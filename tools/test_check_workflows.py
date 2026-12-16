import json
from pathlib import Path
import sys
import tempfile
import unittest

from check_workflows import Evidence


class WorkflowEvidenceTest(unittest.TestCase):
    def test_report_preserves_cases_logs_and_failure(self):
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp)
            ci = root / "ci"
            ci.mkdir()
            (ci / "tests.log").write_text(
                "\x1b[32mPASS\x1b[0m [  0.02s] daw-ui tests::transport\n", encoding="utf-8",
            )
            output = root / "evidence"
            output.mkdir()
            evidence = Evidence(output)
            evidence.import_ci({"tests": {"outcome": "success"}}, ci)
            evidence.run("failed", "Failing check", [sys.executable, "-c", "raise SystemExit(4)"])
            self.assertEqual(evidence.finish(), 1)
            report = json.loads((output / "report.json").read_text(encoding="utf-8"))
            tests = next(check for check in report["checks"] if check["name"] == "Workspace tests")
            self.assertEqual(tests["cases"], [{"name": "daw-ui tests::transport", "status": "PASS"}])
            self.assertTrue((output / "logs/tests.log").is_file())

    def test_capture_rejects_missing_png(self):
        with tempfile.TemporaryDirectory() as temp:
            evidence = Evidence(Path(temp))
            evidence.captures("missing", "Missing screenshot", [
                sys.executable, "-c", "print('SCREENSHOT missing.png')",
            ])
            self.assertEqual(evidence.finish(), 1)
            self.assertEqual(evidence.results[-1]["screenshots"], [])


if __name__ == "__main__":
    unittest.main()
