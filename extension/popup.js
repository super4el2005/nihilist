
const SITE = "https://nihilist.site";
const BRIDGE_DOWNLOADS = "https://github.com/super4el2005/nihilist/releases/latest/download/";
const BRIDGE_BINARIES = "macOS Apple Silicon — bridge-macos-arm64; macOS Intel — bridge-macos-x64; Linux x64 — bridge-linux-x64; Linux ARM64 — bridge-linux-arm64; Windows x64 — bridge-windows-x64.exe.";
const I18N = {
  ru: {
    login: "Войти через Яндекс",
    mine: "Мои пресеты",
    market: "Маркетплейс",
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
    original: "Оригинал",
    empty: "Пресеты появятся здесь.",
    applied: "Пресет включен на этой вкладке.",
    copied: "Промпт скопирован.",
    copyError: "Не удалось скопировать промпт.",
    saved: "Пресет сохранен.",
    host: "Сайт",
    hostSearch: "Поиск сайта",
    hostEmpty: "Сайты не найдены.",
    marketPresets: "Пресеты",
    previewError: "Выберите обычную вкладку сайта.",
    connection: "Подключение к MCP",
    previous: "Предыдущий пресет",
    next: "Следующий пресет",
    apply: "Применить",
    loading: "Загрузка…"
  },
  en: {
    login: "Sign in with Yandex",
    mine: "My presets",
    market: "Marketplace",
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
    original: "Original",
    empty: "Presets will show up here.",
    applied: "Preset is on for this tab.",
    copied: "Prompt copied.",
    copyError: "Could not copy the prompt.",
    saved: "Preset saved.",
    host: "Site",
    hostSearch: "Find a site",
    hostEmpty: "No sites found.",
    marketPresets: "Presets",
    previewError: "Select a regular website tab.",
    connection: "Connecting to MCP",
    previous: "Previous preset",
    next: "Next preset",
    apply: "Apply",
    loading: "Loading…"
  }
};
const PLATFORMS = [
  ["music.yandex.ru", "Я.Музыка", "Яндекс Музыка"],
  ["vk.com", "VK", "ВКонтакте"],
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
let selectedPlatform = "music.yandex.ru";
let highlightedPlatform = 0;
let activeId = null;
let marketIndex = 0;
let listRequest = 0;
let bridgeUp = false;
let toastTimer;

const $ = (id) => document.getElementById(id);
const text = (key) => (I18N[lang] || I18N.ru)[key];

function promptText(port) {
  const ru = lang !== "en";
  const head = ru
    ? "Создай пресет NIHILIST для открытого сайта по требованиям пользователя. Выбери точечную правку или полную замену интерфейса."
    : "Build a NIHILIST preset for the open site based on the user's requirements. Choose a targeted edit or a full UI rebuild.";
  const steps = ru
    ? [
        "Определи ОС и архитектуру машины, где будет запущен MCP. Скачай готовый бинарь NIHILIST Bridge, добавив к " + BRIDGE_DOWNLOADS + " подходящее имя файла. " + BRIDGE_BINARIES,
        "На macOS/Linux сделай скачанный файл исполняемым через chmod +x. Подключи его абсолютный путь как команду MCP-сервера (транспорт stdio) с аргументами --port " + port + ". MCP-клиент сам запустит процесс. Если порт занят, выбери свободный порт на 127.0.0.1 и сообщи его пользователю.",
        "Дождись, пока пользователь нажмёт «Подключить MCP». Вызови snapshot для нужного host и изучи outline, styles и resources.",
        "Составь карту API для нужных функций. В Network или другом доступном сетевом инспекторе посмотри Fetch/XHR и запросы при обычных действиях пользователя. Для каждого действия запиши метод, путь, параметры или тело, форму ответа, требования к сессии, обработку ошибок и связь с состоянием интерфейса. resources из snapshot даёт только список URL. Если инспектора нет, используй доступный исходный код фронтенда или попроси обезличенные примеры запросов и ответов. Неподтверждённые операции оставь неподключёнными.",
        "Для небольшой задачи сохрани DOM и поведение сайта, добавив точечный CSS/JS с replaceStyles: false. Если требования охватывают много экранов или точечные правки слишком дороги, поставь replaceStyles: true, скрой исходный интерфейс и смонтируй свой корневой элемент через js. replaceStyles отключает стили, а DOM и JS сайта остаются. Дождись готовности DOM и сделай повторное применение безопасным: один корневой элемент и один набор обработчиков.",
        "Построй новый интерфейс на подтверждённых API сайта. Вынеси запросы и преобразование ответов в небольшой слой API, вызывай его из соответствующих действий интерфейса, обрабатывай загрузку, пустые данные и ошибки. Используй обычную сессию браузера и штатные механизмы сайта. Не копируй токены, cookies или пользовательские ответы в код пресета. Для работы с реальными API оставь replacements пустым. Запросы, меняющие данные, привязывай к явным действиям пользователя.",
        "Вызови apply с host, css, js, replaceStyles и replacements. Проверь загрузку, повторное применение и нужные сценарии, используя чтение данных или тестовые записи для проверки. Затем вызови save_preset с теми же полями, названием и описанием. Укажи public: false, если пользователь не просил публиковать пресет."
      ]
    : [
        "Identify the OS and architecture of the machine that will run MCP. Download the prebuilt NIHILIST Bridge by appending the matching filename to " + BRIDGE_DOWNLOADS + ". " + BRIDGE_BINARIES,
        "On macOS/Linux, make the downloaded file executable with chmod +x. Configure its absolute path as the stdio MCP server command with arguments --port " + port + ". The MCP client starts the process. If the port is busy, choose a free port on 127.0.0.1 and tell the user which port to enter.",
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
  $("login").textContent = text("login");
  $("tab-mine").textContent = text("mine");
  $("tab-market").textContent = text("market");
  $("tab-mine").className = tab === "mine" ? "on" : "";
  $("tab-market").className = tab === "market" ? "on" : "";
  $("prompt").textContent = text("prompt");
  $("market-save").textContent = text("save");
  $("market-track").setAttribute("aria-label", text("marketPresets"));
  $("prev").setAttribute("aria-label", text("previous"));
  $("next").setAttribute("aria-label", text("next"));
  $("mine").hidden = tab !== "mine";
  $("market").hidden = tab !== "market";
  $("tab-mine").setAttribute("aria-pressed", String(tab === "mine"));
  $("tab-market").setAttribute("aria-pressed", String(tab === "market"));
  $("code").textContent = text("code");
  $("port-label").textContent = text("port");
  $("catalog").textContent = text("catalog") + " ↗";
  $("catalog").href = SITE + "/" + lang;
  $("theme").setAttribute("aria-label", text(theme === "dark" ? "themeBack" : "theme"));
  $("lang").textContent = lang === "en" ? "RU" : "EN";
  $("lang").setAttribute("aria-label", text("lang"));
  $("mcp").textContent = text(bridgeUp ? "mcpOn" : "mcp");
  paintPlatform();
}

function platformLabel(host, name) {
  return lang === "en" && host === "*" ? "Any site" : name;
}

function paintPlatform() {
  const name = platformLabel(...PLATFORMS.find(([host]) => host === selectedPlatform));
  $("plat-name").textContent = name;
  $("current-host").textContent = selectedPlatform === "*" ? currentHost : selectedPlatform;
  $("platform-note").hidden = selectedPlatform !== "music.yandex.ru";
  $("platform").setAttribute("aria-label", text("host") + ": " + name);
  $("platform-options").setAttribute("aria-label", text("host"));
  $("platform-search").placeholder = text("hostSearch");
  $("platform-search").setAttribute("aria-label", text("hostSearch"));
  $("platform-empty").textContent = text("hostEmpty");
  closePlatform();
}

function searchPlatforms(highlightSelected = false) {
  const clean = (value) => value.toLowerCase().replace(/[^\p{L}\p{N}*]+/gu, "");
  const query = clean($("platform-search").value);
  const matches = PLATFORMS.filter(([host, name, alias = ""]) =>
    clean(host).includes(query) || clean(platformLabel(host, name)).includes(query) || clean(alias).includes(query)
  );
  $("platform-options").replaceChildren(...matches.map(([host, name], index) => {
    const option = document.createElement("div");
    option.id = "platform-option-" + index;
    option.dataset.host = host;
    option.setAttribute("role", "option");
    option.setAttribute("aria-selected", String(host === selectedPlatform));
    option.textContent = platformLabel(host, name);
    return option;
  }));
  $("platform-empty").hidden = matches.length > 0;
  highlightPlatform(highlightSelected ? Math.max(matches.findIndex(([host]) => host === selectedPlatform), 0) : 0);
}

function highlightPlatform(index) {
  const options = $("platform-options").children;
  const input = $("platform-search");
  if (!options.length) {
    input.removeAttribute("aria-activedescendant");
    return;
  }
  highlightedPlatform = (index + options.length) % options.length;
  for (const option of options) option.classList.remove("highlighted");
  const option = options[highlightedPlatform];
  option.classList.add("highlighted");
  input.setAttribute("aria-activedescendant", option.id);
  option.scrollIntoView({ block: "nearest" });
}

function openPlatform() {
  const input = $("platform-search");
  $("platform-panel").hidden = false;
  $("platform").setAttribute("aria-expanded", "true");
  input.setAttribute("aria-expanded", "true");
  input.value = "";
  searchPlatforms(true);
  input.focus();
}

function closePlatform() {
  $("platform-panel").hidden = true;
  $("platform").setAttribute("aria-expanded", "false");
  $("platform-search").setAttribute("aria-expanded", "false");
  $("platform-search").removeAttribute("aria-activedescendant");
}

function choosePlatform(host) {
  $("platform").focus();
  closePlatform();
  if (host === selectedPlatform) return;
  selectedPlatform = host;
  paintPlatform();
  if (user) loadPresets();
}

function status(message) {
  clearTimeout(toastTimer);
  const toast = $("status");
  toast.textContent = message || "";
  if (message) toastTimer = setTimeout(() => { toast.textContent = ""; }, 6000);
}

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
  const query = tab === "mine" ? "/api/presets?mine=1" : "/api/presets?host=" + encodeURIComponent(selectedPlatform);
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
    const track = $("market-track");
    $("preview").hidden = !presets.length;
    $("market-empty").hidden = Boolean(presets.length);
    $("market-empty").textContent = message;
    $("preview-css").hidden = true;
    $("pager").hidden = presets.length < 2;
    track.replaceChildren(...presets.map(marketSlide));
    track.scrollLeft = 0;
    marketIndex = 0;
    updateMarketActions();
    return;
  }
  $("list").replaceChildren(presetRow(text("original"), !activeId, restoreOriginal));
  const visible = presets.filter((preset) => selectedPlatform === "*" || preset.host === selectedPlatform || preset.host === "*");
  if (!visible.length) {
    const empty = document.createElement("p");
    empty.className = "list-empty";
    empty.textContent = message;
    $("list").append(empty);
  }
  for (const card of visible) {
    $("list").append(presetRow(card.name, String(card.id) === activeId, () => activate(card)));
  }
}

function marketSlide(card, index) {
  const slide = $("market-slide-template").content.firstElementChild.cloneNode(true);
  const art = slide.querySelector("img");
  if (card.artwork?.startsWith("/art/")) {
    if (index > 1) art.loading = "lazy";
    art.src = SITE + card.artwork;
    art.hidden = false;
  }
  const action = slide.querySelector(".market-art");
  action.setAttribute("aria-label", text("apply") + " — " + card.name);
  action.querySelector("span").textContent = text("apply");
  action.onclick = () => {
    if (index !== marketIndex) scrollToPreset(index);
    else activate(card).catch((e) => status(e.message));
  };
  slide.querySelector(".market-name b").textContent = card.name;
  return slide;
}

function updateMarketActions() {
  $("prev").disabled = marketIndex === 0;
  $("next").disabled = marketIndex >= presets.length - 1;
  $("market-save").title = presets[marketIndex]?.name || "";
  $("code").title = presets[marketIndex]?.name || "";
}

function scrollToPreset(index) {
  const track = $("market-track");
  const slide = track.children[index];
  if (!slide) return;
  track.scrollLeft = slide.offsetLeft;
}

$("market-track").onscroll = () => {
  const track = $("market-track");
  const step = track.children[1]?.offsetLeft || 0;
  const index = step ? Math.min(Math.round(track.scrollLeft / step), presets.length - 1) : 0;
  if (index === marketIndex) return;
  marketIndex = index;
  $("preview-css").hidden = true;
  updateMarketActions();
};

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
  if (tab === "mine") renderPresets();
  status(text("applied"));
}

async function boot() {
  const stored = await chrome.storage.local.get(["lang", "theme", "bridgePort", "bridgeUp", "active"]);
  lang = stored.lang || (((navigator.language || "").toLowerCase().startsWith("en")) ? "en" : "ru");
  theme = stored.theme || "light";
  $("port").value = stored.bridgePort || 3920;
  const [activeTab] = await chrome.tabs.query({ active: true, currentWindow: true });
  if (activeTab && activeTab.url && /^https?:/.test(activeTab.url)) currentHost = new URL(activeTab.url).hostname;
  selectedPlatform = PLATFORMS.some(([host]) => host === currentHost) ? currentHost : currentHost ? "*" : "music.yandex.ru";
  activeId = stored.active?.[currentHost] || null;
  bridgeUp = Boolean(stored.bridgeUp);
  paint();
  await refresh();
}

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
$("platform").onclick = () => {
  if ($("platform-panel").hidden) openPlatform();
  else closePlatform();
};
$("platform").onkeydown = (event) => {
  if (event.key !== "ArrowDown" && event.key !== "ArrowUp") return;
  event.preventDefault();
  openPlatform();
};
$("platform-search").oninput = () => searchPlatforms();
$("platform-search").onkeydown = (event) => {
  if (event.isComposing) return;
  const options = $("platform-options").children;
  if (event.key === "Escape") {
    event.preventDefault();
    event.stopPropagation();
    $("platform").focus();
    closePlatform();
  } else if (options.length && (event.key === "ArrowDown" || event.key === "ArrowUp")) {
    event.preventDefault();
    highlightPlatform(highlightedPlatform + (event.key === "ArrowDown" ? 1 : -1));
  } else if (options.length && event.key === "Enter") {
    event.preventDefault();
    choosePlatform(options[highlightedPlatform].dataset.host);
  }
};
$("platform-picker").onfocusout = (event) => {
  if (!$("platform-picker").contains(event.relatedTarget)) closePlatform();
};
$("platform-options").onpointerdown = (event) => {
  if (event.target.closest("[data-host]")) event.preventDefault();
};
$("platform-options").onclick = (event) => {
  const option = event.target.closest("[data-host]");
  if (option) choosePlatform(option.dataset.host);
};
$("prev").onclick = () => scrollToPreset(marketIndex - 1);
$("next").onclick = () => scrollToPreset(marketIndex + 1);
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
$("prompt").onclick = async () => {
  const port = bridgePort();
  try {
    await navigator.clipboard.writeText(promptText(port));
    status(text("copied"));
  } catch {
    status(text("copyError"));
  }
};
$("mcp").onclick = async () => {
  const port = bridgePort();
  await chrome.storage.local.set({ bridgePort: port });
  status(bridgeUp ? text("mcpOn") : text("connection") + " · " + port);
};
function bridgePort() {
  const input = $("port");
  return input.value && input.validity.valid ? input.valueAsNumber : 3920;
}
$("port").onchange = () => {
  const port = bridgePort();
  $("port").value = port;
  return chrome.storage.local.set({ bridgePort: port });
};
chrome.storage.onChanged.addListener((changes, area) => {
  if (area !== "local" || !changes.bridgeUp) return;
  bridgeUp = Boolean(changes.bridgeUp.newValue);
  $("mcp").textContent = text(bridgeUp ? "mcpOn" : "mcp");
  status(bridgeUp ? text("mcpOn") : "");
});
boot().catch((e) => status(e.message));
