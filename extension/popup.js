
const SITE = "https://nihilist.site";
const BRIDGE_URL = "https://github.com/super4el2005/nihilist/releases/latest/download/bridge.rs";
const I18N = {
  ru: {
    loginCopy: "Войдите через Яндекс, чтобы ставить пресеты и сохранять свои.",
    login: "Войти через Яндекс",
    mine: "Мои пресеты",
    market: "Маркетплейс",
    create: "+ Создать пресет",
    import: "Импорт JSON",
    prompt: "Скопировать промпт",
    mcp: "Подключить MCP",
    mcpOn: "MCP подключен",
    save: "Сохранить",
    code: "Посмотреть код",
    port: "Порт bridge",
    catalog: "Весь каталог",
    theme: "Тёмная тема",
    themeBack: "Светлая тема",
    lang: "English",
    name: "Название",
    original: "Оригинал",
    empty: "Пресеты появятся здесь.",
    applied: "Пресет включен на этой вкладке.",
    copied: "Промпт скопирован.",
    saved: "Пресет сохранен.",
    needName: "Нужно название.",
    host: "Сайт",
    cancel: "Закрыть",
    previewError: "Выберите обычную вкладку сайта.",
    connection: "Подключение к MCP",
    settings: "Настройки",
    previous: "Предыдущий пресет",
    next: "Следующий пресет",
    apply: "Применить",
    loading: "Загрузка…"
  },
  en: {
    loginCopy: "Sign in with Yandex to apply presets and save your own.",
    login: "Sign in with Yandex",
    mine: "My presets",
    market: "Marketplace",
    create: "+ Create preset",
    import: "Import JSON",
    prompt: "Copy prompt",
    mcp: "Connect MCP",
    mcpOn: "MCP connected",
    save: "Save",
    code: "View code",
    port: "Bridge port",
    catalog: "Full catalog",
    theme: "Dark theme",
    themeBack: "Light theme",
    lang: "Русский",
    name: "Name",
    original: "Original",
    empty: "Presets will show up here.",
    applied: "Preset is on for this tab.",
    copied: "Prompt copied.",
    saved: "Preset saved.",
    needName: "Name is required.",
    host: "Site",
    cancel: "Close",
    previewError: "Select a regular website tab.",
    connection: "Connecting to MCP",
    settings: "Settings",
    previous: "Previous preset",
    next: "Next preset",
    apply: "Apply",
    loading: "Loading…"
  }
};
const PLATFORMS = [
  ["music.yandex.ru", "Я.Музыка"],
  ["vk.com", "VK"],
  ["open.spotify.com", "Spotify"],
  ["web.telegram.org", "Telegram"],
  ["www.youtube.com", "YouTube"],
  ["*", "Любой сайт"]
];
let lang = "ru";
let theme = "light";
let tab = "mine";
let user = null;
let presets = [];
let currentHost = "";
let activeId = null;
let marketIndex = 0;
let listRequest = 0;
let bridgeUp = false;

const $ = (id) => document.getElementById(id);
const text = (key) => (I18N[lang] || I18N.ru)[key];

function promptText(port) {
  const ru = lang !== "en";
  const head = ru
    ? "Создай пресет NIHILIST для открытого сайта по требованиям пользователя. Выбери точечную правку или полную замену интерфейса."
    : "Build a NIHILIST preset for the open site based on the user's requirements. Choose a targeted edit or a full UI rebuild.";
  const steps = ru
    ? [
        "Скачай один файл: " + BRIDGE_URL,
        "Собери без Cargo: rustc --edition 2021 bridge.rs -C opt-level=3 -o bridge",
        "Запусти ./bridge --port " + port + " как MCP-сервер по stdio. Если порт занят, выбери свободный порт на 127.0.0.1 и сообщи его пользователю.",
        "Дождись, пока пользователь нажмёт «Подключить MCP». Вызови snapshot для нужного host и изучи outline, styles и resources.",
        "Составь карту API для нужных функций. В Network или другом доступном сетевом инспекторе посмотри Fetch/XHR и запросы при обычных действиях пользователя. Для каждого действия запиши метод, путь, параметры или тело, форму ответа, требования к сессии, обработку ошибок и связь с состоянием интерфейса. resources из snapshot даёт только список URL. Если инспектора нет, используй доступный исходный код фронтенда или попроси обезличенные примеры запросов и ответов. Неподтверждённые операции оставь неподключёнными.",
        "Для небольшой задачи сохрани DOM и поведение сайта, добавив точечный CSS/JS с replaceStyles: false. Если требования охватывают много экранов или точечные правки слишком дороги, поставь replaceStyles: true, скрой исходный интерфейс и смонтируй свой корневой элемент через js. replaceStyles отключает стили, а DOM и JS сайта остаются. Дождись готовности DOM и сделай повторное применение безопасным: один корневой элемент и один набор обработчиков.",
        "Построй новый интерфейс на подтверждённых API сайта. Вынеси запросы и преобразование ответов в небольшой слой API, вызывай его из соответствующих действий интерфейса, обрабатывай загрузку, пустые данные и ошибки. Используй обычную сессию браузера и штатные механизмы сайта. Не копируй токены, cookies или пользовательские ответы в код пресета. Для работы с реальными API оставь replacements пустым. Запросы, меняющие данные, привязывай к явным действиям пользователя.",
        "Вызови apply с host, css, js, replaceStyles и replacements. Проверь загрузку, повторное применение и нужные сценарии, используя чтение данных или тестовые записи для проверки. Затем вызови save_preset с теми же полями, названием и описанием. Укажи public: false, если пользователь не просил публиковать пресет."
      ]
    : [
        "Download one file: " + BRIDGE_URL,
        "Build it without Cargo: rustc --edition 2021 bridge.rs -C opt-level=3 -o bridge",
        "Run ./bridge --port " + port + " as an MCP stdio server. If the port is busy, choose a free port on 127.0.0.1 and tell the user which port to enter.",
        "Wait until the user presses Connect MCP. Call snapshot for the target host and inspect outline, styles, and resources.",
        "Map the API calls behind the required features. Use Network or another available network inspector to observe Fetch/XHR and requests made during normal user actions. For each action, record the method, path, parameters or body, response shape, session requirements, error behavior, and how the response updates the UI. The snapshot resources field only lists URLs. If network inspection is unavailable, inspect the available frontend source or ask for redacted request and response examples. Leave unverified operations disconnected.",
        "For a small task, keep the site's DOM and behavior and add targeted CSS/JS with replaceStyles: false. If the scope spans many screens or targeted changes would take too long, set replaceStyles: true, hide the original UI, and mount your own root from js. replaceStyles disables styles while leaving the site's DOM and JS running. Wait for the DOM to be ready and make reapplication safe with one root and one set of event handlers.",
        "Build the new interface on the site's verified APIs. Put requests and response mapping in a small API layer, invoke it from the corresponding UI actions, and handle loading, empty data, and errors. Use the existing browser session and the site's normal request mechanisms. Keep tokens, cookies, and user response data out of the preset code. Leave replacements empty when using live APIs. Send state-changing requests only in response to explicit user actions.",
        "Call apply with host, css, js, replaceStyles, and replacements. Check loading, reapplication, and the required flows using read-only requests or test records for verification. Then call save_preset with the same fields, a name, and a description. Set public: false unless the user asked to publish the preset."
      ];
  return head + "\n" + steps.map((line, i) => (i + 1) + ". " + line).join("\n");
}

function paint() {
  document.documentElement.lang = lang;
  document.documentElement.dataset.theme = theme;
  document.body.dataset.auth = user ? "1" : "0";
  $("login-copy").textContent = text("loginCopy");
  $("login").textContent = text("login");
  $("tab-mine").textContent = text("mine");
  $("tab-market").textContent = text("market");
  $("tab-mine").className = tab === "mine" ? "on" : "";
  $("tab-market").className = tab === "market" ? "on" : "";
  $("create").textContent = text("create");
  $("import").textContent = text("import");
  $("prompt").textContent = text("prompt");
  $("save").textContent = text("save");
  $("market-save").textContent = text("save");
  $("apply-label").textContent = text("apply");
  $("cancel").textContent = text("cancel");
  $("gear").setAttribute("aria-label", text("settings"));
  $("prev").setAttribute("aria-label", text("previous"));
  $("next").setAttribute("aria-label", text("next"));
  $("platform").setAttribute("aria-label", text("host"));
  $("mine").hidden = tab !== "mine";
  $("market").hidden = tab !== "market";
  $("tab-mine").setAttribute("aria-pressed", String(tab === "mine"));
  $("tab-market").setAttribute("aria-pressed", String(tab === "market"));
  $("code").textContent = text("code");
  $("port-label").textContent = text("port");
  $("name-label").textContent = text("name");
  $("catalog").textContent = text("catalog") + " ↗";
  $("catalog").href = SITE + "/" + lang;
  $("theme").textContent = theme === "dark" ? text("themeBack") : text("theme");
  $("lang").textContent = text("lang");
  $("mcp").textContent = text(bridgeUp ? "mcpOn" : "mcp");
  const select = $("platform");
  const prev = select.value;
  select.replaceChildren();
  for (const [value, name] of PLATFORMS) {
    const option = document.createElement("option");
    option.value = value;
    option.textContent = lang === "en" && value === "" ? "All" : lang === "en" && value === "*" ? "Any site" : name;
    select.appendChild(option);
  }
  select.value = prev || (PLATFORMS.some(([host]) => host === currentHost) ? currentHost : currentHost ? "*" : "music.yandex.ru");
  paintPlatform();
}

function paintPlatform() {
  const select = $("platform");
  const picked = select.selectedOptions[0];
  $("plat-name").textContent = picked ? picked.textContent : "Я.Музыка";
  $("current-host").textContent = select.value !== "*" ? select.value : currentHost;
}

function status(message) { $("status").textContent = message || ""; }

async function api(path, options) {
  const res = await fetch(SITE + path, Object.assign({ credentials: "include", headers: { "x-nihilist": "1" } }, options || {}));
  const data = await res.json().catch(() => ({}));
  if (!res.ok) throw new Error(data.error || res.statusText);
  return data;
}

async function refresh() {
  try {
    const me = await api("/api/me");
    user = me.user;
  } catch (e) {
    user = null;
  }
  paint();
  if (user) await loadPresets();
}

async function loadPresets() {
  const request = ++listRequest;
  const platform = $("platform").value;
  const query = tab === "mine" ? "/api/presets?mine=1" : "/api/presets?host=" + encodeURIComponent(platform);
  presets = [];
  marketIndex = 0;
  renderPresets(text("loading"));
  try {
    const data = await api(query);
    if (request !== listRequest) return;
    presets = data.presets || [];
    renderPresets();
  } catch (e) {
    if (request === listRequest) renderPresets(e.message);
  }
}

function renderPresets(message = text("empty")) {
  if (tab === "market") {
    const card = presets[marketIndex];
    $("preview").hidden = !card;
    $("market-empty").hidden = Boolean(card);
    $("market-empty").textContent = message;
    $("preview-css").hidden = true;
    if (!card) return;
    $("preview-name").textContent = card.name;
    $("market-apply").setAttribute("aria-label", text("apply") + " — " + card.name);
    const art = $("preview-art");
    art.hidden = !card.artwork?.startsWith("/art/");
    if (art.hidden) art.removeAttribute("src");
    else art.src = SITE + card.artwork;
    $("pager").hidden = presets.length < 2;
    return;
  }
  $("list").replaceChildren(presetRow(text("original"), !activeId, restoreOriginal));
  const host = $("platform").value;
  const visible = presets.filter((preset) => host === "*" || preset.host === host || preset.host === "*");
  if (!visible.length) {
    const empty = document.createElement("p");
    empty.className = "list-empty";
    empty.textContent = message;
    $("list").append(empty);
  }
  for (const card of visible) {
    const row = presetRow(card.name, String(card.id) === activeId, () => activate(card));
    const details = document.createElement("button");
    details.type = "button";
    details.className = "more";
    details.textContent = "•••";
    details.setAttribute("aria-label", text("code") + " — " + card.name);
    details.onclick = () => showEditor(card).catch((e) => status(e.message));
    row.append(details);
    $("list").append(row);
  }
}

function presetRow(name, selected, action) {
  const row = document.createElement("div");
  row.className = "item" + (selected ? " on" : "");
  const button = document.createElement("button");
  button.type = "button";
  button.textContent = name;
  button.setAttribute("aria-pressed", String(selected));
  button.onclick = () => action().catch((e) => status(e.message));
  row.append(button);
  return row;
}

async function showEditor(card) {
  const full = await api("/api/presets/" + card.id);
  $("name").value = full.name;
  $("css").value = full.css || "";
  $("editor").hidden = false;
  $("css").focus();
}

async function restoreOriginal() {
  const [activeTab] = await chrome.tabs.query({ active: true, currentWindow: true });
  if (!activeTab?.id || !/^https?:/.test(activeTab.url || "")) throw new Error(text("previewError"));
  const host = new URL(activeTab.url).hostname;
  const stored = await chrome.storage.local.get(["active"]);
  const active = stored.active || {};
  delete active[host];
  await chrome.storage.local.set({ active });
  await chrome.tabs.reload(activeTab.id);
  activeId = null;
  renderPresets();
  status("");
}

async function activate(card) {
  const full = await api("/api/presets/" + card.id);
  const [activeTab] = await chrome.tabs.query({ active: true, currentWindow: true });
  if (!activeTab?.id || !/^https?:/.test(activeTab.url || "")) throw new Error(text("previewError"));
  const host = new URL(activeTab.url).hostname;
  if (host === "nihilist.site" || host === "www.nihilist.site") throw new Error(text("previewError"));
  const stored = await chrome.storage.local.get(["presets", "active"]);
  const bag = stored.presets || {};
  const active = stored.active || {};
  bag[String(full.id)] = full;
  active[host] = String(full.id);
  await chrome.storage.local.set({ presets: bag, active });
  try { await chrome.tabs.sendMessage(activeTab.id, { op: "apply", preset: full }); } catch (e) {}
  activeId = String(full.id);
  renderPresets();
  status(text("applied"));
}

async function boot() {
  const stored = await chrome.storage.local.get(["lang", "theme", "bridgePort", "bridgeUp", "active"]);
  lang = stored.lang || (((navigator.language || "").toLowerCase().startsWith("en")) ? "en" : "ru");
  theme = stored.theme || "light";
  $("port").value = stored.bridgePort || 3920;
  const [activeTab] = await chrome.tabs.query({ active: true, currentWindow: true });
  if (activeTab && activeTab.url && /^https?:/.test(activeTab.url)) currentHost = new URL(activeTab.url).hostname;
  activeId = stored.active?.[currentHost] || null;
  bridgeUp = Boolean(stored.bridgeUp);
  paint();
  await refresh();
}

$("gear").onclick = () => $("gear").setAttribute("aria-expanded", String($("menu").classList.toggle("open")));
$("theme").onclick = async () => {
  theme = theme === "dark" ? "light" : "dark";
  await chrome.storage.local.set({ theme });
  paint();
};
$("lang").onclick = async () => {
  lang = lang === "en" ? "ru" : "en";
  await chrome.storage.local.set({ lang });
  paint();
  if (user) await loadPresets();
};
$("login").onclick = () => chrome.tabs.create({ url: SITE + "/" + lang + "/login" });
$("tab-mine").onclick = async () => { tab = "mine"; paint(); await loadPresets(); };
$("tab-market").onclick = async () => { tab = "market"; paint(); await loadPresets(); };
$("platform").onchange = () => { paintPlatform(); if (user) loadPresets(); };
$("create").onclick = () => {
  $("name").value = "";
  $("css").value = "";
  $("editor").hidden = false;
  $("name").focus();
};
$("cancel").onclick = () => { $("editor").hidden = true; };
$("save").onclick = async () => {
  const name = $("name").value.trim();
  if (!name) { status(text("needName")); return; }
  try {
    await api("/api/presets", {
      method: "POST",
      headers: { "content-type": "application/json", "x-nihilist": "1" },
      body: JSON.stringify({
        name,
        host: currentHost || "*",
        css: $("css").value,
        replaceStyles: true,
        public: true
      })
    });
    status(text("saved"));
    $("editor").hidden = true;
    tab = "mine";
    paint();
    await loadPresets();
  } catch (e) { status(e.message); }
};
function moveMarket(step) {
  marketIndex = (marketIndex + step + presets.length) % presets.length;
  renderPresets();
}
$("market-apply").onclick = () => {
  const card = presets[marketIndex];
  if (card) activate(card).catch((e) => status(e.message));
};
$("prev").onclick = () => moveMarket(-1);
$("next").onclick = () => moveMarket(1);
$("code").onclick = async () => {
  const card = presets[marketIndex];
  if (!card) return;
  const preview = $("preview-css");
  if (!preview.hidden) { preview.hidden = true; return; }
  try {
    const full = await api("/api/presets/" + card.id);
    if (tab !== "market" || presets[marketIndex]?.id !== card.id) return;
    preview.textContent = full.css || "";
    preview.hidden = false;
  } catch (e) { status(e.message); }
};
$("market-save").onclick = async () => {
  const card = presets[marketIndex];
  if (!card) return;
  $("market-save").disabled = true;
  try {
    const full = await api("/api/presets/" + card.id);
    await api("/api/presets", {
      method: "POST",
      headers: { "content-type": "application/json", "x-nihilist": "1" },
      body: JSON.stringify({ ...full, public: false })
    });
    tab = "mine";
    paint();
    status(text("saved"));
    await loadPresets();
  } catch (e) {
    status(e.message);
  } finally {
    $("market-save").disabled = false;
  }
};
$("import").onclick = () => $("file").click();
$("file").onchange = async () => {
  const file = $("file").files && $("file").files[0];
  if (!file) return;
  try {
    const body = JSON.parse(await file.text());
    await api("/api/presets", { method: "POST", headers: { "content-type": "application/json", "x-nihilist": "1" }, body: JSON.stringify(body) });
    status(text("saved"));
    await loadPresets();
  } catch (e) { status(e.message); }
};
$("prompt").onclick = async () => {
  const port = Number($("port").value) || 3920;
  await navigator.clipboard.writeText(promptText(port));
  status(text("copied"));
};
$("mcp").onclick = async () => {
  const port = Number($("port").value) || 3920;
  await chrome.storage.local.set({ bridgePort: port });
  status(bridgeUp ? text("mcpOn") : text("connection") + " · " + port);
};
$("port").onchange = () => chrome.storage.local.set({ bridgePort: Number($("port").value) || 3920 });
chrome.storage.onChanged.addListener((changes, area) => {
  if (area !== "local" || !changes.bridgeUp) return;
  bridgeUp = Boolean(changes.bridgeUp.newValue);
  $("mcp").textContent = text(bridgeUp ? "mcpOn" : "mcp");
  status(bridgeUp ? text("mcpOn") : "");
});
boot().catch((e) => status(e.message));
