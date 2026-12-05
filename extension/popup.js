
const SITE = "https://nihilist.site";
const I18N = {
  ru: {
    login: "Войти через Яндекс",
    mine: "Мои пресеты",
    market: "Маркетплейс",
    save: "Сохранить",
    code: "Посмотреть код",
    catalog: "Весь каталог",
    theme: "Тёмная тема",
    themeBack: "Светлая тема",
    lang: "English",
    original: "Оригинал",
    empty: "Пресеты появятся здесь.",
    applied: "Пресет включен на этой вкладке.",
    saved: "Пресет сохранен.",
    host: "Сайт",
    hostSearch: "Поиск сайта",
    hostEmpty: "Сайты не найдены.",
    marketPresets: "Пресеты",
    previewError: "Выберите обычную вкладку сайта.",
    previous: "Предыдущий пресет",
    next: "Следующий пресет",
    apply: "Применить",
    loading: "Загрузка пресетов…",
    checking: "Проверка входа…",
    applying: "Применение пресета…",
    restoring: "Восстановление страницы…",
    saving: "Сохранение пресета…",
    loadingCode: "Загрузка кода…",
    loadError: "Не удалось загрузить пресеты",
    authError: "Не удалось проверить вход",
    applyError: "Не удалось применить пресет. Обновите вкладку и повторите.",
    actionError: "Не удалось выполнить действие",
  },
  en: {
    login: "Sign in with Yandex",
    mine: "My presets",
    market: "Marketplace",
    save: "Save",
    code: "View code",
    catalog: "Full catalog",
    theme: "Dark theme",
    themeBack: "Light theme",
    lang: "Русский",
    original: "Original",
    empty: "Presets will show up here.",
    applied: "Preset is on for this tab.",
    saved: "Preset saved.",
    host: "Site",
    hostSearch: "Find a site",
    hostEmpty: "No sites found.",
    marketPresets: "Presets",
    previewError: "Select a regular website tab.",
    previous: "Previous preset",
    next: "Next preset",
    apply: "Apply",
    loading: "Loading presets…",
    checking: "Checking sign-in…",
    applying: "Applying preset…",
    restoring: "Restoring the page…",
    saving: "Saving preset…",
    loadingCode: "Loading code…",
    loadError: "Could not load presets",
    authError: "Could not check sign-in",
    applyError: "Could not apply the preset. Reload the tab and try again.",
    actionError: "Could not complete the action",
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
let toastTimer;
const loadingJobs = new Map();

const $ = (id) => document.getElementById(id);
const text = (key) => (I18N[lang] || I18N.ru)[key];

function paint() {
  document.documentElement.lang = lang;
  document.documentElement.dataset.theme = theme;
  document.body.dataset.auth = user ? "1" : "0";
  $("login").textContent = text("login");
  $("tab-mine").textContent = text("mine");
  $("tab-market").textContent = text("market");
  $("tab-mine").className = tab === "mine" ? "on" : "";
  $("tab-market").className = tab === "market" ? "on" : "";
  $("market-save").textContent = text("save");
  $("market-track").setAttribute("aria-label", text("marketPresets"));
  $("prev").setAttribute("aria-label", text("previous"));
  $("next").setAttribute("aria-label", text("next"));
  $("mine").hidden = tab !== "mine";
  $("market").hidden = tab !== "market";
  $("tab-mine").setAttribute("aria-pressed", String(tab === "mine"));
  $("tab-market").setAttribute("aria-pressed", String(tab === "market"));
  $("code").textContent = text("code");
  $("catalog").textContent = text("catalog") + " ↗";
  $("catalog").href = SITE + "/" + lang;
  $("theme").setAttribute("aria-label", text(theme === "dark" ? "themeBack" : "theme"));
  $("lang").textContent = lang === "en" ? "RU" : "EN";
  $("lang").setAttribute("aria-label", text("lang"));
  paintPlatform();
  paintDev();
  paintLoading();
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

function status(message, error = false) {
  clearTimeout(toastTimer);
  const toast = $("status");
  toast.classList.toggle("error", Boolean(message && error));
  toast.textContent = message || "";
  if (message) toastTimer = setTimeout(() => { toast.textContent = ""; }, 6000);
}

function showError(key, error) {
  const detail = error?.message;
  status(text(key) + (detail ? " · " + detail : ""), true);
}

function paintLoading() {
  const key = [...loadingJobs.values()].at(-1);
  const indicator = $("loading");
  indicator.textContent = key ? text(key) : "";
  indicator.hidden = !key;
}

function setLoading(id, key) {
  if (key) loadingJobs.set(id, key);
  else loadingJobs.delete(id);
  paintLoading();
}

async function runAction(button, key, action) {
  const job = Symbol();
  button.disabled = true;
  button.setAttribute("aria-busy", "true");
  setLoading(job, key);
  try {
    await action();
  } catch (e) {
    showError("actionError", e);
  } finally {
    button.disabled = false;
    button.removeAttribute("aria-busy");
    setLoading(job);
  }
}

async function api(path, options) {
  const res = await fetch(SITE + path, {
    credentials: "include",
    headers: { "x-nihilist": "1" },
    signal: AbortSignal.timeout(12000),
    ...options
  });
  const data = await res.json().catch(() => ({}));
  if (!res.ok) {
    const error = new Error(data.error || res.statusText || String(res.status));
    error.status = res.status;
    throw error;
  }
  return data;
}

async function refresh() {
  try {
    const me = await api("/api/me");
    user = me.user;
  } catch (e) {
    user = null;
    if (e.status !== 401) showError("authError", e);
  } finally {
    setLoading("auth");
  }
  paint();
  if (user && !devMode) await loadPresets();
}

async function loadPresets() {
  const request = ++listRequest;
  const query = tab === "mine" ? "/api/presets?mine=1" : "/api/presets?host=" + encodeURIComponent(selectedPlatform);
  presets = [];
  marketIndex = 0;
  setLoading("presets", "loading");
  renderPresets("");
  try {
    const data = await api(query);
    if (request !== listRequest) return;
    presets = data.presets || [];
    renderPresets();
  } catch (e) {
    if (request === listRequest) showError("loadError", e);
  } finally {
    if (request === listRequest) setLoading("presets");
  }
}

function renderPresets(message = text("empty")) {
  if (tab === "market") {
    const track = $("market-track");
    $("preview").hidden = !presets.length;
    $("market-empty").hidden = Boolean(presets.length) || !message;
    $("market-empty").textContent = message;
    $("preview-js").hidden = true;
    $("pager").hidden = presets.length < 2;
    track.replaceChildren(...presets.map(marketSlide));
    track.scrollLeft = 0;
    marketIndex = 0;
    updateMarketActions();
    return;
  }
  $("list").replaceChildren(presetRow(text("original"), !activeId, "restoring", restoreOriginal));
  const visible = presets.filter((preset) => selectedPlatform === "*" || preset.host === selectedPlatform || preset.host === "*");
  if (!visible.length && message) {
    const empty = document.createElement("p");
    empty.className = "list-empty";
    empty.textContent = message;
    $("list").append(empty);
  }
  for (const card of visible) {
    $("list").append(presetRow(card.name, String(card.id) === activeId, "applying", () => activate(card)));
  }
}

function marketSlide(card, index) {
  const slide = $("market-slide-template").content.firstElementChild.cloneNode(true);
  const art = slide.querySelector("img");
  if (card.artwork?.startsWith("/art/") || card.artwork === "/api/presets/" + card.id + "/cover") {
    if (index > 1) art.loading = "lazy";
    art.src = SITE + card.artwork;
    art.hidden = false;
  }
  const action = slide.querySelector(".market-art");
  action.setAttribute("aria-label", text("apply") + " — " + card.name);
  action.querySelector("span").textContent = text("apply");
  action.onclick = () => {
    if (index !== marketIndex) scrollToPreset(index);
    else runAction(action, "applying", () => activate(card));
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
  $("preview-js").hidden = true;
  updateMarketActions();
};

function presetRow(name, selected, loading, action) {
  const row = document.createElement("div");
  row.className = "item" + (selected ? " on" : "");
  const button = document.createElement("button");
  button.type = "button";
  button.textContent = name;
  button.setAttribute("aria-pressed", String(selected));
  button.onclick = () => runAction(button, loading, action);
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
  try {
    await chrome.tabs.sendMessage(activeTab.id, { op: "apply", preset: full });
  } catch {
    throw new Error(text("applyError"));
  }
  activeId = String(full.id);
  if (tab === "mine") renderPresets();
  status(text("applied"));
}

async function boot() {
  setLoading("auth", "checking");
  const stored = await chrome.storage.local.get(["lang", "theme", "devMode", "active"]);
  lang = stored.lang || (((navigator.language || "").toLowerCase().startsWith("en")) ? "en" : "ru");
  theme = stored.theme || "light";
  const [activeTab] = await chrome.tabs.query({ active: true, currentWindow: true });
  if (activeTab && activeTab.url && /^https?:/.test(activeTab.url)) currentHost = new URL(activeTab.url).hostname;
  selectedPlatform = PLATFORMS.some(([host]) => host === currentHost) ? currentHost : currentHost ? "*" : "music.yandex.ru";
  activeId = stored.active?.[currentHost] || null;
  devMode = Boolean(stored.devMode);
  await refresh();
  if (user && devMode) await initDev();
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
  if (user && !devMode) await loadPresets();
};
$("login").onclick = () => chrome.tabs.create({ url: SITE + "/" + lang + "/login" })
  .catch((e) => showError("actionError", e));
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
$("code").onclick = () => {
  const card = presets[marketIndex];
  if (!card) return;
  const preview = $("preview-js");
  if (!preview.hidden) { preview.hidden = true; return; }
  runAction($("code"), "loadingCode", async () => {
    const full = await api("/api/presets/" + card.id);
    if (tab !== "market" || presets[marketIndex]?.id !== card.id) return;
    preview.textContent = full.js;
    preview.hidden = false;
  });
};
$("market-save").onclick = () => {
  const card = presets[marketIndex];
  if (!card) return;
  runAction($("market-save"), "saving", async () => {
    const full = await api("/api/presets/" + card.id);
    await api("/api/presets", {
      method: "POST",
      headers: { "content-type": "application/json", "x-nihilist": "1" },
      body: JSON.stringify({
        name: full.name, host: full.host, description: full.description, js: full.js, public: false,
        cover_from: full.artwork === "/api/presets/" + full.id + "/cover" ? full.id : undefined
      })
    });
    tab = "mine";
    paint();
    status(text("saved"));
    await loadPresets();
  });
};
document.addEventListener("DOMContentLoaded", () => boot().catch((error) => {
  setLoading("auth");
  paint();
  showError("actionError", error);
}));
