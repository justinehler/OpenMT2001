"""Planted sources for the fixed-address executable read check."""
import contextlib
import io
from pathlib import Path
import tempfile
import unittest

import check_exe_reads as check

DIRECT = """fn load(image: &PeImage) {
    let bytes = image.at(0x500000, 4);
}
"""


class ScanTests(unittest.TestCase):
    def lines(self, source, path="src/consumer.rs"):
        return check.scan({path: source}).get(path, [])

    def test_counts_every_way_of_reading_by_position(self):
        source = """fn load(image: &PeImage, data: &ExecutableData) {
    image.at(0x500000, 4);
    image
        .at(BASE + index * 4, 4);
    image.f32_at(SCALE);
    image.raw().file_at(span);
    let read = PeImage::f32_at;
    Cells::process_allocation(bytes);
    data.span(CanonicalSpan { start, len });
}
"""
        self.assertEqual(self.lines(source), [2, 4, 5, 6, 7, 8, 9])

    def test_counts_closure_and_helper_calls_that_pass_an_address(self):
        # A new address given to an existing helper is a new read.
        source = """fn paths(image: &PeImage) {
    let read = |address| -> Result<(), String> {
        image.at(address, 48)
    };
    read(0x500000);
    read(0x500030);
}
fn word(pe: &PeImage, at: u32) { pe.at(at, 4); }
fn float(pe: &PeImage, at: u32) { word(pe, at); }
fn use_them(pe: &PeImage) { float(pe, 0x500000); }
fn cells(cells: &Cells) { cells.word(0x500000); }
"""
        self.assertEqual(self.lines(source), [3, 5, 6, 8, 9, 10])

    def test_counts_calls_of_a_method_helper(self):
        source = """impl Reader<'_> {
    fn word(&self, at: u32) { self.image.at(at, 4); }
    fn both(&self) { self.word(0x500000); }
}
"""
        self.assertEqual(self.lines(source), [2, 3])

    def test_indexed_accessor_calls_are_not_new_reads(self):
        source = """pub fn group(image: &PeImage, category: u32) { image.at(TABLE + category * 4, 4); }
fn rank(image: &PeImage) { group(image, 1); }
"""
        self.assertEqual(self.lines(source), [1])

    def test_follows_a_public_helper_into_other_files(self):
        sources = {
            "src/text/resources.rs": "pub fn ntbs(pe: &PeImage, address: u32) { pe.at(address, 4); }\n",
            "src/by_path.rs": "fn a(pe: &PeImage) { resources::ntbs(pe, 0x500000); }\n",
            "src/by_import.rs": "use crate::text::resources::{self, ntbs};\nfn a(pe: &PeImage) { ntbs(pe, 0x500000); }\n",
            "src/unrelated.rs": "fn a(cells: &Cells) { cells.ntbs(0x500000, 8); }\n",
        }
        found = check.scan(sources)
        self.assertEqual(found["src/by_path.rs"], [1])
        self.assertEqual(found["src/by_import.rs"], [2])
        self.assertNotIn("src/unrelated.rs", found)

    def test_ignores_the_layer_and_test_files(self):
        for path in (
            "src/executable/game_data/players.rs",
            "src/game_data.rs",
            "src/game_data/pack/mod.rs",
            "src/pe.rs",
            "src/pe/player_data.rs",
            "src/consumer/tests.rs",
            "src/consumer_tests.rs",
            "src/consumer/tests/case.rs",
            "src/consumer_test_support.rs",
            "crates/game/tests/city.rs",
        ):
            with self.subTest(path):
                self.assertEqual(self.lines(DIRECT, path), [])
        self.assertEqual(self.lines(DIRECT, "src/pe_consumer.rs"), [2])

    def test_ignores_test_items_but_not_what_follows_them(self):
        source = """#[cfg(test)]
mod tests {
    fn a(image: &PeImage) { image.at(1, 4); }
}
#[test]
fn b() { image.at(1, 4); }
#[cfg(all(test, unix))]
fn c<A, B>() { image.at(1, 4); }
struct Fixture {
    #[cfg(any(test, feature = "test-support"))]
    hook: u32,
}
#[cfg(not(test))]
fn d() { image.at(1, 4); }
#[cfg(any(test, feature = "lua4"))]
fn e() { image.at(1, 4); }
"""
        self.assertEqual(self.lines(source), [14, 16])
        self.assertEqual(self.lines("#![cfg(test)]\\n" + DIRECT), [])

    def test_ignores_comments_strings_and_definitions(self):
        source = r'''/// Calls image.at(0x500000, 4).
/* outer /* image.at(1, 4) */ image.at(2, 4) */
fn at(&self) {
    let quote = '"';
    let text = "image.at(1, 4) \" // still text";
    let raw = r#"image.at(1, "4")"#;
    let url = "https://example.invalid"; image.at(3, 4);
    cells.read(0x500000, 4);
    let (name_at, file_bytes) = (1, 2);
}
'''
        self.assertEqual(self.lines(source), [7])


class RatchetTests(unittest.TestCase):
    def setUp(self):
        directory = tempfile.TemporaryDirectory()
        self.addCleanup(directory.cleanup)
        self.root = Path(directory.name)
        (self.root / ".github").mkdir()
        (self.root / "src").mkdir()

    def source(self, text, name="consumer.rs"):
        (self.root / "src" / name).write_text(text, encoding="utf-8")

    def run_check(self, *arguments):
        output = io.StringIO()
        with contextlib.redirect_stdout(output):
            status = check.main(["--root", str(self.root), *arguments])
        return status, output.getvalue()

    def baseline(self):
        return check.read_baseline(self.root / check.BASELINE)

    def test_planted_read_fails_with_file_line_and_remedy(self):
        self.source("fn quiet() {}\n", "quiet.rs")
        check.write_baseline(self.root / check.BASELINE, {})
        self.assertEqual(self.run_check()[0], 0)
        self.source(DIRECT)
        status, output = self.run_check()
        self.assertEqual(status, 1)
        self.assertIn("src/consumer.rs:2: fixed-address read", output)
        self.assertIn("Add a named item", output)
        self.assertIn("docs/game-data-layers.md", output)

    def test_baselined_reads_pass_and_growth_fails(self):
        self.source(DIRECT)
        check.write_baseline(self.root / check.BASELINE, {"src/consumer.rs": 1})
        self.assertEqual(self.run_check()[0], 0)
        self.source(DIRECT + DIRECT.replace("load", "again"))
        self.assertEqual(self.run_check()[0], 1)
        # Updating never accepts growth.
        self.assertEqual(self.run_check("--update")[0], 1)
        self.assertEqual(self.baseline(), {"src/consumer.rs": 1})

    def test_stale_entries_fail_until_the_baseline_shrinks(self):
        self.source("fn quiet() {}\n")
        check.write_baseline(self.root / check.BASELINE, {"src/consumer.rs": 2, "src/gone.rs": 1})
        status, output = self.run_check()
        self.assertEqual(status, 1)
        self.assertIn("stale entry: src/gone.rs", output)
        self.assertEqual(self.run_check("--update")[0], 0)
        self.assertEqual(self.baseline(), {})


if __name__ == "__main__":
    unittest.main()
