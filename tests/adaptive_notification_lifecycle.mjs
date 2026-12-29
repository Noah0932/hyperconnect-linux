import assert from 'node:assert/strict';
import { pathToFileURL } from 'node:url';

let now = 1_000_000;
let nextTimerId = 1;
const timers = new Map();

globalThis.setTimeout = (fn, delay = 0, ...args) => {
  const id = nextTimerId++;
  timers.set(id, {
    id,
    at: now + Math.max(0, Number(delay) || 0),
    fn,
    args,
    active: true,
  });
  return id;
};
globalThis.clearTimeout = (id) => {
  const timer = timers.get(id);
  if (timer) timer.active = false;
};

function advance(ms) {
  const end = now + ms;
  for (;;) {
    let next = null;
    for (const timer of timers.values()) {
      if (!timer.active || timer.at > end) continue;
      if (!next || timer.at < next.at || (timer.at === next.at && timer.id < next.id)) {
        next = timer;
      }
    }
    if (!next) break;
    next.active = false;
    now = next.at;
    next.fn(...next.args);
  }
  now = end;
}

async function flush() {
  for (let i = 0; i < 20; i++) await Promise.resolve();
}

function makeWindow(id = 1) {
  const listeners = new Map();
  const add = (event, fn) => {
    const list = listeners.get(event) ?? [];
    list.push(fn);
    listeners.set(event, list);
  };
  const win = {
    id,
    destroyed: false,
    visible: false,
    shown: 0,
    closed: 0,
    bounds: null,
    size: null,
    sent: [],
    webContents: {
      id: 1000 + id,
      send(channel, payload) {
        win.sent.push({ channel, payload });
      },
    },
    isDestroyed() { return this.destroyed; },
    isVisible() { return this.visible; },
    isMinimized() { return false; },
    restore() {},
    show() { this.visible = true; },
    showInactive() { this.shown++; this.visible = true; },
    hide() { this.visible = false; },
    focus() {},
    setSize(width, height) { this.size = [width, height]; },
    setBounds(bounds) { this.bounds = bounds; },
    setAlwaysOnTop() {},
    moveTop() {},
    on(event, fn) { add(event, fn); },
    once(event, fn) {
      const wrapped = (...args) => {
        const list = listeners.get(event) ?? [];
        const index = list.indexOf(wrapped);
        if (index >= 0) list.splice(index, 1);
        fn(...args);
      };
      add(event, wrapped);
    },
    close() {
      this.closed++;
      if (this.destroyed) return;
      this.destroyed = true;
      const list = [...(listeners.get('closed') ?? [])];
      listeners.delete('closed');
      for (const fn of list) fn();
    },
  };
  return win;
}

const modulePath = process.argv[2];
assert.ok(modulePath, 'patched host module path is required');
const { zqi: Host } = await import(pathToFileURL(modulePath).href);

async function makeHost({ loaded, loadPromise } = {}) {
  const win = makeWindow();
  const host = new Host({ preloadPath: '/tmp/preload.cjs', isDev: false, preloadPoolSize: 0 });
  host.takeWindow = async () => ({ win, loaded });
  host.loadWindow = () => loadPromise ?? new Promise(() => {});
  const handle = await host.showCard({
    title: 'File transfer',
    description: 'Incoming file',
    timeoutMs: 'never',
    visualStyle: 'mac',
  });
  await flush();
  return { host, win, handle };
}

// Late renderer readiness: content was sent, fallback shows once, late height cancels cleanup.
{
  const { host, win, handle } = await makeHost({ loaded: true });
  assert.equal(win.sent.filter((e) => e.channel === 'adaptiveNotification:render').length, 1);
  assert.equal(win.shown, 0);
  advance(5_000);
  await flush();
  assert.equal(win.shown, 1, 'late-ready fallback shows the notification once');
  host.updateHeight(handle.id, 120);
  await flush();
  assert.equal(win.shown, 1, 'late height must not show the card a second time');
  advance(300_000);
  await flush();
  assert.equal(host.getActiveCount(), 1, 'file confirmation remains active for user action');
  assert.equal(win.closed, 0);
  await handle.close('test');
  await flush();
}

// Window load never completes: no blank topmost window is presented, and the record is cleaned up.
{
  const { host, win } = await makeHost({ loaded: false, loadPromise: new Promise(() => {}) });
  assert.equal(win.shown, 0);
  advance(5_000);
  await flush();
  assert.equal(win.shown, 0, 'pending window load must not present a blank window');
  assert.equal(host.getActiveCount(), 1);
  advance(30_000);
  await flush();
  assert.equal(host.getActiveCount(), 0, 'never-ready record is released');
  assert.equal(win.closed, 1, 'never-ready window is closed');
  assert.equal(win.shown, 0);
  assert.equal(win.sent.filter((e) => e.channel === 'adaptiveNotification:render').length, 0);
}

// Normal file confirmation: ready height presents once and the card waits for the user indefinitely.
{
  const { host, win, handle } = await makeHost({ loaded: true });
  host.updateHeight(handle.id, 120);
  await flush();
  assert.equal(win.shown, 1);
  advance(300_000);
  await flush();
  assert.equal(host.getActiveCount(), 1);
  assert.equal(win.shown, 1);
  assert.equal(win.closed, 0);
  await handle.close('test');
  await flush();
}

console.log('adaptive notification lifecycle tests passed');
