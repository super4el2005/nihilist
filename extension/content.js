const supported = /^https?:$/.test(location.protocol) &&
  !["nihilist.site", "www.nihilist.site"].includes(location.hostname);
let applied;

async function apply(preset) {
  const serialized = JSON.stringify(preset);
  if (!preset || applied === serialized) return;
  applied = serialized;
  document.dispatchEvent(new CustomEvent("nihilist-apply", { detail: { ...preset, js: "" } }));
  if (!preset.js) return;
  const injected = await chrome.runtime.sendMessage({ op: "run-preset-script", id: String(preset.id) }).catch(() => false);
  if (!injected && applied === serialized) {
    document.dispatchEvent(new CustomEvent("nihilist-run", { detail: preset.js }));
  }
}

async function applyStored() {
  const { active, presets } = await chrome.storage.local.get(["active", "presets"]);
  apply(presets?.[active?.[location.hostname]]);
}

if (supported) {
  chrome.storage.local.get(["active", "presets", "devMode"]).then(async (stored) => {
    if (stored.devMode) {
      const response = await chrome.runtime.sendMessage({ op: "dev-preview" }).catch(() => null);
      if (response?.preview) return;
    }
    apply(stored.presets?.[stored.active?.[location.hostname]]);
    chrome.storage.onChanged.addListener((changes, area) => {
      if (area === "local" && (changes.active || changes.presets)) applyStored();
    });
    chrome.runtime.onMessage.addListener((message, _sender, respond) => {
      if (message?.op !== "apply") return;
      apply(message.preset);
      respond({ ok: true });
    });
  });
}
