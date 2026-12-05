const DEV_LABELS = {
  ru: {
    open: "Открыть dev", title: "Режим разработчика", file: "Выбрать JS-файл",
    name: "Название пресета", description: "Описание", public: "Опубликовать в маркете",
    auto: "Автосбор трафика", record: "Записать трафик", stop: "Остановить запись",
    export: "Скачать JSON", count: "Запросов в журнале", limit: "последние 500",
    updated: "JS-файл применён.", enable: "Включите «Разрешить пользовательские скрипты» в настройках расширения Chrome.",
    invalidFile: "Выберите файл .js размером до 256 КБ.",
    invalidName: "Введите название пресета.",
    targetClosed: "Целевая вкладка закрыта или открыла другой сайт."
  },
  en: {
    open: "Open dev tools", title: "Developer mode", file: "Choose JS file",
    name: "Preset name", description: "Description", public: "Publish to Marketplace",
    auto: "Automatically collect traffic", record: "Record traffic", stop: "Stop recording",
    export: "Download JSON", count: "Requests in log", limit: "latest 500",
    updated: "JS file applied.", enable: "Turn on Allow User Scripts in the Chrome extension settings.",
    invalidFile: "Choose a .js file up to 256 KB.",
    invalidName: "Enter a preset name.",
    targetClosed: "The target tab closed or navigated to a different site."
  }
};
const devText = (key) => DEV_LABELS[lang][key];
const params = new URLSearchParams(location.search);
const workspace = params.has("dev");
const targetId = Number(params.get("dev"));
const targetOrigin = params.get("origin");
const traffic = new Map();
const trafficLimit = 500;
let devMode = false;
let targetHost = "";
let fileHandle;
let source;
let fileTimer;
let recording = false;
let targetLost = false;

function siteOrigin(url) {
  try {
    const site = new URL(url);
    if (/^https?:$/.test(site.protocol) && !["nihilist.site", "www.nihilist.site"].includes(site.hostname)) {
      return site.origin;
    }
  } catch {}
  return null;
}

function paintDev() {
  $("dev-switch").checked = devMode;
  $("presets-view").hidden = devMode || workspace;
  $("dev-open").hidden = !devMode || workspace;
  $("dev-workspace").hidden = !devMode || !workspace;
  $("dev-open").textContent = devText("open");
  $("dev-title").textContent = devText("title");
  $("dev-target").textContent = targetHost;
  $("dev-file").textContent = devText("file");
  $("dev-name-label").textContent = devText("name");
  $("dev-description-label").textContent = devText("description");
  $("dev-public-label").textContent = devText("public");
  $("dev-auto-label").textContent = devText("auto");
  $("dev-save").textContent = text("save");
  $("dev-export").textContent = devText("export");
  paintTraffic();
}

$("dev-switch").onchange = async () => {
  try {
    await chrome.storage.local.set({ devMode: $("dev-switch").checked });
  } catch (error) {
    paintDev();
    showError("actionError", error);
  }
};

chrome.storage.onChanged.addListener((changes, area) => {
  if (area !== "local" || !changes.devMode) return;
  devMode = Boolean(changes.devMode.newValue);
  if (devMode && workspace && targetHost && !targetLost && $("dev-auto").checked) setRecording(true);
  if (!devMode && workspace) {
    const hadPreview = source !== undefined;
    stopWorkspace();
    if (hadPreview) reloadTarget().catch((error) => showError("actionError", error));
  }
  paintDev();
  if (!devMode && !workspace && user) void loadPresets();
});

$("dev-open").onclick = () => runAction($("dev-open"), null, async () => {
  const [activeTab] = await chrome.tabs.query({ active: true, currentWindow: true });
  const origin = siteOrigin(activeTab?.url);
  if (!activeTab?.id || !origin) throw new Error(text("previewError"));
  const url = new URL(chrome.runtime.getURL("extension.html"));
  url.search = new URLSearchParams({ dev: activeTab.id, origin });
  const tabs = await chrome.tabs.query({});
  const existing = tabs.find((entry) => entry.url === url.href || entry.pendingUrl === url.href);
  if (existing) await chrome.tabs.update(existing.id, { active: true });
  else await chrome.tabs.create({ url: url.href });
});

async function initWorkspace() {
  document.body.classList.add("workspace");
  reloadTargetControls();
  const target = await chrome.tabs.get(targetId).catch(() => null);
  if (!targetOrigin || siteOrigin(target?.url) !== targetOrigin) {
    loseTarget();
    return;
  }
  targetHost = new URL(targetOrigin).hostname;
  $("dev-auto").checked = Boolean((await chrome.storage.local.get("devAutoTraffic")).devAutoTraffic);
  chrome.runtime.onMessage.addListener(previewDocument);
  chrome.tabs.onRemoved.addListener((id) => {
    if (id === targetId) loseTarget();
  });
  chrome.tabs.onUpdated.addListener((id, change) => {
    if (id === targetId && change.url && siteOrigin(change.url) !== targetOrigin) loseTarget();
  });
  if (devMode && $("dev-auto").checked) setRecording(true);
  paintDev();
}

function reloadTargetControls() {
  $("dev-file").disabled = targetLost;
  $("dev-auto").disabled = targetLost;
  $("dev-save").disabled = source === undefined || targetLost;
}

function stopWorkspace() {
  clearTimeout(fileTimer);
  fileHandle = undefined;
  source = undefined;
  $("dev-filename").hidden = true;
  setRecording(false);
  reloadTargetControls();
}

function loseTarget() {
  targetLost = true;
  stopWorkspace();
  status(devText("targetClosed"), true);
}

function userScripts() {
  try {
    if (chrome.userScripts?.execute) return chrome.userScripts;
  } catch {}
  throw new Error(devText("enable"));
}

function previewDocument(message, sender, respond) {
  if (message?.op !== "dev-preview" || sender.id !== chrome.runtime.id ||
      sender.tab?.id !== targetId || sender.frameId !== 0 || !sender.documentId ||
      siteOrigin(sender.url) !== targetOrigin || !devMode || source === undefined) return;
  const code = source;
  respond({ preview: true });
  Promise.resolve().then(() => userScripts().execute({
    target: { tabId: targetId, documentIds: [sender.documentId] },
    world: "MAIN",
    js: [{ code: code || ";" }]
  })).then((results) => {
    if (results[0]?.error) throw new Error(results[0].error);
    if (!results.length) return;
    status(devText("updated"));
  }).catch((error) => showError("actionError", error));
}

async function reloadTarget() {
  const target = await chrome.tabs.get(targetId);
  if (siteOrigin(target.pendingUrl || target.url) !== targetOrigin) throw new Error(devText("targetClosed"));
  await chrome.tabs.reload(targetId);
}

async function readFile(handle) {
  const file = await handle.getFile();
  if (!/\.js$/i.test(file.name) || file.size > 256 * 1024) throw new Error(devText("invalidFile"));
  return file.text();
}

async function checkFile() {
  const handle = fileHandle;
  if (!handle) return;
  let delay = 750;
  try {
    const next = await readFile(handle);
    if (fileHandle !== handle || next === source) return;
    const previous = source;
    source = next;
    try {
      await reloadTarget();
    } catch (error) {
      if (fileHandle === handle) source = previous;
      throw error;
    }
  } catch (error) {
    if (fileHandle === handle) showError("actionError", error);
    delay = 3000;
  } finally {
    if (fileHandle === handle) fileTimer = setTimeout(checkFile, delay);
  }
}

$("dev-file").onclick = () => runAction($("dev-file"), null, async () => {
  userScripts();
  let selected;
  try {
    [selected] = await window.showOpenFilePicker({
      types: [{ description: "JavaScript", accept: { "text/javascript": [".js"] } }],
      excludeAcceptAllOption: true
    });
  } catch (error) {
    if (error.name === "AbortError") return;
    throw error;
  }
  const code = await readFile(selected);
  if (!devMode || targetLost) return;
  clearTimeout(fileTimer);
  const previous = { fileHandle, source };
  fileHandle = selected;
  source = code;
  try {
    await reloadTarget();
  } catch (error) {
    if (fileHandle === selected) ({ fileHandle, source } = previous);
    throw error;
  } finally {
    if (fileHandle) fileTimer = setTimeout(checkFile, 750);
  }
  if (fileHandle !== selected) return;
  $("dev-filename").textContent = selected.name;
  $("dev-filename").hidden = false;
  if (!$("dev-name").value) $("dev-name").value = selected.name.replace(/\.js$/i, "").slice(0, 80);
  reloadTargetControls();
});

$("dev-form").onsubmit = (event) => {
  event.preventDefault();
  if (source === undefined || targetLost || !devMode) return;
  const handle = fileHandle;
  runAction($("dev-save"), "saving", async () => {
    const name = $("dev-name").value.trim();
    if (!name) throw new Error(devText("invalidName"));
    const js = await readFile(handle);
    if (handle !== fileHandle) return;
    await api("/api/presets", {
      method: "POST",
      headers: { "content-type": "application/json", "x-nihilist": "1" },
      body: JSON.stringify({
        name, host: targetHost, js,
        description: $("dev-description").value.trim(),
        public: $("dev-public").checked
      })
    });
    status(text("saved"));
  }).finally(reloadTargetControls);
};

function paintTraffic() {
  $("dev-record").textContent = devText(recording ? "stop" : "record");
  $("dev-record").disabled = targetLost;
  $("dev-export").disabled = !traffic.size;
  $("dev-count").textContent = devText("count") + ": " + traffic.size +
    (traffic.size === trafficLimit ? " (" + devText("limit") + ")" : "");
}

function startRequest(details) {
  const url = new URL(details.url);
  if (details.type === "main_frame" && url.origin !== targetOrigin) return;
  traffic.delete(details.requestId);
  traffic.set(details.requestId, {
    url: (url.origin + url.pathname).slice(0, 2048),
    method: details.method,
    type: details.type,
    startedAt: new Date(details.timeStamp).toISOString()
  });
  if (traffic.size > trafficLimit) traffic.delete(traffic.keys().next().value);
  paintTraffic();
}

function finishRequest(details) {
  const request = traffic.get(details.requestId);
  if (!request) return;
  request.durationMs = Math.round(details.timeStamp - Date.parse(request.startedAt));
  if (details.error) request.error = details.error;
  else request.status = details.statusCode;
}

function setRecording(enabled) {
  if (enabled === recording) return;
  const { onBeforeRequest, onCompleted, onErrorOccurred } = chrome.webRequest;
  if (enabled) {
    const filter = { tabId: targetId, urls: ["http://*/*", "https://*/*"] };
    onBeforeRequest.addListener(startRequest, filter);
    onCompleted.addListener(finishRequest, filter);
    onErrorOccurred.addListener(finishRequest, filter);
  } else {
    onBeforeRequest.removeListener(startRequest);
    onCompleted.removeListener(finishRequest);
    onErrorOccurred.removeListener(finishRequest);
  }
  recording = enabled;
  paintTraffic();
}

$("dev-record").onclick = () => setRecording(!recording);
$("dev-auto").onchange = async () => {
  try {
    await chrome.storage.local.set({ devAutoTraffic: $("dev-auto").checked });
    if (devMode && !targetLost) setRecording($("dev-auto").checked);
  } catch (error) {
    showError("actionError", error);
  }
};
$("dev-export").onclick = () => {
  const json = JSON.stringify({ host: targetHost, requests: [...traffic.values()] }, null, 2);
  const url = URL.createObjectURL(new Blob([json], { type: "application/json" }));
  const link = document.createElement("a");
  link.href = url;
  link.download = "nihilist-traffic.json";
  link.click();
  setTimeout(() => URL.revokeObjectURL(url), 1000);
};
