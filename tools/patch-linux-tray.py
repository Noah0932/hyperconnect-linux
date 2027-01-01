#!/usr/bin/env python3
"""Patch the supported HyperConnect app.asar with the complete v2 Linux tray, window, Mi Share notification, SSO validation, and continuity IPC fixes.

Supports:
  - Unpatched upstream HyperConnect app.asar (applies v2 tray, SSO secondary validation, and continuity IPC patches)
  - v1-patched app.asar containing `/* hyperconnect-linux-tray-v1 */` (upgrades cleanly)
  - v2-tray-only patched app.asar (upgrades cleanly with SSO secondary validation and continuity IPC patches)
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

MAIN_PATCHES = [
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

QUICKLOCK_PATCHES = [
    (
        'Ur(),Rt(),process.platform==="linux"&&(c.commandLine.appendSwitch("no-sandbox"),c.commandLine.appendSwitch("no-zygote"),c.commandLine.appendSwitch("disable-dev-shm-usage")),',
        'Ur(),Rt(),process.platform==="linux"&&(typeof c.setDesktopName=="function"&&c.setDesktopName("hyperconnect-ai.desktop"),c.commandLine.appendSwitch("no-sandbox"),c.commandLine.appendSwitch("no-zygote"),c.commandLine.appendSwitch("disable-dev-shm-usage")),',
    ),
]

PREVIOUS_SSO_PATCHES = [
    (
        'if(i.bSecondValidation&&i.notificationUrl)throw console.error("[SSO:ServiceTokenManager] \\u2717 Second validation required:",i.notificationUrl),new Error(`Second validation required: ${i.notificationUrl}`);',
        'if(i.bSecondValidation&&i.notificationUrl)throw console.warn("[SSO:ServiceTokenManager] Secondary validation required"),new _ne("Secondary validation required",i.notificationUrl);',
    ),
    (
        'async refreshServiceToken(e){let t=this.account.getAccount()?.userId;if(!t)throw new Error("No account loaded");this.assertRefreshAllowed(t,e);let r=this.getRefreshKey(t,e),i=this.inFlightRefresh.get(r);if(i)return console.log(`[SSO:ServiceTokenManager] Dedup: reusing in-flight refresh for sid "${e}"`),i;let n=this.doRefreshServiceToken(e,t);this.inFlightRefresh.set(r,n);try{return await n}finally{this.inFlightRefresh.get(r)===n&&this.inFlightRefresh.delete(r)}}',
        'async refreshServiceToken(e){let t=this.account.getAccount()?.userId;if(!t)throw new Error("No account loaded");this.assertRefreshAllowed(t,e);let r=this.getRefreshKey(t,e),s=this.__miclawSecValBackoff||(this.__miclawSecValBackoff=new Map),b=s.get(r),now=Date.now();if(b&&now<b.nextRetryAt)throw new _ne("Secondary validation cooldown",b.url);let i=this.inFlightRefresh.get(r);if(i)return console.log(`[SSO:ServiceTokenManager] Dedup: reusing in-flight refresh for sid "${e}"`),i;let n=(async()=>{try{let tok=await this.doRefreshServiceToken(e,t);return s.delete(r),tok}catch(err){if(err?.name==="SecondaryValidationError"&&err.notificationUrl&&e!=="passportapi"&&typeof this.__miclawSecondaryValidator=="function"){let ok=!1;try{this.__miclawSecValPromise||(this.__miclawSecValPromise=Promise.resolve().then(()=>this.__miclawSecondaryValidator(e,err.notificationUrl)).finally(()=>{this.__miclawSecValPromise=null})),ok=await this.__miclawSecValPromise}catch{ok=!1}if(ok){s.delete(r);let tok=await this.doRefreshServiceToken(e,t);return s.delete(r),tok}let prev=s.get(r),fails=(prev?.fails??0)+1,delay=[6e4,3e5,9e5,18e5][Math.min(fails-1,3)];s.set(r,{nextRetryAt:Date.now()+delay,fails,url:err.notificationUrl});console.warn(`[SSO:ServiceTokenManager] Secondary validation cancelled or failed for sid "${e}", backing off ${Math.round(delay/1e3)}s`)}throw err}})();this.inFlightRefresh.set(r,n);try{return await n}finally{this.inFlightRefresh.get(r)===n&&this.inFlightRefresh.delete(r)}}',
    ),
    (
        'qhn=class{constructor(e,t,r,i,n,s,a,o){this.account=e,this.serviceTokenManager=t,this.userInfoService=r,this.businessSIDManager=i,this.httpClient=n,this.cryptoUtil=s,this.reportManager=a,this.deviceIdProvider=o}',
        'qhn=class{constructor(e,t,r,i,n,s,a,o){this.account=e,this.serviceTokenManager=t,this.userInfoService=r,this.businessSIDManager=i,this.httpClient=n,this.cryptoUtil=s,this.reportManager=a,this.deviceIdProvider=o,t&&(t.__miclawSecondaryValidator=async(u,l)=>{let{ValidationWindow:c}=await Promise.resolve().then(()=>(jIe(),qY)),d=new c(this.savedLoginSession||void 0),h=await d.show(l);return h?.success&&h.cookies&&Object.keys(h.cookies).length>0&&await this.updateAccountCookies(h.cookies),!!h?.success})}',
    ),
]

PREVIOUS_IPC_PATCHES = [
    (
        'async request(b,M){let I=t()?.getService();if(!I)throw new Error("[continuity-ipc] interconnect service not ready");return D(),I.getServer().call(b,M??{},{clientId:es})}',
        'async request(b,M){let I=t()?.getService();if(!I)throw new Error("[continuity-ipc] interconnect service not ready");D();let S=I.getServer(),W=ms=>new Promise((res,rej)=>{if(S.hasConnection?.(es)){res();return}if(typeof S.onClientConnection!="function"){rej(new Error(`RPC call ${b} failed: client ${es} disconnected`));return}let done=!1,timer=null,cb=(id,up)=>{id!==es||!up||done||(done=!0,timer&&clearTimeout(timer),S.offClientConnection?.(cb),res())};timer=setTimeout(()=>{done||(done=!0,S.offClientConnection?.(cb),rej(new Error(`RPC call ${b} failed: client ${es} handshake not complete`)))},ms),S.onClientConnection(cb),S.hasConnection?.(es)&&cb(es,!0)}),waitMs=Number(process.env.MICLAW_CONTINUITY_WAIT_MS)||1e4;if(S.hasConnection&&!S.hasConnection(es))await W(waitMs);try{return await S.call(b,M??{},{clientId:es})}catch(err){let msg=err instanceof Error?err.message:String(err);if(/client \\S+ disconnected|handshake not complete/i.test(msg)&&typeof S.onClientConnection=="function")return await W(Math.min(waitMs,5e3)),await S.call(b,M??{},{clientId:es});throw err}}',
    ),
]


# Keep the first issue #9 patch upgradeable for previously patched local runtimes.
SSO_VALIDATION_PATCHES = [
    PREVIOUS_SSO_PATCHES[0],
    (
        PREVIOUS_SSO_PATCHES[1][0],
        """async refreshServiceToken(sid){
          const uid=this.account.getAccount()?.userId;
          if(!uid)throw new Error("No account loaded");
          this.assertRefreshAllowed(uid,sid);
          const key=this.getRefreshKey(uid,sid);
          const pending=this.inFlightRefresh.get(key);
          if(pending)return pending;
          const cooldowns=this.__miclawSecValBackoff??=new Map();
          const previous=cooldowns.get(key);
          if(previous && Date.now()<previous.nextRetryAt)throw new _ne("Secondary validation cooldown");
          const challenged=err=>err?.name==="SecondaryValidationError" && err.notificationUrl;
          const refresh=async()=>{
            const token=await this.doRefreshServiceToken(sid,uid);
            cooldowns.delete(key);
            return token;
          };
          const operation=refresh().catch(async err=>{
            if(!challenged(err) || sid==="passportapi" || !this.__miclawSecondaryValidator)throw err;
            const windows=this.__miclawSecValWindows??=new Map();
            if(!windows.has(uid)){
              const pending=Promise.resolve()
                .then(()=>this.__miclawSecondaryValidator(uid,err.notificationUrl))
                .finally(()=>windows.delete(uid));
              windows.set(uid,pending);
            }
            const ok=await windows.get(uid).catch(()=>false);
            if(this.account.getAccount()?.userId!==uid)throw new Error("Account changed during validation");
            if(ok){
              this.assertRefreshAllowed(uid,sid);
              try{return await refresh()}catch(retryError){
                if(!challenged(retryError))throw retryError;
                err=retryError;
              }
            }
            const fails=(previous?.fails??0)+1;
            const delay=[60000,300000,900000,1800000][Math.min(fails-1,3)];
            cooldowns.set(key,{nextRetryAt:Date.now()+delay,fails});
            console.warn(`[SSO:ServiceTokenManager] Secondary validation failed for sid "${sid}", backing off ${delay/1000}s`);
            throw err;
          });
          this.inFlightRefresh.set(key,operation);
          try{return await operation}finally{
            if(this.inFlightRefresh.get(key)===operation)this.inFlightRefresh.delete(key);
          }
        }""",
    ),
    (
        PREVIOUS_SSO_PATCHES[2][0],
        PREVIOUS_SSO_PATCHES[2][0][:-1] + """;
          if(t)t.__miclawSecondaryValidator=async(uid,url)=>{
            if(t.account.getAccount()?.userId!==uid)return false;
            const target=new URL(url);
            if(target.origin!=="https://account.xiaomi.com" || target.username || target.password)return false;
            const {ValidationWindow}=await Promise.resolve().then(()=>(jIe(),qY));
            const result=await new ValidationWindow(this.savedLoginSession||void 0).show(url);
            if(!result?.success || t.account.getAccount()?.userId!==uid)return false;
            const cookies=result.cookies;
            if(cookies?.userId && String(cookies.userId)!==String(uid))return false;
            if(cookies && Object.keys(cookies).length)await this.updateAccountCookies(cookies);
            return true;
          };
        }""",
    ),
]

CONTINUITY_IPC_PATCHES = [
    (
        PREVIOUS_IPC_PATCHES[0][0],
        """async request(b,M){
          const service=t()?.getService();
          if(!service)throw new Error("[continuity-ipc] interconnect service not ready");
          D();
          const server=service.getServer();
          const wait=ms=>new Promise((resolve,reject)=>{
            if(server.hasConnection?.(es))return resolve();
            if(!server.onClientConnection)return reject(new Error(`client ${es} disconnected`));
            const finish=()=>{
              clearTimeout(timer);
              server.offClientConnection?.(connected);
            };
            const connected=(id,up)=>{
              if(id===es && up){finish();resolve()}
            };
            const timer=setTimeout(()=>{
              finish();
              reject(new Error(`RPC call ${b} failed: client ${es} handshake not complete`));
            },ms);
            server.onClientConnection(connected);
            if(server.hasConnection?.(es))connected(es,true);
          });
          const timeout=Number(process.env.MICLAW_CONTINUITY_WAIT_MS)||10000;
          if(server.hasConnection && !server.hasConnection(es))await wait(timeout);
          const call=()=>server.call(b,M??{},{clientId:es});
          try{return await call()}catch(err){
            const message=String(err?.message??err);
            if(b!=="continuity.setMitalkId" || !server.onClientConnection ||
               !(message.includes(`client ${es} disconnected`) || message.includes(`client ${es} handshake not complete`)))throw err;
            await wait(Math.min(timeout,5000));
            return call();
          }
        }""",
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
    source = apply_patches(source, MAIN_PATCHES)
    for previous in (PREVIOUS_SSO_PATCHES, PREVIOUS_IPC_PATCHES):
        if all(source.count(new) == 1 for _, new in previous):
            for old, new in previous:
                source = replace_once(source, new, old)
    source = apply_patches(source, SSO_VALIDATION_PATCHES)
    source = apply_patches(source, CONTINUITY_IPC_PATCHES)
    return source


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


MIDROP_START = "/* hc-midrop:start */"
MIDROP_END = "/* hc-midrop:end */"
TOOLS = Path(__file__).resolve().parent


def inject_midrop(source, patches, code):
    """Upgrade our own block on subsequent packaging runs without touching other callers."""
    if MIDROP_START not in source and MIDROP_END not in source:
        source = apply_patches(source, patches)
        source += "\n" + MIDROP_START + MIDROP_END
    if source.count(MIDROP_START) != 1 or source.count(MIDROP_END) != 1:
        raise ValueError("Incomplete Mi Drop notification patch")
    before, _, rest = source.partition(MIDROP_START)
    _, end, after = rest.partition(MIDROP_END)
    if not end or any(before.count(new) != 1 for _, new in patches):
        raise ValueError("Unsupported Mi Drop notification bundle")
    return before + MIDROP_START + "\n" + code + MIDROP_END + after


def patch_midrop_host(source):
    # The Windows size/stacking convention is retained. The flag only selects the Linux card.
    size = 'i!==r.height&&(r.height=i,r.window.setSize(this.cardWidth(r.input),r.height,!1)),'
    patches = [
        ('visualStyle:_qi(),metadata:e.metadata',
         'visualStyle:_qi(),linuxMiDrop:process.platform==="linux"&&e.caller==="midrop",metadata:e.metadata'),
        (size + '!r.presented',
         'r.input.linuxMiDrop?(r.height=i,__hcSizeMiDrop(r.window,this.cardWidth(r.input),i)):'
         + size + '__hcMiDropBlur(r.window,r.input),!r.presented'),
    ]
    return inject_midrop(source, patches, (TOOLS / "midrop-blur.js").read_text(encoding="utf-8"))


def patch_midrop_card(source):
    # Branch after the upstream hooks, icon selection, progress clamp and translations.
    start = 'P=!j&&!r.badgeIcon;'
    fallback = 'return n.jsx("div",{className:a?"inline-block bg-transparent p-0'
    patches = [(start + fallback, start + 'if(r.linuxMiDrop)return __hcMiDropCard(i,d,g,b,v,O);' + fallback)]
    code = (TOOLS / "midrop-card.js").read_text(encoding="utf-8")
    css = (TOOLS / "midrop-card.css").read_text(encoding="utf-8")
    return inject_midrop(source, patches, replace_once(code, "__HC_MIDROP_CSS__", json.dumps(css)))


def patch_asar(path, *, update_sqlite=False):
    original = path.read_bytes()
    if len(original) < 16:
        raise ValueError("Invalid ASAR header")
    size_pickle, header_size, payload_size, json_size = struct.unpack_from("<IIII", original)
    if size_pickle != 4 or header_size < 8 or payload_size + 4 != header_size or 16 + json_size > 8 + header_size:
        raise ValueError("Invalid ASAR header")
    header = json.loads(original[16:16 + json_size])
    body = original[8 + header_size:]
    dist_electron = header["files"]["dist-electron"]["files"]

    card_changed = False
    has_renderer = "dist" in header["files"]
    if has_renderer:
        assets = header["files"]["dist"]["files"]["assets"]["files"]
        cards = [k for k in assets if k.startswith("AdaptiveNotificationCard-") and k.endswith(".js")]
        if len(cards) != 1:
            raise ValueError("Expected exactly one adaptive notification renderer")
        body, card_changed = replace_packed_entry(
            header, body, assets[cards[0]], cards[0], patch_midrop_card
        )

    def main_patch(source):
        patched = patch_main(source)
        return patch_midrop_host(patched) if has_renderer else patched

    body, main_changed = replace_packed_entry(
        header, body, dist_electron["main.js"], "dist-electron/main.js", main_patch
    )
    body, quicklock_changed = replace_packed_entry(
        header, body, dist_electron["quickLock.js"], "dist-electron/quickLock.js", patch_quicklock
    )
    sqlite_changed = False
    if update_sqlite:
        relative = Path("node_modules/better-sqlite3/build/Release/better_sqlite3.node")
        entry = header
        for part in relative.parts:
            entry = entry["files"][part]
        if not entry.get("unpacked"):
            raise ValueError("Expected unpacked better_sqlite3.node")
        data = (path.with_name(path.name + ".unpacked") / relative).read_bytes()
        updated = {"size": len(data)}
        if "integrity" in entry:
            updated["integrity"] = integrity(data, entry["integrity"]["blockSize"])
        sqlite_changed = any(entry[key] != value for key, value in updated.items())
        entry.update(updated)
    if not (main_changed or quicklock_changed or card_changed or sqlite_changed):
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
    parser.add_argument("--update-sqlite", action="store_true",
                        help="Refresh unpacked SQLite metadata after replacing the addon")
    parser.add_argument("asar", type=Path, help="Path to resources/app.asar")
    args = parser.parse_args()
    try:
        changed = patch_asar(args.asar, update_sqlite=args.update_sqlite)
    except (OSError, ValueError, KeyError, TypeError, struct.error) as exc:
        parser.exit(1, f"Tray patch failed: {exc}\n")
    print("Linux tray patch applied" if changed else "Linux tray patch already present")


if __name__ == "__main__":
    main()
