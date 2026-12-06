importScripts("traffic-store.js", "traffic.js");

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

const popupUrl = chrome.runtime.getURL("extension.html");
const watchUrl = chrome.runtime.getURL("dev-watch.html");
let dev;
let pendingFile;
let commands = Promise.resolve();
const restoreDev = chrome.storage.session.get("devSession").then(async ({ devSession }) => {
  dev = devSession;
  if (dev?.file && dev.file.code === undefined) {
    const { devSource } = await chrome.storage.local.get("devSource");
    if (devSource?.token === dev.file.token) dev.file.code = devSource.code;
  }
});

function originOf(url) {
  try {
    const site = new URL(url);
    if (/^https?:$/.test(site.protocol) && !["nihilist.site", "www.nihilist.site"].includes(site.hostname)) {
      return site.origin;
    }
  } catch {}
  return null;
}

function serializeDev(action) {
  const result = commands.then(() => restoreDev).then(action);
  commands = result.catch(() => {});
  return result;
}

function persistDev() {
  const file = dev?.file;
  const devSession = file ? { ...dev, file: { name: file.name, token: file.token } } : dev;
  return chrome.storage.session.set({ devSession: devSession || null });
}

function notifyDev(event, error) {
  void chrome.runtime.sendMessage({ op: "dev-ui", tabId: dev?.tabId, event, error }).catch(() => {});
}

async function closeWatcher() {
  if (await chrome.offscreen.hasDocument()) await chrome.offscreen.closeDocument();
}

async function stopDev(reload = false) {
  const previous = dev;
  dev = undefined;
  pendingFile = undefined;
  if (previous && isRecording(previous.tabId)) await stopTraffic();
  await chrome.storage.session.remove("devSession");
  await chrome.storage.local.remove("devSource");
  await closeWatcher();
  if (reload && previous?.file) {
    const tab = await chrome.tabs.get(previous.tabId).catch(() => null);
    if (originOf(tab?.pendingUrl || tab?.url) === previous.origin) await chrome.tabs.reload(tab.id);
  }
}

async function verifyTarget(session) {
  const tab = session && await chrome.tabs.get(session.tabId).catch(() => null);
  if (!tab || originOf(tab.pendingUrl || tab.url) !== session.origin) throw new Error("targetClosed");
  return tab;
}

async function attachDev(tabId) {
  const { devMode } = await chrome.storage.local.get("devMode");
  if (!devMode) throw new Error("targetClosed");
  const tab = await chrome.tabs.get(tabId).catch(() => null);
  const origin = originOf(tab?.pendingUrl || tab?.url);
  if (!origin) throw new Error("previewError");
  if (dev?.tabId === tabId && dev.origin === origin) return;
  await stopDev(true);
  dev = { tabId, origin };
  await persistDev();
}

async function devState() {
  return { file: dev.file?.name, error: dev.error, ...await trafficState(dev.tabId) };
}

async function updateSource(message) {
  const candidate = pendingFile?.token === message.token ? pendingFile : null;
  if (!dev || (!candidate && dev.file?.token !== message.token)) throw new Error("targetClosed");
  const tab = await verifyTarget(dev);
  const previous = dev.file;
  dev.file = { name: candidate?.name || previous.name, token: message.token, code: message.code };
  delete dev.error;
  try {
    await chrome.storage.local.set({ devSource: { token: message.token, code: message.code } });
    await persistDev();
    await chrome.tabs.reload(tab.id);
    if (candidate) pendingFile = undefined;
  } catch (error) {
    dev.file = previous;
    if (previous) await chrome.storage.local.set({ devSource: { token: previous.token, code: previous.code } });
    else await chrome.storage.local.remove("devSource");
    await persistDev();
    throw error;
  }
}

async function handleDev(message) {
  if (message.op === "dev-attach") {
    await attachDev(message.tabId);
    return devState();
  }
  if (message.op === "dev-source") return updateSource(message);
  if (message.op === "dev-watch-error") {
    if (dev?.file?.token !== message.token || dev.error === message.error) return;
    dev.error = message.error;
    await persistDev();
    notifyDev("error", message.error);
    return;
  }
  if (!dev || dev.tabId !== message.tabId) throw new Error("targetClosed");
  switch (message.op) {
    case "dev-state":
      return devState();
    case "dev-file":
      await verifyTarget(dev);
      await openOffscreen();
      pendingFile = { token: message.token, name: message.name };
      return;
    case "dev-record":
      if (isRecording(dev.tabId)) await stopTraffic();
      else {
        const tab = await verifyTarget(dev);
        await startTraffic(tab.id, tab.url, (error) => notifyDev("error", error));
      }
      return devState();
    case "dev-export":
      if (isRecording(dev.tabId)) throw new Error("stopBeforeExport");
      await openOffscreen();
      return chrome.runtime.sendMessage({ op: "traffic-export" });
    case "dev-code": {
      if (!dev.file) throw new Error("targetClosed");
      const result = await chrome.runtime.sendMessage({ op: "dev-read-file", token: dev.file.token });
      if (!result?.ok) throw new Error(result?.error || "targetClosed");
      return result.code;
    }
  }
}

async function openOffscreen() {
  if (await chrome.offscreen.hasDocument()) return;
  await chrome.offscreen.createDocument({
    url: "dev-watch.html",
    reasons: ["BLOBS"],
    justification: "Read the selected JavaScript File and create the local traffic export Blob."
  });
}

chrome.runtime.onMessage.addListener((message, sender, respond) => {
  if (sender.id !== chrome.runtime.id || !message?.op?.startsWith("dev-")) return false;
  if (message.op === "dev-preview") {
    if (!sender.tab?.id || sender.frameId !== 0 || !sender.documentId) return false;
    restoreDev.then(() => {
      if (!dev?.file || dev.tabId !== sender.tab.id || dev.origin !== originOf(sender.url)) {
        respond({ preview: false });
        return;
      }
      const session = dev;
      respond({ preview: true });
      Promise.resolve().then(() => chrome.userScripts.execute({
        target: { tabId: sender.tab.id, documentIds: [sender.documentId] },
        world: "MAIN",
        js: [{ code: session.file.code || ";" }]
      })).then((results) => {
        if (results[0]?.error) throw new Error(results[0].error);
        if (dev === session && results.length) notifyDev("updated");
      }).catch((error) => {
        if (dev === session) notifyDev("error", error.message);
      });
    }, () => respond({ preview: false }));
    return true;
  }
  const watcherOp = ["dev-source", "dev-watch-error"].includes(message.op);
  if (sender.url !== (watcherOp ? watchUrl : popupUrl)) return false;
  serializeDev(() => handleDev(message)).then(
    (value) => respond({ ok: true, value }),
    (error) => respond({ ok: false, error: error.message })
  );
  return true;
});

chrome.storage.onChanged.addListener((changes, area) => {
  if (area === "local" && changes.devMode?.newValue === false) {
    void serializeDev(() => stopDev(true)).catch(() => {});
  }
});

chrome.tabs.onRemoved.addListener((tabId) => {
  void serializeDev(() => dev?.tabId === tabId && stopDev()).catch(() => {});
});
chrome.tabs.onUpdated.addListener((tabId, change) => {
  if (!change.url) return;
  void serializeDev(() => {
    if (dev?.tabId === tabId && originOf(change.url) !== dev.origin) return stopDev();
  }).catch(() => {});
});
