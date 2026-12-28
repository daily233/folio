(() => {
  let last,
    active,
    enabled = false;
  const button = document.createElement("button");
  button.type = "button";
  button.textContent = "＋ Folio";
  const toast = document.createElement("div");
  for (const el of [button, toast])
    el.style.cssText =
      "all:initial;position:fixed;z-index:2147483647;background:#17191f;color:#fff;cursor:pointer;border-radius:7px;padding:7px 11px;font:13px system-ui;box-shadow:0 2px 14px #0006";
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
    return text.replace(/(?:Prompt\s+)?Copied!/gi, "")
      .replace(/(?:--sref\s*)?\[click to copy\]/gi, "").trim();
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
  async function fetchStyle(clip) {
    if (!clip.prompt && /^\/library\/?$/.test(location.pathname) &&
        new URL(clip.pageUrl).origin === location.origin &&
        /^\/library\/[^/]+\/?$/.test(new URL(clip.pageUrl).pathname)) {
      try {
        const response = await fetch(clip.pageUrl, {
          credentials: "include", mode: "same-origin", signal: AbortSignal.timeout(2500),
        });
        if (response.ok) {
          const doc = new DOMParser().parseFromString(await response.text(), "text/html");
          clip.prompt = sample(doc);
        }
      } catch { /* Keep card metadata if the detail page is unavailable. */ }
    }
  }
  function completeStyle(clip, img) {
    clip.prompt = cleanPrompt(clip.prompt);
    clip.sref = clip.prompt.match(/--sref\s+(\d+|https?:\S+)(?=\s|$)/i)?.[1] || "";
    if (!clip.sref) {
      const version = img?.alt?.match(/Midjourney V[\d.]+/i)?.[0];
      const name = cleanPrompt(clip.title).replace(/\s*\(SREF codes\).*$/i, "");
      const style = name + (version && !name.includes(version) ? " (" + version + ")" : "");
      if (name && !clip.prompt.includes(name))
        clip.prompt = [clip.prompt, style].filter(Boolean).join(" · ");
    }
  }
  function extract(img, src) {
    const site = Object.keys(sites).find(
      (k) => location.hostname === k || location.hostname.endsWith("." + k),
    );
    const sourceSite = sites[site] || location.hostname;
    const mid = site === "midlibrary.io";
    const root =
      (mid && img?.closest(".cp-card, .sp-sample, .ml-style, .thin-cell, [data-style], [data-tile], figure, article, main")) ||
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
          document.querySelector(special[i])?.innerText?.trim()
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
      .map((n) => n.innerText?.trim())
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
    const url = new URL(raw, location.href);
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
          (root.innerText || document.body.innerText).match(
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
  let timer;
  async function collect(img, src) {
    button.remove();
    try {
      const clip = extract(img, src);
      if (clip.sourceSite === "MidLibrary") {
        if (/^\/library\/?$/.test(location.pathname)) await fetchStyle(clip);
        completeStyle(clip, img);
      }
      let result = await chrome.runtime.sendMessage({ clip });
      if (result.retryImage) {
        try {
          const imageBase64 = await browserImage(clip.imageUrl, img);
          result = await chrome.runtime.sendMessage({ clip: { ...clip, imageBase64 } });
        } catch {
          // Preserve the original diagnostic if the browser also denies access.
        }
      }
      toast.textContent =
        result.error || (result.duplicate ? "✓ 已入库" : "✓ 已收入 Folio");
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
      last = e.target instanceof HTMLImageElement ? e.target : null;
    },
    true,
  );
  chrome.runtime.onMessage.addListener((msg, _sender, reply) => {
    if (msg.collect) {
      reply({ accepted: true });
      void collect(last, msg.collect);
    }
  });
  function refresh() {
    chrome.runtime
      .sendMessage({ hover: true })
      .then((v) => {
        enabled = v.hover;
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
    if (e.isTrusted) void collect(active, active.currentSrc);
  };
})();
