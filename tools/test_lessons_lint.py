#!/usr/bin/env python3
# =============================================================================
# EH3D-COMMON - tools/test_lessons_lint.py
# Copyright (C) 2026 JuanenRac (Electro Hobby 3D) <electrohobby3d@gmail.com>
# GPL-3.0-or-later - see LICENSE
# =============================================================================
"""The lint of the lessons does not call good what it has not looked at."""
from __future__ import annotations

import contextlib
import io
import json
import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import lessons_lint  # noqa: E402


class NotLookedAtTest(unittest.TestCase):
    def test_the_version_of_the_workspace_is_read(self):
        with tempfile.TemporaryDirectory() as tmp:
            repo = Path(tmp)
            (repo / "Cargo.toml").write_text('[workspace.package]\nversion = "0.1.0"\n', encoding="utf-8")
            (repo / "x.project.json").write_text(json.dumps({"version": "0.2.0"}), encoding="utf-8")
            self.assertEqual({v for _, v, _ in lessons_lint.versions_found(repo)}, {"0.1.0", "0.2.0"})

    def test_an_unknown_rule_of_the_settings_is_a_problem(self):
        with tempfile.TemporaryDirectory() as tmp:
            config = Path(tmp) / lessons_lint.CONFIG_FILE
            config.parent.mkdir(parents=True, exist_ok=True)
            config.write_text(json.dumps({"lessons_lint": {"rules": ["invented-rule"]}}), encoding="utf-8")
            self.assertTrue(any("invented-rule" in line for line in lessons_lint.run_in_ci(Path(tmp))))

    def test_a_precheck_with_no_base_does_not_pass(self):
        with tempfile.TemporaryDirectory() as tmp:
            out = io.StringIO()
            with contextlib.redirect_stdout(out), contextlib.redirect_stderr(io.StringIO()):
                code = lessons_lint.main(["--repo", tmp, "--precheck"])
            self.assertEqual(code, 1)
            self.assertIn("PRECHECK=FAIL", out.getvalue())


if __name__ == "__main__":
    unittest.main()
