"""Exercise the Mi Share card and its Electron host without a running desktop."""
import hashlib
import json
from pathlib import Path
import struct
import subprocess
import tempfile
import unittest

from test_patch_linux_tray import MAIN, QUICKLOCK, patch, read_asar_entries, write_asar

CARD = "AdaptiveNotificationCard-test.js"
HOST = ('function Sqi(e){return{visualStyle:_qi(),metadata:e.metadata}}'
        'function report(r,i){if(i!==r.height&&(r.height=i,r.window.setSize(this.cardWidth(r.input),r.height,!1)),!r.presented)return}')
RENDERER = ('function Z(i,d){const r=i.input,g=r.title,b=r.description,v=null,O=r.progress?.value??0,'
            'j=false,P=!j&&!r.badgeIcon;return n.jsx("div",{className:a?"inline-block bg-transparent p-0":"other"})}')


def fixture(path, renderer=RENDERER):
    write_asar(path, MAIN + HOST, QUICKLOCK)
    header, body = read_asar_entries(path.read_bytes())
    data = renderer.encode()
    asset = {"size": len(data), "offset": str(len(body)), "integrity": patch.integrity(data, 4096)}
    header["files"]["dist"] = {"files": {"assets": {"files": {CARD: asset}}}}
    raw = json.dumps(header, separators=(",", ":")).encode()
    size = (len(raw) + 3) & ~3
    path.write_bytes(struct.pack("<IIII", 4, size + 8, size + 4, len(raw)) + raw.ljust(size, b"\0") + body + data)


def run_node(code):
    result = subprocess.run(["node", "--input-type=module"], input=code, capture_output=True, text=True)
    if result.returncode:
        raise AssertionError(result.stderr[-2000:])


class MiDropTests(unittest.TestCase):
    def test_host_and_lazy_renderer_are_patched_atomically_and_idempotently(self):
        with tempfile.TemporaryDirectory() as tmp:
            path = Path(tmp) / "app.asar"
            fixture(path)
            self.assertTrue(patch.patch_asar(path))
            result = path.read_bytes()
            header, body = read_asar_entries(result)
            for parts, marker in [(("dist-electron", "main.js"), b"_KDE_NET_WM_BLUR_BEHIND_REGION"),
                                  (("dist", "assets", CARD), b"backdrop-filter: blur(")]:
                entry = header
                for key in parts:
                    entry = entry["files"][key]
                start = int(entry["offset"])
                data = body[start:start + entry["size"]]
                self.assertIn(marker, data)
                self.assertEqual(hashlib.sha256(data).hexdigest(), entry["integrity"]["hash"])
            self.assertFalse(patch.patch_asar(path))
            self.assertEqual(path.read_bytes(), result)

    def test_unknown_renderer_fails_before_writing_main(self):
        with tempfile.TemporaryDirectory() as tmp:
            path = Path(tmp) / "app.asar"
            fixture(path, "unsupported")
            before = path.read_bytes()
            with self.assertRaises(ValueError):
                patch.patch_asar(path)
            self.assertEqual(before, path.read_bytes())

    def test_notification_actions_height_hover_and_progress(self):
        run_node(patch.patch_midrop_card(RENDERER) + r"""
import assert from "node:assert/strict";
const calls=[], ref={}, a=true;
const e={createElement:(type,props,...children)=>({type,props:props||{},children:children.flat()})};
const n={jsx:()=> "original-card"}, _={t:k=>k}, w=(text,key)=>key||text, K="svg", z=()=>"icon";
const u={adaptiveNotification:new Proxy({}, {get:(_,key)=>(...args)=>calls.push([key,...args])})};
const all=(node,type)=>node?.type ? [...(node.type===type?[node]:[]), ...node.children.flatMap(c=>all(c,type))] : [];
const render=fields=>Z({id:"one",input:{linuxMiDrop:true,title:"接收完成",...fields}},ref);
assert.equal(render({linuxMiDrop:false}), "original-card");
const connecting=render({metadata:{phase:"hotspot-connecting"},actions:[]});
assert.equal(all(connecting,"button").length,1,"a notification without actions must be dismissible");
all(connecting,"button")[0].props.onClick();
assert.deepEqual(calls.splice(0),[["close","one","close-button"]]);
const transfer=render({metadata:{phase:"transferring", direction:"send"},progress:{value:.375},
    actions:[{id:"hide",behavior:"hide",label:"隐藏"},{id:"cancel",label:"取消发送"}]});
assert.equal(transfer.props.ref,ref);
assert.equal(all(transfer,"progress")[0].props.value,.375);
transfer.props.onMouseEnter(); transfer.props.onMouseLeave();
for(const button of all(transfer,"button"))button.props.onClick();
assert.deepEqual(calls.splice(0),[["setHoverPaused","one",true],["setHoverPaused","one",false],
    ["hide","one"],["close","one","action:cancel"]]);
for(const [phase,ids] of [["confirm",["accept","reject"]],["completed",["open","reveal"]]]){
  const card=render({metadata:{phase,direction:"receive"},thumbnailIcon:"data:,preview",
       actions:ids.map((id,index)=>({id,label:id,role:index?"secondary":"primary"}))});
  assert.ok(all(card,"img").some(im=>im.props.src==="data:,preview"));
  for(const button of all(card,"button"))button.props.onClick();
  for(const id of ids)assert.ok(calls.some(c=>c[2]==="action:"+id));
  assert.equal(calls.some(c=>c[2]==="close-button"),phase==="completed");
  calls.length=0;
}
""")

    def test_shorter_card_resets_window_size_constraints_before_resizing(self):
        run_node(patch.patch_midrop_host(HOST) + r"""
import assert from "node:assert/strict";
delete process.env.DISPLAY;
const calls=[];
const window={
    setMinimumSize:(...size)=>calls.push(["min",...size]),
    setMaximumSize:(...size)=>calls.push(["max",...size]),
    setSize:(...size)=>calls.push(["size",...size]),
    isDestroyed:()=>false
};
const record={window,height:168,input:{linuxMiDrop:true}};
const host={cardWidth:()=>328,report};
host.report(record,120);
assert.deepEqual(calls,[["min",328,48],["max",328,640],["size",328,120,false]]);
assert.equal(record.height,120);
calls.length=0;
host.report({window,height:168,input:{}},120);
assert.deepEqual(calls,[["size",328,120,false]]);
""")

    def test_native_blur_is_linux_midrop_only_and_respects_scale_and_wayland(self):
        run_node(patch.patch_midrop_host(HOST) + r"""
import assert from "node:assert/strict";
const _qi=()=>"windows", calls=[];
const Mqi={app:{commandLine:{getSwitchValue:()=>platform}}};
const BYt={getDisplayMatching:()=>({scaleFactor:2})};
let platform="wayland";
process.env.DISPLAY=":77";
const other=Sqi({caller:"meeting"}), transfer=Sqi({caller:"midrop"});
assert.ok(!other.linuxMiDrop); assert.equal(transfer.linuxMiDrop,true);
const win={getNativeWindowHandle:()=>Buffer.from([42,0,0,0]),getBounds:()=>({width:328,height:120}),isDestroyed:()=>false};
const exec=(...args)=>calls.push(args);
__hcMiDropBlur(win,transfer,exec);
assert.equal(calls.length,0);
platform="x11";
__hcMiDropBlur(win,other,exec);
assert.equal(calls.length,0);
__hcMiDropBlur(win,transfer,exec);
__hcMiDropBlur(win,transfer,exec);
assert.equal(calls.length,1);
const [bin,args]=calls[0];
assert.equal(bin,"xprop");assert.ok(args.includes("42"));assert.ok(args.includes("32c"));
const rects=args.at(-1).split(",").map(Number);
assert.equal(rects.length%4,0);
assert.ok(rects.length<=64, "xprop truncates at 64 CARDINALs");
assert.ok(rects.some((x,i)=>i%4===0 && x===0 && rects[i+2]===656 && rects[i+3]>120));
assert.ok(rects[0]>0);
assert.ok(rects.includes(656));
__hcMiDropBlur(win,other,exec);
assert.ok(calls.at(-1)[1].includes("-remove"));
assert.doesNotThrow(()=>__hcMiDropBlur(win,transfer,()=>{throw new Error("missing xprop")}));
for(let i=0;i<rects.length;i+=4){
 const [x,y,width,height]=rects.slice(i,i+4);
 assert.ok(x>=0 && y>=0 && x+width<=656 && y+height<=240);
}
""")
