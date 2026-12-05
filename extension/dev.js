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
    nameLimit: "До 24 символов", nameTooLong: "Название пресета должно быть не длиннее 24 символов.",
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
    nameLimit: "Up to 24 characters", nameTooLong: "The preset name must be 24 characters or fewer.",
    targetClosed: "The target tab closed or navigated to a different site."
  }
};
const DEV_PROMPT = {
  ru: (site) => `Ты собираешь исходный трафик сайта для будущего локального пресета NIHILIST — расширения Chromium, которое меняет интерфейс сайта в уже открытой вкладке.

Сайт: ${site}
Рабочая папка: открытая папка проекта. Следуй её AGENTS.md.

На этом этапе задача — собрать и проверить трафик по всему доступному интерфейсу. Дизайн и разработку начинай только после отдельного запроса. До него не создавай макеты и не меняй preset.js.

Отвечай коротко и по факту. Сообщай результат, реальные блокеры и конкретный вопрос, если без ответа нельзя продолжить. Пропускай пересказ задачи и рутинные отчёты.

## 1. Начни со сбора

Если URL указан, начни с него. Запроси адрес только если его нет. Не спрашивай заранее, что пользователь хочет изменить.

Сначала проверь, есть ли в рабочей папке nihilist-traffic.json, сохранённые ресурсы или DOM-снимки. Если есть, проверь их принадлежность сайту и определи, какие сценарии уже подтверждены. Используй пригодную запись и дособери пропуски.

Если записи нет или её недостаточно, создай в рабочей папке самостоятельный скрипт collect-traffic.mjs и запусти его из терминала. Используй Playwright и отдельный Chromium. Начни в headless-режиме. Выполняй переходы и действия программно. Не управляй компьютером вручную, не используй CUA и не открывай интерактивное окно без явного разрешения на текущую задачу.

## 2. Пройди по всему доступному интерфейсу

Составь карту интерфейса по реальной навигации: меню, ссылки, вкладки, кнопки, формы и переходы из списков в карточки. Обойди все обнаруженные типы экранов, включая разделы после входа и интерфейс, который открывается без смены URL. Одна загрузка стартовой страницы не завершает сбор.

Для каждого типа экрана пройди основные пользовательские сценарии. Где применимо, проверь поиск, фильтры, сортировку, пагинацию, вкладки, карточки объектов, личные разделы, раскрывающиеся панели, модальные окна и наблюдаемые состояния загрузки, пустого результата или ошибки. Для однотипных страниц возьми представительные примеры с разной структурой. Не перебирай весь каталог и не угадывай скрытые маршруты.

Действуй через штатный интерфейс. Не обходи ограничения доступа и не подтверждай покупки, отправку сообщений, удаление, публикацию или другие действия с внешними последствиями без отдельного разрешения.

После каждого значимого действия дождись признака результата. Например, результаты соответствуют введённому запросу, заголовок карточки совпадает с выбранным объектом, а открытая панель содержит ожидаемые элементы. Клик, HTTP 200 и изменение URL сами по себе не подтверждают, что нужное состояние открыто. Если сценарий не получился, попробуй штатный альтернативный путь. Отмечай, что подтверждено и где остался пробел.

## 3. Если нужен вход, сохрани одну живую тестовую сессию

Если доступна разрешённая тестовая сессия, используй её. Если вход нужен для важных разделов, а сессии ещё нет, попроси разрешение открыть отдельное окно Chromium для входа. Пока ждёшь ответа, закончи независимые гостевые сценарии. Пользователь вводит пароль и коды сам. Не проси пересылать их в чат и не используй его основной профиль.

До первого входа запусти тестовый Chromium как отдельный долгоживущий процесс с выделенным постоянным профилем. Настрой Playwright так, чтобы сборщик мог подключаться к уже запущенному браузеру. Если нужно повторное подключение через CDP, используй его только в выделенной тестовой сессии. До приглашения пользователя войти проверь, что сборщик может подключиться, завершить работу и снова подключиться к тому же браузеру и контексту. Проверь, что аварийное завершение сборщика тоже оставляет браузер открытым.

После «готово» проверь вход по доступности раздела, который требует авторизации, и продолжи сбор в том же браузере, профиле и контексте. Все дополнительные прогоны и проверки выполняй в этой же живой сессии. Сборщик отключается после записи файлов. Его успех, ошибка, таймаут или остановка не должны закрывать окно или контекст, останавливать Chromium или удалять профиль.

Оставь окно открытым между прогонами, сообщениями и этапами задачи. Если потерялось подключение, сначала восстанови связь с уже запущенным браузером. Не заменяй его новым экземпляром и не пытайся переносить вход копированием временного профиля. Проси повторно войти только после проверки, что живая сессия действительно потеряна или вход истёк. Закрывай тестовое окно только по явной просьбе пользователя.

## 4. Запиши трафик, ресурсы и состояние экранов

До первого перехода и до любых действий каждого прогона подпишись на запросы, ответы, ошибки и относящиеся к интерфейсу WebSocket-события.

Собери Document, fetch/XHR и фактически загруженные ресурсы: HTML, JS, CSS, изображения, шрифты и остальные файлы, которые используются в проверяемых сценариях. Для каждого ответа запиши сценарий, метод, очищенный URL, статус, MIME-тип и путь к телу. Для пропущенного или недоступного тела укажи причину на уровне конкретного ответа. Перед завершением дождись чтения и записи всех доступных тел.

В авторизованной тестовой сессии разрешено читать трафик и личный контент, доступный через штатный интерфейс. Сохраняй локально реальные данные экранов и доступные тела ответов API. Не пропускай тело только потому, что запрос авторизован или ответ содержит личный контент. При необходимости используй cookies и auth-токены внутри выделенной сессии. Пароли, cookies, заголовки Authorization, токены и другие данные, предоставляющие доступ, оставляй в тестовом контексте: не выводи их в чат и не включай в артефакты проекта. Из URL, заголовков и тел удаляй секреты, сохраняя данные, необходимые для понимания интерфейса.

Сохрани в текущей рабочей папке:

- nihilist-traffic.json — единый индекс гостевых и авторизованных прогонов, сценариев, снимков и ресурсов.
- nihilist-resources/ — тела ответов и короткие DOM-снимки важных экранов и состояний.
- collect-traffic.mjs — воспроизводимый сборщик, если пришлось его написать. Повторный запуск должен позволять дособрать сценарии, сохраняя уже проверенные записи.

В DOM-снимках оставляй видимые подписи, структуру, состояния контролов, сведения о переходах и содержимое, нужное для понимания экрана. Храни артефакты локально. Не коммить и не публикуй их без отдельной просьбы.

## 5. Проверь сбор и остановись

Сверь итоговый индекс с картой интерфейса. Проверь, что файлы тел существуют, снимки показывают заявленные состояния, а у каждого запланированного сценария указан результат. Различай подтверждённый экран, проверенное действие, заблокированный сценарий и невоспроизведённое состояние. Дособери то, что ещё можно проверить в текущей сессии.

Если существенная часть интерфейса заблокирована, назови конкретный раздел и причину. Если без действия пользователя продолжить нельзя, задай один конкретный вопрос. Не называй сбор полным при известных пробелах.

Когда запись проверена, дай ссылку на nihilist-traffic.json и ответь: «Трафик собран. Что хочешь изменить или нарисовать новый дизайн?» Оставь тестовую сессию открытой и дождись запроса на следующий этап.`,
  en: (site) => `You are capturing the original traffic of a website for a future local NIHILIST preset. NIHILIST is a Chromium extension that changes a site's interface in an open tab.

Site: ${site}
Working directory: the open project folder. Follow its AGENTS.md.

At this stage, capture and verify traffic across the accessible interface. Start design and development only after a separate request. Until then, do not create mockups or edit preset.js.

Keep replies brief and factual. Report results, actual blockers, and a specific question only when you cannot proceed without an answer. Skip restating the task and routine reports.

## 1. Start with the capture

If a URL is provided, start there. Ask for the address only if it is missing. Do not ask upfront what the user wants changed.

First check the working directory for nihilist-traffic.json, saved resources, or DOM snapshots. Verify that they belong to the site and identify which scenarios they confirm. Reuse valid captures and fill the gaps.

If the capture is missing or insufficient, create a standalone collect-traffic.mjs in the working directory and run it from the terminal. Use Playwright with a separate Chromium instance. Start headless. Navigate and interact programmatically. Do not control the computer manually, use CUA, or open an interactive window without explicit permission for the current task.

## 2. Explore the accessible interface

Map the interface through its actual menus, links, tabs, buttons, forms, and transitions from lists to detail views. Cover each discovered screen type, including signed-in areas and states that open without a URL change. Loading the start page once does not complete the capture.

Exercise the common flows for each screen type. Where applicable, check search, filters, sorting, pagination, tabs, item details, personal areas, expandable panels, modals, and observable loading, empty, or error states. For repeated page types, choose representative examples with different structures. Do not enumerate the entire catalog or guess hidden routes.

Use the normal interface. Do not bypass access restrictions or confirm purchases, send messages, delete, publish, or perform other actions with external consequences without separate authorization.

After each meaningful action, wait for evidence of the outcome. For example, search results match the query, the detail heading names the selected item, or the open panel contains the expected controls. A click, HTTP 200, or URL change alone does not confirm the intended state. If a scenario fails, try another supported path. Record what you confirmed and what remains missing.

## 3. If sign-in is needed, preserve one live test session

Use an authorized test session if one is available. If sign-in is required for important sections and there is no session, ask for permission to open a separate Chromium window for sign-in. While waiting, finish independent guest scenarios. The user enters their own password and codes. Do not ask for them in chat or use the user's primary profile.

Before signing in, launch the test Chromium as a separate long-running process with a dedicated persistent profile. Configure Playwright so the collector can connect to the running browser. If you need CDP to reconnect, use it only in the dedicated test session. Before asking the user to sign in, verify that the collector can connect, finish, and reconnect to the same browser and context. Verify that terminating the collector unexpectedly leaves Chromium running.

When the user says they are ready, confirm sign-in by opening a section that requires authentication. Continue in the same browser, profile, and context. Use the same live session for all subsequent captures and checks. Disconnect the collector after saving the files. A successful run, error, timeout, or cancellation must leave the window, context, Chromium process, and profile intact.

Keep the test window open between runs, messages, and stages of the task. If the connection drops, first reconnect to the existing browser. Do not replace it or copy a temporary profile to transfer the login. Ask the user to sign in again only after confirming that the live session is lost or the login expired. Close the test window only at the user's explicit request.

## 4. Save traffic, resources, and screen states

Before the first navigation or interaction of every run, listen for requests, responses, failures, and interface-related WebSocket events.

Capture document and fetch/XHR traffic and the resources actually loaded in the scenarios: HTML, JS, CSS, images, fonts, and other relevant files. Record the scenario, method, sanitized URL, status, MIME type, and body path for each response. Give a reason on the individual response when its body is unavailable or omitted. Wait for all available bodies to be read and written before finishing.

In an authorized test session, you may read traffic and personal content available through the normal interface. Keep actual screen data and available API response bodies locally. Do not skip a body solely because the request is signed in or the response contains personal content. Use cookies and auth tokens inside the dedicated session as needed. Keep passwords, cookies, Authorization headers, tokens, and other access credentials inside the test context. Do not print them in chat or save them in project artifacts. Remove secrets from URLs, headers, and bodies while retaining data required to understand the interface.

Save in the current working directory:

- nihilist-traffic.json — a single index of guest and signed-in runs, scenarios, snapshots, and resources.
- nihilist-resources/ — response bodies and compact DOM snapshots of important screens and states.
- collect-traffic.mjs — a reproducible collector if you needed to write one. Reruns should fill gaps while preserving verified records.

In DOM snapshots, retain visible labels, structure, control states, navigation details, and the content needed to understand each screen. Keep the artifacts local. Commit or publish them only if separately asked.

## 5. Verify the capture and stop

Cross-check the index against the interface map. Verify that body files exist, snapshots show the stated states, and every planned scenario has a result. Distinguish confirmed screens, verified actions, blocked scenarios, and states you could not reproduce. Collect anything else that can still be checked in the current session.

If an important part of the interface is blocked, name the affected section and the reason. If you cannot continue without the user, ask one specific question. Do not claim complete coverage when there are known gaps.

Once the capture is verified, link to nihilist-traffic.json and ask: “Traffic captured. What would you like to change or redesign?” Keep the test session open and wait for the next request.`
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
  $("dev-copy-prompt").textContent = devText("copyPrompt");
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
