import hashlib
import importlib.util
import json
from pathlib import Path
import struct
import tempfile
import unittest

spec = importlib.util.spec_from_file_location(
    "tray_patch", Path(__file__).resolve().parents[1] / "tools/patch-linux-tray.py"
)
patch = importlib.util.module_from_spec(spec)
spec.loader.exec_module(patch)

# Minimal stand-in containing the supported bundle's replacement anchors.
MAIN = (
    'function mdn(e){return{label:kp(cdn(e))}}'
    'function Nrr(e,t,r,i,n={}){return idn.buildFromTemplate(fdn(e,t,r,i,n))}'
    'function ydn(){return s==="win32"?(a()):(tw=Q1,Cu.on("click",tw)),Cu}'
    'function Edn(){Cu&&(rw=n,Cu.setToolTip(krr(t,rw)),ew=Nrr(e,t,r,i,rw))}'
)


def write_asar(path, main):
    data = main.encode()
    tail = b"another file"
    header = {"files": {
        "dist-electron": {"files": {"main.js": {
            "size": len(data), "offset": "0", "integrity": patch.integrity(data, 32)
        }}},
        "tail": {"size": len(tail), "offset": str(len(data))},
        "native.node": {"size": 3, "unpacked": True},
    }}
    encoded = json.dumps(header, separators=(",", ":")).encode()
    pad = (-len(encoded)) % 4
    hp = struct.pack("<II", 4 + len(encoded) + pad, len(encoded)) + encoded + b"\0" * pad
    path.write_bytes(struct.pack("<II", 4, len(hp)) + hp + data + tail)


class PatchTests(unittest.TestCase):
    def test_patch_preserves_other_files_and_is_idempotent(self):
        with tempfile.TemporaryDirectory() as temp:
            path = Path(temp) / "app.asar"
            write_asar(path, MAIN)
            self.assertTrue(patch.patch_asar(path))
            result = path.read_bytes()
            self.assertFalse(patch.patch_asar(path))
            self.assertEqual(result, path.read_bytes())
            _, hs, _, js = struct.unpack_from("<IIII", result)
            header = json.loads(result[16:16 + js])
            body = result[8 + hs:]
            main = header["files"]["dist-electron"]["files"]["main.js"]
            self.assertEqual(hashlib.sha256(body[:main["size"]]).hexdigest(), main["integrity"]["hash"])
            self.assertEqual(body[int(header["files"]["tail"]["offset"]):], b"another file")
            self.assertTrue(header["files"]["native.node"]["unpacked"])

    def test_unknown_bundle_is_left_untouched(self):
        with tempfile.TemporaryDirectory() as temp:
            path = Path(temp) / "app.asar"
            write_asar(path, "unknown bundle")
            original = path.read_bytes()
            with self.assertRaises(ValueError):
                patch.patch_asar(path)
            self.assertEqual(original, path.read_bytes())


if __name__ == "__main__":
    unittest.main()
