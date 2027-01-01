# =============================================================================
# EH3D-COMMON - tools/test_sync_firmware_base.py
# Copyright (C) 2026 JuanenRac (Electro Hobby 3D) <electrohobby3d@gmail.com>
# GPL-3.0-or-later - see LICENSE
# =============================================================================
"""Tests of tools/sync_firmware_base.py: the files of the ESP32-P4 layer reach only the projects that have taken it, with made-up projects (no network)."""
from __future__ import annotations

import json
import sys
import tempfile
import unittest
from pathlib import Path
from unittest import mock

sys.path.insert(0, str(Path(__file__).resolve().parent))
import headers  # noqa: E402
import sync_firmware_base as sync  # noqa: E402


class RestrictedFilesTest(unittest.TestCase):
    def test_every_restricted_file_is_a_candidate_and_has_a_project(self) -> None:
        for rel, projects in sync.RESTRICTED.items():
            self.assertIn(rel, sync.CANDIDATES)
            self.assertTrue(projects)
            for project in projects:
                self.assertIn(project, sync.PROJECTS)

    def test_the_manifest_gives_a_restricted_file_only_to_its_projects(self) -> None:
        manifest = json.loads(sync.MANIFEST.read_text(encoding="utf-8"))
        for rel, projects in sync.RESTRICTED.items():
            self.assertEqual(sorted(manifest["files"][rel]["targets"]), sorted(projects), rel)
            self.assertTrue((sync.BASE_DIR / rel).is_file(), rel)

    def test_the_layer_never_names_the_pin_of_the_owner(self) -> None:
        text = (sync.BASE_DIR / "core" / "factory_button.hpp").read_text(encoding="utf-8")
        self.assertIn("kNoPin", text)
        self.assertNotIn("GPIO_NUM_0", text)

    def test_import_takes_a_restricted_file_from_a_project_of_the_layer_only(self) -> None:
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            base = root / "EH3D-COMMON" / "firmware_base"
            base.mkdir(parents=True)
            manifest = base / "manifest.json"
            manifest.write_text(json.dumps({"files": {"main/improv_serial.cpp": {"targets": {"EH3D-NODE-BUNGARD": "main/improv_serial.cpp", "EH3D-NODE-BUNGARD-AUX": "main/improv_serial.cpp"}}}}), encoding="utf-8")
            for project in ("EH3D-NODE-BUNGARD", "EH3D-NODE-BUNGARD-AUX"):
                (root / project / "main").mkdir(parents=True)
                (root / project / "main" / "improv_serial.cpp").write_text("// " + project + "\n", encoding="utf-8")
            with mock.patch.object(sync, "BASE_DIR", base), mock.patch.object(sync, "MANIFEST", manifest), mock.patch.object(sync, "ROOT", root):
                self.assertEqual(sync.command_import("EH3D-NODE-BUNGARD-AUX", ["main/improv_serial.cpp"]), 0)
                self.assertFalse((base / "main" / "improv_serial.cpp").exists())   # a project that has not taken the layer gives nothing
                self.assertEqual(sync.command_import("EH3D-NODE-BUNGARD", ["main/improv_serial.cpp"]), 0)
                self.assertEqual((base / "main" / "improv_serial.cpp").read_text(encoding="utf-8"), "// @PROJECT@\n")
            targets = json.loads(manifest.read_text(encoding="utf-8"))["files"]["main/improv_serial.cpp"]["targets"]
            self.assertEqual(sorted(targets), sorted(sync.RESTRICTED["main/improv_serial.cpp"]))   # the other project lost the file in the manifest

    def test_an_import_does_not_give_a_file_to_projects_that_do_not_carry_it(self) -> None:
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            base = root / "EH3D-COMMON" / "firmware_base"
            base.mkdir(parents=True)
            manifest = base / "manifest.json"
            manifest.write_text(json.dumps({"files": {"core/auth.hpp": {"targets": {"EH3D-NODE-BUNGARD": "core/auth.hpp"}}}}), encoding="utf-8")
            (root / "EH3D-NODE-BUNGARD" / "core").mkdir(parents=True)
            (root / "EH3D-NODE-BUNGARD" / "core" / "auth.hpp").write_text("// x\n", encoding="utf-8")

            def targets() -> list[str]:
                return sorted(json.loads(manifest.read_text(encoding="utf-8"))["files"]["core/auth.hpp"]["targets"])

            with mock.patch.object(sync, "BASE_DIR", base), mock.patch.object(sync, "MANIFEST", manifest), mock.patch.object(sync, "ROOT", root):
                self.assertEqual(sync.command_import("EH3D-NODE-BUNGARD", ["core/auth.hpp"]), 0)
                self.assertEqual(targets(), ["EH3D-NODE-BUNGARD"])
                self.assertEqual(sync.command_import("EH3D-NODE-BUNGARD", ["core/auth.hpp"], widen=True), 0)
                self.assertIn("EH3D-NODE-PNP-HEAD", targets())

    def test_every_file_of_the_screens_in_the_manifest_is_in_their_list(self) -> None:
        self.assertIn("main/image_confirm.hpp", sync.HMI_CANDIDATES)

    def test_a_header_of_another_repository_or_file_is_not_accepted(self) -> None:
        def banner(owner: str, path: str) -> str:
            return headers.header(owner, path, "#") + "print()\n"

        self.assertFalse(headers.needs(banner("EH3D-COMMON", "tools/a.py"), "EH3D-COMMON", "tools/a.py"))
        self.assertTrue(headers.needs(banner("A.R.M.O.R.", "tools/a.py"), "EH3D-COMMON", "tools/a.py"))
        self.assertTrue(headers.needs(banner("EH3D-COMMON", "other/b.py"), "EH3D-COMMON", "tools/a.py"))
        self.assertFalse(headers.needs(banner("@PROJECT@", "core/a.py"), "EH3D-COMMON", "firmware_base/core/a.py"))
        fixed = headers.with_header(banner("A.R.M.O.R.", "tools/a.py"), "EH3D-COMMON", "tools/a.py", "#")
        self.assertFalse(headers.needs(fixed, "EH3D-COMMON", "tools/a.py"))

    def test_the_base_keeps_the_hardened_copies_of_the_bungard_nodes(self) -> None:
        # a node's fix that is not in the base would be written over by the next sync
        sources = (sync.BASE_DIR / "core" / "admin_sources.hpp").read_text(encoding="utf-8")
        self.assertIn("source_from_ipv6", sources)
        improv = (sync.BASE_DIR / "core" / "improv.hpp").read_text(encoding="utf-8")
        self.assertIn("wifi_rpc_allowed", improv)
        serial = (sync.BASE_DIR / "main" / "improv_serial.cpp").read_text(encoding="utf-8")
        self.assertIn("wifi_allowed()", serial)
        manifest = json.loads(sync.MANIFEST.read_text(encoding="utf-8"))
        for rel in ("core/admin_sources.hpp", "core/improv.hpp"):
            self.assertLessEqual({"EH3D-NODE-BUNGARD", "EH3D-NODE-BUNGARD-AUX"}, set(manifest["files"][rel]["targets"]), rel)


if __name__ == "__main__":
    unittest.main()
