"""Credential-free signing contracts: all macOS commands here are Linux stubs."""

import contextlib
import hashlib
import io
import json
import os
from pathlib import Path
import re
import subprocess
import sys
import tarfile
import tempfile
from types import SimpleNamespace
import unittest

import package


ROOT = Path(__file__).resolve().parents[1]
SECRETS = ("MACOS_CERT_P12_BASE64", "MACOS_CERT_PASSWORD", "APPLE_API_KEY_P8_BASE64",
           "APPLE_API_KEY_ID", "APPLE_API_ISSUER_ID", "APPLE_TEAM_ID")


def workflow_job(name, filename=None):
    filename = filename or ("alpha.yml" if name == "macos-sign" else "package.yml")
    workflow = (ROOT / ".github/workflows" / filename).read_text()
    return re.search(rf"(?ms)^  {name}:\n(.*?)(?=^  [a-z][a-z-]*:|\Z)", workflow)[1]


def workflow_steps(job="macos-sign", filename=None):
    return re.split(r"(?m)^      - ", workflow_job(job, filename))[1:]


def field(step, name):
    match = re.search(rf"(?ms)^        {name}: (.*?)(?=^        [a-z_-]+:|\Z)", step)
    return match[1].strip() if match else ""


class WorkflowSigningTests(unittest.TestCase):
    def test_secret_environment_and_event_boundary(self):
        job = workflow_job("macos-sign")
        self.assertRegex(job, r"(?m)^    environment: release$")
        self.assertRegex(job, r"(?m)^    needs: build$")
        self.assertRegex(job, r"(?m)^    runs-on: macos-15$")
        self.assertRegex(job, r"(?m)^    timeout-minutes: 150$")
        self.assertIn("    permissions:\n      contents: read\n", job)
        condition = re.search(r"(?ms)^    if: >-\n(.*?)(?=^    [a-z])", job)[1].strip()
        self.assertNotIn("pull_request", condition)
        self.assertNotIn("tags", condition)
        expression = " ".join(condition.replace("&&", " and ").replace("||", " or ").split())
        for event in ("pull_request", "pull_request_target", "workflow_run", "repository_dispatch",
                      "schedule", "workflow_dispatch", "push"):
            for ref in ("refs/heads/main", "refs/heads/contributor", "refs/tags/v1.2.3", "refs/tags/other"):
                with self.subTest(event=event, ref=ref):
                    actual = eval(expression, {"__builtins__": {}}, {
                        "github": SimpleNamespace(event_name=event, ref=ref)})
                    self.assertEqual(actual, ref == "refs/heads/main" and
                                     event in ("schedule", "workflow_dispatch"))
        # A versioned release signs with the same steps, and only for a pushed v* tag.
        release_job = workflow_job("macos-sign", "release.yml")
        self.assertEqual(workflow_steps("macos-sign", "release.yml"), workflow_steps())
        self.assertRegex(release_job, r"(?m)^    environment: release$")
        self.assertRegex(release_job, r"(?m)^    needs: build$")
        self.assertIn("    permissions:\n      contents: read\n", release_job)
        release_condition = re.search(r"(?m)^    if: (.+)$", release_job)[1]
        self.assertNotIn("pull_request", release_condition)
        expression = release_condition.replace("&&", " and ").replace("||", " or ")
        for event in ("pull_request", "pull_request_target", "workflow_run", "repository_dispatch",
                      "schedule", "workflow_dispatch", "push"):
            for ref in ("refs/heads/main", "refs/heads/contributor", "refs/tags/v1.2.3", "refs/tags/other",
                        "refs/pull/7/merge"):
                with self.subTest(workflow="release.yml", event=event, ref=ref):
                    actual = eval(expression, {"__builtins__": {}}, {
                        "github": SimpleNamespace(event_name=event, ref=ref),
                        "startsWith": lambda text, prefix: text.startswith(prefix)})
                    self.assertEqual(actual, event == "push" and ref == "refs/tags/v1.2.3")
        release = (ROOT / ".github/workflows/release.yml").read_text()
        self.assertNotRegex(release.split("\njobs:\n")[0], r"pull_request|workflow_run|repository_dispatch|schedule")
        steps = workflow_steps()
        credential_steps = [step for step in steps if "secrets." in step]
        self.assertEqual([step.splitlines()[0] for step in credential_steps],
                         ["name: Sign and notarize macOS app", "name: Sign and notarize macOS disk image"])
        for step in credential_steps:
            self.assertEqual(set(re.findall(r"secrets\.(\w+)", step)), set(SECRETS))
            self.assertEqual(set(re.findall(r"secrets\.(\w+)", re.search(r"(?ms)^        env:\n(.*?)(?=^        run:)", step)[1])), set(SECRETS))
            for line in step.splitlines():
                if "secrets." in line:
                    match = re.fullmatch(r"          (\w+): \$\{\{ secrets\.(\w+) \}\}", line)
                    self.assertIsNotNone(match, line)
                    self.assertEqual(match[1], match[2])
            self.assertIn("        env:\n", step)
        for workflow_path in sorted((ROOT / ".github/workflows").glob("*.yml")):
            name = workflow_path.name
            workflow = (ROOT / ".github/workflows" / name).read_text()
            signs = name in ("alpha.yml", "release.yml")
            outside_signing = workflow.replace(workflow_job("macos-sign", name), "") if signs else workflow
            self.assertNotRegex(outside_signing, r"secrets\.|MACOS_CERT|APPLE_")
            self.assertNotRegex(workflow, r"(?m)^\s*secrets:")
            if not signs:
                self.assertNotRegex(workflow, r"(?m)^  macos-sign:")
            else:
                # Environment secrets are empty in a reusable workflow, and a caller could pass its own.
                self.assertNotIn("workflow_call:", workflow)
        fallback = next(s for s in workflow_steps("build") if s.startswith("name: Ad-hoc sign"))
        self.assertEqual(field(fallback, "if"), "runner.os == 'macOS'")
        cleanup = next(s for s in steps if s.startswith("name: Clean up macOS signing"))
        self.assertEqual(field(cleanup, "if"), "always()")
        self.assertIn("cleanup-macos-signing.sh", cleanup)
        self.assertGreater(steps.index(cleanup), max(steps.index(step) for step in credential_steps))
        self.assertIn('run: test "$MACOS_SIGNED" = true', job)

    def test_no_credential_tracing_and_only_pinned_actions_in_signing(self):
        steps = workflow_steps()
        uses = re.findall(r"(?:^uses:|^        uses:) (.*)", "\n".join(steps), re.M)
        self.assertEqual(len(uses), 4)
        for action, reference in zip(("checkout", "download-artifact", "upload-artifact", "upload-artifact"), uses):
            self.assertRegex(reference, rf"^actions/{action}@[0-9a-f]{{40}} # v4\.\d+\.\d+$")
        checkout = steps[0]
        self.assertIn("persist-credentials: false", checkout)
        self.assertNotIn("ref:", checkout)
        self.assertNotRegex(workflow_job("macos-sign"), r"(?i)cache|pull_request|head_ref")
        build_uses = re.findall(r"(?:^uses:|^        uses:) (\S+)", "\n".join(workflow_steps("build")), re.M)
        self.assertEqual([action.split("@")[0] for action in build_uses],
                         ["actions/checkout", "actions/setup-python", "Swatinem/rust-cache", "actions/cache",
                          "ilammy/setup-nasm", "msys2/setup-msys2", "actions/upload-artifact"])
        for action in build_uses:
            self.assertRegex(action, r"@[0-9a-f]{40}\Z")
        for step in steps + workflow_steps("build"):
            self.assertNotRegex(step, r"\b(?:set|bash)\s+-\w*x")
            self.assertNotRegex(step, r'echo\s+["\']?\$\{?(?:MACOS|APPLE)')
            if any(word in step for word in ("sign-macos.sh", "sign-dmg-macos.sh", "cleanup-macos-signing.sh")):
                self.assertNotIn("uses:", step)
        for script in ("sign-macos.sh", "sign-dmg-macos.sh", "cleanup-macos-signing.sh"):
            content = (ROOT / "packaging" / script).read_text()
            self.assertNotRegex(content, r"\b(?:set|bash)\s+-\w*x")
            self.assertNotRegex(content, r'echo\s+["\']?\$\{?(?:MACOS|APPLE)')
            self.assertIn("set +x", content)

    def test_archive_selection_and_publication_survive_signing_failure(self):
        workflow = (ROOT / ".github/workflows/package.yml").read_text()
        self.assertIn("value: ${{ jobs.checksums.outputs.build-result }}", workflow)
        checksums = workflow_job("checksums")
        self.assertIn("needs: [build, appimage, linux-packages, windows-installer]", checksums)
        self.assertIn("always() && needs.build.result == 'success'", checksums)
        self.assertIn("build-result: ${{ steps.build-result.outputs.result }}", checksums)
        self.assertTrue(workflow_steps("checksums")[-1].startswith("name: Record successful platform builds"))
        self.assertIn("run: echo 'result=success'", workflow_steps("checksums")[-1])
        for name, dependency in (("alpha.yml", "build"), ("release.yml", "build")):
            content = (ROOT / ".github/workflows" / name).read_text()
            publish = workflow_job("publish", name)
            self.assertIn(f"if: always() && needs.{dependency}.result == 'success' && "
                          f"needs.{dependency}.outputs.build-result == 'success'", publish)
            self.assertRegex(publish, r"(?m)^    needs: \[build, macos-sign, windows-sign\]$")
            self.assertIn("macOS build is ad-hoc sealed (not notarized)", content)
            self.assertIn("${{ steps.archives.outputs.macos_signed }}", content)
            self.assertIn("${{ steps.archives.outputs.windows_signed }}", content)
            self.assertIn('--notes "${macos_notice}. ${windows_notice}."' if name == "release.yml" else "${macos_notice}", content)
            self.assertIn("select-artifacts dist", content)
            self.assertNotIn("merge-multiple: true", content)
            steps = workflow_steps("publish", name)
            select = next(i for i, step in enumerate(steps) if "select-artifacts dist" in step)
            self.assertIn("package.py checksums dist", steps[select + 1])
        self.assertIn("select-artifacts dist", checksums)
        self.assertIn("merge-multiple: false", checksums)
        self.assertIn("gh release delete nightly --cleanup-tag --yes", (ROOT / ".github/workflows/alpha.yml").read_text())
        self.assertIn("--verify-tag", (ROOT / ".github/workflows/release.yml").read_text())
        restore = next(s for s in workflow_steps() if s.startswith("name: Restore staged"))
        self.assertIn("mkdir _package", restore)
        self.assertIn("tar -xzf unsigned/openmt2001-macos-arm64.tar.gz -C _package", restore)
        self.assertNotIn("xattr", restore)
        archive = next(s for s in workflow_steps() if s.startswith("name: Archive and inspect"))
        self.assertIn("package.py archive --target macos-arm64", archive)
        self.assertIn("package.py inspect dist/openmt2001-macos-arm64.tar.gz", archive)
        signing = workflow_steps()
        self.assertIn("name: openmt2001-macos-arm64-adhoc", signing[1])
        signed = next(i for i, step in enumerate(signing) if "name: openmt2001-macos-arm64-signed" in step)
        build_dmg = next(i for i, step in enumerate(signing) if step.startswith("name: Build macOS disk image"))
        self.assertLess(signed, build_dmg)  # a dmg failure cannot lose the signed archive
        self.assertIn("name: openmt2001-macos-arm64-dmg-signed", signing[-1])
        self.assertIn("runner.os == 'macOS' && '-adhoc'", workflow_steps("build")[-1])


class ArtifactSelectionTests(unittest.TestCase):
    def fixture(self, root, kinds, checksums=False, packages=False):
        for target in package.TARGETS:
            names = [f"openmt2001-macos-arm64-{kind}" for kind in kinds] if target == "macos-arm64" else [package.package_name(target)]
            for name in names:
                artifact = root / name
                artifact.mkdir()
                (artifact / package.archive_name(target)).write_bytes(name.encode())
        if packages:
            extra = {
                "openmt2001-linux-x86_64-appimage": ["openmt2001-linux-x86_64.AppImage"],
                "openmt2001-linux-x86_64-packages": ["openmt2001-linux-x86_64.deb", "openmt2001-linux-x86_64.rpm"],
                "openmt2001-windows-x86_64-installer": ["openmt2001-windows-x86_64-setup.exe"],
            }
            for artifact, names in extra.items():
                (root / artifact).mkdir()
                for name in names:
                    (root / artifact / name).write_bytes(f"invented {name}".encode())
        if checksums:
            (root / "SHA256SUMS").mkdir()
            (root / "SHA256SUMS/SHA256SUMS").write_text("invented checksums")

    def test_signed_preferred_adhoc_fallback_and_exactly_one_mac_archive(self):
        for kinds in (("signed", "adhoc"), ("adhoc",), ("signed",)):
            for with_checksums in (False, True):
                with self.subTest(kinds=kinds, checksums=with_checksums), tempfile.TemporaryDirectory() as directory:
                    root = Path(directory)
                    self.fixture(root, kinds, with_checksums, packages=True)
                    selected = "signed" if "signed" in kinds else "adhoc"
                    self.assertEqual(package.select_artifacts(root), selected == "signed")
                    expected = set(package.RELEASE_FILE_NAMES) - {package.MACOS_DMG}
                    if with_checksums:
                        expected.add("SHA256SUMS")
                        self.assertEqual((root / "SHA256SUMS").read_text(), "invented checksums")
                    self.assertEqual({path.name for path in root.iterdir()}, expected)
                    self.assertEqual((root / package.archive_name("macos-arm64")).read_text(),
                                     f"openmt2001-macos-arm64-{selected}")
                    package.checksums(root)
                    sums = (root / "SHA256SUMS").read_text().splitlines()
                    self.assertEqual(len(sums), 7)
                    digest = hashlib.sha256(f"openmt2001-macos-arm64-{selected}".encode()).hexdigest()
                    self.assertIn(f"{digest}  {package.archive_name('macos-arm64')}", sums)

    def test_extra_formats_are_flattened_once_with_signed_or_adhoc_macos(self):
        extra = {
            "openmt2001-linux-x86_64-appimage": ["openmt2001-linux-x86_64.AppImage"],
            "openmt2001-linux-x86_64-packages": ["openmt2001-linux-x86_64.deb", "openmt2001-linux-x86_64.rpm"],
            "openmt2001-windows-x86_64-installer": ["openmt2001-windows-x86_64-setup.exe"],
        }
        required = set(package.RELEASE_FILE_NAMES) - {"openmt2001-macos-arm64.dmg"}
        for kinds in (("signed", "adhoc"), ("adhoc",), ("signed",)):
            with self.subTest(kinds=kinds), tempfile.TemporaryDirectory() as temporary:
                root = Path(temporary)
                self.fixture(root, kinds, checksums=True)
                for artifact, names in extra.items():
                    (root / artifact).mkdir()
                    for name in names:
                        (root / artifact / name).write_bytes(f"invented {name}".encode())
                self.assertEqual(package.select_artifacts(root), "signed" in kinds)
                self.assertEqual({p.name for p in root.iterdir()}, required | {"SHA256SUMS"})
                for names in extra.values():
                    for name in names:
                        self.assertEqual((root / name).read_bytes(), f"invented {name}".encode())
                package.checksums(root, required)
                self.assertEqual(len((root / "SHA256SUMS").read_text().splitlines()), 7)
                self.assertIn("signed" if "signed" in kinds else "adhoc",
                              (root / package.archive_name("macos-arm64")).read_text())

    def test_extra_artifact_missing_duplicate_or_unexpected_file_fails_before_mutation(self):
        for bad in ("missing", "duplicate", "unexpected", "symlink"):
            if bad == "symlink" and os.name != "posix":
                continue
            with self.subTest(bad=bad), tempfile.TemporaryDirectory() as temporary:
                root = Path(temporary)
                self.fixture(root, ("signed", "adhoc"))
                artifact = root / "openmt2001-linux-x86_64-packages"
                artifact.mkdir()
                deb = artifact / "openmt2001-linux-x86_64.deb"
                deb.write_bytes(b"invented deb")
                if bad != "missing":
                    (artifact / "openmt2001-linux-x86_64.rpm").write_bytes(b"invented rpm")
                if bad == "duplicate":
                    other = root / "openmt2001-linux-x86_64"
                    (other / deb.name).write_bytes(b"dup")
                elif bad == "unexpected":
                    (artifact / "unexpected").touch()
                elif bad == "symlink":
                    deb.unlink()
                    deb.symlink_to(root / "openmt2001-linux-x86_64" / package.archive_name("linux-x86_64"))
                before = set(root.rglob("*"))
                with self.assertRaises(ValueError):
                    package.select_artifacts(root)
                self.assertEqual(set(root.rglob("*")), before)

    def test_missing_and_unexpected_artifacts_fail_before_mutation(self):
        for kinds, extra in (((), False), (("adhoc",), True)):
            with self.subTest(kinds=kinds), tempfile.TemporaryDirectory() as directory:
                root = Path(directory)
                self.fixture(root, kinds)
                if extra:
                    (root / "openmt2001-macos-arm64-adhoc/unexpected").touch()
                before = set(root.rglob("*"))
                with self.assertRaises(ValueError):
                    package.select_artifacts(root)
                self.assertEqual(set(root.rglob("*")), before)

    def test_cli_reports_selection_to_github_output(self):
        for kinds in (("signed", "adhoc"), ("adhoc",)):
            with self.subTest(kinds=kinds), tempfile.TemporaryDirectory() as directory:
                root = Path(directory)
                artifacts = root / "artifacts"
                artifacts.mkdir()
                self.fixture(artifacts, kinds)
                output = root / "output"
                result = subprocess.run([sys.executable, str(ROOT / "packaging/package.py"), "select-artifacts",
                                         str(artifacts), "--github-output", str(output)],
                                        capture_output=True, text=True, check=True)
                self.assertEqual(
                    output.read_text(),
                    f"macos_signed={str('signed' in kinds).lower()}\nwindows_signed=false\n",
                )
                self.assertIn("Selected macOS artifact:", result.stdout)
                self.assertIn("Selected Windows artifacts: unsigned", result.stdout)

    def test_prefers_signed_windows_artifacts_and_rejects_half_signed_pair(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            self.fixture(root, ("signed", "adhoc"))
            for artifact, name, payload in (
                ("openmt2001-windows-x86_64-signed", "openmt2001-windows-x86_64.zip", b"signed-win-zip"),
                ("openmt2001-windows-x86_64-installer-signed", "openmt2001-windows-x86_64-setup.exe", b"signed-win-exe"),
            ):
                folder = root / artifact
                folder.mkdir()
                (folder / name).write_bytes(payload)
            macos_signed, windows_signed = package.select_artifacts_status(root)
            self.assertTrue(macos_signed)
            self.assertTrue(windows_signed)
            self.assertEqual((root / "openmt2001-windows-x86_64.zip").read_bytes(), b"signed-win-zip")
            self.assertEqual((root / "openmt2001-windows-x86_64-setup.exe").read_bytes(), b"signed-win-exe")
            self.assertFalse((root / "openmt2001-windows-x86_64-signed").exists())
            self.assertFalse((root / "openmt2001-windows-x86_64-installer-signed").exists())

        for single_artifact, filename in (
            ("openmt2001-windows-x86_64-signed", "openmt2001-windows-x86_64.zip"),
            ("openmt2001-windows-x86_64-installer-signed", "openmt2001-windows-x86_64-setup.exe"),
        ):
            with self.subTest(single=single_artifact), tempfile.TemporaryDirectory() as directory:
                root = Path(directory)
                self.fixture(root, ("adhoc",))
                folder = root / single_artifact
                folder.mkdir()
                (folder / filename).write_bytes(b"half-signed")
                before = set(root.rglob("*"))
                with self.assertRaisesRegex(ValueError, "Signed Windows zip and installer"):
                    package.select_artifacts_status(root)
                self.assertEqual(set(root.rglob("*")), before)


class RearchiveTests(unittest.TestCase):
    @unittest.skipUnless(os.name == "posix", "tar extraction preserves executable modes")
    def test_extracted_package_can_be_stapled_and_rearchived_with_existing_writer(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            build, signing = root / "build", root / "signing"
            required, _ = package.package_files("macos-arm64")
            for name in required:
                path = build / "_package" / name
                path.parent.mkdir(parents=True, exist_ok=True)
                path.write_bytes(b"invented package resource\n")
            for name in ("openmt2001", "ffmpeg"):
                (build / "_package/OpenMT2001.app/Contents/MacOS" / name).chmod(0o755)
            unsigned = package.archive(build, "macos-arm64")
            (signing / "_package").mkdir(parents=True)
            subprocess.run(["tar", "-xzf", str(unsigned), "-C", str(signing / "_package")], check=True)
            # Stand in for codesign/stapler; no native tools or secrets here.
            app = signing / "_package/OpenMT2001.app"
            (app / "Contents/_CodeSignature").mkdir()
            (app / "Contents/_CodeSignature/CodeResources").write_bytes(b"invented seal")
            (app / "Contents/CodeResources").write_bytes(b"invented staple")
            final = package.archive(signing, "macos-arm64")
            with contextlib.redirect_stdout(io.StringIO()):
                package.inspect(final)
            with tarfile.open(final) as bundle:
                for name in required:
                    self.assertEqual(bundle.extractfile(name).read(), b"invented package resource\n")
                for name in ("openmt2001", "ffmpeg"):
                    self.assertEqual(bundle.getmember(f"OpenMT2001.app/Contents/MacOS/{name}").mode, 0o755)
                self.assertEqual(bundle.extractfile("OpenMT2001.app/Contents/CodeResources").read(), b"invented staple")
                self.assertEqual(bundle.extractfile("OpenMT2001.app/Contents/_CodeSignature/CodeResources").read(),
                                 b"invented seal")


@unittest.skipUnless(os.name == "posix", "POSIX command stubs")
class SigningCommandTests(unittest.TestCase):
    def fixture(self, root):
        app = root / "App with spaces.app"
        (app / "Contents/MacOS").mkdir(parents=True)
        (app / "Contents/Info.plist").write_text("synthetic metadata")
        for name in ("openmt2001", "ffmpeg", "helper.dylib"):
            (app / "Contents/MacOS" / name).write_text("synthetic Mach-O")
        commands = root / "bin"
        commands.mkdir()
        # Never log arguments to security/notarytool: these stubs also see only invented values.
        stubs = {
            "security": '''
import json, os, pathlib, stat, sys
args = sys.argv[1:]
with open(os.environ['SIGN_TRACE'], 'a') as out:
    out.write('security ' + args[0] + '\\n')
state = pathlib.Path(os.environ['SEARCH_LIST'])
if args[0] == 'list-keychains':
    if '-s' in args:
        paths = args[args.index('-s') + 1:]
        state.write_text(json.dumps(paths))
    else:
        for path in json.loads(state.read_text()):
            print(json.dumps(path))
elif args[0] == 'create-keychain':
    pathlib.Path(args[-1]).touch()
    state.write_text(json.dumps([args[-1], *json.loads(state.read_text())]))
elif args[0] == 'delete-keychain':
    pathlib.Path(args[-1]).unlink()
elif args[0] == 'import':
    cert = pathlib.Path(args[1])
    for name in ('certificate.p12', 'AuthKey.p8'):
        path = cert.parent / name
        assert stat.S_IMODE(path.stat().st_mode) == 0o600
        assert path.read_bytes() == b'invented signing fixture'
    assert stat.S_IMODE(cert.parent.stat().st_mode) == 0o700
''',
            "codesign": '''
import os, sys
with open(os.environ['SIGN_TRACE'], 'a') as out:
    out.write('codesign ' + ('verify ' if '--verify' in sys.argv else 'sign ') + sys.argv[-1] + '\\n')
if '--verify' in sys.argv:
    assert '--deep' in sys.argv and '--strict' in sys.argv and '--verbose=2' in sys.argv
    sys.exit(int(os.environ.get('VERIFY_STATUS', '0')))
assert '--deep' not in sys.argv
assert '--options' in sys.argv and 'runtime' in sys.argv and '--timestamp' in sys.argv
''',
            "file": "import sys; print('XML metadata' if sys.argv[-1].endswith('Info.plist') else 'Mach-O')",
            "ditto": '''
import pathlib, sys
pathlib.Path(sys.argv[-1]).touch()
''',
            "xcrun": '''
import json, os, pathlib, sys
args = sys.argv[1:]
with open(os.environ['SIGN_TRACE'], 'a') as out:
    out.write('xcrun ' + ' '.join(args[:2]) + '\\n')
if args[:2] == ['notarytool', 'submit']:
    assert json.loads(pathlib.Path(os.environ['SEARCH_LIST']).read_text()) == ['/invented/Login Keychain-db', '/invented/System.keychain']
    assert '--key' in args and '--key-id' in args and '--issuer' in args
    assert args[args.index('--timeout') + 1] == '75m' and '--wait' in args
    assert '--apple-id' not in args and '--password' not in args
    if os.environ.get('EMPTY_RESULT'):
        sys.exit(1)
    print(json.dumps({'status': os.environ.get('NOTARY_STATUS', 'Accepted'), 'id': 'invented-submission'}))
    sys.exit(int(os.environ.get('SUBMIT_STATUS', '0')))
if args[:2] == ['notarytool', 'log']:
    print('invented notary failure log')
if args[:2] == ['stapler', 'validate']:
    sys.exit(int(os.environ.get('STAPLER_STATUS', '0')))
''',
            "spctl": '''
import os, sys
print(os.environ.get('ASSESSMENT', 'accepted source=Notarized Developer ID'), file=sys.stderr)
sys.exit(int(os.environ.get('SPCTL_STATUS', '0')))
''',
            "tar": '''
import pathlib, sys
(pathlib.Path(sys.argv[sys.argv.index('-C') + 1]) / 'OpenMT2001.app').mkdir()
''',
            "xattr": "pass",
        }
        for name, body in stubs.items():
            path = commands / name
            path.write_text('#!/usr/bin/env python3\n' + body)
            path.chmod(0o755)
        search = root / "search-list"
        search.write_text(json.dumps(['/invented/Login Keychain-db', '/invented/System.keychain']))
        env = {key: value for key, value in os.environ.items() if not key.startswith(('MACOS_', 'APPLE_'))}
        env.update(PATH=f"{commands}:{os.environ['PATH']}", RUNNER_TEMP=str(root),
                   SIGN_TRACE=str(root / 'trace'), SEARCH_LIST=str(search), GITHUB_OUTPUT=str(root / 'outputs'))
        env.update({name: 'invented-secret-value' for name in SECRETS})
        env.update(APPLE_TEAM_ID='WB7BUK5Z7C', MACOS_CERT_P12_BASE64='aW52ZW50ZWQgc2lnbmluZyBmaXh0dXJl',
                   APPLE_API_KEY_P8_BASE64='aW52ZW50ZWQgc2lnbmluZyBmaXh0dXJl')
        return app, env

    def test_sign_notarize_staple_and_failure_cleanup(self):
        cases = ({}, {'NOTARY_STATUS': 'Invalid'}, {'SUBMIT_STATUS': '1'}, {'VERIFY_STATUS': '7'},
                 {'STAPLER_STATUS': '1'}, {'SPCTL_STATUS': '1'}, {'ASSESSMENT': 'accepted source=Developer ID'})
        for overrides in cases:
            with self.subTest(overrides=overrides), tempfile.TemporaryDirectory() as directory:
                root = Path(directory)
                app, env = self.fixture(root)
                env.update(overrides)
                result = subprocess.run(['bash', str(ROOT / 'packaging/sign-macos.sh'), str(app)],
                                        env=env, capture_output=True, text=True)
                self.assertEqual(result.returncode == 0, not overrides, result.stderr)
                operations = (root / 'trace').read_text().splitlines()
                signs = [line for line in operations if line.startswith('codesign sign')]
                self.assertEqual(signs[0], f'codesign sign {app}/Contents/MacOS/ffmpeg')
                self.assertEqual(signs[-1], f'codesign sign {app}')
                self.assertEqual(len(signs), 4)
                for name in ('ffmpeg', 'openmt2001', 'helper.dylib'):
                    self.assertIn(f'codesign sign {app}/Contents/MacOS/{name}', signs)
                if 'NOTARY_STATUS' in overrides or 'SUBMIT_STATUS' in overrides:
                    self.assertIn('invented notary failure log', result.stdout)
                    self.assertNotIn('xcrun stapler staple', operations)
                self.assertEqual(json.loads((root / 'search-list').read_text()),
                                 ['/invented/Login Keychain-db', '/invented/System.keychain'])
                self.assertEqual(operations[-1], 'security delete-keychain')
                self.assertFalse(list(root.glob('openmt-sign.*')))
                self.assertFalse((root / 'openmt-signing-state').exists())
                self.assertEqual((root / 'outputs').read_text(), 'signed=false\n' + ('signed=true\n' if not overrides else ''))
                self.assertNotIn('invented-secret-value', result.stdout + result.stderr)
                # The separate always() cleanup is safe after the EXIT trap succeeded.
                subprocess.run(['bash', str(ROOT / 'packaging/cleanup-macos-signing.sh')], env=env, check=True)

    def test_independent_cleanup_after_interruption(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            _, env = self.fixture(root)
            scratch = root / 'openmt-sign.invented'
            scratch.mkdir()
            for name in ('certificate.p12', 'AuthKey.p8', 'signing.keychain-db'):
                (scratch / name).write_text('invented unfinished signing state')
            (scratch / 'keychains.json').write_text((root / 'search-list').read_text())
            (root / 'search-list').write_text(json.dumps([str(scratch / 'signing.keychain-db')]))
            (root / 'openmt-signing-state').write_text(str(scratch) + '\n')
            subprocess.run(['bash', str(ROOT / 'packaging/cleanup-macos-signing.sh')], env=env, check=True)
            self.assertFalse(scratch.exists())
            self.assertFalse((root / 'openmt-signing-state').exists())
            self.assertEqual(json.loads((root / 'search-list').read_text()),
                             ['/invented/Login Keychain-db', '/invented/System.keychain'])

    def test_archived_copy_must_pass_gatekeeper_and_stapler_when_signed(self):
        for job, name in (("macos-sign", "name: Verify archived notarized macOS"),
                          ("build", "name: Verify archived macOS")):
            step = next(step for step in workflow_steps(job) if step.startswith(name))
            run = re.search(r'(?s)^        run: \|\n(.*)', step, re.M)[1]
            run = '\n'.join(line[10:] for line in run.splitlines())
            for overrides in ({}, {'VERIFY_STATUS': '1'}, {'SPCTL_STATUS': '1'},
                              {'STAPLER_STATUS': '1'}, {'ASSESSMENT': 'accepted source=Developer ID'}):
                with self.subTest(job=job, overrides=overrides), tempfile.TemporaryDirectory() as directory:
                    root = Path(directory)
                    _, env = self.fixture(root)
                    env.update(overrides)
                    result = subprocess.run(['bash', '-c', run], env=env, capture_output=True, text=True)
                    expected = not overrides or (job == "build" and 'VERIFY_STATUS' not in overrides)
                    self.assertEqual(result.returncode == 0, expected, result.stderr)
