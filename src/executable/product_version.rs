//! The product version an executable prints for itself. The welcome panel's
//! caption (original 0x40a850 and its siblings) formats a "<word> %i.%i" literal
//! with two constants pushed at the call site: major, then minor. Every build
//! carries its own pair, so the number is read from the player's own file. The
//! literal is found by its shape (a single word, a space, the two integer
//! conversions), so the engine carries none of the executable's own text.

use super::raw_pe::RawPe;

/// Tail of the caption literal; the word in front of it is not interpreted.
const CAPTION_TAIL: &[u8] = b"%i.%i\0";
const LONGEST_WORD: usize = 16;

/// Product version as "major.minor", or `None` when the file does not carry the
/// caption call in the expected shape (`push minor; push major; push format`)
/// or its call sites disagree.
pub fn caption_version(exe: &[u8]) -> Option<String> {
    let (major, minor) = caption_pair(&RawPe::parse(exe).ok()?)?;
    Some(format!("{major}.{minor}"))
}

/// The same version as the (major, minor) integers the original passes.
pub fn caption_pair(raw: &RawPe<'_>) -> Option<(i32, i32)> {
    let sections = raw.sections();
    let bytes = |section: &super::raw_pe::Section| raw.file_at(section.raw).ok();
    let mut found = None;
    for section in sections {
        let data = bytes(section)?;
        let mut from = 0;
        while let Some(tail) = find(&data[from..], CAPTION_TAIL) {
            let tail = from + tail;
            from = tail + 1;
            let Some(at) = caption_start(data, tail) else {
                continue;
            };
            let address = raw
                .base()
                .0
                .checked_add(section.rva)?
                .checked_add(u32::try_from(at).ok()?)?;
            let mut call = [0x6a, 0, 0x6a, 0, 0x68, 0, 0, 0, 0];
            call[5..].copy_from_slice(&address.to_le_bytes());
            for code in sections {
                let code = bytes(code)?;
                let mut start = 0;
                // The two immediates differ per build, so match around them.
                while let Some(hit) = find_call(&code[start..], &call) {
                    let hit = start + hit;
                    start = hit + 1;
                    let (minor, major) = (code[hit + 1], code[hit + 3]);
                    if minor >= 100 || major >= 100 {
                        return None;
                    }
                    if *found.get_or_insert((major, minor)) != (major, minor) {
                        return None;
                    }
                }
            }
        }
    }
    found.map(|(major, minor)| (i32::from(major), i32::from(minor)))
}

/// Start of a "<word> " literal ending right before `tail`: ASCII letters and
/// one space, preceded by the end of the previous string or the section start.
fn caption_start(data: &[u8], tail: usize) -> Option<usize> {
    let word = data[..tail.checked_sub(1)?]
        .iter()
        .rev()
        .take_while(|b| b.is_ascii_alphabetic())
        .count();
    let start = tail - 1 - word;
    let bounded = start == 0 || data[start - 1] == 0;
    (data[tail - 1] == b' ' && (1..=LONGEST_WORD).contains(&word) && bounded).then_some(start)
}

fn find(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack.windows(needle.len()).position(|w| w == needle)
}

/// Find `6a ii 6a jj 68 <address>` where only the two immediates are free.
fn find_call(haystack: &[u8], shape: &[u8; 9]) -> Option<usize> {
    haystack
        .windows(shape.len())
        .position(|w| w[0] == shape[0] && w[2] == shape[2] && w[4..] == shape[4..])
}

#[cfg(test)]
mod tests {
    use super::*;

    /// One section holding code then data, image base 0x400000, section at
    /// 0x1000. `calls` are (minor, major) pairs placed one per call site.
    fn image(format: &[u8], calls: &[(u8, u8)]) -> Vec<u8> {
        let base = 0x40_0000u32;
        let rva = 0x1000u32;
        let mut section = Vec::new();
        let format_at = 0x100usize;
        let address = base + rva + format_at as u32;
        for (minor, major) in calls {
            section.extend_from_slice(&[0x6a, *minor, 0x6a, *major, 0x68]);
            section.extend_from_slice(&address.to_le_bytes());
            section.extend_from_slice(&[0x90; 3]);
        }
        assert!(section.len() <= format_at);
        // Strings follow one another, each ended by a NUL.
        section.resize(format_at - 1, 0xcc);
        section.push(0);
        section.extend_from_slice(format);
        section.resize(0x200, 0);
        let mut file = vec![0u8; 0x400];
        file[..2].copy_from_slice(b"MZ");
        file[0x3c..0x40].copy_from_slice(&0x80u32.to_le_bytes());
        let pe = 0x80;
        file[pe..pe + 4].copy_from_slice(b"PE\0\0");
        file[pe + 4..pe + 6].copy_from_slice(&0x14cu16.to_le_bytes());
        file[pe + 6..pe + 8].copy_from_slice(&1u16.to_le_bytes());
        file[pe + 20..pe + 22].copy_from_slice(&0xe0u16.to_le_bytes());
        let optional = pe + 24;
        file[optional..optional + 2].copy_from_slice(&0x10bu16.to_le_bytes());
        file[optional + 28..optional + 32].copy_from_slice(&base.to_le_bytes());
        let table = optional + 0xe0;
        file[table..table + 5].copy_from_slice(b".text");
        file[table + 8..table + 12].copy_from_slice(&0x200u32.to_le_bytes());
        file[table + 12..table + 16].copy_from_slice(&rva.to_le_bytes());
        file[table + 16..table + 20].copy_from_slice(&0x200u32.to_le_bytes());
        file[table + 20..table + 24].copy_from_slice(&0x200u32.to_le_bytes());
        file.truncate(0x200);
        file.extend_from_slice(&section);
        file
    }

    #[test]
    fn reads_the_pair_pushed_at_the_caption_call() {
        let format = b"Build %i.%i\0";
        assert_eq!(
            caption_version(&image(format, &[(0, 1)])).as_deref(),
            Some("1.0")
        );
        assert_eq!(
            caption_version(&image(format, &[(3, 1)])).as_deref(),
            Some("1.3")
        );
        assert_eq!(
            caption_version(&image(format, &[(7, 2)])).as_deref(),
            Some("2.7")
        );
    }

    #[test]
    fn agreeing_call_sites_are_accepted_and_disagreeing_ones_are_not() {
        let format = b"Build %i.%i\0";
        assert_eq!(
            caption_version(&image(format, &[(2, 1), (2, 1), (2, 1)])).as_deref(),
            Some("1.2")
        );
        assert_eq!(caption_version(&image(format, &[(2, 1), (4, 1)])), None);
    }

    #[test]
    fn files_without_the_caption_call_report_nothing() {
        assert_eq!(caption_version(&image(b"Nothing here\0", &[(4, 1)])), None);
        assert_eq!(caption_version(&image(b"Build %i.%i\0", &[])), None);
        assert_eq!(caption_version(&image(b"Fnord q %i.%i\0", &[(4, 1)])), None);
        assert_eq!(caption_version(&image(b"%i.%i\0", &[(4, 1)])), None);
        assert_eq!(caption_version(b"MZ nothing follows"), None);
        assert_eq!(caption_version(&[]), None);
    }

    #[test]
    fn implausible_immediates_are_not_a_version() {
        assert_eq!(caption_version(&image(b"Build %i.%i\0", &[(200, 1)])), None);
    }

    #[test]
    #[ignore = "requires the supplied 1.4 executable"]
    fn supplied_executable_reports_its_version() {
        let exe = std::fs::read(crate::fixtures::path("EXE")).unwrap();
        assert_eq!(caption_version(&exe).as_deref(), Some("1.4"));
    }
}
