const DEV_LABELS = {
  ru: {
    title: "Режим разработчика", file: "Выбрать JS-файл",
    copyPrompt: "Скопировать промпт", promptCopied: "Промпт скопирован.",
    name: "Название пресета", description: "Описание", public: "Опубликовать в маркете",
    record: "Записать трафик", stop: "Остановить запись",
    export: "Скачать JSON", count: "Ресурсов в журнале", stopBeforeExport: "Остановите запись перед выгрузкой.",
    updated: "JS-файл применён.", enable: "Включите «Разрешить пользовательские скрипты» в настройках расширения Chrome.",
    capture: "Снимок сайта", clearCover: "Убрать снимок", coverAlt: "Обложка пресета",
    captured: "Снимок добавлен к пресету.",
    coverSize: "Пресет со снимком превышает 256 КБ. Уберите снимок или сократите JS-файл.",
    invalidFile: "Выберите файл .js размером до 256 КБ.",
    invalidName: "Введите название пресета.",
    targetClosed: "Целевая вкладка закрыта или открыла другой сайт."
  },
  en: {
    title: "Developer mode", file: "Choose JS file",
    copyPrompt: "Copy prompt", promptCopied: "Prompt copied.",
    name: "Preset name", description: "Description", public: "Publish to Marketplace",
    record: "Record traffic", stop: "Stop recording",
    export: "Download JSON", count: "Resources in log", stopBeforeExport: "Stop recording before exporting.",
    updated: "JS file applied.", enable: "Turn on Allow User Scripts in the Chrome extension settings.",
    capture: "Capture site", clearCover: "Remove screenshot", coverAlt: "Preset cover",
    captured: "Screenshot added to the preset.",
    coverSize: "The preset with its screenshot exceeds 256 KB. Remove the screenshot or shorten the JS file.",
    invalidFile: "Choose a .js file up to 256 KB.",
    invalidName: "Enter a preset name.",
    targetClosed: "The target tab closed or navigated to a different site."
  }
};
const DEV_PROMPT = {
  ru: (site) => `Ты разрабатываешь локальный пресет для NIHILIST — расширения Chromium, которое меняет интерфейс сайта в уже открытой вкладке.

Сайт: ${site}
Рабочая папка — уже открытая у пользователя папка проекта. Следуй её AGENTS.md. Работай в два этапа: сначала сбор исходного трафика, потом разработка по запросу пользователя. Отвечай коротко и только по факту. Сообщай результат, реальные блокеры и конкретный вопрос, если без ответа нельзя продолжить. Пропускай вступления, пересказ задачи и рутинные отчёты. Не выдавай предположения за факты.

1. Начни сразу со сбора, не спрашивай заранее, что менять. Если адрес указан, открой главную страницу или маршрут, который указал пользователь. Запроси адрес только если его нет. Если в папке уже есть nihilist-traffic.json или сохранённые ресурсы, сначала проверь, что они относятся к этому сайту и покрывают стартовый экран. Если данных не хватает, напиши в этой папке самостоятельный скрипт сбора трафика на Playwright + Chromium (например, collect-traffic.mjs) и запусти его из терминала. Используй отдельный headless-контекст Chromium. Воспроизведи нужный сценарий программно с помощью Playwright: переходы, ожидание нужных элементов и разрешённые пользовательские действия. Не бери управление компьютером, не открывай интерактивный браузер и не прокликивай сайт вручную. Если сценарий требует входа и пользователь не предоставил разрешённую тестовую сессию или запись, сообщи, каких данных не хватает.

2. Подпишись на запросы, ответы и ошибки до первого перехода. Собери Document, fetch/XHR и ресурсы, которые реально загрузил нужный сценарий: HTML, JS, CSS, изображения, шрифты; добавь WebSocket-события, если они относятся к задаче. Для каждого ресурса запиши метод, очищенный URL, статус, MIME-тип и связь с файлом тела. Перед завершением дождись чтения ответов и запиши в текущую рабочую папку nihilist-traffic.json, тела ресурсов в nihilist-resources/ и короткий DOM-снимок важных экранов. Для тел, которые Chromium не отдаёт, отметь причину. Не записывай cookies, Authorization, токены и персональные данные; очищай заголовки, URL и тела перед сохранением. Оставь артефакты локально.

3. Когда проверенная запись и ресурсы готовы, ответь: «Трафик собран. Что хочешь изменить?» Если пользователь ещё не описал правку, остановись и дождись ответа. До этого момента не создавай и не меняй preset.js. Если сбор не удался, сообщи причину вместо того, чтобы говорить, что запись готова. Если задача уже описана, после сбора переходи к разработке сразу.

4. Используй запись и ресурсы как источник фактов о структуре DOM, SPA-маршрутах, API, состояниях и компонентах оригинала. Переиспользуй штатную логику сайта, когда она решает задачу. Для точечного изменения меняй только нужную часть интерфейса. Для большой переработки смонтируй собственный интерфейс, сохранив нужные функции сайта и нормальную SPA-навигацию. Не выдумывай API, поля или селекторы и не обходи ограничения доступа.

5. Итоговый пресет — один самодостаточный preset.js в текущей рабочей папке. Это обычный JavaScript для контекста страницы: никакого Node.js, Playwright или внешней сборки внутри файла. Сделай безопасный повторный запуск и учти навигацию сайта без полной перезагрузки. В NIHILIST пользователь включит Dev и выберет этот файл; при сохранении правок расширение перезагрузит целевую вкладку. Автоматически проверь изменение в изолированном контексте Playwright, отдельно отметь результаты, которые требуют живой авторизованной сессии. Не коммить и не публикуй без отдельной просьбы.`,
  en: (site) => `You are building a local preset for NIHILIST, a Chromium extension that changes a website's interface in an open tab.

Site: ${site}
Work in the project folder the user already has open and follow its AGENTS.md. Work in two stages: capture the original traffic first, then develop the preset from the user's brief. Keep replies brief and factual. Report the result, real blockers, and a specific question only when the answer is necessary to proceed. Skip introductions, restating the task, and routine progress narration. Keep assumptions distinct from verified facts.

1. Start with the capture immediately. Leave design questions for later. If a site is specified, use its home page or the route the user provided. Ask for the site only if it is missing. If the folder already contains nihilist-traffic.json or saved resources, first check that they belong to the same site and cover the starting page. If anything is missing, write a standalone Playwright + Chromium collector in the same folder (for example, collect-traffic.mjs) and run it from the terminal. Use an isolated headless Chromium context. Reproduce the flow programmatically with Playwright navigation, locator waits, and authorized user actions. Do not take control of the computer, open an interactive browser, or click through the site manually. If sign-in is required and the user hasn't provided an authorized test session or a recording, identify the missing data.

2. Subscribe to requests, responses, and failures before the first navigation. Collect document and fetch/XHR traffic and the resources the flow actually loaded: HTML, JS, CSS, images, and fonts. Include relevant WebSocket events. For each resource, record the method, sanitized URL, status, MIME type, and the path to its body. Wait for pending response reads, then save nihilist-traffic.json, resource bodies under nihilist-resources/, and a compact DOM snapshot of relevant screens in the open project folder. Mark bodies Chromium cannot provide. Omit cookies, Authorization, tokens, and personal data. Sanitize headers, URLs, and bodies before writing them, and keep the artifacts local.

3. Once the verified capture is ready, reply: “Traffic captured. What would you like to change?” If the user has not already described the change, stop and wait. Do not create or edit preset.js before the brief. If the capture failed, state the blocker instead of claiming it is ready. If the user already gave a brief, capture first and then proceed directly.

4. Use the capture and resources as evidence for the original DOM, SPA routes, APIs, states, and components. Reuse the site's existing logic where it fits. For a targeted change, edit only the relevant area. For a broad redesign, mount a new interface and preserve required site features and normal SPA navigation. Do not invent endpoints, response fields, or selectors, or bypass access controls.

5. Deliver one self-contained preset.js in the open project folder. It is plain JavaScript for the page context, with no Node.js, Playwright, or build step inside the preset. Handle reruns and site navigation without duplicate mounts. The user selects the file in NIHILIST's Dev mode; saving edits reloads the target tab. Verify changes automatically in an isolated Playwright context and identify anything that still requires a live signed-in session. Commit or publish only if explicitly asked.`
};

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
  $("dev-copy-prompt").textContent = devText("copyPrompt");
  $("dev-filename").textContent = devState.file || "";
  $("dev-filename").hidden = !devState.file;
  $("dev-name-label").textContent = devText("name");
  $("dev-description-label").textContent = devText("description");
  $("dev-public-label").textContent = devText("public");
  $("dev-save").textContent = text("save");
  $("dev-capture").textContent = devText("capture");
  $("dev-clear-cover").textContent = devText("clearCover");
  $("dev-clear-cover").hidden = !screenshot;
  $("dev-cover").alt = devText("coverAlt");
  $("dev-cover").hidden = !screenshot;
  $("dev-record").textContent = devText(devState.recording ? "stop" : "record");
  $("dev-export").textContent = devText("export");
  $("dev-count").textContent = devText("count") + ": " + (devState.count || 0);
  for (const id of ["dev-file", "dev-save", "dev-capture", "dev-clear-cover", "dev-record", "dev-export"]) {
    $(id).disabled = !devTab || $(id).getAttribute("aria-busy") === "true" ||
      (id === "dev-save" && (!devState.file || $("dev-capture").getAttribute("aria-busy") === "true")) || (id === "dev-export" && (!devState.hasLog || devState.recording));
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
    devTab = { id: active.id, host: new URL(active.url).hostname, origin: new URL(active.url).origin };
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

$("dev-copy-prompt").onclick = () => runAction($("dev-copy-prompt"), null, async () => {
  const site = devTab?.origin || (lang === "en" ? "[site specified by the user]" : "[сайт, указанный пользователем]");
  await navigator.clipboard.writeText(DEV_PROMPT[lang](site));
  status(devText("promptCopied"));
});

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
    if (screenshot && new TextEncoder().encode(body).length > 256 * 1024) {
      devError(new Error("coverSize"));
      return;
    }
    await api("/api/presets", {
      method: "POST",
      headers: { "content-type": "application/json", "x-nihilist": "1" },
      body
    });
    status(text("saved"));
  }).finally(paintDev);
};

$("dev-record").onclick = () => runAction($("dev-record"), null, async () => {
  try {
    setDevState(await devRequest("dev-record"));
  } catch (error) {
    devError(error);
  }
}).finally(paintDev);

$("dev-export").onclick = () => runAction($("dev-export"), null, async () => {
  const exportResult = await devRequest("dev-export");
  if (!exportResult?.url) throw new Error(exportResult?.error || text("actionError"));
  const link = document.createElement("a");
  link.href = exportResult.url;
  link.download = "nihilist-traffic.json";
  link.click();
}).finally(paintDev);
