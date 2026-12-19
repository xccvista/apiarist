"""Regression checks for the documentation gate; never edit the real files."""

import io
from contextlib import redirect_stderr, redirect_stdout
from pathlib import Path
import unittest
from unittest.mock import patch

import check_docs as gate


class DocumentationGate(unittest.TestCase):
    def check(self, name=None, before=None, after=None):
        reader = Path.read_text

        def read(path, *args, **kwargs):
            body = reader(path, *args, **kwargs)
            if name and path == gate.ROOT / name:
                self.assertIn(before, body, "update the fixture for the current baseline")
                return body.replace(before, after, 1)
            return body

        err = io.StringIO()
        with patch.object(Path, "read_text", read), redirect_stderr(err), redirect_stdout(io.StringIO()):
            result = gate.main()
        self.assertEqual(result, int(name is not None), err.getvalue() or f"accepted: {after}")

    def test_baseline(self):
        self.check()

    def test_invalid_reference_next_to_valid(self):
        self.check(gate.TARGET, "FR-SHELL-06 |", "FR-SHELL-06、FR-ABC-9 |")

    def test_missing_acceptance(self):
        self.check(gate.GUIDE, "插件无写句柄 |", "  |")

    def test_empty_nonfunctional_status(self):
        self.check(gate.GUIDE, "已裁定；B 层机制 OPEN |", " |")

    def test_malformed_definition(self):
        self.check(gate.GUIDE, "| NFR-S1 |", "| NFR-S |")

    def test_missing_prototype_action(self):
        self.check(gate.TARGET, "archiveOne /", "archiveTypo /")

    def test_current_prototype_is_checked(self):
        self.check(gate.PROTOTYPE, "function rdRunPlan(", "function renamedPlan(")

    def test_scheduled_jobs_require_a_real_prototype_reference(self):
        self.check(gate.TARGET, "formJob / parseCron / jobPage", "任务页待补")

    def test_empty_rpc_row(self):
        self.check(gate.TARGET, "`knowledge/spec/list`、`knowledge/spec/create` |", "待补 |")

    def test_duplicate_rpc_target(self):
        self.check(gate.TARGET, "| V2-12 | `knowledge/spec/list`", "| V2-12、V2-11 | `knowledge/spec/list`")

    def test_unknown_rpc_alongside_valid(self):
        self.check(gate.TARGET, "`project/select`", "`project/selec`")

    def test_bad_path(self):
        self.check(gate.GUIDE, "`ui/app/archive_view.rs` |", "`ui/app/no_view.rs` |")

    def test_unknown_scenario(self):
        self.check(gate.GUIDE, "13、26–28 |", "13、26–99 |")


if __name__ == "__main__":
    unittest.main()
