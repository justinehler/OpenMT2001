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


def allowed(expression, states, built="success"):
    expression = expression.replace("always()", "True")
    expression = expression.replace("needs.build.outputs.build-result", repr(built))
    expression = re.sub(r"needs\.([\w-]+)\.result", lambda m: repr(states[m[1]]), expression)
    expression = expression.replace("github.ref", repr("refs/heads/main"))
    return eval(expression.replace("&&", " and ").replace("||", " or "), {"__builtins__": {}})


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
                for signing in results:
                    self.assertEqual(allowed(publish_gate, {"build": "success", "macos-sign": signing},
                                             built="success" if successful else ""), successful)
        self.assertFalse(allowed(publish_gate, {"build": "failure", "macos-sign": "success"}))


if __name__ == "__main__":
    unittest.main()
