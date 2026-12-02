"""Synthetic UDIF validation and credential-free DMG workflow contracts."""

import contextlib
import io
import json
import os
from pathlib import Path
import re
import subprocess
import tempfile
from types import SimpleNamespace
import unittest

import package
import test_macos_signing as signing


ROOT = Path(__file__).resolve().parents[1]


def dmg_steps():
    workflow = (ROOT / '.github/workflows/package.yml').read_text()
    job = workflow.split('  macos-dmg:\n', 1)[1]
    return job, re.split(r'(?m)^      - ', job)[1:]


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
    def test_credentials_only_in_allowlisted_step_environment(self):
        job, steps = dmg_steps()
        self.assertIn('    needs: build\n', job)
        self.assertIn('    runs-on: macos-15\n', job)
        credential_steps = [step for step in steps if 'secrets.' in step]
        self.assertEqual(len(credential_steps), 1)
        step = credential_steps[0]
        condition = signing.field(step, 'if').removeprefix('>-').strip()
        expression = ' '.join(condition.replace('&&', ' and ').replace('||', ' or ').split())
        for event in ('pull_request', 'pull_request_target', 'workflow_run', 'repository_dispatch',
                      'schedule', 'workflow_dispatch', 'push'):
            for ref in ('refs/heads/main', 'refs/heads/contributor', 'refs/tags/v1.2.3', 'refs/tags/other'):
                with self.subTest(event=event, ref=ref):
                    actual = eval(expression, {'__builtins__': {}}, {
                        'github': SimpleNamespace(event_name=event, ref=ref),
                        'startsWith': lambda value, prefix: value.startswith(prefix)})
                    expected = event in ('schedule', 'workflow_dispatch') or (
                        event == 'push' and (ref == 'refs/heads/main' or ref.startswith('refs/tags/v')))
                    self.assertEqual(actual, expected)
        self.assertEqual(set(re.findall(r'secrets\.(\w+)', step)), set(signing.SECRETS))
        environment = re.search(r'(?ms)^        env:\n(.*?)(?=^        run:)', step)[1]
        for line in step.splitlines():
            if 'secrets.' in line:
                self.assertIn(line.strip(), environment)
                match = re.fullmatch(r'          (\w+): \$\{\{ secrets\.(\w+) \}\}', line)
                self.assertIsNotNone(match, line)
                self.assertEqual(match[1], match[2])
        cleanup = next(step for step in steps if step.startswith('name: Clean up'))
        self.assertEqual(signing.field(cleanup, 'if'), 'always()')
        self.assertIn('cleanup-macos-signing.sh', cleanup)
        self.assertIn('tar --xattrs -xzf', job)
        self.assertNotIn('adhoc-sign-macos.sh', job)
        self.assertEqual(re.findall(r'(?:^uses:|^        uses:) (\S+)', '\n'.join(steps), re.M),
                         ['actions/checkout@v4', 'actions/download-artifact@v4', 'actions/upload-artifact@v4'])
        script = (ROOT / 'packaging/sign-dmg-macos.sh').read_text()
        self.assertIn('set +x', script)
        for content in (job, script):
            self.assertNotRegex(content, r'\b(?:set|bash)\s+-\w*x')
            self.assertNotRegex(content, r'echo\s+["\']?\$\{?(?:MACOS|APPLE)')


@unittest.skipUnless(os.name == 'posix', 'POSIX command stubs')
class DmgSigningTests(unittest.TestCase):
    def test_quarantined_copies_enforce_proofs_only_when_signed(self):
        _, steps = dmg_steps()
        step = next(step for step in steps if step.startswith('name: Verify mounted'))
        run = re.search(r'(?ms)^        run: \|\n(.*)', step)[1]
        run = '\n'.join(line[10:] for line in run.splitlines())
        for signed in ('true', 'false'):
            for failure in ('', 'codesign', 'spctl', 'stapler', 'mounted-seal'):
                with self.subTest(signed=signed, failure=failure), tempfile.TemporaryDirectory() as directory:
                    root = Path(directory)
                    commands = root / 'bin'
                    commands.mkdir()
                    source = root / 'dmg-source/OpenMT2001.app/Contents/Resources'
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
    shutil.copytree(root / 'dmg-source/OpenMT2001.app', mount / 'OpenMT2001.app')
    (mount / 'Applications').symlink_to('/Applications')
    shutil.copy2(mount / 'OpenMT2001.app/Contents/Resources/START HERE.txt', mount / 'START HERE.txt')
elif command == 'codesign':
    assert all(flag in args for flag in ('--verify', '--deep', '--strict', '--verbose=2'))
    if ('dmgmount' in args[-1] and failure == 'mounted-seal') or ('dmg-proof' in args[-1] and failure == 'codesign'):
        sys.exit(1)
elif command == 'xattr':
    assert args[:2] == ['-w', 'com.apple.quarantine'] and args[2].startswith('0083;') and args[2].endswith(';Safari;')
elif command == 'spctl':
    print('accepted source=Notarized Developer ID' if failure != 'spctl' else 'rejected')
    sys.exit(int(failure == 'spctl'))
elif command == 'xcrun':
    assert args[:2] == ['stapler', 'validate']
    sys.exit(int(failure == 'stapler'))
'''
                    for name in ('ditto', 'hdiutil', 'codesign', 'xattr', 'spctl', 'xcrun'):
                        path = commands / name
                        path.write_text(stub)
                        path.chmod(0o755)
                    env = dict(os.environ, PATH=f"{commands}:{os.environ['PATH']}", RUNNER_TEMP=str(root),
                               MACOS_DMG_SIGNED=signed, PROOF_FAILURE=failure)
                    result = subprocess.run(['bash', '-c', run], cwd=root, env=env, capture_output=True, text=True)
                    expected = failure != 'mounted-seal' and (signed == 'false' or not failure)
                    self.assertEqual(result.returncode == 0, expected, result.stdout + result.stderr)
                    trace = (root / 'trace').read_text()
                    self.assertIn('hdiutil detach', trace)
                    if failure != 'mounted-seal':
                        quarantines = [line for line in trace.splitlines() if line.startswith('xattr')]
                        self.assertEqual(len(quarantines), 2)
                        self.assertIn('/dmg-proof/openmt2001-macos-arm64.dmg', quarantines[0])
                        self.assertIn('/dmg-proof/OpenMT2001.app', quarantines[1])

    def test_sign_notarize_staple_assess_and_cleanup(self):
        cases = ({}, {'NOTARY_STATUS': 'Invalid'}, {'SUBMIT_STATUS': '1'}, {'VERIFY_STATUS': '1'},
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
                self.assertEqual(result.returncode, 0, result.stderr)
                self.assertIn('shipping an unsigned DMG', result.stdout)
                self.assertFalse((root / 'trace').exists())
                self.assertEqual((root / 'outputs').read_text(), 'signed=false\n')
