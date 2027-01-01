"""Exercise the actual deb staging path with a small, already prepared payload."""
import os
from pathlib import Path
import shutil
import subprocess
import tempfile
import unittest
from unittest import mock

from test_patch_linux_tray import MAIN, QUICKLOCK, patch, read_asar_entries, write_asar

ROOT = Path(__file__).resolve().parents[1]
DAEMON = Path("resources/native-interconnect/linux/mi-continuity-linux")
SQLITE = Path("resources/app.asar.unpacked/node_modules/better-sqlite3/build/Release/better_sqlite3.node")


@unittest.skipUnless(all(shutil.which(t) for t in ("dpkg-deb", "cc", "objdump")), "requires Debian build tools")
class NativePackagingTests(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name)
        shutil.copy2(ROOT / "build-deb.sh", self.root)
        shutil.copytree(ROOT / "tools", self.root / "tools")
        self.src = self.root / "payload"
        self.src.mkdir()
        (self.src / "chrome-sandbox").touch(mode=0o755)
        self.cache = self.root / "compat"
        self.elf = self.root / "fixture.so"
        subprocess.run(["cc", "-shared", "-nostdlib", "-x", "c", "-", "-o", self.elf],
                       input="int fixture;", text=True, check=True)
        for target in (Path("hyperConnect"), DAEMON, SQLITE):
            path = self.src / target
            path.parent.mkdir(parents=True, exist_ok=True)
            shutil.copy2(self.elf, path)
        write_asar(self.src / "resources/app.asar", MAIN, QUICKLOCK)
        icon = self.src / "resources/icons/png/256x256.png"
        icon.parent.mkdir(parents=True)
        icon.touch()

    def build(self):
        arch = {"x86_64": "amd64", "aarch64": "arm64"}[os.uname().machine]
        return subprocess.run(
            [self.root / "build-deb.sh", "--arch", arch],
            env={**os.environ, "APP_SRC": str(self.src), "COMPAT_OUT_ROOT": str(self.cache),
                 "ENFORCE_GLIBC_MAX": "1", "MAX_GLIBC": "2.31"},
            capture_output=True, text=True,
        )

    def test_existing_payload_gets_both_compat_natives_without_mutating_source(self):
        cache = self.cache / {"x86_64": "x64", "aarch64": "arm64"}[os.uname().machine]
        cache.mkdir(parents=True)
        for target in (DAEMON, SQLITE):
            (cache / target.name).write_bytes(self.elf.read_bytes() + target.name.encode())
        result = self.build()
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        pkg = next(self.root.glob("*.deb"))
        contents = subprocess.check_output(["dpkg-deb", "-c", pkg], text=True)
        sandbox = next(line for line in contents.splitlines() if line.endswith("/chrome-sandbox"))
        self.assertRegex(sandbox, r"^-rwsr-xr-x\s+root/root")
        subprocess.run(["dpkg-deb", "-x", pkg, self.root / "unpacked"], check=True)
        app = self.root / "unpacked/opt/hyperconnect-ai"
        for target in (DAEMON, SQLITE):
            self.assertEqual((app / target).read_bytes(), (cache / target.name).read_bytes())
            self.assertEqual((self.src / target).read_bytes(), self.elf.read_bytes())
        self.assertTrue(os.access(app / DAEMON, os.X_OK))
        entry, _ = read_asar_entries((app / "resources/app.asar").read_bytes())
        for component in SQLITE.parts[2:]:
            entry = entry["files"][component]
        addon = (app / SQLITE).read_bytes()
        self.assertEqual(entry["size"], len(addon))
        self.assertEqual(entry["integrity"], patch.integrity(addon, 4096))

    def test_rejects_wrong_architecture_even_in_warning_mode(self):
        other = "arm64" if os.uname().machine == "x86_64" else "x64"
        result = subprocess.run(["python3", ROOT / "tools/check-glibc-compat.py",
                                 "--warn-only", "--arch", other, self.elf],
                                capture_output=True, text=True)
        self.assertNotEqual(result.returncode, 0)
        self.assertIn(other, result.stderr)

    def test_invalid_runtime_does_not_silently_start_docker(self):
        docker = self.root / "docker"
        docker.write_text("#!/bin/sh\necho unexpected-docker >&2\nexit 1\n")
        docker.chmod(0o755)
        result = subprocess.run([ROOT / "tools/build-compat-natives.sh", "--runtime", "unknown"],
                                env={**os.environ, "COMPAT_OUT_ROOT": str(self.cache),
                                     "PATH": f"{self.root}:{os.environ['PATH']}"},
                                capture_output=True, text=True)
        self.assertNotEqual(result.returncode, 0)
        self.assertNotIn("unexpected-docker", result.stderr)
        self.assertIn("unknown", result.stderr)

    def test_strict_build_rejects_new_libstdcxx_even_when_glibc_is_compatible(self):
        fake = self.root / "objdump"
        fake.write_text('#!/bin/sh\necho GLIBC_2.31\ncase "$2" in *better_sqlite3.node) echo GLIBCXX_3.4.29;; esac\n')
        fake.chmod(0o755)
        with mock.patch.dict(os.environ, PATH=f"{self.root}:{os.environ['PATH']}"):
            result = self.build()
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("GLIBCXX_3.4.29", result.stdout + result.stderr)
        self.assertFalse(list(self.root.glob("*.deb")))

    def test_strict_build_rejects_stale_incompatible_payload(self):
        fake = self.root / "objdump"
        fake.write_text('#!/bin/sh\ncase "$2" in *better_sqlite3.node) echo GLIBC_2.34;; esac\n')
        fake.chmod(0o755)
        with mock.patch.dict(os.environ, PATH=f"{self.root}:{os.environ['PATH']}"):
            result = self.build()
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("GLIBC_2.34", result.stdout + result.stderr)
        self.assertFalse(list(self.root.glob("*.deb")))
