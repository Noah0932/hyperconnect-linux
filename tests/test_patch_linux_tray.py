import hashlib
import importlib.util
import json
from pathlib import Path
import shutil
import struct
import subprocess
import tempfile
import unittest

spec = importlib.util.spec_from_file_location(
    "tray_patch", Path(__file__).resolve().parents[1] / "tools/patch-linux-tray.py"
)
patch = importlib.util.module_from_spec(spec)
spec.loader.exec_module(patch)

# Minimal stand-in containing every supported v2 replacement anchor for main.js and quickLock.js.
MAIN = "".join(old for old, _ in patch.MAIN_PATCHES)
# Add the v1 `Nrr` and `ydn` wrapper anchors inside the stand-in when upgrading v1 -> v2.
MAIN_V1_EXTRA = (
    'function Nrr(e,t,r,i,n={}){return idn.buildFromTemplate(fdn(e,t,r,i,n))}'
    ':(tw=Q1,Cu.on("click",tw)),Cu}function Edn'
)
QUICKLOCK = "".join(old for old, _ in patch.QUICKLOCK_PATCHES)


def make_v1_main(source):
    for old, new in patch.V1_MAIN_PATCHES:
        source = patch.replace_once(source, old, new)
    return source


def write_asar(path, main, quicklock):
    main_data = main.encode("utf-8")
    quick_data = quicklock.encode("utf-8")
    tail = b"another file"
    header = {
        "files": {
            "dist-electron": {
                "files": {
                    "main.js": {
                        "size": len(main_data),
                        "offset": "0",
                        "integrity": patch.integrity(main_data, 32),
                    },
                    "quickLock.js": {
                        "size": len(quick_data),
                        "offset": str(len(main_data)),
                        "integrity": patch.integrity(quick_data, 32),
                    },
                }
            },
            "tail": {"size": len(tail), "offset": str(len(main_data) + len(quick_data))},
            "native.node": {"size": 3, "unpacked": True},
        }
    }
    encoded = json.dumps(header, separators=(",", ":")).encode("utf-8")
    pad = (-len(encoded)) % 4
    hp = struct.pack("<II", 4 + len(encoded) + pad, len(encoded)) + encoded + b"\0" * pad
    path.write_bytes(struct.pack("<II", 4, len(hp)) + hp + main_data + quick_data + tail)


def read_asar_entries(raw):
    _, hs, _, js = struct.unpack_from("<IIII", raw)
    header = json.loads(raw[16:16 + js])
    body = raw[8 + hs:]
    return header, body


class PatchTests(unittest.TestCase):
    def test_unpatched_bundle_applies_v2_and_is_idempotent(self):
        with tempfile.TemporaryDirectory() as temp:
            path = Path(temp) / "app.asar"
            write_asar(path, MAIN, QUICKLOCK)
            self.assertTrue(patch.patch_asar(path))
            result = path.read_bytes()
            self.assertFalse(patch.patch_asar(path))
            self.assertEqual(result, path.read_bytes())

            header, body = read_asar_entries(result)
            de = header["files"]["dist-electron"]["files"]
            main_entry = de["main.js"]
            quick_entry = de["quickLock.js"]
            main_bytes = body[int(main_entry["offset"]):int(main_entry["offset"]) + main_entry["size"]]
            quick_bytes = body[int(quick_entry["offset"]):int(quick_entry["offset"]) + quick_entry["size"]]

            self.assertEqual(hashlib.sha256(main_bytes).hexdigest(), main_entry["integrity"]["hash"])
            self.assertEqual(hashlib.sha256(quick_bytes).hexdigest(), quick_entry["integrity"]["hash"])
            self.assertEqual(body[int(header["files"]["tail"]["offset"]):], b"another file")
            self.assertTrue(header["files"]["native.node"]["unpacked"])

            main_text = main_bytes.decode("utf-8")
            quick_text = quick_bytes.decode("utf-8")
            self.assertIn("__miclawScheduleLinuxTraySync", main_text)
            self.assertIn("showMainWindow", main_text)
            self.assertIn("renderer not ready; forcing present", main_text)
            self.assertIn("renderer-never-ready", main_text)
            self.assertIn("contentSent", main_text)
            self.assertIn("presentationCleanup", main_text)
            self.assertNotIn("renderer-presentation-timeout", main_text)
            self.assertNotIn(patch.V1_MARKER, main_text)
            self.assertIn('setDesktopName("hyperconnect-ai.desktop")', quick_text)

    def test_v1_patched_bundle_upgrades_cleanly_to_v2(self):
        base_main = MAIN + MAIN_V1_EXTRA
        v1_main = make_v1_main(base_main)
        self.assertIn(patch.V1_MARKER, v1_main)

        with tempfile.TemporaryDirectory() as temp:
            p_fresh = Path(temp) / "fresh.asar"
            p_v1 = Path(temp) / "v1.asar"
            write_asar(p_fresh, base_main, QUICKLOCK)
            write_asar(p_v1, v1_main, QUICKLOCK)

            self.assertTrue(patch.patch_asar(p_fresh))
            self.assertTrue(patch.patch_asar(p_v1))
            self.assertEqual(p_fresh.read_bytes(), p_v1.read_bytes())
            self.assertFalse(patch.patch_asar(p_v1))

            _, body = read_asar_entries(p_v1.read_bytes())
            self.assertNotIn(patch.V1_MARKER.encode("utf-8"), body)

    def test_old_v2_patched_bundle_upgrades_to_notification_fix(self):
        old_v2_main = patch.apply_patches(
            MAIN, patch.V2_MAIN_PATCHES, is_already_patched=False
        )
        self.assertNotIn("renderer-never-ready", old_v2_main)

        with tempfile.TemporaryDirectory() as temp:
            p_fresh = Path(temp) / "fresh.asar"
            p_old_v2 = Path(temp) / "old-v2.asar"
            write_asar(p_fresh, MAIN, QUICKLOCK)
            write_asar(p_old_v2, old_v2_main, QUICKLOCK)

            self.assertTrue(patch.patch_asar(p_fresh))
            self.assertTrue(patch.patch_asar(p_old_v2))
            self.assertEqual(p_fresh.read_bytes(), p_old_v2.read_bytes())
            upgraded = p_old_v2.read_bytes()
            self.assertFalse(patch.patch_asar(p_old_v2))
            self.assertEqual(upgraded, p_old_v2.read_bytes())

    @unittest.skipUnless(shutil.which("node"), "node is required for notification lifecycle tests")
    def test_adaptive_notification_lifecycle(self):
        fixture = Path(__file__).parent / "fixtures" / "adaptive_notification_host.js"
        patched = patch.apply_patches(
            fixture.read_text(), patch.NOTIFICATION_MAIN_PATCHES, is_already_patched=False
        )
        prelude = """const Hqi = (e) => e === undefined ? 2 : e;
const Pqi = class {};
const BYt = { getPrimaryDisplay(){ return { workArea: { x: 0, y: 0, width: 1920, height: 1080 } }; } };
const Nqi = { join(...parts){ return parts.join('/'); } };
const S0 = { RENDER: 'adaptiveNotification:render' };
const Lqi = 5000, Oqi = 5000, W1e = 344, MYt = 328, H1e = 12, GP = 20, xqi = 2;
const Wqi = () => false;
"""
        with tempfile.TemporaryDirectory() as temp:
            host_path = Path(temp) / "adaptive_notification_host.mjs"
            host_path.write_text(prelude + patched + "\nexport { zqi };\n")
            harness = Path(__file__).with_name("adaptive_notification_lifecycle.mjs")
            result = subprocess.run(
                [shutil.which("node"), str(harness), str(host_path)],
                capture_output=True,
                text=True,
            )
            self.assertEqual(
                result.returncode,
                0,
                f"node stdout:\n{result.stdout}\nnode stderr:\n{result.stderr}",
            )

    def test_incomplete_v2_bundle_fails_closed_without_modifying_file(self):
        partial = MAIN
        for old, new in patch.V2_MAIN_PATCHES[:-1]:
            partial = patch.replace_once(partial, old, new)
        with tempfile.TemporaryDirectory() as temp:
            path = Path(temp) / "partial-v2.asar"
            write_asar(path, partial, QUICKLOCK)
            original = path.read_bytes()
            with self.assertRaises(ValueError):
                patch.patch_asar(path)
            self.assertEqual(original, path.read_bytes())

    def test_unknown_bundle_fails_closed_without_modifying_file(self):
        with tempfile.TemporaryDirectory() as temp:
            path = Path(temp) / "bad_main.asar"
            write_asar(path, "unknown bundle", QUICKLOCK)
            original = path.read_bytes()
            with self.assertRaises(ValueError):
                patch.patch_asar(path)
            self.assertEqual(original, path.read_bytes())

            path2 = Path(temp) / "bad_quicklock.asar"
            write_asar(path2, MAIN, "unknown quicklock")
            original2 = path2.read_bytes()
            with self.assertRaises(ValueError):
                patch.patch_asar(path2)
            self.assertEqual(original2, path2.read_bytes())


if __name__ == "__main__":
    unittest.main()
