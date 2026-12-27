"""The agent journey's workflows: a step that times out must leave the
report's upload, the job's last step, its time, so no job's cap is below the
sum of its steps' caps and no step runs uncapped; and the journey must end
itself before its step would, so the report and the cleanup still happen."""

from pathlib import Path
import re
import sys
import unittest

import yaml

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "scripts"))
from agent_journey import ci, cli  # noqa: E402
from agent_journey.contract import active_rows  # noqa: E402
from agent_live_check.processes import TEARDOWN_SECONDS  # noqa: E402
WORKFLOWS = (".github/workflows/agent-journey.yml", ".github/workflows/agent-clis.yml")


class StepCaps(unittest.TestCase):
    def test_every_step_is_capped_within_its_jobs_cap(self):
        for workflow in WORKFLOWS:
            for name, job in yaml.safe_load((ROOT / workflow).read_text())["jobs"].items():
                with self.subTest(workflow=workflow, job=name):
                    steps = job["steps"]
                    self.assertEqual([step.get("name") or step.get("uses") for step in steps
                                      if "timeout-minutes" not in step], [])
                    self.assertGreaterEqual(job["timeout-minutes"], sum(step["timeout-minutes"] for step in steps))

    def test_windows_pr_forms_exercise_the_compiled_controller_boundary(self):
        job = yaml.safe_load((ROOT / WORKFLOWS[0]).read_text())["jobs"]["windows-forms"]
        self.assertEqual(job["runs-on"], "windows-latest")
        steps = job["steps"]
        build = next(i for i, step in enumerate(steps) if "spawn-provider.c" in step.get("run", ""))
        check = next(i for i, step in enumerate(steps) if "check-agent-journey-controller.py" in step.get("run", ""))
        self.assertIn("clang ", steps[build]["run"])
        self.assertLess(build, check)
        self.assertIn("--provider", steps[check]["run"])
        self.assertIn("--run-dir", steps[check]["run"])
        upload = steps[-1]
        self.assertTrue(upload["uses"].startswith("actions/upload-artifact@"))
        self.assertEqual(upload["if"], "always()")
        self.assertEqual(upload["with"]["path"], "${{ env.RUN_DIR }}/")


class JourneyCap(unittest.TestCase):
    def test_the_journey_ends_itself_inside_its_step(self):
        jobs = yaml.safe_load((ROOT / WORKFLOWS[0]).read_text())["jobs"]
        steps = [step for job in jobs.values() for step in job["steps"]
                 if "agent-journey-check.py" in step.get("run", "")]
        self.assertEqual(len(steps), 2)
        for step in steps:
            with self.subTest(step=step["name"]):
                # A hand-written selection; the caller's `$AGENTS` can be every agent.
                named = re.search(r'--agents (?!"\$AGENTS")(\S+)', step["run"])
                fixture = "--fixture-bin" in step["run"]
                # With no --agents, a run measures every registered agent, the stand-ins only theirs.
                agents = (len(named.group(1).split(",")) if named else
                          len(ci.FIXTURE_AGENTS) if fixture else len(active_rows(cli.load_contract(ROOT))))
                # CI runs no provider (operator decision, 2026-10-27): every lane is keyless.
                self.assertTrue(fixture or "--fake-model" in step["run"])
                # The runtime close's teardown window after the run's deadline.
                needed = cli.run_seconds(True, agents) + TEARDOWN_SECONDS
                self.assertLessEqual(needed, step["timeout-minutes"] * 60)

    def test_the_full_fake_journey_has_no_hand_written_agent_selection(self):
        jobs = yaml.safe_load((ROOT / WORKFLOWS[0]).read_text())["jobs"]
        steps = [step for job in jobs.values() for step in job["steps"]]
        fake = next(step["run"] for step in steps if "--fake-model" in step.get("run", ""))
        # The only selection is the `agents` input, empty for every agent.
        self.assertEqual(re.findall(r'--agents ("\$AGENTS"|\S+)', fake), ['"$AGENTS"'])
        triggers = yaml.safe_load((ROOT / WORKFLOWS[0]).read_text())[True]
        self.assertEqual(triggers["workflow_dispatch"]["inputs"]["agents"]["default"], "")
        self.assertEqual(triggers["workflow_call"]["inputs"]["agents"]["default"], "")
        # A pull request's run names the agents it touches; the nightly's and a
        # release's measure every agent.
        callers = {path.name: call["with"].get("agents") for path in (ROOT / ".github/workflows").glob("*.yml")
                   for call in yaml.safe_load(path.read_text(encoding="utf-8"))["jobs"].values()
                   if call.get("uses") == "./.github/workflows/agent-journey.yml" and call["with"].get("fake")}
        self.assertEqual({name: agents for name, agents in callers.items() if agents},
                         {"pr.yml": "${{ needs.plan.outputs.journey-agents }}"})
        self.assertLessEqual({"nightly.yml", "release-candidate.yml"}, set(callers))
        installer = [step["run"] for step in steps if "install-agent-clis.py --all" in step.get("run", "")]
        self.assertEqual(len(installer), 1)


if __name__ == "__main__":
    unittest.main()
