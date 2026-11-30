"""Synthetic locked-graph and source-notice tests, without downloading crates."""

import hashlib
import json
from pathlib import Path
import subprocess
import tempfile
import unittest
from unittest.mock import patch

import dependency_licenses as notices


class DependencyLicenseTests(unittest.TestCase):
    def plasma_fixture(self, root):
        metadata = self.fixture(root)
        crate = metadata["packages"][1]
        crate.update(name="wayland-protocols-plasma", version="0.3.12", source=notices.PLASMA_REVIEW["source"])
        source = root / "runtime"
        protocols = source / "plasma-wayland-protocols/src/protocols"
        protocols.mkdir(parents=True)
        # Identical copyright blocks must still identify both affected inputs.
        for name in ("one.xml", "two.xml"):
            (protocols / name).write_text(
                '<protocol><copyright><![CDATA[\nSPDX-FileCopyrightText: 2026 Example Author\n'
                'SPDX-License-Identifier: LGPL-2.1-or-later\n]]></copyright></protocol>')
        license = source / "plasma-wayland-protocols/COPYING.LIB"
        license.write_text("GNU LESSER GENERAL PUBLIC LICENSE\nVersion 2.1\nSynthetic complete licence grant\n")
        inputs = sorted(p.relative_to(source).as_posix() for p in protocols.glob("*.xml"))
        policy = dict(crate=crate["name"], version=crate["version"], cargo_license="MIT", source=crate["source"],
                      xml_inputs=inputs,
                      lgpl_xml_sha256={name: hashlib.sha256((source / name).read_bytes()).hexdigest() for name in inputs},
                      license_file=license.relative_to(source).as_posix(),
                      license_sha256=hashlib.sha256(license.read_bytes()).hexdigest())
        return metadata, crate, source, policy

    def fixture(self, root):
        packages = []
        for name, license in (("openmt-game", "MIT"), ("runtime", "MIT"),
                              ("generated-code", "Apache-2.0"), ("dev-only", "GPL-3.0-only"),
                              ("unrelated-workspace", "unknown")):
            directory = root / name
            directory.mkdir()
            (directory / "Cargo.toml").write_text("synthetic manifest")
            packages.append(dict(id=name, name=name, version="1.2.3", license=license,
                                 manifest_path=str(directory / "Cargo.toml"), authors=["Example Author"],
                                 repository="https://example.org/source", license_file=None))
        nodes = [dict(id=p["id"], deps=[]) for p in packages]
        nodes[0]["deps"] = [dict(pkg=name, dep_kinds=[dict(kind=kind, target=None)])
                            for name, kind in (("runtime", None), ("generated-code", "build"), ("dev-only", "dev"))]
        nodes[1]["deps"] = [dict(pkg="generated-code", dep_kinds=[dict(kind=None, target=None)])]
        return dict(packages=packages, resolve=dict(nodes=nodes), workspace_members=["openmt-game", "unrelated-workspace"])

    def test_selects_shipped_graph_with_build_code_without_dev_or_other_roots(self):
        with tempfile.TemporaryDirectory() as directory:
            metadata = self.fixture(Path(directory))
            self.assertEqual([p["name"] for p in notices.dependencies(metadata)],
                             ["generated-code", "openmt-game", "runtime"])

    def test_preserves_actual_nested_and_declared_notices_and_source_headers(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            metadata = self.fixture(root)
            crate = metadata["packages"][1]
            source = root / "runtime"
            (source / "LICENSE-MIT").write_text("Unique copyright and actual MIT grant")
            (source / "vendor").mkdir()
            (source / "vendor/NOTICE").write_text("Vendor attribution")
            (source / "terms.txt").write_text("Explicit license_file attribution")
            crate["license_file"] = "terms.txt"
            (source / "vendor/embedded.c").write_text("/* Copyright Vendor. Permission is granted. */\nint value;\n")
            contents = notices.render(metadata, root, "linux-x86_64", "f" * 64)
            for expected in ("Unique copyright and actual MIT grant", "Vendor attribution",
                             "Explicit license_file attribution", "Copyright Vendor. Permission is granted.",
                             "runtime 1.2.3", "Licence expression: MIT", "https://example.org/source", "Example Author"):
                self.assertIn(expected, contents)
            self.assertNotIn("int value;", contents)
            self.assertNotIn("dev-only", contents)
            self.assertNotIn(str(root), contents)

    def test_no_licence_file_uses_standard_text_and_authors(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            contents = notices.render(self.fixture(root), root, "macos-arm64", "d" * 64)
            self.assertIn("SPDX MIT", contents)
            self.assertIn("Permission is hereby granted", contents)
            self.assertIn("Apache License", contents)
            self.assertIn("Authors: Example Author", contents)
            self.assertIn("Target: aarch64-apple-darwin", contents)

    def test_declared_licence_in_symlinked_source_directory(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            metadata = self.fixture(root)
            alias = root / "source-alias"
            try:
                alias.symlink_to(root / "runtime", target_is_directory=True)
            except OSError:
                self.skipTest("This Windows account cannot create symlinks")
            crate = metadata["packages"][1]
            crate["manifest_path"] = str(alias / "Cargo.toml")
            crate["license_file"] = "terms.txt"
            (alias / "terms.txt").write_text("Declared grant through symlink")
            self.assertIn("Declared grant through symlink", notices.render(metadata, root, "macos-arm64", "d" * 64))

    def test_vendored_xml_licence_is_checked_even_when_crate_declares_mit(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            metadata = self.fixture(root)
            source = root / "runtime"
            (source / "LICENSE").write_text("synthetic MIT grant")
            (source / "protocol.xml").write_text(
                '<protocol><copyright><![CDATA[\nSPDX-FileCopyrightText: Example\n'
                'SPDX-License-Identifier: LGPL-2.1-or-later\n]]></copyright></protocol>')
            with self.assertRaisesRegex(ValueError, "LGPL-2.1-or-later"):
                notices.render(metadata, root, "linux-x86_64", "d" * 64)

    def test_authors_file_alone_still_needs_standard_licence_text(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            metadata = self.fixture(root)
            (root / "runtime/AUTHORS").write_text("Source Author")
            contents = notices.render(metadata, root, "linux-x86_64", "d" * 64)
            self.assertIn("Source Author", contents)
            self.assertIn("SPDX MIT", contents)

    def test_vendored_copyleft_text_without_spdx_is_rejected(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            metadata = self.fixture(root)
            vendor = root / "runtime/vendor"
            vendor.mkdir()
            (vendor / "COPYING.LIB").write_text("GNU LESSER GENERAL PUBLIC LICENSE\nVersion 2.1")
            with self.assertRaisesRegex(ValueError, "COPYING.LIB.*copyleft"):
                notices.render(metadata, root, "linux-x86_64", "d" * 64)

    def test_pinned_exception_includes_every_copyright_grant_and_source_location(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            metadata, _, _, policy = self.plasma_fixture(root)
            with patch.object(notices, "PLASMA_REVIEW", policy):
                contents = notices.render(metadata, root, "linux-x86_64", "d" * 64)
            for path in policy["xml_inputs"]:
                self.assertIn(f"--- {path} (source notice) ---", contents)
            self.assertEqual(contents.count("SPDX-FileCopyrightText: 2026 Example Author"), 2)
            self.assertIn("GNU LESSER GENERAL PUBLIC LICENSE\nVersion 2.1", contents)
            self.assertIn("Synthetic complete licence grant", contents)
            self.assertIn("https://crates.io/crates/wayland-protocols-plasma/0.3.12", contents)
            self.assertIn("https://github.com/justinehler/OpenMT2001", contents)
            self.assertIn("accepted by the project owner on 2026-11-29 pending any later review", contents)
            self.assertNotIn("LGPL-2.1-or-later", notices.ALLOWED)

    def test_exception_rejects_changed_identity_file_list_licence_copyright_or_grant(self):
        for change in ("version", "source", "manifest licence", "add XML", "remove XML", "rename XML",
                       "XML licence", "XML copyright", "LGPL text", "new copyleft file"):
            with self.subTest(change=change), tempfile.TemporaryDirectory() as directory:
                root = Path(directory)
                metadata, crate, source, policy = self.plasma_fixture(root)
                path = source / policy["xml_inputs"][0]
                if change in ("version", "source"):
                    crate[change] = "changed"
                elif change == "manifest licence":
                    crate["license"] = "Apache-2.0"
                elif change == "add XML":
                    path.with_name("new.xml").write_text("<protocol />")
                elif change == "remove XML":
                    path.unlink()
                elif change == "rename XML":
                    path.rename(path.with_name("renamed.xml"))
                elif change == "XML licence":
                    path.write_text(path.read_text().replace("LGPL-2.1-or-later", "GPL-3.0-only"))
                elif change == "XML copyright":
                    path.write_text(path.read_text().replace("Example Author", "Another Author"))
                elif change == "LGPL text":
                    (source / policy["license_file"]).write_text("Different licence grant")
                else:
                    (source / "COPYING.NEW").write_text("GNU GENERAL PUBLIC LICENSE\nVersion 3")
                with patch.object(notices, "PLASMA_REVIEW", policy), self.assertRaises(ValueError):
                    notices.render(metadata, root, "linux-x86_64", "d" * 64)

    def test_another_crate_cannot_reuse_the_plasma_exception(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            metadata, crate, _, policy = self.plasma_fixture(root)
            crate["name"] = "another-crate"
            with patch.object(notices, "PLASMA_REVIEW", policy), self.assertRaises(ValueError):
                notices.render(metadata, root, "linux-x86_64", "d" * 64)

    def test_spdx_accepts_composites_legacy_slashes_and_reviewed_exception(self):
        for expression in ("MIT/Apache-2.0", "(MIT OR Apache-2.0) AND Unicode-3.0",
                           "Apache-2.0 WITH LLVM-exception OR MIT"):
            self.assertTrue(notices.license_ids(expression))

    def test_spdx_rejects_copyleft_unknown_missing_and_invalid_expressions(self):
        for expression in (None, "", "GPL-3.0-only", "MIT OR LGPL-2.1-only", "LicenseRef-custom",
                           "MIT WITH unknown", "(MIT", "MIT Apache-2.0", "MIT OR", "MIT!", "MIT AND ()"):
            with self.subTest(expression=expression), self.assertRaises(ValueError):
                notices.license_ids(expression)

    def test_reports_all_unapproved_dependencies_before_writing(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            metadata = self.fixture(root)
            metadata["packages"][1]["license"] = "GPL-3.0-only"
            metadata["packages"][2]["license"] = None
            with self.assertRaises(ValueError) as error:
                notices.render(metadata, root, "windows-x86_64", "d" * 64)
            self.assertIn("runtime 1.2.3", str(error.exception))
            self.assertIn("generated-code 1.2.3", str(error.exception))

    def test_generation_passes_locked_target_and_features_to_cargo(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            metadata = self.fixture(root)
            (root / "Cargo.lock").write_text("exact lockfile")
            runtime = root / "share/doc/rust/COPYRIGHT-library.html"
            runtime.parent.mkdir(parents=True)
            runtime.write_text("synthetic Rust runtime copyright")
            result = subprocess.CompletedProcess([], 0, stdout=json.dumps(metadata))
            sysroot = subprocess.CompletedProcess([], 0, stdout=str(root))
            with patch.object(notices.subprocess, "run", side_effect=[result, sysroot]) as run:
                notices.generate(root, "windows-x86_64", "1.99.0")
            command = run.call_args_list[0].args[0]
            self.assertEqual(command[:2], ["cargo", "+1.99.0"])
            self.assertIn("--locked", command)
            self.assertEqual(command[command.index("--features") + 1], "native")
            self.assertEqual(command[command.index("--filter-platform") + 1], "x86_64-pc-windows-msvc")
            output = root / "_dependency-licenses/dependencies-windows-x86_64.txt"
            self.assertIn(hashlib.sha256(b"exact lockfile").hexdigest(), output.read_text())
            self.assertEqual((output.parent / "Rust-runtime.html").read_text(), "synthetic Rust runtime copyright")
            self.assertEqual(run.call_args_list[1].args[0], ["rustc", "+1.99.0", "--print", "sysroot"])

    def test_unapproved_dependency_does_not_produce_output(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            metadata = self.fixture(root)
            metadata["packages"][1]["license"] = "GPL-3.0-only"
            (root / "Cargo.lock").write_text("exact lockfile")
            result = subprocess.CompletedProcess([], 0, stdout=json.dumps(metadata))
            with patch.object(notices.subprocess, "run", return_value=result), self.assertRaises(ValueError):
                notices.generate(root, "linux-x86_64")
            self.assertFalse((root / "_dependency-licenses").exists())


if __name__ == "__main__":
    unittest.main()
