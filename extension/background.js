const PRESETS_URL = "https://nihilist.site/api/presets";

chrome.runtime.onMessage.addListener((message, sender, respond) => {
  if (message?.op !== "save-bridge-preset" || sender.id !== chrome.runtime.id || !sender.tab || sender.frameId !== 0) {
    return false;
  }
  savePreset(message.preset).then(respond, (error) => respond({ ok: false, error: String(error) }));
  return true;
});

async function savePreset(preset) {
  const response = await fetch(PRESETS_URL, {
    method: "POST",
    credentials: "include",
    headers: { "content-type": "application/json", "x-nihilist": "1" },
    body: JSON.stringify(preset)
  });
  const result = await response.text();
  if (response.status === 401) {
    return { ok: false, error: "Sign in to NIHILIST through the extension to save this preset." };
  }
  return response.ok ? { ok: true, data: result } : { ok: false, error: result || response.statusText };
}
