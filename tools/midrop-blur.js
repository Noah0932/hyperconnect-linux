// This runs in Electron's main process, never in the sandboxed notification page.
import {execFile as __hcExecFile} from "node:child_process";

// Non-resizable X11 windows can retain the previous card's minimum height.
function __hcSizeMiDrop(win, width, height) {
  win.setMinimumSize(width, 48);
  win.setMaximumSize(width, 640);
  win.setSize(width, height, false);
}

const __hcBlurSizes = new WeakMap();
function __hcMiDropBlur(win, input, exec = __hcExecFile) {
  if (process.platform !== "linux" || !process.env.DISPLAY || win.isDestroyed()) return;
  const previous = __hcBlurSizes.get(win);
  if (!input.linuxMiDrop && !previous) return;
  try {
    const platform = Mqi.app.commandLine.getSwitchValue("ozone-platform");
    if (platform === "wayland" || (process.env.WAYLAND_DISPLAY && platform !== "x11")) return;
    const handle = win.getNativeWindowHandle();
    if (handle.length < 4) return;
    const xid = handle.readUInt32LE(0);
    if (!xid) return;
    const atom = "_KDE_NET_WM_BLUR_BEHIND_REGION";
    const args = ["-id", String(xid)];
    if (input.linuxMiDrop) {
      const bounds = win.getBounds();
      const scale = BYt.getDisplayMatching(bounds).scaleFactor || 1;
      const width = Math.round(bounds.width * scale), height = Math.round(bounds.height * scale);
      const size = width + "x" + height;
      if (previous === size || width < 1 || height < 1) return;
      // KWin expects physical X11 pixels. Approximate the 20px CSS corners with strips.
      const radius = Math.min(Math.round(20 * scale), Math.floor(Math.min(width, height) / 2));
      const rects = [];
      // xprop accepts 64 CARDINALs at most. Keep seven strips per edge plus the centre.
      const steps = Math.min(7, radius);
      for (let step = 0; step < steps; step++) {
        const y = Math.round(radius * (step / steps) ** 1.5);
        const next = Math.round(radius * ((step + 1) / steps) ** 1.5);
        if (next === y) continue;
        const inset = Math.ceil(radius - Math.sqrt(radius ** 2 - (radius - y - .5) ** 2));
        const span = width - 2 * inset;
        rects.push(inset, y, span, next - y, inset, height - next, span, next - y);
      }
      rects.push(0, radius, width, height - 2 * radius);
      args.push("-f", atom, "32c", "-set", atom, rects.join(","));
      __hcBlurSizes.set(win, size);
    } else {
      args.push("-remove", atom);
      __hcBlurSizes.delete(win);
    }
    // xprop and compositor blur are optional. Never delay showing or updating a transfer.
    exec("xprop", args, {timeout: 1000}, () => {});
  } catch {
    // Native handles can disappear when a short-lived notification closes.
  }
}
