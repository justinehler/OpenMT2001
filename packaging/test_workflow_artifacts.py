"""Check the packaging job graph and artifact names without a YAML dependency."""

import fnmatch
import itertools
from pathlib import Path
import re
from types import SimpleNamespace
import unittest

import package


WORKFLOWS = Path(__file__).resolve().parents[1] / ".github/workflows"


def jobs(text):
    return dict(re.findall(r"(?ms)^  ([\w-]+):\n(.*?)(?=^  [\w-]+:|\Z)",
                           text.split("\njobs:\n", 1)[1]))


def field(text, name, indent):
    match = re.search(rf"(?m)^{' ' * indent}{name}: (.+)$", text)
    return match[1].strip() if match else ""


def expand(name):
    # These are the build/smoke matrix platforms. Fail on unsupported expressions
    # rather than accepting an artifact name whose expansion was not checked.
    result = set()
    for target, os_name in zip(package.TARGETS, ("Linux", "Windows", "macOS")):
        context = {"matrix": SimpleNamespace(target=target), "runner": SimpleNamespace(os=os_name)}
        def replace(match):
            expression = match[1].replace("&&", " and ").replace("||", " or ")
            return str(eval(expression, {"__builtins__": {}}, context))
        result.add(re.sub(r"\$\{\{\s*(.*?)\s*\}\}", replace, name))
    return result


def condition(job):
    match = re.search(r"(?ms)^    if: >-\n(.*?)(?=^    \S)", job)
    return " ".join(match[1].split()) if match else field(job, "if", 4)


def allowed(expression, states, built="success", event="schedule", ref="refs/heads/main"):
    """Evaluate a job's `if:` for one event; an empty condition needs every dependency to succeed."""
    if not expression:
        return all(state == "success" for state in states.values())
    implicit = "always()" not in expression and not all(state == "success" for state in states.values())
    expression = expression.replace("always()", "True")
    expression = expression.replace("needs.build.outputs.build-result", repr(built))
    expression = re.sub(r"needs\.([\w-]+)\.result", lambda m: repr(states[m[1]]), expression)
    expression = expression.replace("github.event_name", repr(event)).replace("github.ref", repr(ref))
    result = eval(expression.replace("&&", " and ").replace("||", " or "),
                  {"__builtins__": {}, "startsWith": lambda text, prefix: text.startswith(prefix)})
    # Without always(), GitHub skips a job whose dependency did not succeed.
    return bool(result) and not implicit


# Every event that can start a workflow here, and one a fork could try.
EVENTS = [(event, ref) for event in ("push", "workflow_dispatch", "schedule", "pull_request", "pull_request_target")
          for ref in ("refs/heads/main", "refs/heads/feature", "refs/tags/v0.1.1", "refs/tags/nightly",
                      "refs/pull/7/merge")]
SIGNING_SECRETS = ("MACOS_CERT_P12_BASE64", "MACOS_CERT_PASSWORD", "APPLE_API_KEY_P8_BASE64",
                   "APPLE_API_KEY_ID", "APPLE_API_ISSUER_ID", "APPLE_TEAM_ID")
AZURE_SIGNING_VARS = ("AZURE_CLIENT_ID", "AZURE_TENANT_ID", "AZURE_SUBSCRIPTION_ID",
                      "AZURE_SIGNING_ENDPOINT", "AZURE_SIGNING_ACCOUNT_NAME", "AZURE_SIGNING_CERT_PROFILE")


def triggers(text):
    return set(re.findall(r"(?m)^  (\w+):", text.split("\non:\n", 1)[1].split("\npermissions:\n", 1)[0]))


class WorkflowArtifactTests(unittest.TestCase):
    def test_every_needs_reference_exists_and_is_declared(self):
        for path in sorted(WORKFLOWS.glob("*.yml")):
            graph = jobs(path.read_text())
            for name, job in graph.items():
                dependencies = set(re.findall(r"[\w-]+", field(job, "needs", 4)))
                with self.subTest(workflow=path.name, job=name):
                    self.assertLessEqual(dependencies, graph.keys())
                    self.assertLessEqual(set(re.findall(r"needs\.([\w-]+)\.", job)), dependencies)
                    self.assertNotIn(name, dependencies)

    def test_every_downloaded_artifact_name_or_pattern_has_an_upload(self):
        uploads, downloads = set(), []
        for path in sorted(WORKFLOWS.glob("*.yml")):
            for job in jobs(path.read_text()).values():
                for step in re.split(r"(?m)^      - ", job)[1:]:
                    if "actions/upload-artifact@" in step:
                        uploads.update(expand(field(step, "name", 10)))
                    elif "actions/download-artifact@" in step:
                        downloads.append((path.name, field(step, "name", 10), field(step, "pattern", 10)))
        self.assertTrue(uploads)
        self.assertTrue(downloads)
        for workflow, name, pattern in downloads:
            with self.subTest(workflow=workflow, name=name, pattern=pattern):
                self.assertTrue(name or pattern, "Do not download diagnostic artifacts into release inputs")
                if name:
                    self.assertLessEqual(expand(name), uploads)
                else:
                    self.assertTrue(fnmatch.filter(uploads, pattern))
                    self.assertNotIn("windows-installer-logs", fnmatch.filter(uploads, pattern))

    def test_required_package_failure_blocks_publish_but_signing_failure_does_not(self):
        checksum_gate = condition(jobs((WORKFLOWS / "package.yml").read_text())["checksums"])
        publish_gate = condition(jobs((WORKFLOWS / "alpha.yml").read_text())["publish"])
        required = ("build", "appimage", "linux-packages", "windows-installer")
        results = ("success", "failure", "skipped", "cancelled")
        for values in itertools.product(results, repeat=len(required)):
            states = dict(zip(required, values))
            successful = all(value == "success" for value in values)
            with self.subTest(states=states):
                self.assertEqual(allowed(checksum_gate, states), successful)
                for mac_sign in results:
                    for win_sign in results:
                        self.assertEqual(
                            allowed(
                                publish_gate,
                                {"build": "success", "macos-sign": mac_sign, "windows-sign": win_sign},
                                built="success" if successful else "",
                            ),
                            successful,
                        )
        self.assertFalse(allowed(publish_gate, {"build": "failure", "macos-sign": "success", "windows-sign": "success"}))

    def test_versioned_release_signs_and_publishes_only_for_a_pushed_version_tag(self):
        text = (WORKFLOWS / "release.yml").read_text()
        graph = jobs(text)
        # No pull_request trigger: a fork or branch PR cannot start this workflow at all.
        self.assertEqual(triggers(text), {"push", "workflow_dispatch"})
        self.assertIn("\n  push:\n    tags: ['v*']\n", text)
        mac_gate = condition(graph["macos-sign"])
        win_gate = condition(graph["windows-sign"])
        publish_gate = condition(graph["publish"])
        results = ("success", "failure", "skipped", "cancelled")
        for event, ref in EVENTS:
            trusted = event == "push" and ref == "refs/tags/v0.1.1"
            with self.subTest(event=event, ref=ref):
                self.assertEqual(allowed(mac_gate, {"build": "success"}, event=event, ref=ref), trusted)
                self.assertEqual(allowed(win_gate, {"build": "success"}, event=event, ref=ref), trusted)
                for signing in results:
                    # A failed or skipped signing job ships the unsigned fallback; it never blocks the release.
                    self.assertEqual(
                        allowed(
                            publish_gate,
                            {"build": "success", "macos-sign": signing, "windows-sign": signing},
                            event=event,
                            ref=ref,
                        ),
                        trusted,
                    )
                    for built in ("", "failure"):
                        self.assertFalse(
                            allowed(
                                publish_gate,
                                {"build": "success", "macos-sign": signing, "windows-sign": signing},
                                built=built,
                                event=event,
                                ref=ref,
                            )
                        )
                    self.assertFalse(
                        allowed(
                            publish_gate,
                            {"build": "failure", "macos-sign": signing, "windows-sign": signing},
                            event=event,
                            ref=ref,
                        )
                    )
                self.assertFalse(allowed(mac_gate, {"build": "failure"}, event=event, ref=ref))
                self.assertFalse(allowed(win_gate, {"build": "failure"}, event=event, ref=ref))
        self.assertEqual(field(graph["publish"], "needs", 4), "[build, macos-sign, windows-sign]")
        self.assertIn("--verify-tag", graph["publish"])

    def test_nightly_signs_only_on_main_and_never_for_a_pull_request(self):
        text = (WORKFLOWS / "alpha.yml").read_text()
        graph = jobs(text)
        # pull_request_target would run for a fork with the base branch as its ref: never add it.
        self.assertEqual(triggers(text), {"schedule", "workflow_dispatch", "pull_request"})
        mac_gate = condition(graph["macos-sign"])
        win_gate = condition(graph["windows-sign"])
        publish_gate = condition(graph["publish"])
        for event, ref in EVENTS:
            with self.subTest(event=event, ref=ref):
                expected = ref == "refs/heads/main" and event in ("schedule", "workflow_dispatch")
                self.assertEqual(allowed(mac_gate, {"build": "success"}, event=event, ref=ref), expected)
                self.assertEqual(allowed(win_gate, {"build": "success"}, event=event, ref=ref), expected)
                # A pull request's ref is refs/pull/N/merge, so the main-only gate excludes it.
                if ref != "refs/heads/main":
                    self.assertFalse(
                        allowed(
                            publish_gate,
                            {"build": "success", "macos-sign": "success", "windows-sign": "success"},
                            event=event,
                            ref=ref,
                        )
                    )

    def test_signing_secrets_stay_inside_the_release_environment_jobs(self):
        mac_signing = {}
        win_signing = {}
        for path in sorted(WORKFLOWS.glob("*.yml")):
            text = path.read_text()
            # Inherited secrets would hand every caller secret to the reusable package workflow.
            self.assertFalse("secrets: inherit" in text, path.name)
            for name, job in jobs(text).items():
                with self.subTest(workflow=path.name, job=name):
                    environment = field(job, "environment", 4)
                    secrets = set(re.findall(r"secrets\.(\w+)", job))
                    if environment:
                        self.assertEqual(environment, "release")
                        self.assertIn(name, ("macos-sign", "windows-sign"))
                        self.assertNotIn("contents: write", job)
                        self.assertIn("persist-credentials: false", job)
                        if name == "macos-sign":
                            self.assertEqual(secrets, set(SIGNING_SECRETS))
                            # Read only; publishing is a separate job without the secrets.
                            self.assertIn("    permissions:\n      contents: read\n", job)
                            self.assertNotIn("id-token: write", job)
                            mac_signing[path.name] = job
                        else:
                            # Windows signing uses OIDC only (no static secrets).
                            self.assertFalse(secrets)
                            self.assertIn("    permissions:\n      contents: read\n      id-token: write\n", job)
                            self.assertEqual(set(re.findall(r"vars\.(AZURE_\w+)", job)), set(AZURE_SIGNING_VARS))
                            win_signing[path.name] = job
                    else:
                        self.assertFalse(secrets, "Secrets need the release environment's own gate")
                        self.assertNotIn("id-token: write", job)
        # package.yml runs for pull requests, so it must never name a secret or an environment.
        self.assertFalse("secrets." in (WORKFLOWS / "package.yml").read_text())
        self.assertEqual(set(mac_signing), {"alpha.yml", "release.yml"})
        self.assertEqual(set(win_signing), {"alpha.yml", "release.yml"})
        # Environment jobs are repeated in both callers: everything after the gate must stay identical.
        mac_bodies = {name: job[job.index("    environment: release\n"):].rstrip() for name, job in mac_signing.items()}
        self.assertEqual(mac_bodies["alpha.yml"], mac_bodies["release.yml"])
        win_bodies = {name: job[job.index("    environment: release\n"):].rstrip() for name, job in win_signing.items()}
        self.assertEqual(win_bodies["alpha.yml"], win_bodies["release.yml"])
        # Third-party code in signing jobs is pinned to a full commit.
        for uses in re.findall(r"uses: (\S+)", mac_bodies["release.yml"]):
            self.assertRegex(uses, r"\Aactions/[\w-]+@[0-9a-f]{40}\Z")
        for uses in re.findall(r"uses: (\S+)", win_bodies["release.yml"]):
            self.assertRegex(uses, r"\A(?:actions|Azure)/[\w-]+@[0-9a-f]{40}\Z")

    def test_release_pipeline_pins_every_action_to_a_full_commit(self):
        # A tag moved in someone else's repository must not change what builds, signs or publishes.
        for name in ("package.yml", "alpha.yml", "release.yml"):
            uses = re.findall(r"(?m)^\s+(?:- )?uses: (.+)$", (WORKFLOWS / name).read_text())
            self.assertTrue(uses)
            for action in uses:
                with self.subTest(workflow=name, uses=action):
                    if action.startswith("./"):
                        self.assertEqual(action, "./.github/workflows/package.yml")
                    else:
                        self.assertRegex(action, r"\A[\w.-]+/[\w.-]+@[0-9a-f]{40} # v\d+\.\d+\.\d+\Z")

    def test_releasing_guide_names_the_signing_secrets_the_workflows_read(self):
        guide = (WORKFLOWS.parents[1] / "RELEASING.md").read_text(encoding="utf-8")
        documented = set(re.findall(r"`((?:MACOS|APPLE)_[A-Z0-9_]+)`", guide))
        self.assertEqual(documented, set(SIGNING_SECRETS))
        for workflow in ("alpha.yml", "release.yml"):
            text = (WORKFLOWS / workflow).read_text()
            with self.subTest(workflow=workflow):
                self.assertEqual(set(re.findall(r"secrets\.((?:MACOS|APPLE)_\w+)", text)), documented)
        scripts = "".join(Path(__file__).with_name(name).read_text()
                          for name in ("sign-macos.sh", "sign-dmg-macos.sh"))
        for name in sorted(documented):
            self.assertIn(name, scripts)
        self.assertIn("`release` environment", guide)
        documented_azure = set(re.findall(r"`(AZURE_[A-Z0-9_]+)`", guide))
        self.assertEqual(documented_azure, set(AZURE_SIGNING_VARS))
        for workflow in ("alpha.yml", "release.yml"):
            text = (WORKFLOWS / workflow).read_text()
            with self.subTest(workflow=workflow, platform="windows"):
                self.assertEqual(set(re.findall(r"vars\.(AZURE_\w+)", text)), documented_azure)

    def test_package_workflow_reads_the_build_version_from_one_place(self):
        # A v* tag can be ahead of Cargo's version. A step that reads Cargo.toml itself would
        # disagree with the engine it checks, and fail the tagged release.
        text = (WORKFLOWS / "package.yml").read_text()
        self.assertFalse("Cargo.toml" in text, "package.yml reads a version from Cargo.toml itself")
        self.assertEqual(text.count("package.build_version(Path.cwd())"), 2)
        self.assertEqual(text.count("package.py identity >> \"$GITHUB_ENV\""), 2)


if __name__ == "__main__":
    unittest.main()
