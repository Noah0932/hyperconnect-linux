#!/usr/bin/env python3
"""Patch the supported HyperConnect app.asar with the complete v2 Linux tray & window fixes.

Supports:
  - Unpatched upstream HyperConnect app.asar (applies v2 patches to main.js & quickLock.js)
  - v1-patched app.asar containing `/* hyperconnect-linux-tray-v1 */` (upgrades cleanly to v2)
  - Older v2-patched app.asar without the notification lifecycle fixes (upgrades cleanly)
  - Already fully patched app.asar (idempotent no-op)

Fail closed if an unsupported Electron bundle is supplied. No npm packages are required.
"""
import argparse
import hashlib
import json
import os
from pathlib import Path
import struct
import tempfile

V1_MARKER = "/* hyperconnect-linux-tray-v1 */"

V1_MAIN_PATCHES = [
    (
        'function mdn(e){return{label:kp(cdn(e))}}',
        'function mdn(e){return{label:kp(cdn(e)),enabled:process.platform!=="linux"}}',
    ),
    (
        'function Nrr(e,t,r,i,n={}){return idn.buildFromTemplate(fdn(e,t,r,i,n))}',
        'function Nrr(e,t,r,i,n={}){let a=fdn(e,t,r,i,n);'
        'if((n.platform??process.platform)==="linux"){'
        'a=a.map(v=>typeof v.label==="string"?{...v,label:v.label.replace(/\\u2007/g,"")}:v);'
        'a=a.filter((v,j)=>v.type!=="separator"||(j>0&&j<a.length-1&&a[j-1].type!=="separator"))}'
        'return idn.buildFromTemplate(a)}',
    ),
    (
        ':(tw=Q1,Cu.on("click",tw)),Cu}function Edn',
        ':s==="linux"?(' + V1_MARKER +
        'J1.setDesktopName?.("hyperconnect-ai.desktop"),Cu.setContextMenu(ew),'
        'tw=()=>{let h=e();if(!h||h.isDestroyed())return;'
        'if(h.isVisible()&&!h.isMinimized()&&h.isFocused())h.hide();else wv(h)},'
        'Cu.on("click",tw)):(tw=Q1,Cu.on("click",tw)),Cu}function Edn',
    ),
    (
        'Cu&&(rw=n,Cu.setToolTip(krr(t,rw)),ew=Nrr(e,t,r,i,rw))',
        'Cu&&(rw=n,(rw.platform??process.platform)!=="linux"&&Cu.setToolTip(krr(t,rw)),'
        'ew=Nrr(e,t,r,i,rw),(rw.platform??process.platform)==="linux"&&Cu?.setContextMenu(ew))',
    ),
]

V2_MAIN_PATCHES = [
    (
        'var gXt=0;function wv(e){return!e||e.isDestroyed()?null:(e.isMinimized()&&e.restore(),e.isVisible()||e.show(),e.isFocused()||e.focus(),e)}function JY(e){if(!e||e.isDestroyed())return null;',
        'var gXt=0;function wv(e){if(!e||e.isDestroyed())return null;let t=e.isVisible();if(e.isMinimized()&&e.restore(),e.isVisible()||e.show(),process.platform==="linux"){try{typeof e.moveTop=="function"&&e.moveTop()}catch{}if(!process.env.WAYLAND_DISPLAY)try{e.setAlwaysOnTop(!0),e.focus(),e.setAlwaysOnTop(!1)}catch{}return e.isFocused()||e.focus(),t&&process.env.WAYLAND_DISPLAY&&!e.isFocused()&&setTimeout(()=>{!e||e.isDestroyed()||!e.isVisible()||!e.isMinimized()&&e.isFocused()||(e.hide(),setImmediate(()=>{!e||e.isDestroyed()||(e.isMinimized()&&e.restore(),e.show(),e.focus())}))},90),e}return e.isFocused()||e.focus(),e}function JY(e){if(!e||e.isDestroyed())return null;',
    ),
    (
        'r}forwardCurrentDeviceList(){let e=this.options.getMainWindow();if(e&&!e.isDestroyed())try{',
        'r}forwardCurrentDeviceList(){__miclawScheduleLinuxTraySync();let e=this.options.getMainWindow();if(e&&!e.isDestroyed())try{',
    ),
    (
        '}forwardCachedDeviceSnapshot(e=this.getCachedDeviceSnapshot()){for(let t of this.getEventWindows())this.sendInterconnectEvent(t,Et.CACHED_DEVICE_SNAPSHOT_CHANGED,',
        '}forwardCachedDeviceSnapshot(e=this.getCachedDeviceSnapshot()){__miclawScheduleLinuxTraySync();for(let t of this.getEventWindows())this.sendInterconnectEvent(t,Et.CACHED_DEVICE_SNAPSHOT_CHANGED,',
    ),
    (
        'applyUiSuppression:u=>{e.uiConflictGate.setSuppressed(u),u&&(e.transferWindow.peek()?.close(),e.windowsFileTransferBridge.flushPendingWindowsFileTransferPaths(),',
        'applyUiSuppression:u=>{e.uiConflictGate.setSuppressed(u),__miclawScheduleLinuxTraySync(),u&&(e.transferWindow.peek()?.close(),e.windowsFileTransferBridge.flushPendingWindowsFileTransferPaths(),',
    ),
    (
        'Irr=24,brr="\\u2007",sdn=6;function N2e(e){let t=J1.isPackaged?zN.join(process.resourcesPath,',
        'Irr=24,brr="\\u2007",sdn=6,__miclawLinuxTraySyncFn=null,__miclawLinuxTraySig="",__miclawLinuxTrayTip="",__miclawLinuxTrayTimer=null,__miclawLinuxThemeListener=null,__miclawLinuxTrayBlurMap=new WeakMap,__miclawLinuxTrackedWins=new WeakSet;function __miclawTrackWinBlur(e){!e||e.isDestroyed()||__miclawLinuxTrackedWins.has(e)||(__miclawLinuxTrackedWins.add(e),e.on("blur",()=>{__miclawLinuxTrayBlurMap.set(e,Date.now())}))}function __miclawComputeLinuxTraySig(e,t,r){let i=!!(!t||t.isUiSuppressed?.()),n="";if(!i)try{n=t.getDevices().filter(s=>s.online).map(s=>`${s.id}:${cdn(s)}:${s.type}:${!!s.capabilities?.sharedDesktop}:${!!s.adbReady}`).join("|")}catch{}return`${Rrr(e)}::${r.flavor??"generic"}::${!!r.hideNewChat}::${!!udn()}::${i}::${n}`}function __miclawScheduleLinuxTraySync(e=100){!Cu||!__miclawLinuxTraySyncFn||(__miclawLinuxTrayTimer&&clearTimeout(__miclawLinuxTrayTimer),__miclawLinuxTrayTimer=setTimeout(()=>{__miclawLinuxTrayTimer=null,__miclawLinuxTraySyncFn?.(!1)},e),__miclawLinuxTrayTimer.unref?.())}function N2e(e){let t=J1.isPackaged?zN.join(process.resourcesPath,',
    ),
    (
        'if(t.flavor==="xiaomi-notebook")return O2e(e).superXiaoAi;let r=t.platform??process.platform,i=r==="darwin"||r==="win32"?Rrr(e):"zh";return Eh(t.flavor??"generic",i)}',
        'if(t.flavor==="xiaomi-notebook")return O2e(e).superXiaoAi;let r=t.platform??process.platform,i=r==="darwin"||r==="win32"||r==="linux"?Rrr(e):"zh";return Eh(t.flavor??"generic",i)}',
    ),
    (
        'for(let r of e)t+=/[\\u2E80-\\u9FFF\\uF900-\\uFAFF\\uFF00-\\uFFEF]/u.test(r)?2:1;return t}function kp(e){let t=Math.max(0,Drr-x2e(e));return`${e}${brr.repeat(t)}`}function L2e(e,t){let r=x2e(e),i=x2e(t),n=Math.max(sdn,Drr-r-i);return`${e}${brr.repeat(n)}${t}',
        'for(let r of e)t+=/[\\u2E80-\\u9FFF\\uF900-\\uFAFF\\uFF00-\\uFFEF]/u.test(r)?2:1;return t}function kp(e,t=rw.platform??process.platform){if(t==="linux")return e;let r=Math.max(0,Drr-x2e(e));return`${e}${brr.repeat(r)}`}function L2e(e,t,r=rw.platform??process.platform){if(r==="linux")return`${e}  ${t}`;let i=x2e(e),n=x2e(t),s=Math.max(sdn,Drr-i-n);return`${e}${brr.repeat(s)}${t}',
    ),
    (
        't){let r=e();return r&&!r.isDestroyed()?WQ.showOpenDialog(r,t):WQ.showOpenDialog(t)}function mdn(e){return{label:kp(cdn(e))}}function gdn(e,t,r,i,n){let s=e.capabilities,a=[];if(i==="darwin"&&e.type==="phone"&&s.hotspot){let o=r.getHotspotPhase(e.id);o==="active"?a.push({label:L2e(t.hotspot,t.hotspotEnabled),icon:n("hotspotActive"),click:()=>Z1(t.disconnectHotspot,t.formatActionFailed(t.disconnectHotspot),()=>r.disconnectHotspot())}):o==="connecting"||o==="linking"?a.push({label:L2e(t.hotspot,t.hotspotBusy),icon:n("hotspot"),click:()=>{}}):o==="disconnecting"?a.push({label:L2e(t.hotspot,t.hotspotBusy),icon:n("hotspotActive"),click:()=>{}}):a.push({label:kp(t.hotspot),icon:n("hotspot"),click:()=>Z1(t.hotspot,t.formatActionFailed(t.hotspot),()=>r.requestHotspot(e.id))})}return(i==="darwin"||i==="win32")&&e.type==="phone"&&s.sharedDesktop&&a.push({label:kp(t.sharedDesktop),icon:n("sharedDesktop"),click:()=>Z1(t.sharedDesktop,t.formatActionFailed(t.sharedDesktop),()=>r.openSharedDesktop(e.id))}),i==="darwin"&&e.type==="pad"&&s.padExtension&&a.push({label:kp(t.screenExtension),icon:n("screenExtension"),click:()=>Z1(t.screenExtension,',
        't){let r=e();return r&&!r.isDestroyed()&&r.isVisible()?WQ.showOpenDialog(r,t):WQ.showOpenDialog(t)}function mdn(e,t=rw.platform??process.platform){return t==="linux"?{label:cdn(e),enabled:!1}:{label:kp(cdn(e),t)}}function gdn(e,t,r,i,n,o){let s=e.capabilities,a=[];if(i==="darwin"&&e.type==="phone"&&s.hotspot){let u=r.getHotspotPhase(e.id);u==="active"?a.push({label:L2e(t.hotspot,t.hotspotEnabled,i),icon:n("hotspotActive"),click:()=>Z1(t.disconnectHotspot,t.formatActionFailed(t.disconnectHotspot),()=>r.disconnectHotspot())}):u==="connecting"||u==="linking"?a.push({label:L2e(t.hotspot,t.hotspotBusy,i),icon:n("hotspot"),click:()=>{}}):u==="disconnecting"?a.push({label:L2e(t.hotspot,t.hotspotBusy,i),icon:n("hotspotActive"),click:()=>{}}):a.push({label:kp(t.hotspot,i),icon:n("hotspot"),click:()=>Z1(t.hotspot,t.formatActionFailed(t.hotspot),()=>r.requestHotspot(e.id))})}return(i==="darwin"||i==="win32"||i==="linux")&&e.type==="phone"&&s.sharedDesktop&&a.push({label:kp(t.sharedDesktop,i),icon:n("sharedDesktop"),click:()=>Z1(t.sharedDesktop,t.formatActionFailed(t.sharedDesktop),()=>(i==="linux"&&e.adbReady===!1&&wv(o?.()),r.openSharedDesktop(e.id)))}),i==="darwin"&&e.type==="pad"&&s.padExtension&&a.push({label:kp(t.screenExtension,i),icon:n("screenExtension"),click:()=>Z1(t.screenExtension,',
    ),
    (
        'function Mrr(e,t,r){if(!t||t.isUiSuppressed?.())return[];let i=[],',
        'function Mrr(e,t,r,o){if(!t||t.isUiSuppressed?.())return[];let i=[],',
    ),
    (
        't,r.platform,r.iconResolver);a.length!==0&&(i.length>0&&i.push({type:"separator"}),i.push(mdn(s),...a))}return i}function Prr(e,t,r){return{label:kp(e.newChat),click:()=>{if(r){r();return}let i=wv(t());i&&i.webContents.send("app:newTask")}}}',
        't,r.platform,r.iconResolver,o);a.length!==0&&(i.length>0&&i.push({type:"separator"}),i.push(mdn(s,r.platform),...a))}return i}function Prr(e,t,r,i=rw.platform??process.platform){return{label:kp(e.newChat,i),click:()=>{if(r){r();return}let n=wv(t());n&&n.webContents.send("app:newTask")}}}',
    ),
    (
        '$2e(s.quit,r)];if(a.platform==="darwin"&&o){let c=Mrr(s,o,a);if(c.length>0){let d=[...c];return a.hideNewChat||d.unshift(Prr(s,e,n.onNewChat)),d.push({type:"separator"},{label:kp(s.sendFile),click:()=>Z1(s.sendFile,s.formatActionFailed(s.sendFile),',
        '$2e(s.quit,r)];if(a.platform==="linux"){let c=[{label:kp(s.showMainWindow,a.platform),click:()=>{wv(e())}}];a.hideNewChat||c.push({type:"separator"},Prr(s,e,n.onNewChat,a.platform));let d=Mrr(s,o,a,e);return d.length>0&&c.push({type:"separator"},...d),o&&c.push({type:"separator"},{label:kp(s.sendFile,a.platform),click:()=>Z1(s.sendFile,s.formatActionFailed(s.sendFile),()=>Brr(e,o,a.platform))}),c.push({type:"separator"},{label:kp(s.settings,a.platform),click:()=>{let h=wv(e());h&&h.webContents.send("app:openSettings")}},{type:"separator"},$2e(kp(s.quit,a.platform),r)),c}if(a.platform==="darwin"&&o){let c=Mrr(s,o,a,e);if(c.length>0){let d=[...c];return a.hideNewChat||d.unshift(Prr(s,e,n.onNewChat,a.platform)),d.push({type:"separator"},{label:kp(s.sendFile,a.platform),click:()=>Z1(s.sendFile,s.formatActionFailed(s.sendFile),',
    ),
    (
        ',{type:"separator"},{label:kp(s.settings),click:()=>{let h=wv(e());h&&h.webContents.send("app:openSettings")}},',
        ',{type:"separator"},{label:kp(s.settings,a.platform),click:()=>{let h=wv(e());h&&h.webContents.send("app:openSettings")}},',
    ),
    (
        '},{type:"separator"},$2e(kp(s.quit),r),{type:"separator"}),d}',
        '},{type:"separator"},$2e(kp(s.quit,a.platform),r),{type:"separator"}),d}',
    ),
    (
        'a.hideNewChat||u.push(Prr(s,e,n.onNewChat));let l=Mrr(s,o,a);return l.length>0&&u.push({type:"separator"}',
        'a.hideNewChat||u.push(Prr(s,e,n.onNewChat,a.platform));let l=Mrr(s,o,a,e);return l.length>0&&u.push({type:"separator"}',
    ),
    (
        'o&&u.push({type:"separator"},{label:kp(s.sendFile),click:()=>Z1(s.sendFile,s.formatActionFailed(s.sendFile),()=>Brr(e,o,',
        'o&&u.push({type:"separator"},{label:kp(s.sendFile,a.platform),click:()=>Z1(s.sendFile,s.formatActionFailed(s.sendFile),()=>Brr(e,o,',
    ),
    (
        ',{label:kp(s.settings),click:()=>{let c=wv(e());',
        ',{label:kp(s.settings,a.platform),click:()=>{let c=wv(e());',
    ),
    (
        '},{type:"separator"},$2e(kp(s.quit),r),{type:"separator"}),u}',
        '},{type:"separator"},$2e(kp(s.quit,a.platform),r),{type:"separator"}),u}',
    ),
    (
        'a=odn(n),o=P2e.createFromPath(a);s==="darwin"&&(o.setTemplateImage(!0),o.getSize().height>18&&(o=o.resize({height:18}),o.setTemplateImage(!0))),Cu=new rdn(o),Cu.setToolTip(krr(t,n));',
        'a=odn(n),o=P2e.createFromPath(a);if(s==="darwin"&&(o.setTemplateImage(!0),o.getSize().height>18&&(o=o.resize({height:18}),o.setTemplateImage(!0))),Cu=new rdn(o),rw=n,s==="linux"){__miclawTrackWinBlur(e());let l=(c=!1)=>{if(!Cu)return;__miclawTrackWinBlur(e());let d=__miclawComputeLinuxTraySig(t,i,rw);(!c&&d===__miclawLinuxTraySig)||(__miclawLinuxTraySig=d,ew=Nrr(e,t,r,i,rw),Cu.setContextMenu(ew));let h=krr(t,rw);h!==__miclawLinuxTrayTip&&(__miclawLinuxTrayTip=h,Cu.setToolTip(h))};return __miclawLinuxTraySyncFn=l,l(!0),__miclawLinuxThemeListener=()=>__miclawScheduleLinuxTraySync(80),ndn.on("updated",__miclawLinuxThemeListener),tw=()=>{let c=e();if(!c||c.isDestroyed())return;if(__miclawTrackWinBlur(c),rw.flavor==="xiaomi-notebook"){JY(c);return}if(c.isVisible()&&!c.isMinimized()&&(c.isFocused()||Date.now()-(__miclawLinuxTrayBlurMap.get(c)??0)<250)){_J(c);return}wv(c)},Cu.on("click",tw),__miclawScheduleLinuxTraySync(1500),Cu}Cu.setToolTip(krr(t,n));',
    ),
    (
        'rw),ew);return rw=n,ew=u(),Q1=()=>{ew=u(),',
        'rw),ew);return ew=u(),Q1=()=>{ew=u(),',
    ),
    (
        '}){Cu&&(rw=n,Cu.setToolTip(krr(t,rw)),ew=Nrr(e,t,r,i,rw))}function Fdn(){Cu&&(tw&&Cu.removeListener("click",tw),',
        '}){if(!Cu)return;rw=n;let s=rw.platform??process.platform;if(s==="linux"){__miclawLinuxTraySyncFn=(a=!1)=>{if(!Cu)return;__miclawTrackWinBlur(e());let o=__miclawComputeLinuxTraySig(t,i,rw);(!a&&o===__miclawLinuxTraySig)||(__miclawLinuxTraySig=o,ew=Nrr(e,t,r,i,rw),Cu.setContextMenu(ew));let u=krr(t,rw);u!==__miclawLinuxTrayTip&&(__miclawLinuxTrayTip=u,Cu.setToolTip(u))},__miclawLinuxTraySyncFn(!0);return}Cu.setToolTip(krr(t,rw)),ew=Nrr(e,t,r,i,rw)}function Fdn(){__miclawLinuxTrayTimer&&(clearTimeout(__miclawLinuxTrayTimer),__miclawLinuxTrayTimer=null),__miclawLinuxThemeListener&&(ndn.removeListener("updated",__miclawLinuxThemeListener),__miclawLinuxThemeListener=null),__miclawLinuxTraySyncFn=null,__miclawLinuxTraySig="",__miclawLinuxTrayTip="",Cu&&(tw&&Cu.removeListener("click",tw),',
    ),
    (
        'return e==="1"||e==="true"}function Ccr(e){if(e.isMinimized()&&e.restore(),c2n()){e.isVisible()||e.showInactive();return}e.isVisible()||e.show(),e.isFocused()||e.focus()}function URe(){!ur||ur.isDestroyed()||Ccr(ur)}',
        'return e==="1"||e==="true"}function Ccr(e){if(c2n()){e.isMinimized()&&e.restore(),e.isVisible()||e.showInactive();return}wv(e)}function URe(){!ur||ur.isDestroyed()||Ccr(ur)}',
    ),
]

NOTIFICATION_MAIN_PATCHES = [
    (
        'updateHeight(e,t){let r=this.records.get(e);if(!r||r.window.isDestroyed())return;let i=Math.max(48,Math.min(640,Math.ceil(t)));',
        'updateHeight(e,t){let r=this.records.get(e);if(!r||r.window.isDestroyed())return;this.clearPresentationTimeout(r);let i=Math.max(48,Math.min(640,Math.ceil(t)));',
    ),
    (
        'render(e){e.window.isDestroyed()||(e.window.setSize(this.cardWidth(e.input),e.height,!1),e.window.webContents.send(S0.RENDER,{id:e.id,input:e.input}))}',
        'render(e){e.window.isDestroyed()||(e.contentSent=!0,e.window.setSize(this.cardWidth(e.input),e.height,!1),e.window.webContents.send(S0.RENDER,{id:e.id,input:e.input}))}',
    ),
    (
        'clearPresentationTimeout(e){e.presentationTimeout&&(clearTimeout(e.presentationTimeout),e.presentationTimeout=null)}',
        'clearPresentationTimeout(e){e.presentationTimeout&&(clearTimeout(e.presentationTimeout),e.presentationTimeout=null),e.presentationCleanup&&(clearTimeout(e.presentationCleanup),e.presentationCleanup=null)}',
    ),
    (
        'e.presentationTimeout=setTimeout(()=>{let t=this.records.get(e.id);!t||t.presented||(console.error("[AdaptiveNotificationHost] renderer was not ready to present within 5000ms",{id:t.id,webContentsId:t.window.webContents.id}),this.closeRecord(t,"renderer-presentation-timeout"))},Lqi)',
        'e.presentationTimeout=setTimeout(()=>{let t=this.records.get(e.id);if(!t||t.presented)return;let i=t.window.webContents.id;t.contentSent?(console.warn("[AdaptiveNotificationHost] renderer not ready; forcing present",{id:t.id,webContentsId:i}),this.presentRecord(t)):console.warn("[AdaptiveNotificationHost] window load pending; waiting before present",{id:t.id,webContentsId:i}),t.presentationCleanup||(t.presentationCleanup=setTimeout(()=>{let r=this.records.get(t.id);r&&r===t&&(console.error("[AdaptiveNotificationHost] renderer never became ready; closing notification",{id:r.id,webContentsId:r.window.isDestroyed()?null:r.window.webContents.id}),this.closeRecord(r,"renderer-never-ready"))},3e4))},Lqi)',
    ),
]

MAIN_PATCHES = V2_MAIN_PATCHES + NOTIFICATION_MAIN_PATCHES

QUICKLOCK_PATCHES = [
    (
        'Ur(),Rt(),process.platform==="linux"&&(c.commandLine.appendSwitch("no-sandbox"),c.commandLine.appendSwitch("no-zygote"),c.commandLine.appendSwitch("disable-dev-shm-usage")),',
        'Ur(),Rt(),process.platform==="linux"&&(typeof c.setDesktopName=="function"&&c.setDesktopName("hyperconnect-ai.desktop"),c.commandLine.appendSwitch("no-sandbox"),c.commandLine.appendSwitch("no-zygote"),c.commandLine.appendSwitch("disable-dev-shm-usage")),',
    ),
]


def replace_once(source, old, new):
    if source.count(old) != 1:
        raise ValueError("Unsupported Electron bundle: expected one occurrence of " + old[:100])
    return source.replace(old, new, 1)


def apply_patches(source, patches, is_already_patched=None):
    if is_already_patched is None:
        is_already_patched = all(source.count(new) == 1 for _, new in patches)
    if is_already_patched:
        return source
    for old, new in patches:
        source = replace_once(source, old, new)
    return source


def patch_main(source):
    if V1_MARKER in source:
        if source.count(V1_MARKER) != 1:
            raise ValueError("Incomplete v1 tray patch")
        for v1_old, v1_new in reversed(V1_MAIN_PATCHES):
            source = replace_once(source, v1_new, v1_old)
    v2_done = all(source.count(new) == 1 for _, new in V2_MAIN_PATCHES)
    notification_done = all(source.count(new) == 1 for _, new in NOTIFICATION_MAIN_PATCHES)
    if v2_done and notification_done:
        return source
    if v2_done:
        return apply_patches(source, NOTIFICATION_MAIN_PATCHES, is_already_patched=False)
    if notification_done:
        raise ValueError("Unsupported Electron bundle: notification patch present without complete v2 tray patches")
    return apply_patches(source, MAIN_PATCHES, is_already_patched=False)


def patch_quicklock(source):
    return apply_patches(source, QUICKLOCK_PATCHES)


def integrity(data, block_size):
    digest = lambda b: hashlib.sha256(b).hexdigest()
    return {
        "algorithm": "SHA256",
        "hash": digest(data),
        "blockSize": block_size,
        "blocks": [digest(data[i:i + block_size]) for i in range(0, len(data), block_size)],
    }


def replace_packed_entry(header, body, entry, label, patch_fn):
    if "offset" not in entry or entry.get("unpacked"):
        raise ValueError(f"Expected packed {label}")
    offset, size = int(entry["offset"]), entry["size"]
    before = body[offset:offset + size]
    if len(before) != size:
        raise ValueError(f"Truncated {label}")
    old_integrity = entry.get("integrity")
    if old_integrity and hashlib.sha256(before).hexdigest() != old_integrity["hash"]:
        raise ValueError(f"{label} integrity mismatch")
    after = patch_fn(before.decode("utf-8")).encode("utf-8")
    if after == before:
        return body, False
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
    return body[:offset] + after + body[offset + size:], True


def patch_asar(path):
    original = path.read_bytes()
    if len(original) < 16:
        raise ValueError("Invalid ASAR header")
    size_pickle, header_size, payload_size, json_size = struct.unpack_from("<IIII", original)
    if size_pickle != 4 or header_size < 8 or payload_size + 4 != header_size or 16 + json_size > 8 + header_size:
        raise ValueError("Invalid ASAR header")
    header = json.loads(original[16:16 + json_size])
    body = original[8 + header_size:]
    dist_electron = header["files"]["dist-electron"]["files"]

    body, main_changed = replace_packed_entry(
        header, body, dist_electron["main.js"], "dist-electron/main.js", patch_main
    )
    body, quicklock_changed = replace_packed_entry(
        header, body, dist_electron["quickLock.js"], "dist-electron/quickLock.js", patch_quicklock
    )
    if not (main_changed or quicklock_changed):
        return False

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
            out.write(body)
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
