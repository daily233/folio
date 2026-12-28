chrome.storage.local.setAccessLevel({ accessLevel: "TRUSTED_CONTEXTS" });
chrome.runtime.onInstalled.addListener(() =>
  chrome.contextMenus.create({
    id: "folio",
    title: "收入 Folio",
    contexts: ["image"],
  }),
);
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
  return res.json();
}
chrome.runtime.onMessage.addListener((msg, sender, reply) => {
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
chrome.contextMenus.onClicked.addListener(async (info, tab) => {
  if (info.menuItemId !== "folio") return;
  try {
    await chrome.tabs.sendMessage(
      tab.id,
      { collect: info.srcUrl },
      { frameId: info.frameId },
    );
  } catch {
    const result = await call({
      imageUrl: info.srcUrl,
      pageUrl: info.pageUrl,
      title: tab.title,
      sourceSite: new URL(info.pageUrl).hostname,
    }).catch(() => null);
    chrome.action.setBadgeText({ tabId: tab.id, text: result ? "✓" : "!" });
  }
});
