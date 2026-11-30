use super::*;
use cap_std::fs::{Dir, OpenOptions};
use flate2::{Decompress, FlushDecompress, Status};
use std::sync::atomic::{AtomicU64, Ordering};

struct Segment<'a> {
    stream: Box<dyn ReadSeek + 'a>,
    left: u64,
}
struct Input<'a> {
    segments: Vec<Segment<'a>>,
    current: usize,
    left: u64,
    seed: u64,
    obfuscated: bool,
}
impl Input<'_> {
    fn read_exact(&mut self, mut output: &mut [u8]) -> io::Result<()> {
        if output.len() as u64 > self.left {
            return Err(invalid("read exceeds recorded file size"));
        }
        let original_len = output.len();
        while !output.is_empty() {
            let segment = self
                .segments
                .get_mut(self.current)
                .ok_or_else(|| invalid("missing cabinet segment"))?;
            let count = output
                .len()
                .min(segment.left.min(usize::MAX as u64) as usize);
            if count == 0 {
                self.current += 1;
                continue;
            }
            let (part, rest) = output.split_at_mut(count);
            segment.stream.read_exact(part)?;
            if self.obfuscated {
                for byte in part {
                    *byte = (*byte ^ 0xd5)
                        .rotate_right(2)
                        .wrapping_sub((self.seed % 0x47) as u8);
                    self.seed += 1;
                }
            }
            segment.left -= count as u64;
            output = rest;
        }
        self.left -= original_len as u64;
        Ok(())
    }
}
fn input<'a, S: Source>(cab: &'a Cabinet<S>, file: &File) -> io::Result<Input<'a>> {
    let mut segments = Vec::new();
    let mut left = file.stored_bytes;
    let mut volume = file.volume;
    // Even zero-length files validate the referenced volume and offset.
    loop {
        if volume > cab.limits.max_volumes {
            return Err(invalid("volume limit exceeded"));
        }
        let mut stream = cab.source.open(&format!("data{volume}.cab"))?;
        let len = stream.seek(SeekFrom::End(0))?;
        stream.seek(SeekFrom::Start(0))?;
        let mut header = [0; 84];
        stream.read_exact(&mut header)?;
        if parse::common(&header)? != cab.version {
            return Err(invalid("cabinet volume version mismatch"));
        }
        let u32_at =
            |at| u32::from_le_bytes([header[at], header[at + 1], header[at + 2], header[at + 3]]);
        let u64_at = |at| u64::from(u32_at(at)) | (u64::from(u32_at(at + 4)) << 32);
        let first = u32_at(28) as usize;
        let last = u32_at(32) as usize;
        if first > last || last >= cab.files.len() || !(first..=last).contains(&file.index) {
            return Err(invalid("file outside volume index range"));
        }
        let (offset, length) = if file.flags & 1 == 0 {
            (file.offset, file.stored_bytes)
        } else if file.index == last && u64_at(60) != 0x7fff_ffff {
            (
                u64_at(60),
                if file.compressed {
                    u64_at(76)
                } else {
                    u64_at(68)
                },
            )
        } else if file.index == first {
            (
                u64_at(36),
                if file.compressed {
                    u64_at(52)
                } else {
                    u64_at(44)
                },
            )
        } else {
            return Err(invalid("split file is not a volume endpoint"));
        };
        if offset < 84 || length > left || (length == 0 && left != 0) {
            return Err(invalid("invalid cabinet segment size or offset"));
        }
        range(offset, length, len)?;
        stream.seek(SeekFrom::Start(offset))?;
        segments.push(Segment {
            stream,
            left: length,
        });
        left -= length;
        if left == 0 {
            break;
        }
        if file.flags & 1 == 0 {
            return Err(invalid("unexpected volume continuation"));
        }
        volume = volume
            .checked_add(1)
            .ok_or_else(|| invalid("volume number overflow"))?;
    }
    Ok(Input {
        segments,
        current: 0,
        left: file.stored_bytes,
        seed: 0,
        obfuscated: file.obfuscated,
    })
}

pub(super) fn file<S: Source>(
    cab: &Cabinet<S>,
    index: usize,
    mut writer: impl Write,
    mut progress: impl FnMut(u64) -> io::Result<()>,
) -> io::Result<()> {
    let requested = cab
        .files
        .get(index)
        .ok_or_else(|| invalid("file index out of bounds"))?;
    if !requested.valid {
        return Err(invalid("invalid cabinet file descriptor"));
    }
    let mut resolved = requested;
    while let Some(previous) = resolved.previous {
        resolved = &cab.files[previous];
    }
    let mut input = input(cab, resolved)?;
    let mut digest = Md5::new();
    let mut written = 0u64;
    // One 16-bit compressed chunk plus a deflate lookahead byte. Expanded
    // chunks are at most 64 KiB, independently of the claimed expanded size.
    let mut compressed = vec![0; 65536];
    let mut expanded = vec![0; 65537];
    while input.left > 0 {
        let count = if resolved.compressed {
            let mut length = [0; 2];
            input.read_exact(&mut length)?;
            let length = u16::from_le_bytes(length) as usize;
            if length == 0 {
                return Err(invalid("zero compressed chunk length"));
            }
            input.read_exact(&mut compressed[..length])?;
            compressed[length] = 0;
            let mut decoder = Decompress::new(false);
            let status = decoder
                .decompress(
                    &compressed[..=length],
                    &mut expanded,
                    FlushDecompress::Finish,
                )
                .map_err(|_| invalid("invalid deflate chunk"))?;
            if status != Status::StreamEnd
                || decoder.total_out() > 65536
                || decoder.total_in() < length as u64
            {
                return Err(invalid("incomplete, oversized or trailing deflate chunk"));
            }
            decoder.total_out() as usize
        } else {
            let count = input.left.min(65536) as usize;
            input.read_exact(&mut expanded[..count])?;
            count
        };
        written = written
            .checked_add(count as u64)
            .ok_or_else(|| invalid("expanded size overflow"))?;
        if written > requested.expanded_bytes {
            return Err(invalid("expanded file exceeds recorded size"));
        }
        digest.update(&expanded[..count]);
        writer.write_all(&expanded[..count])?;
        progress(count as u64)?;
    }
    if written != requested.expanded_bytes {
        return Err(invalid("expanded file size mismatch"));
    }
    if digest.finalize().as_slice() != requested.md5 {
        return Err(invalid("cabinet MD5 checksum mismatch"));
    }
    Ok(())
}

struct Temporary<'a> {
    dir: &'a Dir,
    name: String,
}
impl Drop for Temporary<'_> {
    fn drop(&mut self) {
        let _ = self.dir.remove_file(&self.name);
    }
}

fn leaf_directory(root: &Dir, relative: &Path) -> io::Result<Dir> {
    let mut dir = root.try_clone()?;
    for component in relative.components() {
        let std::path::Component::Normal(name) = component else {
            return Err(invalid("unsafe destination path"));
        };
        match dir.create_dir(name) {
            Ok(()) => {}
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {}
            Err(e) => return Err(e),
        }
        let metadata = dir.symlink_metadata(name)?;
        if !metadata.is_dir() || metadata.is_symlink() {
            return Err(invalid("destination component is not a real directory"));
        }
        dir = dir.open_dir(name)?;
    }
    Ok(dir)
}

pub(super) fn extract<S: Source>(
    cab: &Cabinet<S>,
    destination: &Path,
    plan: Plan,
    mut progress: impl FnMut(Progress<'_>) -> bool,
) -> io::Result<()> {
    let total_files = plan.files.len();
    if !progress(Progress {
        total_bytes: plan.total_bytes,
        completed_bytes: 0,
        completed_files: 0,
        total_files,
        path: None,
    }) {
        return Err(cancelled());
    }
    cab.source.check_destination(destination)?;
    std::fs::create_dir_all(destination)?;
    if std::fs::symlink_metadata(destination)?
        .file_type()
        .is_symlink()
    {
        return Err(invalid("destination root is a symlink"));
    }
    let root = Dir::open_ambient_dir(destination, cap_std::ambient_authority())?;
    let mut completed_bytes = 0;
    for (completed_files, planned) in plan.files.iter().enumerate() {
        let parent = planned
            .relative_path
            .parent()
            .ok_or_else(|| invalid("missing destination parent"))?;
        let name = planned
            .relative_path
            .file_name()
            .ok_or_else(|| invalid("missing destination name"))?;
        let dir = leaf_directory(&root, parent)?;
        match dir.symlink_metadata(name) {
            Ok(meta) if !meta.is_file() || meta.is_symlink() => {
                return Err(invalid("destination entry is not a regular file"));
            }
            Ok(_) => {}
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            Err(e) => return Err(e),
        }
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let (temporary, mut output) = loop {
            let temporary = format!(
                ".openmt-extract-{}-{}.part",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            );
            match dir.open_with(&temporary, OpenOptions::new().write(true).create_new(true)) {
                Ok(output) => {
                    break (
                        Temporary {
                            dir: &dir,
                            name: temporary,
                        },
                        output,
                    );
                }
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
                Err(e) => return Err(e),
            }
        };
        file(cab, planned.index, &mut output, |bytes| {
            completed_bytes += bytes;
            if progress(Progress {
                total_bytes: plan.total_bytes,
                completed_bytes,
                completed_files,
                total_files,
                path: Some(&planned.relative_path),
            }) {
                Ok(())
            } else {
                Err(cancelled())
            }
        })?;
        output.sync_all()?;
        drop(output);
        dir.rename(&temporary.name, &dir, name)?;
        drop(temporary);
        if !progress(Progress {
            total_bytes: plan.total_bytes,
            completed_bytes,
            completed_files: completed_files + 1,
            total_files,
            path: Some(&planned.relative_path),
        }) {
            return Err(cancelled());
        }
    }
    Ok(())
}
