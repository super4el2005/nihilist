chrome.runtime.onMessage.addListener((message, sender, respond) => {
  if (message?.op !== "run-preset-script" || sender.id !== chrome.runtime.id ||
      sender.frameId !== 0 || !sender.documentId || !sender.tab?.id ||
      !/^https?:/.test(sender.url || "")) return false;

  runStoredScript(message.id, sender).then(respond, () => respond(false));
  return true;
});

async function runStoredScript(id, sender) {
  const { active, presets } = await chrome.storage.local.get(["active", "presets"]);
  const host = new URL(sender.url).hostname;
  if (host === "nihilist.site" || host === "www.nihilist.site" || active?.[host] !== id) return false;
  const code = presets?.[id]?.js;
  if (!code || !chrome.userScripts?.execute) return false;
  await chrome.userScripts.execute({
    target: { tabId: sender.tab.id, documentIds: [sender.documentId] },
    world: "MAIN",
    js: [{ code }]
  });
  return true;
}
