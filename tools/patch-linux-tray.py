#!/usr/bin/env python3
"""Patch the supported HyperConnect app.asar in a prepared Linux runtime.

The upstream Electron bundle is supplied separately. Fail closed if its tray
implementation changes. No npm packages are required.
"""
import argparse
import hashlib
import json
import os
from pathlib import Path
import struct
import tempfile

MARKER = "/* hyperconnect-linux-tray-v1 */"


def replace_once(source, old, new):
    if source.count(old) != 1:
        raise ValueError("Unsupported Electron bundle: expected one occurrence of " + old[:100])
    return source.replace(old, new, 1)


def patch_main(source):
    if MARKER in source:
        # Verify the marker is accompanied by the expected patched code.
        if source.count(MARKER) != 1 or "Cu?.setContextMenu(ew)" not in source:
            raise ValueError("Incomplete tray patch")
        return source
    source = replace_once(
        source,
        'function mdn(e){return{label:kp(cdn(e))}}',
        'function mdn(e){return{label:kp(cdn(e)),enabled:process.platform!=="linux"}}',
    )
    source = replace_once(
        source,
        'function Nrr(e,t,r,i,n={}){return idn.buildFromTemplate(fdn(e,t,r,i,n))}',
        'function Nrr(e,t,r,i,n={}){let a=fdn(e,t,r,i,n);'
        'if((n.platform??process.platform)==="linux"){'
        'a=a.map(v=>typeof v.label==="string"?{...v,label:v.label.replace(/\\u2007/g,"")}:v);'
        'a=a.filter((v,j)=>v.type!=="separator"||(j>0&&j<a.length-1&&a[j-1].type!=="separator"))}'
        'return idn.buildFromTemplate(a)}',
    )
    source = replace_once(
        source,
        ':(tw=Q1,Cu.on("click",tw)),Cu}function Edn',
        ':s==="linux"?(' + MARKER +
        'J1.setDesktopName?.("hyperconnect-ai.desktop"),Cu.setContextMenu(ew),'
        'tw=()=>{let h=e();if(!h||h.isDestroyed())return;'
        'if(h.isVisible()&&!h.isMinimized()&&h.isFocused())h.hide();else wv(h)},'
        'Cu.on("click",tw)):(tw=Q1,Cu.on("click",tw)),Cu}function Edn',
    )
    source = replace_once(
        source,
        'Cu&&(rw=n,Cu.setToolTip(krr(t,rw)),ew=Nrr(e,t,r,i,rw))',
        'Cu&&(rw=n,(rw.platform??process.platform)!=="linux"&&Cu.setToolTip(krr(t,rw)),'
        'ew=Nrr(e,t,r,i,rw),(rw.platform??process.platform)==="linux"&&Cu?.setContextMenu(ew))',
    )
    return source


def integrity(data, block_size):
    digest = lambda b: hashlib.sha256(b).hexdigest()
    return {
        "algorithm": "SHA256", "hash": digest(data), "blockSize": block_size,
        "blocks": [digest(data[i:i + block_size]) for i in range(0, len(data), block_size)],
    }


def patch_asar(path):
    original = path.read_bytes()
    if len(original) < 16:
        raise ValueError("Invalid ASAR header")
    size_pickle, header_size, payload_size, json_size = struct.unpack_from("<IIII", original)
    if size_pickle != 4 or header_size < 8 or payload_size + 4 != header_size or 16 + json_size > 8 + header_size:
        raise ValueError("Invalid ASAR header")
    header = json.loads(original[16:16 + json_size])
    body = original[8 + header_size:]
    entry = header["files"]["dist-electron"]["files"]["main.js"]
    if "offset" not in entry or entry.get("unpacked"):
        raise ValueError("Expected packed dist-electron/main.js")
    offset, size = int(entry["offset"]), entry["size"]
    before = body[offset:offset + size]
    if len(before) != size:
        raise ValueError("Truncated main.js")
    old_integrity = entry.get("integrity")
    if old_integrity and hashlib.sha256(before).hexdigest() != old_integrity["hash"]:
        raise ValueError("main.js integrity mismatch")
    after = patch_main(before.decode("utf-8")).encode("utf-8")
    if after == before:
        return False
    delta = len(after) - size

    def shift(files):
        for item in files.values():
            if "files" in item:
                shift(item["files"])
            elif "offset" in item and item is not entry:
                pos = int(item["offset"])
                if pos >= offset + size:
                    item["offset"] = str(pos + delta)
                elif pos >= offset:
                    raise ValueError("Overlapping ASAR entries")

    shift(header["files"])
    entry["size"] = len(after)
    if old_integrity:
        entry["integrity"] = integrity(after, old_integrity["blockSize"])
    encoded = json.dumps(header, ensure_ascii=False, separators=(",", ":")).encode("utf-8")
    padding = (-len(encoded)) % 4
    header_pickle = struct.pack("<II", 4 + len(encoded) + padding, len(encoded)) + encoded + b"\0" * padding
    prefix = struct.pack("<II", 4, len(header_pickle))
    mode = path.stat().st_mode
    temp = None
    try:
        with tempfile.NamedTemporaryFile(dir=path.parent, delete=False) as out:
            temp = Path(out.name)
            out.write(prefix)
            out.write(header_pickle)
            out.write(body[:offset])
            out.write(after)
            out.write(body[offset + size:])
        os.chmod(temp, mode)
        os.replace(temp, path)
    finally:
        if temp is not None:
            temp.unlink(missing_ok=True)
    return True


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("asar", type=Path, help="Path to resources/app.asar")
    args = parser.parse_args()
    try:
        changed = patch_asar(args.asar)
    except (OSError, ValueError, KeyError, TypeError, struct.error) as exc:
        parser.exit(1, f"Tray patch failed: {exc}\n")
    print("Linux tray patch applied" if changed else "Linux tray patch already present")


if __name__ == "__main__":
    main()
