// Exercise the real content script with a minimal extension/DOM fixture.
import { readFileSync } from "node:fs";
import { runInNewContext } from "node:vm";
import assert from "node:assert/strict";
const js = readFileSync(
  new URL("../extensions/folio-clipper/content.js", import.meta.url),
  "utf8",
);
function clip(host, src, alt = "", srcset = "", retry, fixture) {
  let context, receive, saved;
  class Image {
    dataset = {};
    closest(selector) {
      if (fixture?.closest) return fixture.closest(selector);
      return selector.includes(".cp-card") ? fixture?.root : null;
    }
  }
  const img = Object.assign(new Image(), { alt, srcset, naturalWidth: 40, naturalHeight: 40 });
  const document = {
    title: "Study",
    body: { innerText: "Blender Unreal Engine 5" },
    createElement: () => ({ setAttribute() {}, style: {}, remove() {},
      getContext: () => ({ drawImage() {} }),
      toBlob: (cb) => cb({ size: 6, data: "canvas" }),
    }),
    querySelector: selector => fixture?.document?.querySelector(selector) || null,
    querySelectorAll: selector => fixture?.document?.querySelectorAll?.(selector) || [],
    addEventListener(k, fn) {
      if (k === "contextmenu") context = fn;
    },
    documentElement: { className: fixture?.translated ? "translated-ltr" : "", append(el) {
      if (retry) retry.toast = el.textContent;
      if (fixture) fixture.toast = el.textContent;
    } },
  };
  const runtime = {
    id: "fixture",
    onMessage: {
      addListener(fn) {
        receive = fn;
      },
    },
    async sendMessage(msg) {
      if (fixture?.reports && "videoPresence" in msg) fixture.reports.push(msg.videoPresence);
      if (msg.clip) {
        saved = msg.clip;
        if (fixture) fixture.saved = saved;
        if (retry) {
          retry.calls.push(saved);
          if (!saved.imageBase64) return { error: "下载失败 403 Forbidden", retryImage: true };
          if (retry.response) return retry.response;
        }
      }
      return { hover: false };
    },
  };
  runInNewContext(js, {
    URL, AbortSignal, navigator: { clipboard: fixture?.clipboard },
    DOMParser: class { parseFromString() { return fixture.detail; } },
    fetch: async (url, options) => {
      if (fixture) {
        fixture.request = [url, options.credentials];
        fixture.options = options;
        return { ok: true, text: async () => "detail" };
      }
      retry.credentials = options.credentials;
      if (retry.canvas) throw Error("CORS");
      return { ok: true, headers: { get: () => "image/png" }, blob: async () => ({ size: 5, data: "fetch" }) };
    },
    FileReader: class {
      readAsDataURL(blob) { this.result = blob.data; this.onload(); }
    },
    location: new URL("https://" + host),
    chrome: { runtime },
    document,
    MutationObserver: fixture?.reports ? class {
      constructor(fn) { fixture.mutate = fn; }
      observe() {}
    } : undefined,
    HTMLImageElement: Image, getComputedStyle: el => el.style || {},
    window: { addEventListener() {} },
    setTimeout(fn, ms) {
      if (fixture?.clipboard && ms === 50) queueMicrotask(fn);
      if (fixture?.reports && ms === 250) fixture.flush = fn;
      return 1;
    },
    clearTimeout() {},
  });
  const target = fixture?.overlay?.(img, document) || img;
  context({ target, clientX: 150, clientY: 150 });
  receive({ collect: src, target: retry?.target || fixture?.target }, null, () => {});
  return saved;
}
let hasVideo = false;
const dynamic = {
  reports: [],
  document: { querySelector: selector => selector === "video" && hasVideo ? {} : null },
};
clip("example.org", "https://example.org/a.png", "", "", null, dynamic);
for (hasVideo of [true, false]) {
  dynamic.mutate();
  dynamic.mutate();
  dynamic.flush();
}
assert.deepEqual(dynamic.reports, [false, false, true, false]);
for (const mode of ["stack", "dialog", "background", "blank"]) {
  const url = "https://cdn.example.org/full.webp";
  const fixture = {
    target: "active_board",
    root: card({ ".cp-prompt-text": "sunset --sref 456" }),
    overlay(img, doc) {
      const bounds = { left: 0, top: 0, right: 800, bottom: 600, width: 800, height: 600 };
      Object.assign(img, { currentSrc: url, getBoundingClientRect: () => bounds });
      const cloud = Object.assign(new img.constructor(), {
        currentSrc: "data:image/bmp;base64,AAA", matches: s => s === ".dp-cloud",
        getBoundingClientRect: () => ({ ...bounds, width: 1200 }),
      });
      const icon = Object.assign(new img.constructor(), {
        currentSrc: "https://cdn.example.org/icon.png",
        getBoundingClientRect: () => ({ ...bounds, width: 48, height: 48 }),
      });
      const modal = { contains: () => true, querySelectorAll: () => [cloud, img] };
      const overlay = {
        dataset: {}, getBoundingClientRect: () => bounds,
        closest: sel => mode === "dialog" && sel.includes("dialog") ? modal : null,
        style: { backgroundImage: 'url("data:image/bmp;base64,AAA")' },
      };
      if (mode === "background") overlay.style.backgroundImage += ', url("' + url + '")';
      doc.elementsFromPoint = () => [overlay, cloud, ...(mode === "stack" ? [icon, img] : [])];
      return overlay;
    },
  };
  clip("midlibrary.io/library/art", "", "", "", null, fixture);
  await new Promise(resolve => setImmediate(resolve));
  if (mode === "blank") {
    assert.equal(fixture.toast, "当前位置未检测到图片");
    assert.equal(fixture.saved, undefined);
  } else {
    assert.equal(fixture.saved.imageUrl, url);
    assert.equal(fixture.saved.target, "active_board");
    if (mode !== "background") assert.equal(fixture.saved.sref, "456");
  }
}
console.log("Lightbox overlay, dialog, CSS background and blank space passed");
const prompt = "ocean --sref 123 45 --p abc --ar 3:2 --stylize 200";
const direct = { target: "active_board", calls: [], response: { target: "active_board" } };
clip("example.org", "https://cdn.example.org/test.png", "", "", direct);
await new Promise(resolve => setImmediate(resolve));
assert.deepEqual(direct.calls.map(c => c.target), ["active_board", "active_board"]);
assert.ok(direct.calls[1].imageBase64);
assert.match(direct.toast, /已直投到当前画布/);
const noBoard = { target: "active_board", calls: [], canvas: true, response: { fallback: "library" } };
clip("example.org", "https://cdn.example.org/test.png", "", "", noBoard);
await new Promise(resolve => setImmediate(resolve));
assert.equal(noBoard.calls[1].target, "active_board");
assert.match(noBoard.toast, /未打开画布，已收录到素材库/);
console.log("Active-board delivery and library fallback passed both image retry paths");
const mj = clip(
  "www.midjourney.com",
  "https://cdn.midjourney.com/job/0_2_640_N.webp",
  prompt,
);
assert.equal(mj.prompt, prompt);
assert.equal(mj.sref, "123 45");
assert.equal(mj.imageUrl, "https://cdn.midjourney.com/job/0_2.png");
assert.equal(mj.target, undefined);
const art = clip(
  "artstation.com",
  "https://cdna.artstation.com/test/small/a.jpg",
);
assert.equal(art.imageUrl, "https://cdna.artstation.com/test/large/a.jpg");
assert.deepEqual([...art.tags], ["Blender", "Unreal Engine 5"]);
for (const host of [
  "fab.com",
  "80.lv",
  "behance.net",
  "cosmos.so",
  "savee.it",
  "pinterest.com",
  "civitai.com",
  "film-grab.com",
  "shotdeck.com",
]) {
  const item = clip(
    host,
    "https://example.org/t.jpg",
    "",
    "https://example.org/t.jpg 64w, https://example.org/full.jpg 2048w",
  );
  assert.equal(item.imageUrl, "https://example.org/full.jpg");
  assert.notEqual(item.sourceSite, host);
}


const mid = clip("midlibrary.io", "https://cdn.example.org/a.png", prompt);
assert.equal(mid.sourceSite, "MidLibrary");
assert.equal(mid.prompt, prompt);
assert.ok(mid.tags.includes(prompt));

for (const canvas of [false, true]) {
  const retry = { canvas, calls: [] };
  clip("midlibrary.io", "https://cdn.example.org/a.png", prompt, "", retry);
  await new Promise((resolve) => setImmediate(resolve));
  assert.equal(retry.credentials, "include");
  assert.equal(retry.calls.length, 2);
  assert.equal(retry.calls[1].imageBase64, canvas ? "canvas" : "fetch");
}
console.log("12 site fixtures and both 403 retry paths passed");

const event = { addListener() {} };
const manifest = JSON.parse(readFileSync(new URL("../extensions/folio-clipper/manifest.json", import.meta.url)));
assert.deepEqual(manifest.commands["capture-video-frame"], {
  suggested_key: { default: "Alt+Shift+F", mac: "Alt+Shift+F" },
  description: "抓取视频当前帧到 Folio",
});
let handle;
const background = readFileSync(new URL("../extensions/folio-clipper/background.js", import.meta.url), "utf8");
runInNewContext(background, {
  chrome: {
    commands: { onCommand: event },
    storage: { local: { setAccessLevel() {}, async get() { return { port: 41595, token: "test" }; } } },
    alarms: { onAlarm: { addListener() {} } },
    runtime: { onStartup: { addListener() {} }, onInstalled: { addListener() {} }, onMessage: { addListener(fn) { handle = fn; } } },
    contextMenus: { onClicked: { addListener() {} } },
  },
  fetch: async () => ({ ok: false, json: async () => ({ error: "下载失败 403 Forbidden" }) }),
});
for (const imageBase64 of [undefined, "data:image/png;base64,AA=="]) {
  const response = await new Promise((reply) => handle({ clip: { imageBase64 } }, {}, reply));
  assert.equal(response.retryImage, !imageBase64);
}

function card(fields) {
  return {
    querySelectorAll: () => [],
    querySelector(selector) {
      if (selector.startsWith("a.ml-style-link")) return fields.link && { href: fields.link };
      const textContent = fields[selector];
      return textContent && { textContent, cloneNode() { return { textContent, querySelectorAll: () => [] }; } };
    },
  };
}
const detail = card({
  ".cp-prompt-text": "abstract 3D render --sref [click to copy]",
  ".answer-done": "Prompt copied!",
  ".ml-style-name": "Luminook",
});
for (const list of [true, false]) {
  const fixture = { root: list ? card({
    ".ml-style-name": "Luminook", ".ml-style-category": "SREF", link: "/library/luminook",
  }) : detail, detail };
  clip("midlibrary.io/library" + (list ? "?page=10" : "/luminook"),
    "https://cdn.example.org/art.png", "Luminook style (SREF codes), Midjourney V8.2", "", null, fixture);
  await new Promise(resolve => setImmediate(resolve));
  const item = fixture.saved;
  assert.equal(item.pageUrl, "https://midlibrary.io/library/luminook");
  assert.equal(item.sref, "");
  assert.equal(item.prompt, "abstract 3D render · Luminook (Midjourney V8.2)");
  if (list) {
    assert.deepEqual(fixture.request, [item.pageUrl, "include"]);
    assert.ok(item.tags.includes("SREF"));
  }
}
let reloads = 0;
const saved = { port: 41595, token: "test" };

runInNewContext(background, {
  chrome: {
    commands: { onCommand: event },
    alarms: { onAlarm: event },
    storage: { local: { setAccessLevel() {}, get: async () => saved, set: async data => Object.assign(saved, data) } },
    runtime: { onInstalled: event, onStartup: event, getManifest: () => ({ version: "0.4.7" }),
      reload() { assert.equal(saved.reloadedVersion, "0.4.10"); reloads++; },
      onMessage: { addListener(fn) { handle = fn; } } },
    contextMenus: { onClicked: event },
  },
  fetch: async () => ({ ok: true, json: async () => ({ version: "0.4.10" }) }),
});
for (let n = 0; n < 2; n++)
  assert.ok((await new Promise(reply => handle({}, {}, reply))).newer);
assert.equal(reloads, 1);
assert.ok(manifest.permissions.includes("clipboardRead"));
const expectedColors = ["#cc625a", "#ffffff", "#000000", "#000001", "#000002", "#000003", "#000004", "#000005"];
for (const [path, container, result] of [
  ["library", ".ml-style", "sky --sref 123 Copied!"],
  ["categories/art", ".ml-style-card", "--sref 123"],
  ["sref-codes", ".ml-style", "sky --sref 123"],
  ["library/art", ".sp-hero", "sky --sref 123"],
  ["library/art", ".sp-q", "sky --sref 123"],
  ["library/art", ".cp-card", "sky --sref 123"],
  ["library/art", ".sp-sample", "sky --sref 123"],
  ["library/art", ".sp-app", "sky --sref 123"],
  ["library/art", ".sp-renders", "sky --sref https://cdn.example.org/ref"],
  ["library/art", ".cp-card", ""],
  ["library/art", ".cp-card", "--sref [click to copy]"],
]) {
  const listing = container.startsWith(".ml");
  let clicks = 0, reads = 0;
  const btn = {
    textContent: "Copy SREF code", closest: () => null, querySelector: () => null,
    click() { clicks++; if (container === ".sp-q") this.innerText = "Copied!"; },
  };
  const tab = card({});
  tab.querySelectorAll = sel => {
    if (sel === "button.sp-action") return [btn];
    if (sel !== ".sp-colour") return [];
    return ["bad", "#CC625A", ...expectedColors, "#123456"].map(hex => ({
      closest: () => null, style: { getPropertyValue: key => key === "--c" ? hex : "" },
    }));
  };
  const doc = { querySelector: sel => sel === ".sp-tab:not([hidden])" ? tab : null };
  const root = card({ link: listing && "/library/art", ".cp-prompt-text": "fallback --sref 77" });
  const query = root.querySelector;
  root.querySelector = sel => sel === (listing ? "button.ml-style-copy-prompt-link" : "button.cp-prompt") ? btn : query(sel);
  const fixture = {
    closest: sel => sel.split(", ").includes(container) ? root : null,
    document: doc, detail: doc,
    clipboard: { async readText() {
      reads++;
      if (container === ".sp-q" && !clicks) throw Error("denied");
      return clicks && result ? result : "private";
    } },
  };
  clip("midlibrary.io/" + path, "https://cdn.example.org/art.png", "", "", null, fixture);
  await new Promise(resolve => setImmediate(resolve));
  assert.equal(clicks, 1);
  assert.ok(reads >= 2 && reads <= 17);
  const valid = result && !result.includes("[");
  assert.equal(fixture.saved.prompt, valid ? result.replace(" Copied!", "") : "fallback --sref 77");
  assert.equal(fixture.saved.sref, valid ? result.split("--sref ")[1].split(" ")[0] : "77");
  assert.deepEqual([...fixture.saved.palette], expectedColors);
}
console.log("MidLibrary detail/list and extension reload passed");

for (const mode of ["mid", "generic", "spa"]) {
  const mid = mode === "mid";
  const spa = mode === "spa";
  let copied = false;
  const translated = card({ ".sp-prompt": "蓝色的海洋 --sref [点击复制]" });
  const font = { tagName: "FONT", textContent: "蓝色的海洋" };
  const action = {
    textContent: "复制提示词", closest: () => null,
    querySelector: sel => sel === ".answer-done" ? { getClientRects: () => copied ? [{}] : [] } : null,
    click() { copied = true; },
  };
  const original = card({
    "h1,h2,figcaption": "Blue Sea",
    ".ml-style-name": "Blue Sea",
    ".sp-prompt": "partial --sref [click to copy]",
    '[data-testid="prompt"],[class*="promptText"],[data-prompt]': "ocean --sref 987",
    '[class*="negativePrompt"]': "blur",
  });
  original.querySelectorAll = sel => sel.includes("[rel=tag]") ? [{ textContent: "Seascape" }] : [];
  const fixture = {
    translated: !spa,
    detail: spa ? card({}) : original,
    closest: sel => mid && sel.includes(".sp-hero") ? translated : null,
    clipboard: { async readText() { return copied ? "ocean --sref 987 提示词已复制！" : "private"; } },
    document: {
      querySelector(sel) {
        if (sel.startsWith("font > font") || sel.includes("promptText")) return font;
        if (sel.startsWith("h1")) return { textContent: "蓝色海洋" };
        if (spa && sel.includes("og:title")) return { content: "Blue Sea" };
        if (spa && sel === "[data-prompt]") return { getAttribute: () => "ocean --sref 987" };
      },
      querySelectorAll(sel) {
        if (sel.includes("[rel=tag]")) return [{ innerText: "海景" }];
        if (sel.includes("ld+json")) return [{ textContent: '{"keywords":"Seascape","negativePrompt":"blur"}' }];
        if (sel === "button.sp-action") return [
          { closest: s => s.includes(".sp-like") ? {} : null, click() { throw Error("like"); } }, action,
        ];
        return [];
      },
    },
  };
  clip(mid ? "midlibrary.io/library/sea" : "example.org/sea", "https://cdn.example.org/sea.jpg", "", "", null, fixture);
  await new Promise(resolve => setImmediate(resolve));
  assert.equal(fixture.options.mode, "same-origin");
  assert.equal(fixture.options.cache, "force-cache");
  assert.equal(copied, mid);
  assert.equal(fixture.saved.title, "Blue Sea");
  assert.equal(fixture.saved.prompt, "ocean --sref 987");
  assert.equal(fixture.saved.sref, "987");
  assert.equal(fixture.saved.negativePrompt, "blur");
  assert.ok(fixture.saved.tags.includes("Seascape"));
  assert.ok(!fixture.saved.tags.includes("海景"));
}
console.log("Translated MidLibrary, generic HTML and dynamic metadata passed");

// Exercise video selection behind player overlays and context invalidation in the real script.
function videoPage({ stale, cors, shadow, mediaKeys, qqTitle, seconds = 135, host = "www.bilibili.com/video/BV123?p=2", src = "blob:test" } = {}) {
  let message, menu, focus, removed = 0, sent = 0;
  const video = {
    tagName: "VIDEO", currentTime: seconds, videoWidth: 2560, videoHeight: 1440,
    readyState: 4, mediaKeys, currentSrc: src, paused: true, querySelectorAll: () => [],
    getBoundingClientRect: () => ({ left: 20, top: 30, width: 640, height: 360, right: 660, bottom: 390 }),
  };
  const other = { ...video, paused: false, currentTime: 0,
    getBoundingClientRect: () => ({ left: 700, top: 0, width: 200, height: 100, right: 900, bottom: 100 }) };
  const window = { innerWidth: 1000, innerHeight: 800, devicePixelRatio: 2,
    addEventListener(name, fn) { if (name === "focus") focus = fn; } };
  window.top = window;
  const runtime = {
    id: stale === "missing" ? undefined : "fixture",
    onMessage: { addListener(fn) { message = fn; } },
    sendMessage() {
      sent++;
      if (stale === "throw") throw Error("Extension context invalidated.");
      return Promise.resolve({ hover: true });
    },
  };
  const document = {
    title: qqTitle || "Fallback - YouTube",
    querySelector: selector => qqTitle
      ? (selector.includes(".episode-list") ? { textContent: "12" } : null)
      : selector === ".video-title" ? { textContent: "黑神话_哔哩哔哩_bilibili" } : null,
    querySelectorAll: selector => selector === "video" ? [other, video] : [],
    elementsFromPoint: () => [{ tagName: "DIV" }],
    addEventListener(name, fn) { if (name === "contextmenu") menu = fn; },
    createElement: () => ({ setAttribute() {},
      style: {}, remove() { removed++; },
      getContext: () => ({ drawImage(el, x, y) { assert.equal(el, video); assert.equal(x + y, 0); } }),
      toDataURL(type) {
        if (cors) throw Object.assign(Error("tainted"), { name: "SecurityError" });
        assert.equal(type, "image/png");
        assert.deepEqual([this.width, this.height], [2560, 1440]);
        return "data:image/png;base64,clean";
      },
    }),
  };
  if (shadow) {
    const inner = { querySelectorAll: selector => selector === "video" ? [video] : [] };
    const hostRoot = shadowRoot => selector => selector === "*" ? [{ shadowRoot }] : [];
    document.querySelectorAll = hostRoot({ querySelectorAll: hostRoot(inner) });
  }
  runInNewContext(js, { document, window, URL, chrome: { runtime }, location: new URL("https://" + host),
    HTMLImageElement: class {}, innerWidth: 1000, innerHeight: 800, getComputedStyle: () => ({}) });
  focus();
  if (stale) {
    assert.equal(removed, 2);
    assert.equal(sent, stale === "missing" ? 0 : 2);
    return;
  }
  menu({ target: {}, clientX: 101, clientY: 80 });
  return videoAction => {
    let result;
    message({ videoAction }, {}, value => { result = value; });
    return result;
  };
}
videoPage({ stale: "throw" });
videoPage({ stale: "missing" });
const player = videoPage();
const frame = player("frame").clip;
assert.deepEqual([...frame.tags], ["02:15", "黑神话 P2"]);
assert.equal(frame.imageBase64, "data:image/png;base64,clean");
assert.equal(new URL(frame.pageUrl).searchParams.get("t"), "135");
assert.equal(player("video").clip.imageUrl, "https://www.bilibili.com/video/BV123?p=2");
const stream = videoPage({ host: "example.org", seconds: 3872 });
assert.equal(stream("frame").clip.tags[0], "1:04:32");
assert.match(stream("video").error, /分片流/);
assert.equal(videoPage({ host: "example.org", src: "https://cdn.example/a.mp4" })("video").clip.imageUrl, "https://cdn.example/a.mp4");
const qq = { shadow: true, host: "v.qq.com/x/cover/abc.html" };
for (const suffix of [" - 腾讯视频", "_腾讯视频", "_腾讯视频_高清1080P在线观看平台"]) {
  const page = videoPage({ ...qq, qqTitle: "三体" + suffix });
  assert.equal(page("frame").clip.title, "三体 第12集 · 02:15");
  assert.match(page("video").error, /分片流.*腾讯视频.*抓取视频当前帧到 Folio/);
}
assert.match(videoPage({ ...qq, mediaKeys: {}, src: "https://cdn.example/a.mp4" })("video").error,
  /DRM.*无法直接下载原片.*抓取视频当前帧到 Folio/);
const fallback = videoPage({ cors: true })("frame");
assert.equal(fallback.rect.dpr, 2);
assert.equal(fallback.clip.imageBase64, undefined);
let crop;
const active = { id: 1, windowId: 3, url: "https://example.org" };
const worker = {
  chrome: {
    commands: { onCommand: event },
    storage: { local: { setAccessLevel() {} } }, runtime: { onInstalled: event, onStartup: event, onMessage: event },
    alarms: { onAlarm: event }, contextMenus: { onClicked: event },
    tabs: { query: async () => [active], captureVisibleTab: async () => "screenshot" },
  },
  fetch: async () => ({ blob: async () => ({}) }), btoa,
  createImageBitmap: async () => ({ width: 2000, height: 1600, close() {} }),
  OffscreenCanvas: class {
    getContext() { return { drawImage(_, ...args) { crop = args; } }; }
    async convertToBlob() { return new Blob(["png"]); }
  },
};
runInNewContext(background, worker);
assert.equal(await worker.visibleFrame(active, fallback.rect), "data:image/png;base64,cG5n");
assert.deepEqual(crop, [40, 60, 1280, 720, 0, 0, 1280, 720]);
await assert.rejects(worker.visibleFrame({ ...active, id: 2 }, fallback.rect), /页面已切换/);
await assert.rejects(worker.visibleFrame(active, { ...fallback.rect, left: -20 }), /完整显示/);
console.log("Stale context, native video frames, metadata, direct video and screenshot crop passed");

const menus = [], installed = [], posted = [];
const visibility = new Map(), probes = [], imageRequests = [];
let activateTab, updateTab, removeTab, presenceMessage;
let clickMenu, command, shortcutResponse = fallback;
const badges = [], statuses = [];
runInNewContext(background, {
  ...worker,
  chrome: {
    commands: { onCommand: { addListener(fn) { command = fn; } } },
    storage: { local: { setAccessLevel() {}, get: async () => ({ port: 41595, token: "local-test", folderId: "target" }) } },
    alarms: { onAlarm: event },
    runtime: { onInstalled: { addListener(fn) { installed.push(fn); } }, onStartup: event, onMessage: { addListener(fn) { presenceMessage = fn; } } },
    contextMenus: {
      create(item) { menus.push(item); },
      update(id, options) { visibility.set(id, options.visible); },
      onClicked: { addListener(fn) { clickMenu = fn; } },
    },
    tabs: { ...worker.chrome.tabs,
      onActivated: { addListener(fn) { activateTab = fn; } },
      onUpdated: { addListener(fn) { updateTab = fn; } },
      onRemoved: { addListener(fn) { removeTab = fn; } },
      async sendMessage(id, msg, options) {
      if (msg.checkVideo) return probes.push(id);
      if ("collect" in msg) imageRequests.push(msg);
      if (options.frameId === 0) {
        assert.equal(id, active.id);
        if (msg.videoStatus) return statuses.push(msg.videoStatus);
        assert.equal(msg.videoAction, "frame");
        assert.equal(msg.shortcut, true);
        return shortcutResponse;
      }
      assert.equal(id, active.id);
      assert.equal(options.frameId, 7);
      if (msg.collect) assert.equal(msg.target, "active_board");
      return msg.videoAction ? player(msg.videoAction) : { accepted: true };
    } },
    action: { async setBadgeText({ text }) { badges.push(text); } },
  },
  fetch: async (url, options) => {
    if (url === "screenshot") return worker.fetch(url);
    assert.equal(url, "http://127.0.0.1:41595/api/clip");
    assert.equal(options.method, "POST");
    assert.equal(options.headers["X-Folio-Token"], "local-test");
    posted.push(JSON.parse(options.body));
    return { ok: true, json: async () => ({ duplicate: false }) };
  },
});
installed[0]();
await new Promise(resolve => setImmediate(resolve));
assert.deepEqual(probes, [active.id]);
for (const id of ["folio", "folio-board"]) {
  assert.deepEqual([...menus.find(item => item.id === id).contexts], ["image", "page", "frame", "link"]);
  await clickMenu({ menuItemId: id, frameId: 7 }, active);
}
assert.equal(imageRequests[0].collect, "");
assert.equal(imageRequests[1].target, "active_board");
const report = (id, frameId, videoPresence) =>
  presenceMessage({ videoPresence }, { tab: { id }, frameId }, () => {});
function assertMenus(visible) {
  for (const id of ["folio-frame", "folio-video"]) assert.equal(visibility.get(id), visible);
}
report(active.id, 0, false);
assertMenus(false);
const otherTab = active.id + 1;
report(otherTab, 7, true);
assertMenus(false);
activateTab({ tabId: otherTab });
report(otherTab, 0, false);
assertMenus(true);
report(otherTab, 7, false);
assertMenus(false);
report(otherTab, 0, true);
assertMenus(true);
updateTab(otherTab, { status: "loading" }, { active: true });
assertMenus(false);
report(otherTab, 0, true);
removeTab(otherTab);
assertMenus(false);
activateTab({ tabId: active.id });
assert.equal(menus.find(m => m.id === "folio-board").title, "直投当前 Folio 画布");
await clickMenu({ menuItemId: "folio-board", frameId: 7, srcUrl: "https://example.org/a.png" }, active);
for (const menuItemId of ["folio-frame", "folio-video"]) {
  const menu = menus.find(item => item.id === menuItemId);
  assert.ok(menu.contexts.includes("page") && menu.contexts.includes("video"));
  await clickMenu({ menuItemId, frameId: 7 }, active);
}
assert.equal(posted[0].imageBase64, frame.imageBase64);
assert.deepEqual(posted[0].tags, ["02:15", "黑神话 P2"]);
assert.equal(posted[1].video, true);
assert.equal(posted[1].folderId, "target");
assert.equal(posted[1].imageBase64, undefined);
console.log("Both video context menus submitted to the authenticated local clip endpoint fixture");

await command("unrelated");
assert.equal(posted.length, 2);
await command("capture-video-frame");
assert.equal(posted[2].imageBase64, "data:image/png;base64,cG5n");
assert.match(statuses[0], /已收入 Folio/);
shortcutResponse = { error: "未找到可见视频" };
await command("capture-video-frame");
assert.equal(posted.length, 3);
assert.equal(statuses[1], shortcutResponse.error);
assert.deepEqual(badges, ["✓", "✓", "✓", "!"]);
console.log("Nested shadow video, Tencent titles, DRM and shortcut fallback passed");
