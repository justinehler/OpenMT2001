"""Credential-free signing contracts: all macOS commands here are Linux stubs."""

import json
import os
from pathlib import Path
import re
import subprocess
import tempfile
from types import SimpleNamespace
import unittest


ROOT = Path(__file__).resolve().parents[1]
SECRETS = ("MACOS_CERT_P12_BASE64", "MACOS_CERT_PASSWORD", "APPLE_API_KEY_P8_BASE64",
           "APPLE_API_KEY_ID", "APPLE_API_ISSUER_ID", "APPLE_TEAM_ID")


def workflow_steps():
    build = (ROOT / ".github/workflows/package.yml").read_text().split("  checksums:")[0]
    return re.split(r"(?m)^      - ", build)[1:]


def field(step, name):
    match = re.search(rf"(?ms)^        {name}: (.*?)(?=^        [a-z_-]+:|\Z)", step)
    return match[1].strip() if match else ""


class WorkflowSigningTests(unittest.TestCase):
    def test_secret_environment_and_event_boundary(self):
        steps = workflow_steps()
        credential_steps = [step for step in steps if re.search(r"secrets\.(?:MACOS_CERT|APPLE_)", step)]
        self.assertEqual(len(credential_steps), 1)
        step = credential_steps[0]
        condition = field(step, "if").removeprefix(">-").strip()
        self.assertIn("github.event_name", condition)
        # Execute the actual workflow allowlist against hostile and trusted callers.
        expression = condition.replace("&&", " and ").replace("||", " or ")
        expression = " ".join(expression.split())
        for event in ("pull_request", "pull_request_target", "workflow_run", "repository_dispatch",
                      "schedule", "workflow_dispatch", "push"):
            for ref in ("refs/heads/main", "refs/heads/contributor", "refs/tags/v1.2.3", "refs/tags/other"):
                for platform in ("macOS", "Linux", "Windows"):
                    with self.subTest(event=event, ref=ref, platform=platform):
                        actual = eval(expression, {"__builtins__": {}}, {
                            "github": SimpleNamespace(event_name=event, ref=ref),
                            "runner": SimpleNamespace(os=platform),
                            "startsWith": lambda value, prefix: value.startswith(prefix)})
                        expected = platform == "macOS" and (event in ("schedule", "workflow_dispatch") or
                            (event == "push" and (ref == "refs/heads/main" or ref.startswith("refs/tags/v"))))
                        self.assertEqual(actual, expected)
        self.assertEqual(set(re.findall(r"secrets\.(\w+)", step)), set(SECRETS))
        for line in step.splitlines():
            if "secrets." in line:
                match = re.fullmatch(r"          (\w+): \$\{\{ secrets\.(\w+) \}\}", line)
                self.assertIsNotNone(match, line)
                self.assertEqual(match[1], match[2])
        self.assertIn("        env:\n", step)
        workflow = (ROOT / ".github/workflows/package.yml").read_text()
        declarations = workflow.split("    secrets:\n", 1)[1].split("permissions:", 1)[0]
        self.assertEqual(set(re.findall(r"^      (\w+):", declarations, re.M)), set(SECRETS))
        fallback = next(s for s in steps if s.startswith("name: Ad-hoc sign"))
        self.assertEqual(field(fallback, "if"), "runner.os == 'macOS' && steps.macos-sign.outcome == 'skipped'")
        cleanup = next(s for s in steps if s.startswith("name: Clean up macOS signing"))
        self.assertEqual(field(cleanup, "if"), "always() && runner.os == 'macOS'")
        self.assertIn("cleanup-macos-signing.sh", cleanup)
        for caller in ("alpha.yml", "release.yml"):
            self.assertIn("secrets: inherit", (ROOT / ".github/workflows" / caller).read_text())

    def test_no_credential_tracing_or_new_actions(self):
        steps = workflow_steps()
        for step in steps:
            self.assertNotRegex(step, r"\b(?:set|bash)\s+-\w*x")
            self.assertNotRegex(step, r'echo\s+["\']?\$\{?(?:MACOS|APPLE)')
        uses = re.findall(r"(?:^uses:|^        uses:) (\S+)", "\n".join(steps), re.M)
        self.assertEqual(uses, ["actions/checkout@v4", "actions/setup-python@v5", "Swatinem/rust-cache@v2",
                                "actions/cache@v4", "ilammy/setup-nasm@v1", "msys2/setup-msys2@v2",
                                "actions/upload-artifact@v4"])
        for step in steps:
            if any(word in step for word in ("sign-macos.sh", "cleanup-macos-signing.sh")):
                self.assertNotIn("uses:", step)
        for script in ("sign-macos.sh", "cleanup-macos-signing.sh"):
            content = (ROOT / "packaging" / script).read_text()
            self.assertNotRegex(content, r"\b(?:set|bash)\s+-\w*x")
            self.assertNotRegex(content, r'echo\s+["\']?\$\{?(?:MACOS|APPLE)')
            self.assertIn("set +x", content)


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
    assert args[args.index('--timeout') + 1] == '20m' and '--wait' in args
    assert '--apple-id' not in args and '--password' not in args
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
        step = next(step for step in workflow_steps() if step.startswith('name: Verify archived macOS'))
        run = re.search(r'(?s)^        run: \|\n(.*)', step, re.M)[1]
        run = '\n'.join(line[10:] for line in run.splitlines())
        for signed in ('true', 'false'):
            for overrides in ({}, {'SPCTL_STATUS': '1'}, {'STAPLER_STATUS': '1'}, {'ASSESSMENT': 'accepted source=Developer ID'}):
                with self.subTest(signed=signed, overrides=overrides), tempfile.TemporaryDirectory() as directory:
                    root = Path(directory)
                    _, env = self.fixture(root)
                    env.update(overrides, MACOS_SIGNED=signed)
                    result = subprocess.run(['bash', '-c', run], env=env, capture_output=True, text=True)
                    self.assertEqual(result.returncode == 0, signed == 'false' or not overrides, result.stderr)
