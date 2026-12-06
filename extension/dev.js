const DEV_LABELS = {
  ru: {
    trafficPrompt: "Скопировать промпт для сбора трафика", presetPrompt: "Скопировать промпт для разработки пресета",
    copied: "Промпт скопирован.", record: "Записать трафик", stop: "Остановить запись", download: "Скачать запись",
    recordHelp: "Начните запись, перезагрузите вкладку для сбора стартовых ресурсов и пройдите сценарий. Файл может содержать личные данные и ключи доступа. Новая запись заменяет предыдущую.",
    recording: "Идёт запись. Запросов", recorded: "Запросов в последней записи", stopBeforeExport: "Сначала остановите запись.",
    title: "Режим разработчика", file: "Выбрать JS-файл",
    name: "Название пресета", description: "Описание", public: "Опубликовать в маркете",
    updated: "JS-файл применён.", enable: "Включите «Разрешить пользовательские скрипты» в настройках расширения Chrome.",
    capture: "Снимок сайта", clearCover: "Убрать снимок", coverAlt: "Обложка пресета",
    captured: "Снимок добавлен к пресету.",
    coverSize: "Не удалось сжать обложку.",
    invalidFile: "Выберите файл .js.",
    invalidName: "Введите название пресета.",
    nameLimit: "До 24 символов", nameTooLong: "Название пресета должно быть не длиннее 24 символов.",
    targetClosed: "Целевая вкладка закрыта или открыла другой сайт."
  },
  en: {
    trafficPrompt: "Copy traffic collection prompt", presetPrompt: "Copy preset development prompt",
    copied: "Prompt copied.", record: "Record traffic", stop: "Stop recording", download: "Download capture",
    recordHelp: "Start recording, reload the tab to capture startup resources, and perform the scenario. The file may contain private data and access credentials. Starting a new capture replaces the previous one.",
    recording: "Recording. Requests", recorded: "Requests in last capture", stopBeforeExport: "Stop recording first.",
    title: "Developer mode", file: "Choose JS file",
    name: "Preset name", description: "Description", public: "Publish to Marketplace",
    updated: "JS file applied.", enable: "Turn on Allow User Scripts in the Chrome extension settings.",
    capture: "Capture site", clearCover: "Remove screenshot", coverAlt: "Preset cover",
    captured: "Screenshot added to the preset.",
    coverSize: "Could not compress the cover image.",
    invalidFile: "Choose a .js file.",
    invalidName: "Enter a preset name.",
    nameLimit: "Up to 24 characters", nameTooLong: "The preset name must be 24 characters or fewer.",
    targetClosed: "The target tab closed or navigated to a different site."
  }
};
const MAX_PRESET_NAME = 24;
const devText = (key) => DEV_LABELS[lang][key];
let devMode = false;
let devTab;
let devState = {};
let devStateTimer;
let screenshot;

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
  $("dev-name-limit").textContent = devText("nameLimit");
  $("dev-description-label").textContent = devText("description");
  $("dev-public-label").textContent = devText("public");
  $("dev-save").textContent = text("save");
  $("dev-capture").textContent = devText("capture");
  $("dev-clear-cover").textContent = devText("clearCover");
  $("dev-clear-cover").hidden = !screenshot;
  $("dev-cover").alt = devText("coverAlt");
  $("dev-cover").hidden = !screenshot;
  $("dev-traffic-prompt").textContent = devText("trafficPrompt");
  $("dev-preset-prompt").textContent = devText("presetPrompt");
  $("dev-record").textContent = devText(devState.recording ? "stop" : "record");
  $("dev-export").textContent = devText("download");
  const count = devState.recording || devState.hasLog
    ? " " + devText(devState.recording ? "recording" : "recorded") + ": " + devState.count + "."
    : "";
  $("dev-record-help").textContent = devText("recordHelp") + count;
  for (const id of ["dev-traffic-prompt", "dev-preset-prompt", "dev-record", "dev-export", "dev-file", "dev-save", "dev-capture", "dev-clear-cover"]) {
    $(id).disabled = !devTab || $(id).getAttribute("aria-busy") === "true" ||
      (id === "dev-export" && (!devState.hasLog || devState.recording)) ||
      (id === "dev-save" && (!devState.file || $("dev-capture").getAttribute("aria-busy") === "true"));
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
    $("dev-name").value = Array.from(next.file.replace(/\.js$/i, "")).slice(0, MAX_PRESET_NAME).join("");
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
  setScreenshot();
  setDevState({});
}

async function initDev() {
  try {
    const [active] = await chrome.tabs.query({ active: true, currentWindow: true });
    if (!devMode) return;
    if (!active?.id || !/^https?:/.test(active.url || "")) throw new Error("previewError");
    const next = await devRequest("dev-attach", { tabId: active.id });
    if (!devMode) return;
    const url = new URL(active.url);
    devTab = { id: active.id, host: url.hostname, origin: url.origin, route: url.origin + url.pathname };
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

for (const kind of ["traffic", "preset"]) {
  const button = $("dev-" + kind + "-prompt");
  button.onclick = () => runAction(button, null, async () => {
    await navigator.clipboard.writeText(DEV_PROMPTS[lang][kind](devTab.route));
    status(devText("copied"));
  }).finally(paintDev);
}

$("dev-record").onclick = () => runAction($("dev-record"), null, async () => {
  setDevState(await devRequest("dev-record"));
  status(devText(devState.recording ? "recording" : "recorded") + ": " + devState.count);
}).finally(paintDev);

$("dev-export").onclick = () => runAction($("dev-export"), null, async () => {
  const result = await devRequest("dev-export");
  if (!result?.url) throw new Error(result?.error || text("actionError"));
  const link = document.createElement("a");
  link.href = result.url;
  link.download = "nihilist-traffic.json";
  link.click();
}).finally(paintDev);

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

function setScreenshot(image) {
  screenshot = image;
  if (image) $("dev-cover").src = image;
  else $("dev-cover").removeAttribute("src");
}

async function currentCaptureTab(target) {
  const [tab] = await chrome.tabs.query({ active: true, currentWindow: true });
  if (devTab !== target || !tab?.url || tab.id !== target.id || new URL(tab.url).origin !== target.origin) {
    throw new Error(text("previewError"));
  }
  return tab;
}

async function compactScreenshot(source) {
  const image = new Image();
  image.src = source;
  await image.decode();
  const canvas = document.createElement("canvas");
  const ctx = canvas.getContext("2d", { alpha: false });
  let scale = Math.min(1, 960 / image.width, 720 / image.height);
  for (const quality of [0.8, 0.72, 0.64, 0.56, 0.48]) {
    canvas.width = Math.max(1, Math.round(image.width * scale));
    canvas.height = Math.max(1, Math.round(image.height * scale));
    ctx.drawImage(image, 0, 0, canvas.width, canvas.height);
    const data = canvas.toDataURL("image/jpeg", quality);
    if (data.startsWith("data:image/jpeg;base64,") && data.split(",")[1].length <= 48 * 1024) return data;
    scale *= 0.75;
  }
  throw new Error(devText("coverSize"));
}

$("dev-capture").onclick = () => {
  const target = devTab;
  if (!target) return;
  const capture = runAction($("dev-capture"), null, async () => {
    const tab = await currentCaptureTab(target);
    const screenshotData = await chrome.tabs.captureVisibleTab(tab.windowId, { format: "jpeg", quality: 85 });
    const check = await currentCaptureTab(target);
    if (check.url !== tab.url) throw new Error(text("previewError"));
    const cover = await compactScreenshot(screenshotData);
    if (devTab !== target) return;
    setScreenshot(cover);
    status(devText("captured"));
  });
  paintDev();
  void capture.finally(paintDev);
};

$("dev-clear-cover").onclick = () => {
  setScreenshot();
  paintDev();
};

$("dev-form").onsubmit = (event) => {
  event.preventDefault();
  if (!devState.file || !devTab) return;
  runAction($("dev-save"), "saving", async () => {
    const name = $("dev-name").value.trim();
    if (!name) {
      devError(new Error("invalidName"));
      return;
    }
    if (Array.from(name).length > MAX_PRESET_NAME) {
      devError(new Error("nameTooLong"));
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
    const body = JSON.stringify({
      name, host, js,
      description: $("dev-description").value.trim(),
      public: $("dev-public").checked,
      cover_jpeg: screenshot?.split(",")[1]
    });
    await api("/api/presets", {
      method: "POST",
      headers: { "content-type": "application/json", "x-nihilist": "1" },
      body
    });
    status(text("saved"));
  }).finally(paintDev);
};
