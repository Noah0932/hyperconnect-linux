import hashlib
import importlib.util
import json
from pathlib import Path
import struct
import subprocess
import tempfile
import unittest

spec = importlib.util.spec_from_file_location(
    "tray_patch", Path(__file__).resolve().parents[1] / "tools/patch-linux-tray.py"
)
patch = importlib.util.module_from_spec(spec)
spec.loader.exec_module(patch)

# Exact verbatim anchors from HyperConnect dist-electron/main.js for SSO (#9.5) and Continuity IPC (#9.6).
SSO_SECOND_VAL_ANCHOR = (
    'if(i.bSecondValidation&&i.notificationUrl)throw console.error("[SSO:ServiceTokenManager] \\u2717 Second validation required:",'
    'i.notificationUrl),new Error(`Second validation required: ${i.notificationUrl}`);'
)
SSO_REFRESH_ANCHOR = (
    'async refreshServiceToken(e){let t=this.account.getAccount()?.userId;if(!t)throw new Error("No account loaded");'
    'this.assertRefreshAllowed(t,e);let r=this.getRefreshKey(t,e),i=this.inFlightRefresh.get(r);'
    'if(i)return console.log(`[SSO:ServiceTokenManager] Dedup: reusing in-flight refresh for sid "${e}"`),i;'
    'let n=this.doRefreshServiceToken(e,t);this.inFlightRefresh.set(r,n);try{return await n}finally{'
    'this.inFlightRefresh.get(r)===n&&this.inFlightRefresh.delete(r)}}'
)
SSO_QHN_CTOR_ANCHOR = (
    'qhn=class{constructor(e,t,r,i,n,s,a,o){this.account=e,this.serviceTokenManager=t,this.userInfoService=r,'
    'this.businessSIDManager=i,this.httpClient=n,this.cryptoUtil=s,this.reportManager=a,this.deviceIdProvider=o}'
)
CONTINUITY_IPC_ANCHOR = (
    'async request(b,M){let I=t()?.getService();if(!I)throw new Error("[continuity-ipc] interconnect service not ready");'
    'return D(),I.getServer().call(b,M??{},{clientId:es})}'
)

# Minimal stand-in containing every supported v2 replacement anchor for main.js and quickLock.js.
MAIN_TRAY_ONLY = "".join(old for old, _ in patch.MAIN_PATCHES)
MAIN = MAIN_TRAY_ONLY + SSO_SECOND_VAL_ANCHOR + SSO_REFRESH_ANCHOR + SSO_QHN_CTOR_ANCHOR + CONTINUITY_IPC_ANCHOR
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


def make_v2_tray_only_main(source):
    for old, new in patch.MAIN_PATCHES:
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
    entry = header
    for component in "node_modules/better-sqlite3/build/Release".split("/"):
        entry = entry["files"].setdefault(component, {"files": {}})
    entry["files"]["better_sqlite3.node"] = {
        "unpacked": True, "size": 3, "integrity": patch.integrity(b"old", 4096),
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
            self.assertIn("__miclawSecondaryValidator", main_text)
            self.assertIn("MICLAW_CONTINUITY_WAIT_MS", main_text)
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

    def test_v2_tray_only_bundle_upgrades_cleanly_with_sso_and_ipc_patches(self):
        v2_tray_only = make_v2_tray_only_main(MAIN)
        with tempfile.TemporaryDirectory() as temp:
            p_fresh = Path(temp) / "fresh.asar"
            p_v2 = Path(temp) / "v2.asar"
            write_asar(p_fresh, MAIN, QUICKLOCK)
            write_asar(p_v2, v2_tray_only, QUICKLOCK)

            self.assertTrue(patch.patch_asar(p_fresh))
            self.assertTrue(patch.patch_asar(p_v2))
            self.assertEqual(p_fresh.read_bytes(), p_v2.read_bytes())
            self.assertFalse(patch.patch_asar(p_v2))

    def test_previous_issue_9_patch_upgrades_to_same_result(self):
        previous = make_v2_tray_only_main(MAIN)
        previous = patch.apply_patches(previous, patch.PREVIOUS_SSO_PATCHES)
        previous = patch.apply_patches(previous, patch.PREVIOUS_IPC_PATCHES)
        self.assertEqual(patch.patch_main(previous), patch.patch_main(MAIN))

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

    def test_sso_secondary_validation_behavior_in_node(self):
        self.assertTrue(
            hasattr(patch, "SSO_VALIDATION_PATCHES"),
            "tools/patch-linux-tray.py must define SSO_VALIDATION_PATCHES",
        )
        patched_second_val = patch.apply_patches(SSO_SECOND_VAL_ANCHOR, patch.SSO_VALIDATION_PATCHES[:1])
        patched_refresh = patch.apply_patches(SSO_REFRESH_ANCHOR, patch.SSO_VALIDATION_PATCHES[1:2])
        patched_qhn = patch.apply_patches(SSO_QHN_CTOR_ANCHOR, patch.SSO_VALIDATION_PATCHES[2:3])

        script = f"""
const assert = require("node:assert/strict");
class _ne extends Error {{
  constructor(msg = "Secondary validation required", url = "") {{
    super(msg);
    this.name = "SecondaryValidationError";
    this.notificationUrl = url;
  }}
}}
const qY = {{}};
const jIe = () => {{
  qY.ValidationWindow = class {{
    constructor(session) {{ this.session = session; }}
    async show(url) {{
      globalThis.__windowCalls.push(url);
      return await globalThis.__nextValidationResult();
    }}
  }};
}};
const {patched_qhn}
  async updateAccountCookies(cookies) {{
    globalThis.__cookieUpdates.push(cookies);
  }}
}};

class FakeSTM {{
  constructor(handler) {{
    this.account = {{ getAccount: () => ({{ userId: "u1" }}) }};
    this.inFlightRefresh = new Map();
    this.handler = handler;
  }}
  assertRefreshAllowed() {{}}
  getRefreshKey(t, e) {{ return `${{t}}::${{e}}`; }}
  async doRefreshServiceToken(e, t) {{ return await this.handler(e, t); }}
  {patched_refresh}
}}

(async () => {{
  // 1. bSecondValidation branch throws SecondaryValidationError (_ne)
  let thrown = null;
  try {{
    const i = {{ bSecondValidation: true, notificationUrl: "https://account.xiaomi.com/pass/authStart?x=1" }};
    {patched_second_val}
  }} catch (e) {{ thrown = e; }}
  assert.equal(thrown?.name, "SecondaryValidationError");
  assert.equal(thrown?.notificationUrl, "https://account.xiaomi.com/pass/authStart?x=1");

  // 2. Case A: sid=micloud opens ValidationWindow, updates cookies, retries once and succeeds
  globalThis.__windowCalls = [];
  globalThis.__cookieUpdates = [];
  let callsA = 0;
  const stmA = new FakeSTM(async (sid) => {{
    callsA++;
    if (callsA === 1) throw new _ne("need 2fa", "https://account.xiaomi.com/pass/authStart?a=1");
    return "tok-" + sid;
  }});
  new qhn({{}}, stmA, {{}}, {{}}, {{}}, {{}}, {{}}, null);
  globalThis.__nextValidationResult = async () => ({{ success: true, cookies: {{ passToken: "new" }} }});
  const tokA = await stmA.refreshServiceToken("micloud");
  assert.equal(tokA, "tok-micloud");
  assert.equal(callsA, 2);
  assert.equal(globalThis.__windowCalls.length, 1);
  assert.deepEqual(globalThis.__cookieUpdates, [{{ passToken: "new" }}]);

  // 3. Case B: concurrent calls share a single ValidationWindow
  globalThis.__windowCalls = [];
  globalThis.__cookieUpdates = [];
  let callsB = 0;
  const stmB = new FakeSTM(async (sid) => {{
    callsB++;
    if (callsB <= 2) throw new _ne("need 2fa", "https://account.xiaomi.com/pass/authStart?b=1");
    return "tok-" + sid;
  }});
  new qhn({{}}, stmB, {{}}, {{}}, {{}}, {{}}, {{}}, null);
  globalThis.__nextValidationResult = () => new Promise(res => setTimeout(() => res({{ success: true, cookies: {{}} }}), 30));
  const [tb1, tb2] = await Promise.all([stmB.refreshServiceToken("micloud"), stmB.refreshServiceToken("miclaw")]);
  assert.equal(tb1, "tok-micloud");
  assert.equal(tb2, "tok-miclaw");
  assert.equal(globalThis.__windowCalls.length, 1);

  // 4. Case C: cancel triggers exponential backoff & deduped error logging
  globalThis.__windowCalls = [];
  let errLogs = 0;
  const origWarn = console.warn;
  console.warn = (...args) => {{ if (String(args[0]).includes("Secondary validation")) errLogs++; }};
  let callsC = 0;
  const stmC = new FakeSTM(async () => {{
    callsC++;
    throw new _ne("need 2fa", "https://account.xiaomi.com/pass/authStart?c=1");
  }});
  new qhn({{}}, stmC, {{}}, {{}}, {{}}, {{}}, {{}}, null);
  globalThis.__nextValidationResult = async () => ({{ success: false }});
  await assert.rejects(() => stmC.refreshServiceToken("micloud"), /need 2fa|Secondary validation/);
  await assert.rejects(() => stmC.refreshServiceToken("micloud"), /Secondary validation/);
  await assert.rejects(() => stmC.refreshServiceToken("micloud"), /Secondary validation/);
  console.warn = origWarn;
  assert.equal(callsC, 1, "must not re-hit server during cooldown");
  assert.equal(globalThis.__windowCalls.length, 1, "must not pop repeated validation windows");
  assert.equal(errLogs, 1, "must dedupe warnings during cooldown");

  // 5. Case D: passportapi still propagates without opening ValidationWindow here
  globalThis.__windowCalls = [];
  const stmD = new FakeSTM(async () => {{
    throw new _ne("need 2fa", "https://account.xiaomi.com/pass/authStart?p=1");
  }});
  new qhn({{}}, stmD, {{}}, {{}}, {{}}, {{}}, {{}}, null);
  await assert.rejects(() => stmD.refreshServiceToken("passportapi"), (e) => e.name === "SecondaryValidationError");
  assert.equal(globalThis.__windowCalls.length, 0);
  // A successful window can still be followed by the same server challenge.
  let attempts = 0;
  const repeating = new FakeSTM(async () => {{
    attempts++;
    throw new _ne("still challenged", "https://account.xiaomi.com/pass/authStart?again");
  }});
  new qhn(repeating.account, repeating);
  globalThis.__nextValidationResult = async () => ({{ success: true, cookies: {{}} }});
  await assert.rejects(repeating.refreshServiceToken("micloud"), /still challenged/);
  await assert.rejects(repeating.refreshServiceToken("micloud"), /cooldown/);
  assert.equal(attempts, 2);
  assert.equal(globalThis.__windowCalls.length, 1);

  // Never apply a completed window's cookies to another logged-in account.
  globalThis.__cookieUpdates = [];
  let current = "u1";
  const switching = new FakeSTM(async () => {{
    throw new _ne("challenge", "https://account.xiaomi.com/pass/authStart?switch");
  }});
  switching.account.getAccount = () => ({{ userId: current }});
  new qhn(switching.account, switching);
  globalThis.__nextValidationResult = async () => {{
    current = "u2";
    return {{ success: true, cookies: {{ userId: "u1", passToken: "old" }} }};
  }};
  await assert.rejects(switching.refreshServiceToken("micloud"));
  assert.deepEqual(globalThis.__cookieUpdates, []);
  // Challenge links are opened with a login session, so only allow the account origin.
  globalThis.__windowCalls = [];
  for (const url of ["http://account.xiaomi.com/", "https://account.xiaomi.com.invalid/", "file:///tmp/a"]) {{
    const unsafe = new FakeSTM(async () => {{ throw new _ne("bad origin", url); }});
    new qhn(unsafe.account, unsafe);
    await assert.rejects(unsafe.refreshServiceToken("micloud"));
  }}
  assert.deepEqual(globalThis.__windowCalls, []);
  console.log("SSO_OK");
}})();
"""
        proc = subprocess.run(["node", "-e", script], capture_output=True, text=True, check=False)
        self.assertEqual(proc.returncode, 0, proc.stdout + proc.stderr)
        self.assertIn("SSO_OK", proc.stdout)

    def test_continuity_ipc_handshake_wait_and_retry_in_node(self):
        self.assertTrue(
            hasattr(patch, "CONTINUITY_IPC_PATCHES"),
            "tools/patch-linux-tray.py must define CONTINUITY_IPC_PATCHES",
        )
        patched_req = patch.apply_patches(CONTINUITY_IPC_ANCHOR, patch.CONTINUITY_IPC_PATCHES)

        script = f"""
const assert = require("node:assert/strict");
const es = "continuity-runtime";
function D() {{}}
function makeHarness(server) {{
  const t = () => ({{ getService: () => ({{ getServer: () => server }}) }});
  return {{ {patched_req} }};
}}
function makeServer(initialConnected, callImpl) {{
  const listeners = new Set();
  return {{
    connected: initialConnected,
    listeners,
    hasConnection(id) {{ return id === es && this.connected; }},
    onClientConnection(cb) {{ this.listeners.add(cb); }},
    offClientConnection(cb) {{ this.listeners.delete(cb); }},
    trigger(id, up) {{ this.connected = up; for (const cb of [...this.listeners]) cb(id, up); }},
    async call(method, params, opts) {{ return await callImpl(this, method, params, opts); }},
  }};
}}

(async () => {{
  // Case A: waits for handshake event then succeeds & removes listener
  const srvA = makeServer(false, async (s, method, params, opts) => {{
    assert.equal(opts.clientId, es);
    return {{ ok: true, method, params }};
  }});
  const hA = makeHarness(srvA);
  setTimeout(() => srvA.trigger(es, true), 40);
  const resA = await hA.request("continuity.setMitalkId", {{ mitalkId: "abc" }});
  assert.equal(resA.ok, true);
  assert.equal(srvA.listeners.size, 0);

  // Case B: already connected calls immediately
  let callsB = 0;
  const srvB = makeServer(true, async () => ({{ ok: ++callsB }}));
  const hB = makeHarness(srvB);
  const resB = await hB.request("continuity.ping", {{}});
  assert.equal(resB.ok, 1);
  assert.equal(srvB.listeners.size, 0);

  // Case C: transient disconnect triggers wait + single retry
  let callsC = 0;
  const srvC = makeServer(true, async (s) => {{
    callsC++;
    if (callsC === 1) {{
      s.connected = false;
      setTimeout(() => s.trigger(es, true), 30);
      throw new Error("RPC call continuity.setMitalkId failed: client continuity-runtime disconnected");
    }}
    return {{ ok: true, retried: true }};
  }});
  const hC = makeHarness(srvC);
  const resC = await hC.request("continuity.setMitalkId", {{ mitalkId: "xyz" }});
  assert.equal(resC.retried, true);
  assert.equal(callsC, 2);
  assert.equal(srvC.listeners.size, 0);

  // Case D: timeout cleans up listener and rejects cleanly
  process.env.MICLAW_CONTINUITY_WAIT_MS = "80";
  const srvD = makeServer(false, async () => ({{ ok: true }}));
  const hD = makeHarness(srvD);
  await assert.rejects(() => hD.request("continuity.setMitalkId", {{ mitalkId: "nope" }}), /disconnected|not complete|timed out/i);
  assert.equal(srvD.listeners.size, 0);
  // A lost response must not re-run an operation that may already have executed.
  for (const [method, client] of [["interconnect.sendFiles", es], ["continuity.setMitalkId", "another-client"]]) {{
    let calls = 0;
    const server = makeServer(true, async () => {{
      calls++;
      throw new Error("client " + client + " disconnected");
    }});
    await assert.rejects(makeHarness(server).request(method, {{}}), /disconnected/);
    assert.equal(calls, 1);
  }}
  console.log("IPC_OK");
}})();
"""
        proc = subprocess.run(["node", "-e", script], capture_output=True, text=True, check=False)
        self.assertEqual(proc.returncode, 0, proc.stdout + proc.stderr)
        self.assertIn("IPC_OK", proc.stdout)


if __name__ == "__main__":
    unittest.main()
