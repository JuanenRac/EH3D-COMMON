# =============================================================================
# @PROJECT@ - tools/test_gen_server_errors.py
# Copyright (C) 2026 JuanenRac (Electro Hobby 3D) <electrohobby3d@gmail.com>
# GPL-3.0-or-later - see LICENSE
# =============================================================================
# Copyright (C) 2026 JuanenRac (Electro Hobby 3D). GPL-3.0-or-later.
"""Tests of tools/gen_server_errors.py: the header it writes is well formed and, when the server and the phone app are next to this repository, it is the one on disk."""
import contextlib
import io
import json
import sys
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import gen_server_errors as gen  # noqa: E402

EIGHT = ["en", "es", "it", "de", "fr", "pt", "zh", "ja"]


class HeaderTests(unittest.TestCase):
    def test_rows_are_sorted_and_have_eight_texts(self):
        text = gen.header({"zeta": EIGHT, "alpha": EIGHT})
        self.assertLess(text.index('"alpha"'), text.index('"zeta"'))
        self.assertIn("kServerErrorCount = 2;", text)
        self.assertEqual(text.count('{"alpha", {'), 1)

    def test_quotes_and_backslashes_are_escaped(self):
        text = gen.header({"a": ['say "x"', "back\\slash"] + EIGHT[2:]})
        self.assertIn('"say \\"x\\""', text)
        self.assertIn('"back\\\\slash"', text)

    def test_a_row_without_eight_texts_is_refused(self):
        with self.assertRaises(ValueError):
            gen.header({"a": EIGHT[:7]})
        with self.assertRaises(ValueError):
            gen.header({"a": EIGHT[:7] + [" "]})

    def test_a_bad_code_is_refused(self):
        for code in ("", "Bad", "has space", "a-b"):
            with self.assertRaises(ValueError):
                gen.header({code: EIGHT})


class StudioRowTests(unittest.TestCase):
    def test_a_row_of_studio_is_read_in_the_order_of_the_screen(self):
        line = "  err_a_1: [" + ", ".join(json.dumps(t) for t in EIGHT) + "],"
        self.assertEqual(gen.studio_rows("const t = {\n" + line + "\n  other: [\"x\"],\n};"), {"a_1": EIGHT})


class SourcesTests(unittest.TestCase):
    @unittest.skipUnless(gen.CODES.is_file() and gen.TABLE.is_file() and gen.STUDIO.is_file(), "EH3D-SERVER, EH3D-ANDROID-CONTROL or EH3D-STUDIO is not next to this repository")
    def test_the_file_on_disk_is_the_one_the_sources_give(self):
        text, missing = gen.build()
        self.assertEqual(gen.OUT.read_bytes().decode("utf-8").replace("\r\n", "\n"), text)
        self.assertIsInstance(missing, list)

    @unittest.skipUnless(gen.CODES.is_file() and gen.TABLE.is_file(), "EH3D-SERVER or EH3D-ANDROID-CONTROL is not next to this repository")
    def test_every_code_of_the_table_is_a_code_of_the_server(self):
        import json
        codes = {item["code"] for item in json.loads(gen.CODES.read_text(encoding="utf-8"))}
        table = json.loads(gen.TABLE.read_text(encoding="utf-8"))
        self.assertEqual(set(table) - codes, set())


class BehindTests(unittest.TestCase):
    """The check of CI: the codes of the screen against the list of the server."""

    def ours(self):
        return sorted(gen.codes_of_header(gen.OUT.read_text(encoding="utf-8")))

    def run_check(self, codes):
        raw = json.dumps([{"code": c} for c in codes]).encode("utf-8")
        with contextlib.redirect_stdout(io.StringIO()) as out:
            return gen.check_against_server(lambda: raw), out.getvalue()

    def test_the_codes_of_the_header_are_read(self):
        self.assertEqual(gen.codes_of_header(gen.header({"zeta": EIGHT, "a_1": EIGHT})), {"zeta", "a_1"})

    def test_the_same_list_passes(self):
        self.assertEqual(self.run_check(self.ours())[0], 0)

    def test_a_new_or_a_removed_code_fails_and_is_named(self):
        code, out = self.run_check(self.ours() + ["a_brand_new_code"])
        self.assertEqual(code, 1)
        self.assertIn("a_brand_new_code", out)
        self.assertEqual(self.run_check(self.ours()[1:])[0], 1)

    def test_a_server_that_cannot_be_read_is_a_failure(self):
        with contextlib.redirect_stdout(io.StringIO()):
            self.assertEqual(gen.check_against_server(lambda: b"[]"), 1)


if __name__ == "__main__":
    unittest.main()
