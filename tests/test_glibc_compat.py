import importlib.util
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest
from unittest import mock

TOOL_PATH = Path(__file__).resolve().parents[1] / "tools" / "check-glibc-compat.py"


def load_checker():
    if not TOOL_PATH.is_file():
        raise ModuleNotFoundError(f"Missing tool module: {TOOL_PATH}")
    spec = importlib.util.spec_from_file_location("check_glibc_compat", TOOL_PATH)
    module = importlib.util.module_from_spec(spec)
    sys.modules[spec.name] = module
    spec.loader.exec_module(module)
    return module


SAMPLE_OBJDUMP_HIGH = """
Version References:
  required from libm.so.6:
    0x09691a75 0x00 05 GLIBC_2.2.5
    0x06969197 0x00 04 GLIBC_2.29
  required from libc.so.6:
    0x0d696919 0x00 09 GLIBC_2.9
    0x0d696917 0x00 08 GLIBC_2.17
    0x06969199 0x00 07 GLIBC_2.31
    0x069691b1 0x00 06 GLIBC_2.33
    0x069691b2 0x00 02 GLIBC_2.34
"""

SAMPLE_OBJDUMP_OK = """
Version References:
  required from libc.so.6:
    0x0d696917 0x00 08 GLIBC_2.17
    0x06969199 0x00 07 GLIBC_2.31
    0x0d696919 0x00 09 GLIBC_2.9
"""

SAMPLE_OBJDUMP_STATIC = """
Dynamic Section:
  NEEDED               libc.so.6
"""


class GlibcCompatTests(unittest.TestCase):
    def test_parse_version_numeric_ordering(self):
        mod = load_checker()
        self.assertLess(mod.parse_version("2.2.5"), mod.parse_version("2.9"))
        self.assertLess(mod.parse_version("2.9"), mod.parse_version("2.17"))
        self.assertLess(mod.parse_version("2.17"), mod.parse_version("2.31"))
        self.assertLess(mod.parse_version("2.31"), mod.parse_version("2.33"))
        self.assertLess(mod.parse_version("2.33"), mod.parse_version("2.34"))
        self.assertEqual(mod.parse_version("2.31"), mod.parse_version("2.31.0"))

    def test_extract_glibc_versions_from_objdump_output(self):
        mod = load_checker()
        versions = mod.extract_glibc_versions(SAMPLE_OBJDUMP_HIGH)
        self.assertEqual(
            versions,
            ["2.2.5", "2.9", "2.17", "2.29", "2.31", "2.33", "2.34"],
        )
        self.assertEqual(mod.extract_glibc_versions(SAMPLE_OBJDUMP_STATIC), [])
        self.assertEqual(mod.extract_glibc_versions(""), [])

    def test_check_binary_glibc_detects_violations_and_compliance(self):
        mod = load_checker()
        with mock.patch.object(mod, "read_elf_versions_text", return_value=SAMPLE_OBJDUMP_HIGH):
            res = mod.check_binary_glibc(Path("better_sqlite3.node"), max_glibc="2.31")
        self.assertFalse(res.ok)
        self.assertEqual(res.max_glibc, "2.34")
        self.assertEqual(res.offending_versions, ["2.33", "2.34"])

        with mock.patch.object(mod, "read_elf_versions_text", return_value=SAMPLE_OBJDUMP_OK):
            res_ok = mod.check_binary_glibc(Path("hyperConnect"), max_glibc="2.31")
        self.assertTrue(res_ok.ok)
        self.assertEqual(res_ok.max_glibc, "2.31")
        self.assertEqual(res_ok.offending_versions, [])

        with mock.patch.object(mod, "read_elf_versions_text", return_value=SAMPLE_OBJDUMP_STATIC):
            res_static = mod.check_binary_glibc(Path("static-bin"), max_glibc="2.31")
        self.assertTrue(res_static.ok)
        self.assertIsNone(res_static.max_glibc)
        self.assertEqual(res_static.offending_versions, [])

    def test_readelf_fallback_when_objdump_cannot_read_foreign_arch(self):
        mod = load_checker()
        wrong_arch = subprocess.CompletedProcess([], 1, "", "file format not recognized")
        arm_symbols = subprocess.CompletedProcess([], 0, "Name: GLIBC_2.34", "")
        with mock.patch.object(mod.shutil, "which", side_effect=lambda tool: tool), \
                mock.patch.object(mod.subprocess, "run", side_effect=[wrong_arch, arm_symbols]) as run:
            report = mod.check_binary_glibc(TOOL_PATH)
        self.assertFalse(report.ok)
        self.assertEqual(run.call_args.args[0][:2], ["readelf", "-V"])

    def test_cli_exit_codes_with_mock_objdump(self):
        load_checker()  # ensure module exists first
        with tempfile.TemporaryDirectory() as tmp:
            tmp_path = Path(tmp)
            fake_bin_dir = tmp_path / "bin"
            fake_bin_dir.mkdir()
            ok_elf = tmp_path / "ok.elf"
            bad_elf = tmp_path / "bad.elf"
            ok_elf.write_bytes(b"ELF")
            bad_elf.write_bytes(b"ELF")

            fake_objdump = fake_bin_dir / "objdump"
            fake_objdump.write_text(
                "#!/usr/bin/env bash\n"
                'target="${@: -1}"\n'
                'if [[ "$target" == *"bad.elf" ]]; then\n'
                "  printf 'GLIBC_2.17\\nGLIBC_2.33\\nGLIBC_2.34\\n'\n"
                "else\n"
                "  printf 'GLIBC_2.17\\nGLIBC_2.25\\n'\n"
                "fi\n",
                encoding="utf-8",
            )
            fake_objdump.chmod(0o755)

            env = {"PATH": f"{fake_bin_dir}:/usr/bin:/bin"}
            p_ok = subprocess.run(
                [sys.executable, str(TOOL_PATH), "--max-glibc", "2.31", str(ok_elf)],
                env=env,
                capture_output=True,
                text=True,
                check=False,
            )
            self.assertEqual(p_ok.returncode, 0, p_ok.stdout + p_ok.stderr)
            self.assertIn("2.25", p_ok.stdout)

            p_bad = subprocess.run(
                [sys.executable, str(TOOL_PATH), "--max-glibc", "2.31", str(bad_elf)],
                env=env,
                capture_output=True,
                text=True,
                check=False,
            )
            self.assertEqual(p_bad.returncode, 1, p_bad.stdout + p_bad.stderr)
            self.assertIn("2.33", p_bad.stdout)
            self.assertIn("2.34", p_bad.stdout)

            p_warn = subprocess.run(
                [
                    sys.executable,
                    str(TOOL_PATH),
                    "--max-glibc",
                    "2.31",
                    "--warn-only",
                    str(bad_elf),
                ],
                env=env,
                capture_output=True,
                text=True,
                check=False,
            )
            self.assertEqual(p_warn.returncode, 0, p_warn.stdout + p_warn.stderr)


if __name__ == "__main__":
    unittest.main()
