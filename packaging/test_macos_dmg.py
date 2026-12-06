"""Synthetic UDIF validation and credential-free DMG workflow contracts."""

import contextlib
import io
import json
import os
from pathlib import Path
import re
import subprocess
import sys
import tempfile
import unittest

import package
import test_macos_signing as signing


ROOT = Path(__file__).resolve().parents[1]


def dmg_steps():
    return signing.workflow_job('macos-sign'), signing.workflow_steps()


def synthetic_dmg():
    payload = b'invented compressed disk' * 32
    trailer = bytearray(512)
    trailer[:4] = b'koly'
    trailer[4:8] = (4).to_bytes(4, 'big')
    trailer[8:12] = (512).to_bytes(4, 'big')
    trailer[32:40] = (256).to_bytes(8, 'big')
    trailer[216:224] = (256).to_bytes(8, 'big')
    trailer[224:232] = (len(payload) - 256).to_bytes(8, 'big')
    return payload + trailer


class DmgInspectionTests(unittest.TestCase):
    def test_udif_envelope_and_cli(self):
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / 'openmt2001-macos-arm64.dmg'
            path.write_bytes(synthetic_dmg())
            with contextlib.redirect_stdout(io.StringIO()) as output:
                package.inspect_dmg(path)
            self.assertIn('UDIF trailer valid', output.getvalue())
            result = subprocess.run(['python3', str(ROOT / 'packaging/package.py'), 'inspect-dmg', str(path)],
                                    capture_output=True, text=True)
            self.assertEqual(result.returncode, 0, result.stderr)
            self.assertIn('UDIF trailer valid', result.stdout)

    def test_rejects_truncated_misplaced_or_out_of_bounds_trailers(self):
        valid = synthetic_dmg()
        cases = [b'', b'koly', valid[-512:], valid[:-1], valid + b'extra', b'koly' + bytes(1024)]
        for offset, value in ((8, 511), (32, 0), (24, len(valid)), (216, len(valid)), (224, 0)):
            malformed = bytearray(valid)
            width = 4 if offset == 8 else 8
            malformed[len(valid) - 512 + offset:len(valid) - 512 + offset + width] = value.to_bytes(width, 'big')
            cases.append(bytes(malformed))
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / 'synthetic.dmg'
            for index, data in enumerate(cases):
                with self.subTest(case=index):
                    path.write_bytes(data)
                    with self.assertRaises(ValueError):
                        package.inspect_dmg(path)


class DmgWorkflowTests(unittest.TestCase):
    def test_dmg_follows_verified_tar_and_requires_all_proofs_before_upload(self):
        job, steps = dmg_steps()
        prefixes = ('name: Sign and notarize macOS app',
                    'name: Require notarized signing', 'name: Archive and inspect notarized',
                    'name: Verify archived notarized', 'name: Build macOS disk image',
                    'name: Sign and notarize macOS disk image', 'name: Require notarized disk image',
                    'name: Clean up macOS signing', 'name: Verify mounted',
                    'name: Remove macOS disk image scratch')
        positions = [next(i for i, step in enumerate(steps) if step.startswith(prefix)) for prefix in prefixes]
        self.assertEqual(positions, sorted(set(positions)))
        # The signed archive is uploaded after its verification and BEFORE any dmg step.
        signed_upload = next(i for i, step in enumerate(steps) if 'name: openmt2001-macos-arm64-signed' in step)
        self.assertGreater(signed_upload, positions[3])
        self.assertLess(signed_upload, positions[4])
        self.assertIn('make-dmg-macos.sh _package/OpenMT2001.app dist/openmt2001-macos-arm64.dmg', job)
        self.assertIn('run: test "$MACOS_DMG_SIGNED" = true', job)
        self.assertIn('name: openmt2001-macos-arm64-dmg-signed', steps[-1])
        self.assertIn('path: dist/openmt2001-macos-arm64.dmg', steps[-1])
        proof = next(step for step in steps if step.startswith('name: Verify mounted'))
        self.assertNotIn('MACOS_DMG_SIGNED', proof)
        self.assertNotIn('||', proof)
        self.assertNotIn('Informational', proof)
        self.assertIn('set -euo pipefail', proof)
        self.assertIn('test -L "$mountpoint/Applications"', proof)
        self.assertIn('test -f "$mountpoint/START HERE.txt"', proof)
        self.assertIn('if: always()', next(step for step in steps if step.startswith('name: Remove')))
        publish = signing.workflow_job('publish', 'alpha.yml')
        self.assertIn("if: always() && needs.build.result == 'success'", publish)
        self.assertNotIn("needs.macos-sign.result == 'success'", publish)
        self.assertIn('select-artifacts dist', publish)
        self.assertIn('package.py checksums dist', publish)
        self.assertIn('gh release create nightly dist/*', publish)
        self.assertIn('if [[ -f dist/openmt2001-macos-arm64.dmg ]]; then', publish)
        self.assertIn('macOS build is Developer ID signed and notarized (archive and dmg)', publish)
        self.assertNotIn('make-dmg-macos.sh', signing.workflow_job('build'))

    @unittest.skipUnless(sys.platform.startswith("linux"), "runs the Linux publish job's bash snippet (macOS ships bash 3.2)")
    def test_release_notice_tracks_the_selected_assets_after_dmg_failure(self):
        steps = signing.workflow_steps('publish', 'alpha.yml')
        publish = next(step for step in steps if step.startswith('name: Replace the nightly'))
        run = re.search(r'(?ms)^        run: \|\n(.*)', publish)[1]
        # Exercise the notice from the real workflow without invoking release commands.
        run = '\n'.join(line[10:] for line in run.splitlines()).split('# GitHub removes the tag of a deleted release')[0]
        run += 'printf "%s" "$macos_notice"\n'
        for signed, dmg, expected in (
                ('true', True, 'macOS build is Developer ID signed and notarized (archive and dmg)'),
                ('true', False, 'macOS build is Developer ID signed and notarized (archive)'),
                ('false', False, 'macOS build is ad-hoc sealed (not notarized)')):
            with self.subTest(signed=signed, dmg=dmg), tempfile.TemporaryDirectory() as directory:
                root = Path(directory)
                (root / 'dist').mkdir()
                if dmg:
                    (root / 'dist' / package.MACOS_DMG).touch()
                result = subprocess.run(['bash', '-c', run], cwd=root, text=True, capture_output=True,
                                        env=dict(os.environ, MACOS_SIGNED=signed, GITHUB_SHA='a' * 40, GH_REPO='invented/example'),
                                        check=True)
                self.assertEqual(result.stdout, expected)

    def test_optional_dmg_selection_and_checksums(self):
        for kinds, dmg in ((('signed', 'adhoc'), True), (('signed',), True), (('signed',), False), (('adhoc',), False)):
            with self.subTest(kinds=kinds, dmg=dmg), tempfile.TemporaryDirectory() as directory:
                root = Path(directory)
                signing.ArtifactSelectionTests().fixture(root, kinds, checksums=True, packages=True)
                if dmg:
                    artifact = root / 'openmt2001-macos-arm64-dmg-signed'
                    artifact.mkdir()
                    (artifact / package.MACOS_DMG).write_bytes(synthetic_dmg())
                package.select_artifacts(root)
                package.checksums(root)
                manifest = (root / 'SHA256SUMS').read_text()
                self.assertEqual(len(manifest.splitlines()), 8 if dmg else 7)
                self.assertEqual(package.MACOS_DMG in manifest, dmg)
                if dmg:
                    self.assertEqual((root / package.MACOS_DMG).read_bytes(), synthetic_dmg())
                    (root / 'openmt2001-unsigned.dmg').touch()
                    with self.assertRaises(ValueError):
                        package.checksums(root)

    def test_dmg_without_signed_tar_or_with_extra_file_is_rejected_before_mutation(self):
        for kinds, extra in ((('adhoc',), False), (('signed',), True)):
            with self.subTest(kinds=kinds, extra=extra), tempfile.TemporaryDirectory() as directory:
                root = Path(directory)
                signing.ArtifactSelectionTests().fixture(root, kinds)
                artifact = root / 'openmt2001-macos-arm64-dmg-signed'
                artifact.mkdir()
                (artifact / package.MACOS_DMG).write_bytes(synthetic_dmg())
                if extra:
                    (artifact / 'unexpected').touch()
                before = set(root.rglob('*'))
                with self.assertRaises(ValueError):
                    package.select_artifacts(root)
                self.assertEqual(set(root.rglob('*')), before)


@unittest.skipUnless(os.name == 'posix', 'POSIX command stubs')
class DmgSigningTests(unittest.TestCase):
    def test_image_layout_preserves_the_stapled_app_without_editing_it(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            app = root / 'Stapled app with spaces.app'
            (app / 'Contents').mkdir(parents=True)
            (app / 'Contents/Info.plist').write_bytes(b'invented metadata')
            (app / 'Contents/CodeResources').write_bytes(b'invented notarization ticket')
            before = {p.relative_to(app): p.read_bytes() for p in app.rglob('*') if p.is_file()}
            commands = root / 'bin'
            commands.mkdir()
            (commands / 'ditto').write_text('''#!/usr/bin/env python3
import shutil, sys
assert sys.argv[1:3] == ['--rsrc', '--extattr']
shutil.copytree(sys.argv[-2], sys.argv[-1])
''')
            (commands / 'hdiutil').write_text('''#!/usr/bin/env python3
import os, pathlib, sys
args = sys.argv[1:]
with open(os.environ['IMAGE_TRACE'], 'a') as out:
    out.write(args[0] + '\\n')
if args[0] == 'create':
    assert args[args.index('-format') + 1] == 'UDZO'
    assert args[args.index('-fs') + 1] == 'HFS+'
    layout = pathlib.Path(args[args.index('-srcfolder') + 1])
    assert {p.name for p in layout.iterdir()} == {'Applications', 'OpenMT2001.app', 'START HERE.txt'}
    assert (layout / 'Applications').is_symlink()
    assert os.readlink(layout / 'Applications') == '/Applications'
    assert (layout / 'OpenMT2001.app/Contents/CodeResources').read_bytes() == b'invented notarization ticket'
    guide = (layout / 'START HERE.txt').read_text()
    assert 'Drag OpenMT2001.app onto Applications' in guide
    assert 'own Monopoly Tycoon game files' in guide
    pathlib.Path(args[-1]).write_bytes(b'invented disk image')
''')
            for path in commands.iterdir():
                path.chmod(0o755)
            output = root / package.MACOS_DMG
            env = dict(os.environ, PATH=f"{commands}:{os.environ['PATH']}", RUNNER_TEMP=str(root),
                       IMAGE_TRACE=str(root / 'image-trace'))
            subprocess.run(['bash', str(ROOT / 'packaging/make-dmg-macos.sh'), str(app), str(output)],
                           env=env, check=True)
            self.assertEqual((root / 'image-trace').read_text().splitlines(), ['create', 'verify', 'imageinfo'])
            self.assertEqual({p.relative_to(app): p.read_bytes() for p in app.rglob('*') if p.is_file()}, before)
            self.assertEqual(output.read_bytes(), b'invented disk image')
            self.assertFalse(list(root.glob('openmt-dmg.*')))

    def test_quarantined_copies_require_every_proof_and_detach_on_failure(self):
        _, steps = dmg_steps()
        step = next(step for step in steps if step.startswith('name: Verify mounted'))
        run = re.search(r'(?ms)^        run: \|\n(.*)', step)[1]
        run = '\n'.join(line[10:] for line in run.splitlines())
        for signed in ('true', 'false'):
            for failure in ('', 'codesign', 'dmg-seal', 'spctl', 'dmg-spctl', 'stapler', 'dmg-stapler', 'mounted-seal'):
                with self.subTest(signed=signed, failure=failure), tempfile.TemporaryDirectory() as directory:
                    root = Path(directory)
                    commands = root / 'bin'
                    commands.mkdir()
                    source = root / '_package/OpenMT2001.app/Contents/Resources'
                    source.mkdir(parents=True)
                    (source / 'START HERE.txt').write_text('invented guide')
                    (root / 'dist').mkdir()
                    (root / 'dist/openmt2001-macos-arm64.dmg').write_bytes(synthetic_dmg())
                    (root / 'packaging').symlink_to(ROOT / 'packaging', target_is_directory=True)
                    stub = '''#!/usr/bin/env python3
import os, pathlib, shutil, sys
command = pathlib.Path(sys.argv[0]).name
args = sys.argv[1:]
root = pathlib.Path(os.environ['RUNNER_TEMP'])
with (root / 'trace').open('a') as out:
    out.write(command + ' ' + ' '.join(args) + '\\n')
failure = os.environ['PROOF_FAILURE']
if command == 'ditto':
    source, destination = map(pathlib.Path, args[-2:])
    if source.is_dir():
        shutil.copytree(source, destination)
    else:
        shutil.copy2(source, destination)
elif command == 'hdiutil' and args[0] == 'attach':
    assert all(flag in args for flag in ('-readonly', '-nobrowse', '-noverify'))
    mount = pathlib.Path(args[args.index('-mountpoint') + 1])
    shutil.copytree(root / '_package/OpenMT2001.app', mount / 'OpenMT2001.app')
    (mount / 'Applications').symlink_to('/Applications')
    shutil.copy2(mount / 'OpenMT2001.app/Contents/Resources/START HERE.txt', mount / 'START HERE.txt')
elif command == 'codesign':
    assert all(flag in args for flag in ('--verify', '--strict', '--verbose=2'))
    assert ('--deep' in args) == args[-1].endswith('.app')
    if ('dmgmount' in args[-1] and failure == 'mounted-seal') or ('dmg-proof' in args[-1] and failure == ('dmg-seal' if args[-1].endswith('.dmg') else 'codesign')):
        sys.exit(1)
elif command == 'xattr':
    assert args[:2] == ['-w', 'com.apple.quarantine'] and args[2].startswith('0083;') and args[2].endswith(';Safari;')
elif command == 'spctl':
    rejected = failure == ('dmg-spctl' if args[-1].endswith('.dmg') else 'spctl')
    print('rejected' if rejected else 'accepted source=Notarized Developer ID')
    sys.exit(int(rejected))
elif command == 'xcrun':
    assert args[:2] == ['stapler', 'validate']
    sys.exit(int(failure == ('dmg-stapler' if args[-1].endswith('.dmg') else 'stapler')))
'''
                    for name in ('ditto', 'hdiutil', 'codesign', 'xattr', 'spctl', 'xcrun'):
                        path = commands / name
                        path.write_text(stub)
                        path.chmod(0o755)
                    env = dict(os.environ, PATH=f"{commands}:{os.environ['PATH']}", RUNNER_TEMP=str(root),
                               MACOS_DMG_SIGNED=signed, PROOF_FAILURE=failure)
                    result = subprocess.run(['bash', '-c', run], cwd=root, env=env, capture_output=True, text=True)
                    expected = not failure
                    self.assertEqual(result.returncode == 0, expected, result.stdout + result.stderr)
                    trace = (root / 'trace').read_text()
                    self.assertIn('hdiutil detach', trace)
                    if failure != 'mounted-seal':
                        quarantines = [line for line in trace.splitlines() if line.startswith('xattr')]
                        self.assertEqual(len(quarantines), 2)
                        self.assertIn('/dmg-proof/openmt2001-macos-arm64.dmg', quarantines[0])
                        self.assertIn('/dmg-proof/OpenMT2001.app', quarantines[1])

    def test_sign_notarize_staple_assess_and_cleanup(self):
        cases = ({}, {'NOTARY_STATUS': 'Invalid'}, {'SUBMIT_STATUS': '1'}, {'EMPTY_RESULT': '1'}, {'VERIFY_STATUS': '1'},
                 {'STAPLER_STATUS': '1'}, {'SPCTL_STATUS': '1'}, {'ASSESSMENT': 'accepted source=Developer ID'})
        for overrides in cases:
            with self.subTest(overrides=overrides), tempfile.TemporaryDirectory() as directory:
                root = Path(directory)
                _, env = signing.SigningCommandTests().fixture(root)
                env.update(overrides)
                dmg = root / 'Image with spaces.dmg'
                dmg.write_bytes(synthetic_dmg())
                (root / 'bin/codesign').write_text('''#!/usr/bin/env python3
import os, sys
assert sys.argv[-1].endswith('.dmg')
assert '--strict' in sys.argv if '--verify' in sys.argv else ('--timestamp' in sys.argv and '--force' in sys.argv)
assert '--deep' not in sys.argv
if '--verify' in sys.argv:
    sys.exit(int(os.environ.get('VERIFY_STATUS', '0')))
assert sys.argv[sys.argv.index('--sign') + 1] == 'Developer ID Application: Justin Ehler (WB7BUK5Z7C)'
''')
                (root / 'bin/spctl').write_text('''#!/usr/bin/env python3
import os, sys
assert sys.argv[1:6] == ['--assess', '--type', 'open', '--context', 'context:primary-signature']
print(os.environ.get('ASSESSMENT', 'accepted source=Notarized Developer ID'), file=sys.stderr)
sys.exit(int(os.environ.get('SPCTL_STATUS', '0')))
''')
                result = subprocess.run(['bash', str(ROOT / 'packaging/sign-dmg-macos.sh'), str(dmg)],
                                        env=env, capture_output=True, text=True)
                self.assertEqual(result.returncode == 0, not overrides, result.stderr)
                operations = (root / 'trace').read_text().splitlines()
                if not overrides:
                    for operation in ('xcrun notarytool submit', 'xcrun stapler staple', 'xcrun stapler validate'):
                        self.assertIn(operation, operations)
                self.assertEqual(operations[-1], 'security delete-keychain')
                self.assertEqual(json.loads((root / 'search-list').read_text()),
                                 ['/invented/Login Keychain-db', '/invented/System.keychain'])
                self.assertFalse(list(root.glob('openmt-sign.*')))
                self.assertFalse((root / 'openmt-signing-state').exists())
                self.assertNotIn('invented-secret-value', result.stdout + result.stderr)
                self.assertEqual((root / 'outputs').read_text(), 'signed=false\n' + ('signed=true\n' if not overrides else ''))
                subprocess.run(['bash', str(ROOT / 'packaging/cleanup-macos-signing.sh')], env=env, check=True)

    def test_missing_credentials_never_touch_keychain_or_notary(self):
        for missing in signing.SECRETS:
            with self.subTest(missing=missing), tempfile.TemporaryDirectory() as directory:
                root = Path(directory)
                _, env = signing.SigningCommandTests().fixture(root)
                del env[missing]
                result = subprocess.run(['bash', str(ROOT / 'packaging/sign-dmg-macos.sh'), 'unused.dmg'],
                                        env=env, capture_output=True, text=True)
                self.assertNotEqual(result.returncode, 0)
                self.assertIn('refusing to publish a DMG', result.stderr)
                self.assertFalse((root / 'trace').exists())
                self.assertEqual((root / 'outputs').read_text(), 'signed=false\n')
