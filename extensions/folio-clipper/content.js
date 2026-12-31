(() => {
  let last, lastSrc,
    active,
    enabled = false;
  const button = document.createElement("button");
  button.type = "button";
  button.textContent = "＋ Folio";
  const toast = document.createElement("div");
  for (const el of [button, toast]) {
    el.translate = false;
    el.setAttribute("translate", "no");
    el.className = "notranslate";
    el.style.cssText =
      "all:initial;position:fixed;z-index:2147483647;background:#17191f;color:#fff;cursor:pointer;border-radius:7px;padding:7px 11px;font:13px system-ui;box-shadow:0 2px 14px #0006";
  }
  toast.style.right = "18px";
  toast.style.bottom = "18px";
  const sites = {
    "midlibrary.io": "MidLibrary",
    "midjourney.com": "Midjourney",
    "artstation.com": "ArtStation",
    "fab.com": "Fab",
    "80.lv": "80 Level",
    "behance.net": "Behance",
    "cosmos.so": "Cosmos",
    "savee.it": "Savee",
    "pinterest.com": "Pinterest",
    "civitai.com": "Civitai",
    "film-grab.com": "FilmGrab",
    "shotdeck.com": "ShotDeck",
  };
  function cleanPrompt(text) {
    return text.replace(/(?:Prompt\s+)?Copied!|(?:提示词)?已复制[！!]?/gi, "")
      .replace(/(?:--sref\s*)?\[(?:click to copy|点击复制)\]/gi, "").trim();
  }
  function sample(root) {
    for (const sel of [".cp-prompt-text", ".sp-prompt .answer-idle", ".sp-prompt"]) {
      const node = root.querySelector(sel);
      if (!node) continue;
      const copy = node.cloneNode(true);
      copy.querySelectorAll(".answer-done").forEach((n) => n.remove());
      const prompt = cleanPrompt(copy.textContent);
      if (prompt) return prompt;
    }
    return "";
  }
  const tabSelector = ".sp-tab:not([hidden])";
  const detailPath = /^\/library\/[^/]+\/?$/;
  const samples = ".cp-card, .sp-sample, .sp-app";
  const cards = ".ml-style, .ml-style-card";
  function stylePalette(doc, tab = doc.querySelector(tabSelector)) {
    const colors = new Set();
    for (const scope of [tab, doc]) {
      if (!scope) continue;
      for (const node of scope.querySelectorAll(".sp-colour")) {
        if (node.closest(".sp-tab[hidden]")) continue;
        const hex = node.style.getPropertyValue("--c").trim().toLowerCase();
        if (/^#[a-f0-9]{6}$/.test(hex)) colors.add(hex);
        if (colors.size === 8) break;
      }
      if (colors.size) break;
    }
    return [...colors];
  }
  function copyButton(img) {
    if (!img || img.closest(".sp-tab[hidden]")) return;
    const card = img.closest(cards);
    for (let example = img.closest(samples); example; example = example.parentElement?.closest(samples)) {
      if (card && !card.contains(example)) break;
      const prompt = example.querySelector("button.cp-prompt");
      if (prompt) return prompt;
      if (example.matches?.(".cp-card")) break;
    }
    if (card) return card.querySelector("button.ml-style-copy-prompt-link");
    if (img.closest(samples) && !img.closest(".sp-hero, .sp-q, .sp-renders")) return;
    const tab = img.closest(tabSelector);
    if (!tab && !img.closest(".sp-hero, .sp-q, .sp-renders")) return;
    const scope = tab || document.querySelector(tabSelector) || document;
    const actions = [...scope.querySelectorAll("button.sp-action")].filter(b =>
      !b.closest("[hidden],a[href],.sp-like,.sp-share") &&
      !b.matches?.("[class*=external],[class*=share],[data-action*=like],[data-action*=share],[onclick*=open],[formaction],[data-href]"));
    return actions.find(b => b.matches?.('[data-action*=copy],[class*=copy],[data-clipboard-text],[aria-label*=copy i]')) ||
      actions.find(b => b.querySelector(".answer-done")) ||
      actions.find(b => /copy\s+(prompt|sref\s+code)|复制(?:提示词|提示|代码|sref)/i.test(b.textContent));
  }
  async function copyStyle(btn) {
    const delay = ms => new Promise(resolve => setTimeout(resolve, ms));
    const read = async () => {
      try {
        return await Promise.race([navigator.clipboard.readText(), delay(150).then(() => null)]);
      } catch { return null; }
    };
    try {
      const done = () => !!btn.querySelector(".answer-done")?.getClientRects?.().length ||
        /copied!|已复制/i.test(btn.innerText || "");
      const before = await read();
      const alreadyDone = done();
      btn.click();
      const deadline = Date.now() + 800;
      for (let i = 0; i < 16 && Date.now() < deadline; i++) {
        await delay(50);
        const text = await read();
        if (!text || /\[(?:click to copy|点击复制)\]/i.test(text)) continue;
        const prompt = cleanPrompt(text);
        if (prompt && ((before !== null && before !== text) || (!alreadyDone && done()))) {
          return prompt;
        }
      }
    } catch { /* Keep DOM metadata when the public action is unavailable. */ }
  }
  function isTranslated(doc) {
    return /\btranslated-(ltr|rtl)\b/.test(doc.documentElement?.className || "") ||
      !!doc.querySelector("font > font, font[style*='vertical-align: inherit'], [data-google-translate]");
  }

  const originals = new Map();
  function originalPage(url) {
    if (new URL(url).origin !== location.origin) return;
    const cached = originals.get(url);
    if (cached && Date.now() < cached.expires) return cached.task;
    const task = (async () => {
      try {
        const response = await fetch(url, {
          credentials: "include", mode: "same-origin", cache: "force-cache",
          signal: AbortSignal.timeout(2500),
        });
        if (response.ok) {
          const doc = new DOMParser().parseFromString(await response.text(), "text/html");
          if (doc?.head && !doc.querySelector("base[href]")) {
            const base = doc.createElement("base");
            base.href = url;
            doc.head.prepend(base);
          }
          return doc;
        }
      } catch { /* Dynamic pages can still supply attributes and structured data. */ }
    })();
    if (originals.size >= 4) originals.delete(originals.keys().next().value);
    originals.set(url, { task, expires: Date.now() + 30000 });
    return task;
  }

  function stableFields(doc, img) {
    const root = img?.closest("article,figure,[data-prompt],[data-style-name],.ml-style,.cp-card") || doc;
    const data = key => img?.getAttribute?.(key) || root.getAttribute?.(key) ||
      root.querySelector("[" + key + "]")?.getAttribute?.(key);
    const meta = key => doc.querySelector('meta[property="' + key + '"],meta[name="' + key + '"]')?.content;
    const records = [];
    for (const script of doc.querySelectorAll('script[type="application/ld+json"]')) {
      try {
        const value = JSON.parse(script.textContent);
        records.push(...[value].flat().flatMap(v => v?.["@graph"] || v));
      } catch { /* Ignore malformed markup. */ }
    }
    const ld = records.find(v => v?.prompt || v?.["@type"] === "ImageObject") ||
      records.find(v => v?.headline || v?.name || v?.keywords || v?.negativePrompt || v?.description) || {};
    const author = [ld.author || ld.creator].flat()[0];
    const keywords = data("data-tags") || ld.keywords || meta("keywords") || "";
    return {
      title: data("data-style-name") || data("data-title") || meta("og:title") || meta("twitter:title") || ld.headline || ld.name,
      author: data("data-author") || meta("author") || meta("article:author") || author?.name || author,
      tags: String(keywords).split(/[,;]/).map(t => t.trim()).filter(Boolean).slice(0, 20),
      prompt: data("data-prompt") || ld.prompt,
      description: ld.description || meta("description") || meta("og:description"),
      negativePrompt: data("data-negative-prompt") || ld.negativePrompt,
    };
  }

  async function restoreOriginal(clip, img, src, translated) {
    const doc = await originalPage(clip.pageUrl);
    const mid = clip.sourceSite === "MidLibrary";
    if (doc && mid) {
      const palette = stylePalette(doc);
      if (palette.length && !clip.palette?.length) clip.palette = palette;
    }
    if (!translated) {
      if (doc && mid) clip.prompt ||= sample(doc.querySelector(tabSelector) || doc);
      return;
    }
    const live = stableFields(document, img);
    const match = doc && [...doc.querySelectorAll("img")].find(n =>
      [n.src, n.dataset?.src, n.dataset?.original].some(url => url && (url === src || url === img?.src)));
    const raw = doc ? extract(match, src, doc) : {};
    const fields = doc ? stableFields(doc, match) : {};
    const first = (...values) => values.find(v => typeof v === "string" && v.trim())?.trim() || "";
    clip.title = first(raw.title !== doc?.title && raw.title, fields.title, live.title, doc?.title, img?.alt);
    clip.author = first(raw.author, fields.author, live.author);
    clip.tags = raw.tags?.length ? raw.tags : fields.tags?.length ? fields.tags : live.tags;
    const tabPrompt = mid && doc && !match && sample(doc.querySelector(tabSelector) || doc);
    clip.prompt = cleanPrompt(first(fields.prompt, tabPrompt, raw.prompt, live.prompt, fields.description, live.description));
    clip.negativePrompt = first(fields.negativePrompt, raw.negativePrompt, live.negativePrompt);
    clip.sref = clip.prompt.match(/--sref\s+(.+?)(?=\s+--|$)/s)?.[1] || "";
  }
  function completeStyle(clip, img) {
    clip.prompt = cleanPrompt(clip.prompt);
    clip.sref = clip.prompt.match(/--sref\s+(https?:\S+|[\w]+(?:-[\w]+)*)(?=\s|$)/i)?.[1] || "";
    if (!clip.sref) {
      const version = img?.alt?.match(/Midjourney V[\d.]+/i)?.[0];
      const name = cleanPrompt(clip.title).replace(/\s*\(SREF codes\).*$/i, "");
      const style = name + (version && !name.includes(version) ? " (" + version + ")" : "");
      if (name && !clip.prompt.includes(name))
        clip.prompt = [clip.prompt, style].filter(Boolean).join(" · ");
    }
  }
  function extract(img, src, document = globalThis.document) {
    const site = Object.keys(sites).find(
      (k) => location.hostname === k || location.hostname.endsWith("." + k),
    );
    const sourceSite = sites[site] || location.hostname;
    const mid = site === "midlibrary.io";
    const root =
      (mid && (img?.closest(cards) || img?.closest(samples) || img?.closest(".sp-hero, .sp-q, .sp-renders, .thin-cell, [data-style], [data-tile], figure, article, main"))) ||
      img?.closest(
        'article,figure,[role="dialog"],[data-testid*="pin"],[class*="project"],[class*="card"]',
      ) || document;
    const read = (selector) => {
      const node = root.querySelector(selector);
      return (node?.innerText || node?.textContent)?.trim() || "";
    };
    const meta = (name) =>
      document.querySelector(
        'meta[property="' + name + '"],meta[name="' + name + '"]',
      )?.content || "";
    const special = {
      "midlibrary.io": ['[data-style-name],.style-name,[class*="title"],h3', '[rel=author],.artist-name'],
      "fab.com": ['[class*="listingTitle"]', 'a[href*="/sellers/"]'],
      "80.lv": ["h1", 'a[href*="/author/"]'],
      "behance.net": ['[class*="ProjectTitle"]', '[class*="Owner"] a'],
      "cosmos.so": ['[class*="title"]', 'a[href*="/user/"]'],
      "savee.it": ['[class*="title"]', '[class*="user"] a'],
      "pinterest.com": [
        '[data-test-id="pinTitle"]',
        '[data-test-id="creator-profile-name"]',
      ],
      "civitai.com": ["h1", 'a[href*="/user/"]'],
      "film-grab.com": [".entry-title", ".author a"],
      "shotdeck.com": ['[class*="film-title"]', '[class*="cinematographer"]'],
      "artstation.com": [".project-title", ".artist-name"],
      "midjourney.com": ["h1", 'a[href*="/profiles/"]'],
    }[site];
    const field = (i) =>
      special
        ? read(special[i]) ||
          document.querySelector(special[i])?.textContent?.trim()
        : "";
    const title =
      (mid && (read(".ml-style-name") || read(".thin-caption-link") || document.querySelector("h1")?.textContent?.trim())) ||
      field(0) ||
      read("h1,h2,figcaption") ||
      meta("og:title") ||
      img?.alt ||
      document.title;
    const author =
      field(1) ||
      read(
        '[rel=author],[data-testid*=author],[class*=author],[class*=username],a[href*="/profile/"],a[href*="/users/"],a[href^="/@"]',
      ) ||
      meta("author") ||
      meta("article:author");
    const tags = [
      ...root.querySelectorAll('a[href*="/tags/"],[rel=tag],[class*=software]'),
    ]
      .map((n) => (n.innerText || n.textContent)?.trim())
      .filter((t) => t && t.length < 64)
      .slice(0, 20);
    const candidates = [
      ...(img?.srcset || "").split(",").map((s) => s.trim().split(/\s+/)),
    ].sort((a, b) => parseFloat(b[1]) - parseFloat(a[1]));
    const link = img?.closest("a")?.href;
    let raw =
      img?.dataset.original ||
      img?.dataset.full ||
      img?.dataset.srcOriginal ||
      (link && /\.(png|jpe?g|webp)(\?|$)/i.test(link) ? link : "") ||
      candidates[0]?.[0] ||
      src;
    if (
      site &&
      root === document &&
      meta("og:image") &&
      new URL(meta("og:image"), location.href).pathname.split("/").pop() ===
        new URL(src, location.href).pathname.split("/").pop() &&
      +meta("og:image:width") > img?.naturalWidth
    )
      raw = meta("og:image");
    const url = new URL(imageUrl(raw) || src, location.href);
    if (site === "behance.net" && url.hostname.endsWith(".behance.net"))
      url.pathname = url.pathname.replace(/\/(?:404|808|1400)\//, "/max_3840/");
    if (site === "fab.com" && url.hostname.endsWith(".epicgames.com")) {
      for (const key of ["width", "height", "w", "h"])
        url.searchParams.delete(key);
    }
    let prompt = read(
      '[data-testid="prompt"],[class*="promptText"],[data-prompt]',
    );
    let pageUrl = location.href;
    if (mid) {
      const category = read(".ml-style-category") || read(".thin-caption-kind");
      if (category) tags.push(category);
      const href = root.querySelector("a.ml-style-link, a.thin-caption-link")?.href ||
        (root.dataset?.tile && "/library/" + encodeURIComponent(root.dataset.tile));
      if (href) {
        const target = new URL(href, location.href);
        if (target.origin === location.origin && /^\/library\/[^/]+\/?$/.test(target.pathname))
          pageUrl = target.href;
      }
      const style = read(".ml-style-name") || read(".thin-caption-link") ||
        read('[data-style-name],.style-name,[class*="style-title"]') || img?.alt || title;
      if (style) tags.push(cleanPrompt(style));
      let parent = img?.parentElement;
      prompt = "";
      while (parent && parent !== root && parent !== document.body) {
        prompt = sample(parent);
        if (prompt) break;
        parent = parent.parentElement;
      }
      prompt = prompt || sample(root) || cleanPrompt(root.querySelector("[data-prompt]")?.dataset.prompt ||
        prompt || (img?.alt?.includes("--") ? img.alt : ""));
    }
    if (site === "midjourney.com") {
      prompt =
        prompt ||
        read('[class*="prompt"],[class*="Prompt"]') ||
        img?.alt ||
        meta("og:description");
      for (const flag of ["sref", "p", "ar", "stylize"]) {
        const value = root
          .querySelector('[data-parameter="' + flag + '"]')
          ?.textContent?.trim();
        if (value && !prompt.split(/\s+/).includes("--" + flag)) {
          prompt += " --" + flag + " " + value.replace(/^--\S+\s*/, "");
        }
      }
      if (url.hostname === "cdn.midjourney.com")
        url.pathname = url.pathname.replace(
          /_(?:384|640|1024)_[A-Za-z]+\.(webp|png|jpe?g)$/,
          ".png",
        );
    }
    if (site === "artstation.com") {
      url.pathname = url.pathname.replace(
        /\/(small|micro|medium|smaller|small_square|medium_square)\//,
        "/large/",
      );
      tags.push(
        ...(
          (root.innerText || document.body?.innerText || root.textContent || "").match(
            /Unreal Engine(?: 5)?|Blender|ZBrush|Maya|Substance Painter/gi,
          ) || []
        ).slice(0, 10),
      );
    }
    if (site === "pinterest.com" && url.hostname.endsWith(".pinimg.com"))
      url.pathname = url.pathname.replace(/^\/\d+x[^/]*\//, "/originals/");
    if (site === "civitai.com" && url.hostname === "image.civitai.com")
      url.pathname = url.pathname.replace(/\/width=\d+\//, "/original=true/");
    return {
      ...(mid && detailPath.test(location.pathname) && pageUrl === location.href &&
        !img?.closest(cards) ? { palette: stylePalette(document, img?.closest(tabSelector) || undefined) } : {}),
      imageUrl: url.href,
      pageUrl,
      title,
      author,
      sourceSite,
      tags: [...new Set(tags)],
      prompt,
      negativePrompt: read('[class*="negativePrompt"]'),
      sref: prompt.match(/--sref\s+(.+?)(?=\s+--|$)/s)?.[1] || "",
    };
  }
  async function browserImage(url, img) {
    const limit = 32 * 1024 * 1024;
    let blob;
    try {
      const response = await fetch(url, { credentials: "include" });
      if (!response.ok || !response.headers.get("content-type")?.startsWith("image/"))
        throw Error("图片不可用");
      if (Number(response.headers.get("content-length")) > limit) throw Error("图片过大");
      blob = await response.blob();
    } catch {
      if (!img?.naturalWidth || img.naturalWidth * img.naturalHeight > 40000000)
        throw Error("无法读取原图");
      const canvas = document.createElement("canvas");
      canvas.width = img.naturalWidth;
      canvas.height = img.naturalHeight;
      canvas.getContext("2d").drawImage(img, 0, 0);
      blob = await new Promise((resolve) => canvas.toBlob(resolve, "image/png"));
    }
    if (!blob?.size || blob.size > limit) throw Error("图片大小无效");
    return new Promise((resolve, reject) => {
      const reader = new FileReader();
      reader.onload = () => resolve(reader.result);
      reader.onerror = reject;
      reader.readAsDataURL(blob);
    });
  }
  function safeSend(message) {
    const stale = () => {
      enabled = false;
      button.remove();
      return null;
    };
    try {
      if (!globalThis.chrome?.runtime?.id) return Promise.resolve(stale());
      return Promise.resolve(chrome.runtime.sendMessage(message)).catch(stale);
    } catch {
      return Promise.resolve(stale());
    }
  }

  let point;
  function imageUrl(value) {
    if (typeof value !== "string" || !value.trim()) return "";
    try {
      const url = new URL(value, location.href);
      return /^https?:$/.test(url.protocol) ? url.href : "";
    } catch { return ""; }
  }

  function findImageAt(x, y, target) {
    const direct = el => el instanceof HTMLImageElement && !el.matches?.(".dp-cloud") &&
      (imageUrl(el.currentSrc) || imageUrl(el.src));
    const src = direct(target);
    if (src) return { img: target, src };
    const stack = (document.elementsFromPoint?.(x, y) || []).filter(el => el !== button && el !== toast);
    const modal = target?.closest?.('dialog[open], [role="dialog"]') ||
      target?.parentElement?.closest('[class*="lightbox" i], [class*="modal" i], [class*="enlarge" i]');
    const area = el => {
      const r = el.getBoundingClientRect?.();
      if (!r || r.width < 40 || r.height < 40 || x < r.left || x >= r.right || y < r.top || y >= r.bottom) return 0;
      const style = getComputedStyle(el);
      return style.visibility === "hidden" || style.opacity === "0" || style.display === "none" ? 0 : r.width * r.height;
    };
    function largest(nodes) {
      let best, size = 0;
      for (const img of nodes) {
        const src = direct(img);
        if (!src) continue;
        const pixels = area(img);
        if (pixels > size) {
          best = { img, src };
          size = pixels;
        }
      }
      return best;
    }
    const hit = largest(modal ? stack.filter(el => modal.contains(el)) : stack);
    if (hit) return hit;
    // Images with pointer-events:none are absent from elementsFromPoint.
    const scope = modal || target?.parentElement || target;
    if (scope && scope !== document.body && scope !== document.documentElement) {
      const nested = largest(scope.querySelectorAll?.("img") || []);
      if (nested) return nested;
    }
    for (const el of new Set([target, ...stack])) {
      if (!el || el === button || el === toast || el === document.body || el === document.documentElement ||
          el.matches?.(".dp-cloud") || (modal && !modal.contains(el)) || !area(el)) continue;
      const css = getComputedStyle(el).backgroundImage || "";
      for (const match of css.matchAll(/url\(\s*(?:"([^"]+)"|'([^']+)'|([^)]*))\s*\)/gi)) {
        const src = imageUrl(match[1] || match[2] || match[3]);
        if (src) return { img: el, src };
      }
    }
  }

  function pageVideos() {
    const videos = [];
    function visit(root) {
      for (const video of root.querySelectorAll("video")) videos.push(video);
      for (const host of root.querySelectorAll("*")) {
        if (host.shadowRoot) visit(host.shadowRoot);
      }
    }
    visit(document);
    return videos;
  }
  function findVideo(point) {
    const videos = pageVideos();
    const visible = video => {
      const r = video.getBoundingClientRect();
      const style = getComputedStyle(video);
      return r.width > 0 && r.height > 0 && r.bottom > 0 && r.right > 0 &&
        r.left < innerWidth && r.top < innerHeight &&
        style.visibility !== "hidden" && style.opacity !== "0";
    };
    if (point) {
      const { x, y } = point;
      const hit = document.elementsFromPoint(x, y)
        .find(el => el.tagName === "VIDEO" && visible(el));
      if (hit) return hit;
    }
    const score = video => {
      const r = video.getBoundingClientRect();
      const inside = point && point.x >= r.left && point.x < r.right &&
        point.y >= r.top && point.y < r.bottom;
      return (inside ? 2e12 : 0) + (video.paused ? 0 : 1e12) + r.width * r.height;
    };
    return videos.filter(visible).sort((a, b) => score(b) - score(a))[0];
  }

  function timestamp(seconds) {
    const pad = n => String(n).padStart(2, "0");
    const hours = Math.floor(seconds / 3600);
    return (hours ? hours + ":" : "") + pad(Math.floor(seconds / 60) % 60) + ":" + pad(seconds % 60);
  }

  function videoInfo(video) {
    const page = new URL(location.href);
    const seconds = Math.max(0, Math.floor(video.currentTime || 0));
    const stamp = timestamp(seconds);
    const query = selector => document.querySelector(selector)?.textContent?.trim();
    const tencent = /(^|\.)v\.qq\.com$/i.test(page.hostname);
    const qqTitle = tencent && (query(".video_title") || query(".player_title") ||
      document.querySelector('meta[property="og:title"]')?.content);
    let title = (qqTitle || query(".video-title") || query("h1.ytd-watch-metadata") || query("h1") ||
      document.querySelector('meta[property="og:title"]')?.content || document.title)
      .replace(/\s*[-_|｜–—]\s*(?:哔哩哔哩(?:_bilibili)?|bilibili|YouTube|Vimeo)\s*$/i, "").trim();
    if (tencent) {
      title = title.replace(/(?:\s*[-_|｜–—]\s*(?:腾讯视频|高清(?:1080P)?在线观看平台))+\s*$/i, "").trim();
    }
    const qqPart = tencent && (query(".episode-list .current, .episode-item.active, .mod_episode .current, .episode-number.is-active") ||
      document.title.match(/第\s*\d+\s*集/)?.[0]);
    const part = qqPart || query("#multi_page .on .part, .video-pod__item.active, .episode-item.active, .multi-page .active");
    const p = page.searchParams.get("p");
    const episode = (qqPart && /^\d+$/.test(qqPart) && "第" + qqPart + "集") || part?.match(/P\d+|第\s*\d+\s*集/i)?.[0] ||
      (/^\d+$/.test(p) ? "P" + p : part?.slice(0, 48));
    const label = [title, episode && !title.includes(episode) && episode].filter(Boolean).join(" ");
    page.searchParams.set("t", String(seconds));
    return { title: label + " · " + stamp, pageUrl: page.href, sourceSite: page.hostname, tags: [stamp, label] };
  }

  function captureVideo(frame, shortcut) {
    const video = findVideo(shortcut ? null : point);
    if (!video) throw Error("未找到可见视频，请在播放器上右键");
    const clip = videoInfo(video);
    if (!frame) {
      const advice = "浏览器扩展无法直接下载原片，请改用「抓取视频当前帧到 Folio」参考画面。";
      if (video.mediaKeys) throw Error("该视频受 DRM 加密保护。" + advice);
      const bv = /(^|\.)bilibili\.com$/i.test(location.hostname) &&
        location.pathname.match(/^\/video\/(BV[a-z0-9]+)/i)?.[1];
      const direct = [video.currentSrc, video.src, ...[...video.querySelectorAll("source")].map(el => el.src)]
        .find(src => /^https?:\/\//i.test(src) && !/\.(m3u8|mpd)([?#]|$)/i.test(src));
      if (bv) {
        const url = new URL("https://www.bilibili.com/video/" + bv);
        const part = new URL(location.href).searchParams.get("p");
        if (/^\d+$/.test(part)) url.searchParams.set("p", part);
        clip.imageUrl = url.href;
      } else if (/^blob:|\.(m3u8|mpd)([?#]|$)/i.test(video.currentSrc || video.src)) {
        throw Error("检测到分片流或流媒体保护（如腾讯视频正片）。" + advice);
      } else if (direct) clip.imageUrl = direct;
      else throw Error("未找到可下载的视频直链。" + advice);
      clip.video = true;
      return { clip };
    }
    if (!video.videoWidth || !video.videoHeight || video.readyState < 2)
      throw Error("请先播放视频再抓取当前帧");
    const source = new URL(clip.pageUrl);
    source.hash = "folio-frame-" + Math.round(video.currentTime * 1000);
    clip.imageUrl = source.href;
    const canvas = document.createElement("canvas");
    canvas.width = video.videoWidth;
    canvas.height = video.videoHeight;
    try {
      canvas.getContext("2d").drawImage(video, 0, 0);
      clip.imageBase64 = canvas.toDataURL("image/png");
      if (!clip.imageBase64.startsWith("data:image/png;")) throw Error("视频帧尺寸超限");
      return { clip };
    } catch (e) {
      if (e.name !== "SecurityError") throw e;
      // Only crop when we can map this frame to the top-level viewport.
      let { left, top, width, height } = video.getBoundingClientRect();
      let owner = window;
      while (owner !== owner.top) {
        const frame = owner.frameElement;
        if (!frame) throw Error("跨域嵌入视频无法定位，请打开视频原页再抓取");
        const rect = frame.getBoundingClientRect();
        left += rect.left + frame.clientLeft;
        top += rect.top + frame.clientTop;
        owner = owner.parent;
      }
      return { clip, rect: { left, top, width, height, dpr: owner.devicePixelRatio,
        viewportWidth: owner.innerWidth, viewportHeight: owner.innerHeight } };
    }
  }

  let timer;
  async function collect(img, src, target) {
    button.remove();
    try {
      const clip = extract(img, src);
      if (target === "active_board") clip.target = target;
      const mid = clip.sourceSite === "MidLibrary";
      const translated = isTranslated(document);
      const btn = mid && copyButton(img);
      // Start native copy during the user gesture, before waiting on the network.
      const copied = btn && !btn.disabled && copyStyle(btn);
      if (translated || (mid && detailPath.test(new URL(clip.pageUrl).pathname))) {
        await restoreOriginal(clip, img, src, translated);
      }
      if (mid) {
        if (copied) clip.prompt = (await copied) || clip.prompt;
        completeStyle(clip, img);
      }
      let result = await safeSend({ clip });
      if (!result) return;
      if (result.retryImage) {
        try {
          const imageBase64 = await browserImage(clip.imageUrl, img);
          result = await safeSend({ clip: { ...clip, imageBase64 } });
        } catch {
          // Preserve the original diagnostic if the browser also denies access.
        }
      }
      if (!result) return;
      toast.textContent =
        result.error || (result.target === "active_board" ? "✓ 已直投到当前画布" :
          result.fallback === "library" ? "未打开画布，已收录到素材库" :
          result.duplicate ? "✓ 已入库" : "✓ 已收入 Folio");
    } catch {
      toast.textContent = "剪藏失败，请检查 Folio";
    }
    document.documentElement.append(toast);
    clearTimeout(timer);
    timer = setTimeout(() => toast.remove(), 3000);
  }
  document.addEventListener(
    "contextmenu",
    (e) => {
      point = { x: e.clientX, y: e.clientY };
      const hit = findImageAt(point.x, point.y, e.target);
      last = hit?.img || e.target;
      lastSrc = hit?.src;
      reportVideo();
    },
    true,
  );
  chrome.runtime.onMessage.addListener((msg, _sender, reply) => {
    if (msg.checkVideo) {
      reportVideo();
      reply({ accepted: true });
      return;
    }
    if (msg.videoAction) {
      try { reply(captureVideo(msg.videoAction === "frame", msg.shortcut)); }
      catch (e) { reply({ error: e.message }); }
      return;
    }
    if ("collect" in msg) {
      reply({ accepted: true });
      const hit = lastSrc ? { img: last, src: lastSrc } : point && findImageAt(point.x, point.y, last);
      const src = hit?.src || imageUrl(msg.collect);
      if (src) {
        void collect(hit?.img || (last instanceof HTMLImageElement ? last : null), src, msg.target);
        return;
      }
      showStatus("当前位置未检测到图片");
      return;
    }
    if (msg.videoStatus) {
      showStatus(msg.videoStatus);
      reply({ accepted: true });
    }
  });
  function showStatus(text) {
    toast.textContent = text;
    document.documentElement.append(toast);
    clearTimeout(timer);
    timer = setTimeout(() => toast.remove(), 3500);
  }
  let lightVideo;
  function videoState() {
    lightVideo = Boolean(document.querySelector("video"));
    return { videoPresence: lightVideo || pageVideos().length > 0, focused: document.hasFocus?.() };
  }
  function reportVideo() {
    void safeSend(videoState());
  }
  if (typeof MutationObserver !== "undefined") {
    let pending;
    new MutationObserver(() => {
      if (pending) return;
      pending = setTimeout(() => {
        pending = null;
        if (Boolean(document.querySelector("video")) !== lightVideo) reportVideo();
      }, 250);
    }).observe(document.documentElement, { childList: true, subtree: true });
    window.addEventListener("pagehide", () => void safeSend({ videoPresence: false }));
  }
  function refresh() {
    safeSend({ hover: true, ...videoState() })
      .then((v) => {
        enabled = Boolean(v?.hover);
        if (!enabled) button.remove();
      })
      .catch(() => {});
  }
  refresh();
  window.addEventListener("focus", refresh);
  document.addEventListener(
    "pointerover",
    (e) => {
      if (e.target === button) return;
      button.remove();
      if (!enabled || !(e.target instanceof HTMLImageElement)) return;
      const rect = e.target.getBoundingClientRect();
      if (rect.width < 120 || rect.height < 80) return;
      active = e.target;
      button.style.top = Math.max(4, rect.top + 6) + "px";
      button.style.left = Math.min(innerWidth - 88, rect.right - 84) + "px";
      document.documentElement.append(button);
    },
    true,
  );
  window.addEventListener("scroll", () => button.remove(), true);
  button.onclick = (e) => {
    if (!e.isTrusted) return;
    const src = imageUrl(active.currentSrc || active.src);
    if (src && !active.matches(".dp-cloud")) void collect(active, src);
    else showStatus("当前位置未检测到图片");
  };
})();
