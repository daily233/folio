chrome.storage.local.setAccessLevel({ accessLevel: "TRUSTED_CONTEXTS" });
chrome.runtime.onInstalled.addListener(() => {
  chrome.contextMenus.create({
    id: "folio",
    title: "收入 Folio",
    contexts: ["image", "page", "frame", "link"],
  });
  chrome.contextMenus.create({ id: "folio-board", title: "直投当前 Folio 画布", contexts: ["image", "page", "frame", "link"] });
  for (const [id, title] of [["folio-frame", "抓取视频当前帧到 Folio"], ["folio-video", "收录视频到 Folio"]])
    chrome.contextMenus.create({ id, title, visible: false, contexts: ["video", "page", "frame", "image", "link"] });
});
// Chrome menu visibility is global. Only apply the foreground tab's frame union.
const videoFrames = new Map();
let foreground;
function showVideoMenus(tabId) {
  if (tabId !== foreground) return;
  const visible = Boolean(videoFrames.get(tabId)?.size);
  for (const id of ["folio-frame", "folio-video"]) {
    // A newly installed worker can wake before menu creation has completed.
    chrome.contextMenus.update(id, { visible }, () => void chrome.runtime.lastError);
  }
}
function activate(tabId) {
  foreground = tabId;
  showVideoMenus(tabId);
  // Broadcast to every injected frame, including after worker suspension.
  chrome.tabs.sendMessage(tabId, { checkVideo: true }).catch(() => {});
}
chrome.tabs?.onActivated?.addListener(({ tabId }) => activate(tabId));
chrome.tabs?.onUpdated?.addListener((tabId, change, tab) => {
  if (change.status === "loading") {
    videoFrames.delete(tabId);
    showVideoMenus(tabId);
  } else if (change.status === "complete" && tab.active) {
    activate(tabId);
  }
});
chrome.tabs?.onRemoved?.addListener(tabId => {
  videoFrames.delete(tabId);
  if (foreground === tabId) {
    showVideoMenus(tabId);
    foreground = undefined;
  }
});
if (chrome.tabs?.onActivated) {
  chrome.tabs.query({ active: true, lastFocusedWindow: true }).then(([tab]) => {
    if (tab?.id != null && (foreground == null || foreground === tab.id)) activate(tab.id);
  }).catch(() => {});
}

const alarm = "folio-update";
function startChecks() {
  chrome.alarms.create(alarm, { periodInMinutes: 30 });
  call().catch(() => {}); // Folio may be offline.
}
chrome.runtime.onStartup.addListener(startChecks);
chrome.runtime.onInstalled.addListener(startChecks);
chrome.alarms.onAlarm.addListener(({ name }) => {
  if (name === alarm) call().catch(() => {});
});

let reloading = false;
async function checkUpdate(status) {
  const installed = chrome.runtime.getManifest().version;
  const newer = Boolean(status.version && status.version.localeCompare(installed, "en", { numeric: true }) > 0);
  if (newer) {
    const { reloadedVersion } = await chrome.storage.local.get("reloadedVersion");
    if (!reloading && reloadedVersion !== status.version) {
      reloading = true;
      try {
        await chrome.storage.local.set({ reloadedVersion: status.version });
        chrome.runtime.reload();
      } finally {
        reloading = false;
      }
    }
  }
  return { ...status, newer };
}
async function call(clip) {
  const { port, token, folderId } = await chrome.storage.local.get({
    port: 41595,
    token: "",
    folderId: "",
  });
  if (!token || !Number.isInteger(port) || port < 1 || port > 65535)
    throw Error("请设置端口和 Token");
  const res = await fetch(
    "http://127.0.0.1:" + port + "/api/clip" + (clip ? "" : "/status"),
    {
      method: clip ? "POST" : "GET",
      redirect: "error",
      headers: { "X-Folio-Token": token, "Content-Type": "application/json" },
      body: clip ? JSON.stringify({ ...clip, folderId }) : undefined,
    },
  );
  if (!res.ok)
    throw Error(
      (await res.json().catch(() => null))?.error || "连接失败 · " + res.status,
    );
  return clip ? res.json() : checkUpdate(await res.json());
}
chrome.runtime.onMessage.addListener((msg, sender, reply) => {
  if (typeof msg.videoPresence === "boolean" && sender.tab?.id != null) {
    const { id, active } = sender.tab;
    const frames = videoFrames.get(id) || new Set();
    if (msg.videoPresence) frames.add(sender.frameId ?? 0);
    else frames.delete(sender.frameId ?? 0);
    videoFrames.set(id, frames);
    if (active && (foreground == null || msg.focused)) foreground = id;
    showVideoMenus(id);
    if (!msg.hover) {
      reply({ accepted: true });
      return;
    }
  }
  if (msg.hover) {
    chrome.storage.local.get({ hover: false }).then(reply);
    return true;
  }
  if (!msg.clip && sender.tab) return false;
  call(msg.clip).then(reply, (e) =>
    reply({
      error: e.message,
      retryImage: Boolean(msg.clip && !msg.clip.imageBase64 &&
        /下载失败|\b(401|403|503)\b/.test(e.message)),
    }),
  );
  return true;
});
async function collectVideo(tab, frameId, videoAction, shortcut = false) {
  const send = data => chrome.tabs.sendMessage(tab.id, data, { frameId });
  let status, ok = false;
  try {
    const response = await send({ videoAction, shortcut });
    if (!response?.clip) throw Error(response?.error || "请刷新网页再重试");
    const { clip, rect } = response;
    if (rect) clip.imageBase64 = await visibleFrame(tab, rect);
    const result = await call(clip);
    ok = true;
    status = result.duplicate ? "✓ 已入库" : "✓ 已收入 Folio";
  } catch (error) {
    status = error.message || "视频剪藏失败";
  }
  await send({ videoStatus: status }).catch(() => {});
  await chrome.action.setBadgeText({ tabId: tab.id, text: ok ? "✓" : "!" });
}

chrome.commands.onCommand.addListener(async command => {
  if (command !== "capture-video-frame") return;
  const [tab] = await chrome.tabs.query({ active: true, currentWindow: true });
  if (tab?.id != null) await collectVideo(tab, 0, "frame", true);
});

chrome.contextMenus.onClicked.addListener(async (info, tab) => {
  if (info.menuItemId === "folio-frame" || info.menuItemId === "folio-video") {
    return collectVideo(tab, info.frameId, info.menuItemId === "folio-frame" ? "frame" : "video");
  }
  const board = info.menuItemId === "folio-board";
  if (!board && info.menuItemId !== "folio") return;
  const destination = board ? { target: "active_board" } : {};
  try {
    await chrome.tabs.sendMessage(
      tab.id,
      { collect: info.srcUrl || "", ...destination },
      { frameId: info.frameId },
    );
  } catch {
    if (!/^https?:\/\//i.test(info.srcUrl || "")) {
      await chrome.action.setBadgeText({ tabId: tab.id, text: "!" });
      return;
    }
    const result = await call({
      ...destination,
      imageUrl: info.srcUrl,
      pageUrl: info.pageUrl,
      title: tab.title,
      sourceSite: new URL(info.pageUrl).hostname,
    }).catch(() => null);
    chrome.action.setBadgeText({ tabId: tab.id, text: !result ? "!" : board ? (result.target === "active_board" ? "画布" : "入库") : "✓" });
  }
});

// Never send the tab screenshot to Folio. Only the video rectangle leaves this worker.
async function visibleFrame(tab, rect) {
  const verify = async () => {
    const [active] = await chrome.tabs.query({ active: true, windowId: tab.windowId });
    if (active?.id !== tab.id || active.url !== tab.url) throw Error("页面已切换，请重新抓取");
  };
  await verify();
  const url = await chrome.tabs.captureVisibleTab(tab.windowId, { format: "png" });
  await verify();
  const bitmap = await createImageBitmap(await (await fetch(url)).blob());
  try {
    const sx = rect.viewportWidth ? bitmap.width / rect.viewportWidth : rect.dpr;
    const sy = rect.viewportHeight ? bitmap.height / rect.viewportHeight : rect.dpr;
    const x = Math.ceil(rect.left * sx), y = Math.ceil(rect.top * sy);
    const width = Math.floor((rect.left + rect.width) * sx) - x;
    const height = Math.floor((rect.top + rect.height) * sy) - y;
    if (!(x >= 0 && y >= 0 && width > 0 && height > 0 &&
      x + width <= bitmap.width && y + height <= bitmap.height))
      throw Error("请将视频完整显示在窗口内再抓取");
    const canvas = new OffscreenCanvas(width, height);
    canvas.getContext("2d").drawImage(bitmap, x, y, width, height, 0, 0, width, height);
    const blob = await canvas.convertToBlob({ type: "image/png" });
    const bytes = new Uint8Array(await blob.arrayBuffer());
    let binary = "";
    for (let i = 0; i < bytes.length; i += 32768)
      binary += String.fromCharCode(...bytes.subarray(i, i + 32768));
    return "data:image/png;base64," + btoa(binary);
  } finally {
    bitmap.close();
  }
}
