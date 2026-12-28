const $ = (id) => document.getElementById(id);
$("version").textContent = "v" + chrome.runtime.getManifest().version;
$("reload").onclick = () => chrome.runtime.reload();
async function load() {
  const p = await chrome.storage.local.get({
    port: 41595,
    token: "",
    folderId: "",
    hover: false,
  });
  $("port").value = p.port;
  $("token").value = p.token;
  $("hover").checked = p.hover;
  const s = await chrome.runtime.sendMessage({});
  $("update").hidden = !s.newer;
  $("state").style.color = s.error ? "#ffa591" : "#7af0bf";
  $("state").textContent =
    s.error ||
    "● " +
      s.library +
      " · " +
      (s.cloudFirstIngest ? "云盘优先防加密" : "本地优先");
  $("folder").length = 1;
  function add(nodes) {
    for (const n of nodes) {
      $("folder").add(new Option(n.relativePath, n.id));
      add(n.children);
    }
  }
  if (!s.error) {
    add(s.folders);
    $("folder").value = p.folderId;
  }
}
$("folder").onchange = () =>
  chrome.storage.local.set({ folderId: $("folder").value });
$("hover").onchange = () =>
  chrome.storage.local.set({ hover: $("hover").checked });
$("save").onclick = async () => {
  await chrome.storage.local.set({
    port: Number($("port").value),
    token: $("token").value.trim(),
  });
  await load();
};
load();
