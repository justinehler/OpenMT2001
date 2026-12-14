//! Operating-system random bytes for secrets that must not be guessable, such
//! as reconnect tokens. Nothing here falls back to a clock, a counter or a
//! process-local hasher: when the operating system cannot supply randomness
//! the caller gets an error and issues no secret.

/// Fill `out` with cryptographically secure random bytes from the OS.
pub fn fill(out: &mut [u8]) -> Result<(), String> {
    imp::fill(out)
}

#[cfg(unix)]
mod imp {
    use std::{fs::File, io::Read};

    pub fn fill(out: &mut [u8]) -> Result<(), String> {
        File::open("/dev/urandom")
            .and_then(|mut file| file.read_exact(out))
            .map_err(|error| format!("The operating system gave no secure random bytes: {error}"))
    }
}

#[cfg(windows)]
mod imp {
    // RtlGenRandom, exported by advapi32 as SystemFunction036, is the
    // documented way to reach the system CSPRNG without extra libraries.
    #[link(name = "advapi32")]
    unsafe extern "system" {
        #[link_name = "SystemFunction036"]
        fn rtl_gen_random(buffer: *mut u8, length: u32) -> u8;
    }

    pub fn fill(out: &mut [u8]) -> Result<(), String> {
        for chunk in out.chunks_mut(u32::MAX as usize) {
            // SAFETY: `chunk` is a live, writable buffer of exactly `length` bytes.
            let ok = unsafe { rtl_gen_random(chunk.as_mut_ptr(), chunk.len() as u32) };
            if ok == 0 {
                return Err("The operating system gave no secure random bytes.".into());
            }
        }
        Ok(())
    }
}

#[cfg(not(any(unix, windows)))]
mod imp {
    pub fn fill(_: &mut [u8]) -> Result<(), String> {
        Err("No secure random source on this platform.".into())
    }
}

#[cfg(test)]
mod tests {
    use super::fill;

    #[test]
    fn successive_fills_differ_and_are_not_zero() {
        let mut seen = std::collections::HashSet::new();
        for _ in 0..256 {
            let mut bytes = [0u8; 16];
            fill(&mut bytes).unwrap();
            assert_ne!(bytes, [0; 16]);
            assert!(seen.insert(bytes), "a repeated 128-bit value");
        }
    }
}
