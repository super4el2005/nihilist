const SKIP = { "nihilist.site": 1, "www.nihilist.site": 1 };
let socket = null;
let socketPort = 0;
let reconnect = null;

function emit(preset) {
  document.dispatchEvent(new CustomEvent("nihilist-apply", { detail: preset }));
}

function snapshot() {
  const styles = [];
  let budget = 80000;
  for (const sheet of document.styleSheets) {
    if (budget <= 0) break;
    let text = "";
    try {
      for (const rule of sheet.cssRules) {
        text += rule.cssText + "\n";
        if (text.length > 20000) break;
      }
    } catch (e) {
      text = "";
    }
    text = text.slice(0, budget);
    budget -= text.length;
    styles.push({ href: sheet.href || "", text });
  }
  const resources = performance.getEntriesByType("resource").slice(0, 200).map((entry) => entry.name);
  return {
    url: location.href,
    host: location.hostname,
    title: document.title,
    outline: outline(document.body, 0).slice(0, 20000),
    styles,
    resources
  };
}

function outline(node, depth) {
  if (!node || depth > 4 || node.nodeType !== 1) return "";
  if (node.id === "nihilist-style") return "";
  const name = node.tagName.toLowerCase();
  const cls = typeof node.className === "string" && node.className ? "." + node.className.trim().split(/\s+/).slice(0, 2).join(".") : "";
  let out = "  ".repeat(depth) + name + cls + "\n";
  const kids = node.children || [];
  for (let i = 0; i < Math.min(kids.length, 12); i++) out += outline(kids[i], depth + 1);
  return out;
}

function remember(preset) {
  if (SKIP[location.hostname]) return;
  chrome.storage.local.get(["presets", "active"], (stored) => {
    const presets = stored.presets || {};
    const active = stored.active || {};
    const id = String(preset.id || ("live:" + location.hostname));
    presets[id] = Object.assign({ id, host: location.hostname }, preset);
    active[location.hostname] = id;
    chrome.storage.local.set({ presets, active });
  });
}

function applyStored() {
  if (SKIP[location.hostname]) return;
  chrome.storage.local.get(["presets", "active"], (stored) => {
    const id = stored.active && stored.active[location.hostname];
    const preset = id && stored.presets && stored.presets[id];
    if (preset) emit(preset);
  });
}

function reply(id, ok, data, error) {
  if (!socket || socket.readyState !== 1) return;
  socket.send(JSON.stringify({ type: "reply", id, ok, data: data || null, error: error || "" }));
}

function connect(port) {
  port = Number(port) || 0;
  if (!port) {
    if (socket) socket.close();
    socket = null;
    socketPort = 0;
    return;
  }
  if (socket && socketPort === port && socket.readyState < 2) return;
  socketPort = port;
  if (socket) socket.close();
  let opened;
  try {
    opened = new WebSocket("ws://127.0.0.1:" + port + "/ws");
  } catch (e) {
    return;
  }
  socket = opened;
  opened.onopen = () => {
    chrome.storage.local.set({ bridgeUp: true });
    opened.send(JSON.stringify({ type: "hello", url: location.href, host: location.hostname, title: document.title }));
  };
  opened.onclose = () => {
    if (socket === opened) {
      chrome.storage.local.set({ bridgeUp: false });
      clearTimeout(reconnect);
      reconnect = setTimeout(() => chrome.storage.local.get("bridgePort", (s) => connect(s.bridgePort)), 1500);
    }
  };
  opened.onmessage = (event) => {
    let msg;
    try { msg = JSON.parse(event.data); } catch (e) { return; }
    if (msg.type === "snapshot") {
      reply(msg.id, true, snapshot(), "");
    } else if (msg.type === "apply") {
      const preset = {
        id: "live:" + location.hostname,
        host: location.hostname,
        css: msg.css || "",
        js: msg.js || "",
        replaceStyles: !!msg.replaceStyles,
        replacements: msg.replacements || []
      };
      remember(preset);
      emit(preset);
      reply(msg.id, true, { host: location.hostname }, "");
    } else if (msg.type === "save") {
      const body = {
        name: msg.name || "Preset",
        host: msg.host || location.hostname || "*",
        description: msg.description || "",
        public: msg.public !== false,
        css: msg.css || "",
        js: msg.js || "",
        replaceStyles: !!msg.replaceStyles,
        replacements: msg.replacements || []
      };
      fetch("https://nihilist.site/api/presets", {
        method: "POST",
        credentials: "include",
        headers: { "content-type": "application/json", "x-nihilist": "1" },
        body: JSON.stringify(body)
      }).then(async (res) => {
        const text = await res.text();
        reply(msg.id, res.ok, text, res.ok ? "" : text);
      }).catch((err) => reply(msg.id, false, null, String(err)));
    }
  };
}

chrome.runtime.onMessage.addListener((msg, _sender, sendResponse) => {
  if (msg && msg.op === "apply" && msg.preset) {
    remember(msg.preset);
    emit(msg.preset);
    sendResponse({ ok: true });
  }
  return false;
});

chrome.storage.onChanged.addListener((changes, area) => {
  if (area !== "local") return;
  if (changes.bridgePort) connect(changes.bridgePort.newValue);
  if (changes.active || changes.presets) applyStored();
});

chrome.storage.local.get("bridgePort", (stored) => connect(stored.bridgePort));
applyStored();
document.addEventListener("DOMContentLoaded", applyStored);
