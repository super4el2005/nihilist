const DEV_LABELS = {
  ru: {
    title: "Режим разработчика", file: "Выбрать JS-файл",
    name: "Название пресета", description: "Описание", public: "Опубликовать в маркете",
    auto: "Автосбор трафика", record: "Записать трафик", stop: "Остановить запись",
    export: "Скачать JSON", count: "Запросов в журнале", limit: "последние 500",
    updated: "JS-файл применён.", enable: "Включите «Разрешить пользовательские скрипты» в настройках расширения Chrome.",
    invalidFile: "Выберите файл .js размером до 256 КБ.",
    invalidName: "Введите название пресета.",
    targetClosed: "Целевая вкладка закрыта или открыла другой сайт."
  },
  en: {
    title: "Developer mode", file: "Choose JS file",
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
let devMode = false;
let devTab;
let devState = {};
let devStateTimer;

function paintDev() {
  const toggle = $("dev-switch");
  toggle.hidden = !user;
  toggle.setAttribute("aria-checked", String(devMode));
  $("presets-view").hidden = devMode;
  $("dev-workspace").hidden = !devMode;
  $("dev-title").textContent = devText("title");
  $("dev-target").textContent = devTab?.host || "";
  $("dev-file").textContent = devText("file");
  $("dev-filename").textContent = devState.file || "";
  $("dev-filename").hidden = !devState.file;
  $("dev-name-label").textContent = devText("name");
  $("dev-description-label").textContent = devText("description");
  $("dev-public-label").textContent = devText("public");
  $("dev-auto-label").textContent = devText("auto");
  $("dev-auto").checked = Boolean(devState.auto);
  $("dev-save").textContent = text("save");
  $("dev-record").textContent = devText(devState.recording ? "stop" : "record");
  $("dev-export").textContent = devText("export");
  $("dev-count").textContent = devText("count") + ": " + (devState.count || 0) +
    (devState.count === 500 ? " (" + devText("limit") + ")" : "");
  for (const id of ["dev-file", "dev-save", "dev-auto", "dev-record", "dev-export"]) {
    $(id).disabled = !devTab || $(id).getAttribute("aria-busy") === "true" ||
      (id === "dev-save" && !devState.file) || (id === "dev-export" && !devState.count);
  }
}

async function devRequest(op, data = {}) {
  const response = await chrome.runtime.sendMessage({ op, tabId: devTab?.id, ...data });
  if (!response?.ok) throw new Error(response?.error || "targetClosed");
  return response.value;
}

function devError(error) {
  const key = error.message;
  status(devText(key) || text(key) || (text("actionError") + " · " + key), true);
}

function setDevState(next) {
  if (next.file && next.file !== devState.file && !$("dev-name").value) {
    $("dev-name").value = next.file.replace(/\.js$/i, "").slice(0, 80);
  }
  devState = next;
  paintDev();
}

async function syncDev() {
  if (!devMode || !devTab) return;
  if (document.querySelector("#dev-workspace [aria-busy=true]")) return;
  try {
    const next = await devRequest("dev-state");
    if (devMode && devTab) setDevState(next);
  } catch (error) {
    resetDev();
    if (devMode) devError(error);
  }
}

function resetDev() {
  clearInterval(devStateTimer);
  devTab = undefined;
  setDevState({});
}

async function initDev() {
  try {
    const [active] = await chrome.tabs.query({ active: true, currentWindow: true });
    if (!devMode) return;
    if (!active?.id || !/^https?:/.test(active.url || "")) throw new Error("previewError");
    const next = await devRequest("dev-attach", { tabId: active.id });
    if (!devMode) return;
    devTab = { id: active.id, host: new URL(active.url).hostname };
    setDevState(next);
    if (next.error) devError(new Error(next.error));
    clearInterval(devStateTimer);
    devStateTimer = setInterval(syncDev, 1000);
  } catch (error) {
    resetDev();
    if (devMode) devError(error);
  }
}

$("dev-switch").onclick = async () => {
  const toggle = $("dev-switch");
  toggle.disabled = true;
  try {
    await chrome.storage.local.set({ devMode: !devMode });
  } catch (error) {
    devError(error);
  } finally {
    toggle.disabled = false;
  }
};

chrome.storage.onChanged.addListener((changes, area) => {
  if (area !== "local" || !changes.devMode) return;
  devMode = Boolean(changes.devMode.newValue);
  paintDev();
  if (!user) return;
  if (devMode) void initDev();
  else {
    resetDev();
    void loadPresets();
  }
});

chrome.runtime.onMessage.addListener((message, sender) => {
  if (message?.op !== "dev-ui" || sender.id !== chrome.runtime.id || sender.tab ||
      !devMode || message.tabId !== devTab?.id) return;
  if (message.event === "updated") status(devText("updated"));
  if (message.event === "error") devError(new Error(message.error));
});

async function selectHandle(handle) {
  const token = crypto.randomUUID();
  await devRequest("dev-file", { name: handle.name, token });
  const channel = new BroadcastChannel("nihilist-dev-file");
  try {
    await new Promise((resolve, reject) => {
      const timeout = setTimeout(() => reject(new Error("targetClosed")), 10000);
      channel.onmessage = ({ data }) => {
        if (data.token !== token) return;
        clearTimeout(timeout);
        if (data.ok) resolve();
        else reject(new Error(data.error));
      };
      channel.postMessage({ handle, token });
    });
  } finally {
    channel.close();
  }
  setDevState(await devRequest("dev-state"));
}

$("dev-file").onclick = () => runAction($("dev-file"), null, async () => {
  try {
    if (!chrome.userScripts?.execute) throw new Error("enable");
  } catch {
    devError(new Error("enable"));
    return;
  }
  try {
    const [handle] = await window.showOpenFilePicker({
      types: [{ description: "JavaScript", accept: { "text/javascript": [".js"] } }],
      excludeAcceptAllOption: true
    });
    if (devMode && devTab) await selectHandle(handle);
  } catch (error) {
    if (error.name !== "AbortError") devError(error);
  }
}).finally(paintDev);

$("dev-form").onsubmit = (event) => {
  event.preventDefault();
  if (!devState.file || !devTab) return;
  runAction($("dev-save"), "saving", async () => {
    const name = $("dev-name").value.trim();
    if (!name) {
      devError(new Error("invalidName"));
      return;
    }
    const host = devTab.host;
    let js;
    try {
      js = await devRequest("dev-code");
    } catch (error) {
      devError(error);
      return;
    }
    await api("/api/presets", {
      method: "POST",
      headers: { "content-type": "application/json", "x-nihilist": "1" },
      body: JSON.stringify({
        name, host, js,
        description: $("dev-description").value.trim(),
        public: $("dev-public").checked
      })
    });
    status(text("saved"));
  }).finally(paintDev);
};

$("dev-record").onclick = async () => {
  try {
    setDevState(await devRequest("dev-record"));
  } catch (error) {
    devError(error);
  }
};

$("dev-auto").onchange = async () => {
  try {
    setDevState(await devRequest("dev-auto", { enabled: $("dev-auto").checked }));
  } catch (error) {
    paintDev();
    devError(error);
  }
};

$("dev-export").onclick = () => runAction($("dev-export"), null, async () => {
  const requests = await devRequest("dev-export");
  const json = JSON.stringify({ host: devTab.host, requests }, null, 2);
  const url = URL.createObjectURL(new Blob([json], { type: "application/json" }));
  const link = document.createElement("a");
  link.href = url;
  link.download = "nihilist-traffic.json";
  link.click();
  setTimeout(() => URL.revokeObjectURL(url), 1000);
}).finally(paintDev);
