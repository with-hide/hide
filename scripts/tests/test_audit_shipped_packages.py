"""Only what ships stops: a member's own dependencies, and Electron, which the
packager wants among the development ones."""
import importlib.util
import json
import pathlib
import subprocess
import unittest
from unittest import mock

SCRIPT = pathlib.Path(__file__).resolve().parents[1] / "audit-shipped-packages.py"
spec = importlib.util.spec_from_file_location("audit_shipped_packages", SCRIPT)
audit = importlib.util.module_from_spec(spec)
spec.loader.exec_module(audit)


def advisories(*entries):
    return {"advisories": {
        str(number): {"module_name": name, "severity": severity, "patched_versions": ">=2.0.0",
                      "url": f"https://github.com/advisories/{name}", "findings": [{"version": "1.0.0", "paths": [name]}]}
        for number, (name, severity) in enumerate(entries)
    }}


class AuditShippedPackages(unittest.TestCase):
    def test_a_high_advisory_stops_in_what_ships_and_nowhere_else(self):
        production = advisories(("dompurify", "high"), ("ws", "critical"), ("semver", "moderate"))
        development = advisories(("electron", "high"), ("vite", "critical"))
        names = [line.split()[0] for line in audit.refused(production, development)]
        self.assertEqual(names, ["dompurify", "electron", "ws"])
        self.assertEqual(audit.refused(advisories(("semver", "moderate")), advisories(("vite", "critical"))), [])

    def test_a_registry_that_gave_no_report_is_a_failure_and_not_a_clean_audit(self):
        for answer in ("", "[]", json.dumps({"error": {"code": "ERR_PNPM_AUDIT_BAD_RESPONSE"}})):
            with self.subTest(answer=answer), \
                 mock.patch.object(subprocess, "run", return_value=subprocess.CompletedProcess([], 1, answer, "registry down")), \
                 self.assertRaises(SystemExit) as stopped:
                audit.main()
            self.assertIn("gave no report", str(stopped.exception))


if __name__ == "__main__":
    unittest.main()
