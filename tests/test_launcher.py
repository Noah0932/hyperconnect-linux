import json
import os
from pathlib import Path
import shutil
import subprocess
import tempfile
import unittest

REPO_ROOT = Path(__file__).resolve().parents[1]
LAUNCHER = REPO_ROOT / "tools" / "hyperconnect-launcher.sh"
LAUNCH_SH = REPO_ROOT / "launch.sh"


def make_mock_app(app_dir: Path, include_sandbox: bool = False, include_daemon: bool = True, include_sqlite: bool = True) -> Path:
    app_dir.mkdir(parents=True, exist_ok=True)
    capture_file = app_dir / "capture.json"
    mock_bin = app_dir / "hyperConnect"
    mock_bin.write_text(
        "#!/usr/bin/env python3\n"
        "import json, os, sys\n"
        f"open({str(capture_file)!r}, 'w').write(json.dumps({{\n"
        "  'argv': sys.argv[1:],\n"
        "  'exe': sys.argv[0],\n"
        "  'ELECTRON_OZONE_PLATFORM_HINT': os.environ.get('ELECTRON_OZONE_PLATFORM_HINT'),\n"
        "  'CHROME_DESKTOP': os.environ.get('CHROME_DESKTOP'),\n"
        "  'MICLAW_INTERCONNECT_HOST': os.environ.get('MICLAW_INTERCONNECT_HOST'),\n"
        "}))\n",
        encoding="utf-8",
    )
    mock_bin.chmod(0o755)
    if include_daemon:
        daemon = app_dir / "resources" / "native-interconnect" / "linux" / "mi-continuity-linux"
        daemon.parent.mkdir(parents=True, exist_ok=True)
        daemon.write_text("#!/bin/sh\nexit 0\n", encoding="utf-8")
        daemon.chmod(0o755)
    if include_sqlite:
        node_mod = (
            app_dir
            / "resources"
            / "app.asar.unpacked"
            / "node_modules"
            / "better-sqlite3"
            / "build"
            / "Release"
            / "better_sqlite3.node"
        )
        node_mod.parent.mkdir(parents=True, exist_ok=True)
        node_mod.write_bytes(b"fake-node")
    if include_sandbox:
        sandbox = app_dir / "chrome-sandbox"
        sandbox.write_bytes(b"fake-sandbox")
        sandbox.chmod(0o755)
    return capture_file


def make_fake_ldd(bin_dir: Path, body: str) -> None:
    bin_dir.mkdir(parents=True, exist_ok=True)
    ldd = bin_dir / "ldd"
    ldd.write_text("#!/usr/bin/env bash\n" + body, encoding="utf-8")
    ldd.chmod(0o755)


def base_env(extra: dict[str, str] | None = None, fake_bin_dir: Path | None = None) -> dict[str, str]:
    path = f"{fake_bin_dir}:/usr/bin:/bin" if fake_bin_dir else "/usr/bin:/bin"
    env = {
        "PATH": path,
        "HOME": "/tmp",
    }
    if extra:
        env.update(extra)
    return env


class LauncherTests(unittest.TestCase):
    def _run_launcher(
        self,
        cmd: list[str],
        env: dict[str, str],
    ) -> subprocess.CompletedProcess[str]:
        self.assertTrue(LAUNCHER.is_file(), f"Missing launcher: {LAUNCHER}")
        return subprocess.run(cmd, env=env, capture_output=True, text=True, check=False)

    def test_relocatable_path_resolution_through_symlink(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            app_dir = root / "custom-root"
            capture = make_mock_app(app_dir)
            copied_launcher = app_dir / "hyperconnect-ai"
            shutil.copy2(LAUNCHER, copied_launcher)
            copied_launcher.chmod(0o755)
            bin_dir = root / "bin"
            bin_dir.mkdir()
            link = bin_dir / "hyperconnect-ai"
            link.symlink_to(copied_launcher)

            fake_bin = root / "fakebin"
            make_fake_ldd(fake_bin, 'if [[ "${1:-}" == "--version" ]]; then echo "ldd (GNU libc) 2.38"; else echo "libc.so.6 => /lib/libc.so.6"; fi\n')
            dri = root / "dri"
            dri.mkdir()
            (dri / "renderD128").touch()

            res = self._run_launcher(
                [str(link), "--user-flag"],
                base_env({"HYPERCONNECT_DRI_DIR": str(dri), "WAYLAND_DISPLAY": "wayland-0"}, fake_bin),
            )
            self.assertEqual(res.returncode, 0, res.stderr)
            data = json.loads(capture.read_text(encoding="utf-8"))
            self.assertEqual(
                data["MICLAW_INTERCONNECT_HOST"],
                str(app_dir / "resources" / "native-interconnect" / "linux" / "mi-continuity-linux"),
            )
            self.assertEqual(data["CHROME_DESKTOP"], "hyperconnect-ai.desktop")
            self.assertEqual(data["argv"], ["--user-flag"])

    def test_no_dri_with_display_falls_back_to_x11(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            app_dir = root / "app"
            capture = make_mock_app(app_dir)
            copied = app_dir / "hyperconnect-ai"
            shutil.copy2(LAUNCHER, copied)
            copied.chmod(0o755)
            fake_bin = root / "fakebin"
            make_fake_ldd(fake_bin, 'if [[ "${1:-}" == "--version" ]]; then echo "ldd (GNU libc) 2.31"; else echo "libc.so.6 => /lib/libc.so.6"; fi\n')

            for dri_path in [root / "missing-dri", root / "empty-dri"]:
                if dri_path.name == "empty-dri":
                    dri_path.mkdir()
                res = self._run_launcher(
                    [str(copied)],
                    base_env(
                        {
                            "HYPERCONNECT_DRI_DIR": str(dri_path),
                            "DISPLAY": ":0",
                            "WAYLAND_DISPLAY": "wayland-0",
                        },
                        fake_bin,
                    ),
                )
                self.assertEqual(res.returncode, 0, res.stderr)
                data = json.loads(capture.read_text(encoding="utf-8"))
                self.assertEqual(data["ELECTRON_OZONE_PLATFORM_HINT"], "x11")
                self.assertIn("--ozone-platform=x11", data["argv"])

    def test_auto_hint_still_uses_explicit_x11_flag_without_dri(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            capture = make_mock_app(root)
            copied = root / "hyperconnect-ai"
            shutil.copy2(LAUNCHER, copied)
            for hint in ("auto", ""):
                result = self._run_launcher([str(copied)], base_env({
                    "HYPERCONNECT_SKIP_PREFLIGHT": "1", "DISPLAY": ":0",
                    "ELECTRON_OZONE_PLATFORM_HINT": hint, "HYPERCONNECT_DRI_DIR": str(root / "missing"),
                }))
                self.assertEqual(result.returncode, 0, result.stderr)
                self.assertIn("--ozone-platform=x11", json.loads(capture.read_text())["argv"])

    def test_preflight_checks_selected_daemon_and_forces_english_ldd(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            capture = make_mock_app(root)
            copied = root / "hyperconnect-ai"
            shutil.copy2(LAUNCHER, copied)
            override = root / "custom-daemon"
            override.touch(mode=0o755)
            make_fake_ldd(root / "bin", """
if [[ "$1" == */mi-continuity-linux ]]; then echo 'libbad.so => not found'
elif [[ "$1" == */custom-daemon && "${LC_ALL:-}" == C ]]; then echo 'libcustom.so => not found'
fi
""")
            result = self._run_launcher([str(copied)], base_env({
                "MICLAW_INTERCONNECT_HOST": str(override), "LANG": "zh_CN.UTF-8",
            }, root / "bin"))
            self.assertNotEqual(result.returncode, 0)
            self.assertIn("libcustom.so", result.stderr)
            self.assertNotIn("libbad.so", result.stderr)
            self.assertFalse(capture.exists())

    def test_with_dri_preserves_wayland_auto(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            app_dir = root / "app"
            capture = make_mock_app(app_dir)
            copied = app_dir / "hyperconnect-ai"
            shutil.copy2(LAUNCHER, copied)
            copied.chmod(0o755)
            dri = root / "dri"
            dri.mkdir()
            (dri / "renderD128").touch()
            fake_bin = root / "fakebin"
            make_fake_ldd(fake_bin, 'echo "libc.so.6 => /lib/libc.so.6"\n')

            res = self._run_launcher(
                [str(copied)],
                base_env(
                    {
                        "HYPERCONNECT_DRI_DIR": str(dri),
                        "DISPLAY": ":0",
                        "WAYLAND_DISPLAY": "wayland-0",
                    },
                    fake_bin,
                ),
            )
            self.assertEqual(res.returncode, 0, res.stderr)
            data = json.loads(capture.read_text(encoding="utf-8"))
            self.assertEqual(data["ELECTRON_OZONE_PLATFORM_HINT"], "auto")
            self.assertNotIn("--ozone-platform=x11", data["argv"])

    def test_explicit_ozone_overrides_are_respected(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            app_dir = root / "app"
            capture = make_mock_app(app_dir)
            copied = app_dir / "hyperconnect-ai"
            shutil.copy2(LAUNCHER, copied)
            copied.chmod(0o755)
            fake_bin = root / "fakebin"
            make_fake_ldd(fake_bin, 'echo "libc.so.6 => /lib/libc.so.6"\n')
            missing_dri = root / "no-dri"

            res1 = self._run_launcher(
                [str(copied)],
                base_env(
                    {
                        "HYPERCONNECT_DRI_DIR": str(missing_dri),
                        "DISPLAY": ":0",
                        "ELECTRON_OZONE_PLATFORM_HINT": "wayland",
                    },
                    fake_bin,
                ),
            )
            self.assertEqual(res1.returncode, 0, res1.stderr)
            d1 = json.loads(capture.read_text(encoding="utf-8"))
            self.assertEqual(d1["ELECTRON_OZONE_PLATFORM_HINT"], "wayland")
            self.assertNotIn("--ozone-platform=x11", d1["argv"])
            self.assertIn("--ozone-platform=wayland", d1["argv"])

            for arg_list in [["--ozone-platform=wayland"], ["--ozone-platform", "x11"]]:
                res2 = self._run_launcher(
                    [str(copied), *arg_list],
                    base_env({"HYPERCONNECT_DRI_DIR": str(missing_dri), "DISPLAY": ":0"}, fake_bin),
                )
                self.assertEqual(res2.returncode, 0, res2.stderr)
                d2 = json.loads(capture.read_text(encoding="utf-8"))
                self.assertNotIn("--ozone-platform=x11", d2["argv"])
                self.assertEqual(d2["argv"], arg_list)

    def test_no_dri_without_display_does_not_force_x11(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            app_dir = root / "app"
            capture = make_mock_app(app_dir)
            copied = app_dir / "hyperconnect-ai"
            shutil.copy2(LAUNCHER, copied)
            copied.chmod(0o755)
            fake_bin = root / "fakebin"
            make_fake_ldd(fake_bin, 'echo "libc.so.6 => /lib/libc.so.6"\n')

            res = self._run_launcher(
                [str(copied)],
                base_env({"HYPERCONNECT_DRI_DIR": str(root / "no-dri")}, fake_bin),
            )
            self.assertEqual(res.returncode, 0, res.stderr)
            data = json.loads(capture.read_text(encoding="utf-8"))
            self.assertEqual(data["ELECTRON_OZONE_PLATFORM_HINT"], "auto")
            self.assertNotIn("--ozone-platform=x11", data["argv"])

    def test_invalid_helper_does_not_disable_the_entire_sandbox(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            app_dir = root / "app"
            capture = make_mock_app(app_dir, include_sandbox=True)
            copied = app_dir / "hyperconnect-ai"
            shutil.copy2(LAUNCHER, copied)
            copied.chmod(0o755)
            dri = root / "dri"
            dri.mkdir()
            (dri / "card0").touch()
            fake_bin = root / "fakebin"
            make_fake_ldd(fake_bin, 'echo "libc.so.6 => /lib/libc.so.6"\n')

            res = self._run_launcher(
                [str(copied)],
                base_env({"HYPERCONNECT_DRI_DIR": str(dri)}, fake_bin),
            )
            self.assertEqual(res.returncode, 0, res.stderr)
            data = json.loads(capture.read_text(encoding="utf-8"))
            self.assertNotIn("--no-sandbox", data["argv"])
            self.assertIn("--disable-setuid-sandbox", data["argv"])

            res_dup = self._run_launcher(
                [str(copied), "--no-sandbox"],
                base_env({"HYPERCONNECT_DRI_DIR": str(dri)}, fake_bin),
            )
            self.assertEqual(res_dup.returncode, 0, res_dup.stderr)
            d_dup = json.loads(capture.read_text(encoding="utf-8"))
            self.assertEqual(d_dup["argv"].count("--no-sandbox"), 1)

    def test_glibc_preflight_blocks_with_readable_error_and_allows_skip(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            app_dir = root / "app"
            capture = make_mock_app(app_dir)
            copied = app_dir / "hyperconnect-ai"
            shutil.copy2(LAUNCHER, copied)
            copied.chmod(0o755)
            fake_bin = root / "fakebin"
            make_fake_ldd(
                fake_bin,
                'if [[ "${1:-}" == "--version" ]]; then\n'
                '  echo "ldd (Ubuntu GLIBC 2.31-0kylin9.1) 2.31"\n'
                'elif [[ "${1:-}" == *"better_sqlite3.node" ]]; then\n'
                '  cat <<\'EOF\'\n'
                'libc.so.6: version `GLIBC_2.33\' not found (required by better_sqlite3.node)\n'
                'EOF\n'
                'else\n'
                '  echo "libc.so.6 => /lib/aarch64-linux-gnu/libc.so.6"\n'
                'fi\n',
            )

            res = self._run_launcher(
                [str(copied)],
                base_env({"HYPERCONNECT_DRI_DIR": str(root / "no-dri"), "DISPLAY": ":0"}, fake_bin),
            )
            self.assertNotEqual(res.returncode, 0)
            self.assertIn("better_sqlite3.node", res.stderr)
            self.assertIn("GLIBC_2.33", res.stderr)
            self.assertIn("2.31", res.stderr)
            self.assertFalse(capture.exists())

            res_skip = self._run_launcher(
                [str(copied)],
                base_env(
                    {
                        "HYPERCONNECT_DRI_DIR": str(root / "no-dri"),
                        "DISPLAY": ":0",
                        "HYPERCONNECT_SKIP_PREFLIGHT": "1",
                    },
                    fake_bin,
                ),
            )
            self.assertEqual(res_skip.returncode, 0, res_skip.stderr)
            self.assertTrue(capture.exists())

    def test_launch_sh_standalone_has_no_dri_fallback_and_preflight(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            copied_launch = root / "launch.sh"
            shutil.copy2(LAUNCH_SH, copied_launch)
            copied_launch.chmod(0o755)
            capture = make_mock_app(root / "HyperConnect_AI", include_sandbox=True)
            fake_bin = root / "fakebin"
            make_fake_ldd(fake_bin, 'echo "libc.so.6 => /lib/libc.so.6"\n')

            res = subprocess.run(
                [str(copied_launch)],
                env=base_env({"HYPERCONNECT_DRI_DIR": str(root / "no-dri"), "DISPLAY": ":0"}, fake_bin),
                capture_output=True,
                text=True,
                check=False,
            )
            self.assertEqual(res.returncode, 0, res.stderr)
            data = json.loads(capture.read_text(encoding="utf-8"))
            self.assertEqual(data["ELECTRON_OZONE_PLATFORM_HINT"], "x11")
            self.assertIn("--ozone-platform=x11", data["argv"])
            self.assertNotIn("--no-sandbox", data["argv"])
            self.assertIn("--disable-setuid-sandbox", data["argv"])

    def test_packaging_relative_symlinks_resolve_under_custom_prefix(self):
        expected = "../../opt/hyperconnect-ai/hyperconnect-ai"
        broken = "ln -s ../opt/hyperconnect-ai/hyperconnect-ai"
        for rel_path in [
            "build-deb.sh",
            "build-rpm.sh",
            "packaging/arch/PKGBUILD",
            "packaging/aur-bin/PKGBUILD",
        ]:
            content = (REPO_ROOT / rel_path).read_text(encoding="utf-8")
            self.assertNotIn(broken, content, f"broken symlink in {rel_path}")
            self.assertIn(f"ln -s {expected}", content, f"missing relative symlink in {rel_path}")

        with tempfile.TemporaryDirectory() as tmp:
            prefix = Path(tmp) / "prefix"
            app_dir = prefix / "opt" / "hyperconnect-ai"
            capture = make_mock_app(app_dir)
            copied = app_dir / "hyperconnect-ai"
            shutil.copy2(LAUNCHER, copied)
            copied.chmod(0o755)
            usr_bin = prefix / "usr" / "bin"
            usr_bin.mkdir(parents=True)
            link = usr_bin / "hyperconnect-ai"
            link.symlink_to(expected)

            self.assertEqual(link.resolve(), copied.resolve())
            dri = Path(tmp) / "dri"
            dri.mkdir()
            (dri / "renderD128").touch()
            fake_bin = Path(tmp) / "fakebin"
            make_fake_ldd(fake_bin, 'echo "libc.so.6 => /lib/libc.so.6"\n')

            res = self._run_launcher(
                [str(link)],
                base_env({"HYPERCONNECT_DRI_DIR": str(dri)}, fake_bin),
            )
            self.assertEqual(res.returncode, 0, res.stderr)
            data = json.loads(capture.read_text(encoding="utf-8"))
            self.assertEqual(data["exe"], str(app_dir / "hyperConnect"))


if __name__ == "__main__":
    unittest.main()
