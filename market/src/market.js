(() => {
  const root = document.documentElement;
  const toast = document.getElementById("toast");
  let toastTimer;
  let navigation = 0;
  let suggestionRequest;
  let suggestionTimer;
  let activeOption = -1;

  function showToast(message) {
    clearTimeout(toastTimer);
    toast.textContent = message;
    toastTimer = setTimeout(() => { toast.textContent = ""; }, 6000);
  }

  function setPreference(name, value) {
    const secure = location.protocol === "https:" ? "; Secure" : "";
    document.cookie = name + "=" + value + "; Path=/; Max-Age=31536000; SameSite=Lax" + secure;
  }

  function syncHeader() {
    const url = new URL(location.href);
    document.querySelectorAll(".links a").forEach((link) => {
      const current = new URL(link.href).pathname === url.pathname;
      link.classList.toggle("on", current);
      if (current) link.setAttribute("aria-current", "page");
      else link.removeAttribute("aria-current");
    });
    document.querySelector(".search input").value = url.searchParams.get("q") || "";
    syncThemeLink(url);
    const language = document.querySelector(".lang");
    const page = url.pathname.replace(/^\/(ru|en)/, "");
    language.href = "/" + language.hreflang + (page === "/login" ? "/my" : page) + url.search;
  }

  function syncThemeLink(url = new URL(location.href)) {
    const themeLink = document.querySelector(".theme-link");
    const themeUrl = new URL(themeLink.href);
    themeUrl.searchParams.set("theme", root.dataset.theme === "dark" ? "light" : "dark");
    themeUrl.searchParams.set("back", url.pathname + url.search);
    themeLink.href = themeUrl;
  }

  function revealActiveFilter(scrollLeft = 0) {
    const row = document.querySelector(".platforms");
    const active = row?.querySelector("[aria-current=true]");
    if (!active) return;
    row.scrollLeft = scrollLeft;
    const viewport = row.getBoundingClientRect();
    const card = active.getBoundingClientRect();
    if (card.right > viewport.right) row.scrollLeft += card.right - viewport.right + 8;
    if (card.left < viewport.left) row.scrollLeft -= viewport.left - card.left + 8;
  }

  function expandCard(card) {
    if (card.hasAttribute("data-expanded")) return;
    const caption = card.querySelector("b");
    const width = card.offsetWidth;
    const row = card.offsetParent;
    const viewport = card.closest(".hero, .strip");
    if (!caption || !width || !row || !viewport) return;
    const rect = viewport.getBoundingClientRect();
    const skew = Math.abs(Number.parseFloat(getComputedStyle(card).getPropertyValue("--card-skew")) || 14);
    const inset = Math.min(20, Math.ceil(card.offsetHeight * Math.tan(skew * Math.PI / 180) / 2));
    const maxWidth = Math.max(width, rect.width - 2 * inset);
    const expanded = Math.min(maxWidth, Math.ceil(Math.max(width * 1.13, width + caption.scrollWidth - caption.clientWidth + 3)));
    const left = row.getBoundingClientRect().left + card.offsetLeft - row.scrollLeft;
    const preferred = left - (expanded - width) / 2;
    const start = Math.min(Math.max(preferred, rect.left + inset), rect.right - inset - expanded);
    card.style.setProperty("--card-expanded-width", expanded + "px");
    card.style.setProperty("--card-overhang", (width - expanded) + "px");
    card.style.setProperty("--card-shift", (start - left) + "px");
    card.setAttribute("data-expanded", "");
  }

  function collapseCard(card) {
    if (!card.matches(":hover, :focus-visible")) card.removeAttribute("data-expanded");
  }

  document.addEventListener("pointerover", (event) => {
    const card = event.target.closest(".shot, .tile");
    if (card && event.pointerType !== "touch" && !card.contains(event.relatedTarget)) expandCard(card);
  });
  document.addEventListener("pointerout", (event) => {
    const card = event.target.closest(".shot, .tile");
    if (card && !card.contains(event.relatedTarget)) collapseCard(card);
  });
  document.addEventListener("focusin", (event) => {
    if (event.target.matches(".shot:focus-visible, .tile:focus-visible")) expandCard(event.target);
  });
  document.addEventListener("focusout", (event) => {
    if (event.target.matches(".shot, .tile")) queueMicrotask(() => collapseCard(event.target));
  });

  async function go(url, { push = true, body } = {}) {
    const id = ++navigation;
    closeSuggestions();
    try {
      const res = await fetch(url, {
        method: body ? "POST" : "GET",
        body,
        headers: { "x-nihilist": "fragment" },
        credentials: "same-origin"
      });
      if (!res.ok && res.status !== 404) throw new Error(res.statusText);
      const html = await res.text();
      if (id !== navigation) return;
      const doc = new DOMParser().parseFromString(html, "text/html");
      const next = doc.getElementById("main");
      const top = doc.querySelector(".top");
      if (!next || !top) throw new Error("Missing page fragment");
      const currentTop = document.querySelector(".top");
      if (top.dataset.lang !== root.lang) {
        const footer = doc.getElementById("market-footer");
        if (footer) document.getElementById("market-footer").replaceWith(footer);
      }
      if (top.dataset.lang !== root.lang || top.dataset.user !== root.dataset.user) {
        currentTop.replaceWith(top);
        root.lang = top.dataset.lang;
        root.dataset.user = top.dataset.user;
        setPreference("lang", root.lang);
      }
      const current = document.getElementById("main");
      const filterScroll = current.querySelector(".platforms")?.scrollLeft || 0;
      current.replaceWith(next);
      revealActiveFilter(filterScroll);
      const final = new URL(res.url);
      if (push && final.href !== location.href) history.pushState({}, "", final.pathname + final.search);
      syncHeader();
      document.title = next.dataset.title;
      const metadata = doc.getElementById("page-seo");
      if (metadata) {
        document.head.querySelectorAll("[data-seo]").forEach((node) => node.remove());
        document.head.append(metadata.content);
      }
      if (push) window.scrollTo(0, 0);
    } catch (e) {
      if (id === navigation) showToast(document.querySelector(".top").dataset.error);
    }
  }

  function closeSuggestions() {
    clearTimeout(suggestionTimer);
    suggestionRequest?.abort();
    activeOption = -1;
    const list = document.getElementById("suggestions");
    const input = document.querySelector(".search input");
    list.hidden = true;
    list.replaceChildren();
    input.setAttribute("aria-expanded", "false");
    input.removeAttribute("aria-activedescendant");
  }

  async function suggest(input) {
    const request = new AbortController();
    suggestionRequest = request;
    const url = new URL("/api/suggestions", location.origin);
    url.searchParams.set("q", input.value.trim());
    const platform = new URL(location.href).searchParams.get("platform");
    if (platform) url.searchParams.set("platform", platform);
    try {
      const res = await fetch(url, { signal: request.signal });
      if (!res.ok) return;
      const { presets } = await res.json();
      if (request.signal.aborted || document.activeElement !== input || !presets.length) return;
      const list = document.getElementById("suggestions");
      list.replaceChildren(...presets.map((preset) => {
        const option = document.createElement("a");
        option.href = "/" + root.lang + "/preset/" + preset.id;
        option.dataset.spa = "";
        option.id = "suggestion-" + preset.id;
        option.tabIndex = -1;
        option.setAttribute("role", "option");
        option.setAttribute("aria-selected", "false");
        const title = document.createElement("b");
        title.textContent = preset.name;
        const host = document.createElement("small");
        host.textContent = preset.host === "*" ? (root.lang === "en" ? "Any site" : "Любой сайт") : preset.host;
        option.append(title, host);
        return option;
      }));
      list.hidden = false;
      input.setAttribute("aria-expanded", "true");
    } catch {
      // The form still submits a full preset search if suggestions are unavailable.
    }
  }

  document.addEventListener("input", (event) => {
    const input = event.target;
    if (!input.matches(".search input")) return;
    closeSuggestions();
    if (input.value.trim()) suggestionTimer = setTimeout(() => suggest(input), 140);
  });

  document.addEventListener("keydown", (event) => {
    const input = event.target;
    if (!input.matches(".search input") || event.isComposing) return;
    const options = [...document.querySelectorAll("#suggestions [role=option]")];
    if (event.key === "Escape") {
      closeSuggestions();
    } else if (options.length && (event.key === "ArrowDown" || event.key === "ArrowUp")) {
      event.preventDefault();
      const direction = event.key === "ArrowDown" ? 1 : -1;
      activeOption = activeOption < 0 && direction < 0 ? options.length - 1 : (activeOption + direction + options.length) % options.length;
      options.forEach((option, i) => option.setAttribute("aria-selected", String(i === activeOption)));
      input.setAttribute("aria-activedescendant", options[activeOption].id);
      options[activeOption].scrollIntoView({ block: "nearest" });
    } else if (event.key === "Enter" && options[activeOption]) {
      event.preventDefault();
      go(new URL(options[activeOption].href));
    }
  });

  document.addEventListener("pointerdown", (event) => {
    if (event.target.closest("#suggestions [role=option]")) event.preventDefault();
  });

  document.addEventListener("focusout", (event) => {
    if (event.target.closest(".search") && !event.relatedTarget?.closest(".search")) closeSuggestions();
  });

  document.addEventListener("click", (event) => {
    if (!event.target.closest(".search")) closeSuggestions();
    const scroll = event.target.closest("[data-scroll]");
    if (scroll) {
      const row = document.getElementById("strip");
      if (row) row.scrollBy({ left: Number(scroll.dataset.scroll) * (row.firstElementChild.offsetWidth + 8) });
      return;
    }
    if (event.metaKey || event.ctrlKey || event.shiftKey || event.altKey || event.defaultPrevented) return;
    if (event.target.closest(".theme-link")) {
      event.preventDefault();
      root.dataset.theme = root.dataset.theme === "dark" ? "light" : "dark";
      setPreference("theme", root.dataset.theme);
      syncThemeLink();
      return;
    }
    const chromeLink = event.target.closest("[data-chrome-link]");
    if (chromeLink) {
      event.preventDefault();
      if (navigator.clipboard) {
        navigator.clipboard.writeText(chromeLink.getAttribute("href")).then(() => {
          showToast(chromeLink.dataset.copied);
        }).catch(() => showToast(chromeLink.dataset.fallback));
      } else {
        showToast(chromeLink.dataset.fallback);
      }
      return;
    }
    const link = event.target.closest("a[data-spa]");
    if (!link || link.origin !== location.origin) return;
    event.preventDefault();
    go(new URL(link.href));
  });

  document.addEventListener("submit", (event) => {
    const form = event.target;
    if (!form.matches("form[data-spa]")) return;
    event.preventDefault();
    const url = new URL(form.action);
    const data = new URLSearchParams(new FormData(form));
    if (form.method === "post") {
      go(url, { body: data });
      return;
    }
    const platform = new URL(location.href).searchParams.get("platform");
    if (platform) url.searchParams.set("platform", platform);
    const search = data.get("q")?.trim();
    if (search) url.searchParams.set("q", search);
    go(url);
  });

  addEventListener("popstate", () => go(new URL(location.href), { push: false }));
  syncHeader();
  revealActiveFilter();
})();
