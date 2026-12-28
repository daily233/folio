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
      return selector.includes(".cp-card") ? fixture?.root : null;
    }
  }
  const img = Object.assign(new Image(), { alt, srcset, naturalWidth: 40, naturalHeight: 40 });
  const document = {
    title: "Study",
    body: { innerText: "Blender Unreal Engine 5" },
    createElement: () => ({ style: {}, remove() {},
      getContext: () => ({ drawImage() {} }),
      toBlob: (cb) => cb({ size: 6, data: "canvas" }),
    }),
    querySelector: () => null,
    querySelectorAll: () => [],
    addEventListener(k, fn) {
      if (k === "contextmenu") context = fn;
    },
    documentElement: { append() {} },
  };
  const runtime = {
    onMessage: {
      addListener(fn) {
        receive = fn;
      },
    },
    async sendMessage(msg) {
      if (msg.clip) {
        saved = msg.clip;
        if (fixture) fixture.saved = saved;
        if (retry) {
          retry.calls.push(saved);
          if (!saved.imageBase64) return { error: "下载失败 403 Forbidden", retryImage: true };
        }
      }
      return { hover: false };
    },
  };
  runInNewContext(js, {
    URL, AbortSignal,
    DOMParser: class { parseFromString() { return fixture.detail; } },
    fetch: async (url, options) => {
      if (fixture) {
        fixture.request = [url, options.credentials];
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
    HTMLImageElement: Image,
    window: { addEventListener() {} },
    setTimeout() {},
    clearTimeout() {},
  });
  context({ target: img });
  receive({ collect: src }, null, () => {});
  return saved;
}
const prompt = "ocean --sref 123 45 --p abc --ar 3:2 --stylize 200";
const mj = clip(
  "www.midjourney.com",
  "https://cdn.midjourney.com/job/0_2_640_N.webp",
  prompt,
);
assert.equal(mj.prompt, prompt);
assert.equal(mj.sref, "123 45");
assert.equal(mj.imageUrl, "https://cdn.midjourney.com/job/0_2.png");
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

let handle;
const background = readFileSync(new URL("../extensions/folio-clipper/background.js", import.meta.url), "utf8");
runInNewContext(background, {
  chrome: {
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
const event = { addListener() {} };
runInNewContext(background, {
  chrome: {
    alarms: { onAlarm: event },
    storage: { local: { setAccessLevel() {}, get: async () => saved, set: async data => Object.assign(saved, data) } },
    runtime: { onInstalled: event, onStartup: event, getManifest: () => ({ version: "0.4.3" }),
      reload() { assert.equal(saved.reloadedVersion, "0.4.10"); reloads++; },
      onMessage: { addListener(fn) { handle = fn; } } },
    contextMenus: { onClicked: event },
  },
  fetch: async () => ({ ok: true, json: async () => ({ version: "0.4.10" }) }),
});
for (let n = 0; n < 2; n++)
  assert.ok((await new Promise(reply => handle({}, {}, reply))).newer);
assert.equal(reloads, 1);
console.log("MidLibrary detail/list and extension reload passed");
