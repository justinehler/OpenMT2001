//! Source-only guard for the gameplay values module: numbers, never literals
//! that could carry text.
use std::path::Path;

/// The first line that holds a string, byte-string or character literal, or a
/// construct that could hide one from this reading.
fn literal(source: &str) -> Option<usize> {
    source
        .lines()
        .position(|line| {
            let code = line.split_once("//").map_or(line, |(code, _)| code);
            code.contains(['"', '\'']) || code.contains("/*") || code.contains("stringify!")
        })
        .map(|at| at + 1)
}

#[test]
fn gameplay_values_hold_no_literal_text() {
    let mut pending = vec![Path::new(env!("CARGO_MANIFEST_DIR")).join("src/gameplay_values")];
    let mut files = 0;
    while let Some(folder) = pending.pop() {
        for entry in std::fs::read_dir(folder).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                pending.push(path);
                continue;
            }
            assert_eq!(path.extension().unwrap(), "rs", "{}", path.display());
            let source = std::fs::read_to_string(&path).unwrap();
            assert_eq!(literal(&source), None, "{}", path.display());
            files += 1;
        }
    }
    assert!(files > 1);
}

#[test]
fn literal_reading_finds_each_form() {
    for source in [
        "const A: &str = \"invented\";",
        "const B: &[u8] = b\"invented\";",
        "const C: &str = r#\"invented\"#;",
        "const D: u8 = b'x';",
        "const E: char = 'y';",
        "const F: &str = \"// invented\";",
        "/* hidden */",
        "const G: &str = stringify!(invented words);",
    ] {
        assert_eq!(literal(source), Some(1), "{source}");
    }
    assert_eq!(
        literal("//! The player's \"words\"\nconst H: u8 = 3; // it's"),
        None
    );
}
