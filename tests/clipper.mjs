// Exercise the real content script with a minimal extension/DOM fixture.
import { readFileSync } from "node:fs";
import { runInNewContext } from "node:vm";
import assert from "node:assert/strict";
const js = readFileSync(
  new URL("../extensions/folio-clipper/content.js", import.meta.url),
  "utf8",
);
function clip(host, src, alt = "", srcset = "") {
  let context, receive, saved;
  class Image {
    dataset = {};
    closest() {
      return null;
    }
  }
  const img = Object.assign(new Image(), { alt, srcset });
  const document = {
    title: "Study",
    body: { innerText: "Blender Unreal Engine 5" },
    createElement: () => ({ style: {}, remove() {} }),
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
      if (msg.clip) saved = msg.clip;
      return { hover: false };
    },
  };
  runInNewContext(js, {
    URL,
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
console.log("11 site fixtures passed");
