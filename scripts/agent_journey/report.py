"""The journey table as report.md and report.json, and as the terminal shows it."""

from datetime import datetime, timezone
import json

from agent_live_check.protection import write_private

from .cells import CELLS


def text(value):
    return str(value).replace("|", "\\|").replace("\n", " ").replace("\r", " ")


def clock(ms):
    return datetime.fromtimestamp(ms / 1000, timezone.utc).strftime("%H:%M:%S.%f")[:-3]


def table_lines(report):
    lines = ["| Agent | " + " | ".join(CELLS) + " |", "| --- |" + " --- |" * len(CELLS)]
    for agent, cells in report["table"].items():
        lines.append("| " + agent + " | " + " | ".join(cells[name]["status"] for name in CELLS) + " |")
    return lines


def markdown(report):
    lines = ["# Agent journey", "",
             f"Mode: {report['mode']}. "
             f"Holder sha256: {text(report['holders'].get('holder_sha256', 'not started'))}. "
             f"Candidate hided sha256: {text(report['holders'].get('hided_sha256', 'not started'))}.", "",
             *(["**Fixture run**: the compiled stand-ins of web/e2e/shims answered in place of the CLIs and no model "
                "read a prompt; this report is never a release's agent evidence.", ""] if report.get("fixture") else []),
             *(["**Fake model run**: the real CLIs with Hide's real kit, answered by the journey's fake model instead "
                "of a provider; its rows are apart from a signed-in run's and never prove a provider or a login.", ""]
               if report.get("fake_model") else []),
             "Each cell is judged from what Hide reported (spawn answer, snapshot rows, Hide's conversation reader, "
             "the letter record, the engine's session report or Hide's registration ledger), never from screen text; the composer cell is judged by the "
             "product's composer parser on the screen's styling, and keeps no screen text.", "",
             *table_lines(report), "",
             "## Every cell", "", "| Agent | Cell | Result | Reason | Evidence |", "| --- | --- | --- | --- | --- |"]
    for agent, cells in report["table"].items():
        for name in CELLS:
            row = cells[name]
            lines.append("| " + " | ".join(text(value) for value in
                                            (agent, name, row["status"], row["reason"], row["evidence"] or "")) + " |")
    if report.get("fixture_limits"):
        lines.extend(["", "## What a stand-in cannot show", ""])
        lines.extend(f"- {text(limit)}" for limit in report["fixture_limits"])
    if report.get("fake_model_limits"):
        lines.extend(["", "## What a fake model cannot show", ""])
        lines.extend(f"- {text(limit)}" for limit in report["fake_model_limits"])
    lines.extend(["", "## Systems", ""])
    lines.extend(f"- {name}: {text(value)}" for name, value in report["systems"].items())
    lines.extend(["", "## What each agent was started with", "",
                  "The spawn arguments are the product's; the route is the only thing local mode adds "
                  "(scripts/agent_journey/local.py).", ""])
    for agent in report["agents"]:
        lines.append(f"### {agent['id']}")
        lines.append("")
        lines.append(f"- CLI: {text(agent.get('version', 'not probed'))}")
        if "private_home" in agent:
            lines.append(f"- private HOME: `{text(json.dumps(agent['private_home']))}`")
        if "authentication_diagnostic" in agent:
            lines.append(f"- authentication diagnostic: `{text(json.dumps(agent['authentication_diagnostic']))}`")
        if "requests" in agent:
            budget = agent.get("request_budget")
            lines.append(f"- model requests: {agent['requests']}" + (f" (budget {budget})" if budget is not None else "")
                         + (f", {agent['session_requests']} in its session files" if "session_requests" in agent else ""))
        for key in ("spawn", "start_untrusted"):
            if agent.get(key):
                lines.append(f"- {key} argv: `{text(json.dumps(agent[key]['argv']))}`")
        if agent.get("spawn"):
            lines.append(f"- route: `{text(json.dumps(agent['spawn']['route']))}`")
        if agent.get("steps"):
            # When each step ran, to read a failed cell's hided log against.
            lines.append("- steps (UTC): " + ", ".join(
                f"{step['step']} {clock(step['started_ms'])}-{clock(step['ended_ms']) if 'ended_ms' in step else '?'}"
                for step in agent["steps"]))
        for cut in agent.get("hided_logs_cut", []):
            lines.append(f"- {text(cut['file'])} cut to its last whole lines at {text(cut['limit'])}")
        for line in agent.get("memory_cap", []):
            # The guardian ended this agent's process, not the daemon (processes.over_memory_cap).
            measured = json.loads(line.split(":", 2)[2])
            lines.append(f"- the run's memory cap ended `{text(measured['ended']['executable'])}` "
                         f"({measured['ended']['rss_bytes']} bytes) of {measured['rss_bytes']} bytes; "
                         "the daemon went on to the next agent")
        lines.append("")
    if report.get("hide_ai_requests"):
        lines.extend(["## Hide AI", "", "The candidate's own model requests, outside every agent's budget: "
                      + text(", ".join(f"{provider} {count}" for provider, count in report["hide_ai_requests"].items())), ""])
    if report.get("hook_records"):
        # The hook's own last outcome, which the run reads where the candidate
        # keeps it: a turn that never read idle is explained here rather than
        # by the reader going to the copied file (agent_journey/hook_records.py).
        records = report["hook_records"]
        lines.extend(["## Hook records", "",
                      "The last report outcome the candidate's own hooks recorded, read where its state folder keeps"
                      " it (`hook_records.folder`): " + text(records["cause"]), ""])
    if report.get("product_findings"):
        lines.extend(["## Product findings", ""])
        lines.extend(f"- {text(finding)}" for finding in report["product_findings"])
        lines.append("")
    for name in report.get("operator_watch", {}).get("external_changes", []):
        lines.append(f"바깥에서 바뀜: {text(name)}")
    lines.extend(["## Isolation, operator files and cleanup", "", "```json",
                  json.dumps({key: report[key] for key in ("measured_repository", "measured_commit", "measured_project", "created",
                                               "configuration", "operator_watch", "cli_cache", "operator_trust", "operator_session_folders",
                                               "leftover_copies", "cleanup", "failures")
                                if key in report},
                             indent=2, default=str), "```", ""])
    return "\n".join(lines)


def save(run, report):
    write_private(run / "report.json", (json.dumps(report, indent=2, ensure_ascii=False, default=str) + "\n").encode())
    write_private(run / "report.md", markdown(report).encode())
