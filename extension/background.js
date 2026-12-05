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
const trafficLimit = 500;
let dev;
let traffic;
let journalTimer;
let pendingFile;
let commands = Promise.resolve();
const restoreDev = chrome.storage.session.get(["devSession", "devTraffic"]).then((stored) => {
  dev = stored.devSession;
  traffic = new Map(stored.devTraffic);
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
  return chrome.storage.session.set({ devSession: dev || null });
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
  traffic.clear();
  clearTimeout(journalTimer);
  journalTimer = undefined;
  await chrome.storage.session.remove(["devSession", "devTraffic"]);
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
  const { devMode, devAutoTraffic } = await chrome.storage.local.get(["devMode", "devAutoTraffic"]);
  if (!devMode) throw new Error("targetClosed");
  const tab = await chrome.tabs.get(tabId).catch(() => null);
  const origin = originOf(tab?.pendingUrl || tab?.url);
  if (!origin) throw new Error("previewError");
  if (dev?.tabId === tabId && dev.origin === origin) return;
  await stopDev(true);
  dev = { tabId, origin, recording: Boolean(devAutoTraffic), auto: Boolean(devAutoTraffic) };
  await persistDev();
}

function devState() {
  return { file: dev.file?.name, recording: dev.recording, auto: dev.auto, count: traffic.size, error: dev.error };
}

async function updateSource(message) {
  const candidate = pendingFile?.token === message.token ? pendingFile : null;
  if (!dev || (!candidate && dev.file?.token !== message.token)) throw new Error("targetClosed");
  const tab = await verifyTarget(dev);
  const previous = dev.file;
  dev.file = { name: candidate?.name || previous.name, token: message.token, code: message.code };
  delete dev.error;
  try {
    await persistDev();
    await chrome.tabs.reload(tab.id);
    if (candidate) pendingFile = undefined;
  } catch (error) {
    dev.file = previous;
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
      if (!await chrome.offscreen.hasDocument()) {
        await chrome.offscreen.createDocument({
          url: "dev-watch.html",
          reasons: ["BLOBS"],
          justification: "Read the selected JavaScript file as a File while the popup is closed."
        });
      }
      pendingFile = { token: message.token, name: message.name };
      return;
    case "dev-auto":
      await chrome.storage.local.set({ devAutoTraffic: message.enabled });
      dev.auto = message.enabled;
      dev.recording = message.enabled;
      break;
    case "dev-record":
      dev.recording = !dev.recording;
      break;
    case "dev-export":
      return [...traffic.values()];
    case "dev-code": {
      if (!dev.file) throw new Error("targetClosed");
      const result = await chrome.runtime.sendMessage({ op: "dev-read-file", token: dev.file.token });
      if (!result?.ok) throw new Error(result?.error || "targetClosed");
      return result.code;
    }
  }
  await persistDev();
  return devState();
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

function saveTraffic() {
  if (journalTimer) return;
  journalTimer = setTimeout(() => {
    journalTimer = undefined;
    void chrome.storage.session.set({ devTraffic: [...traffic] }).catch(() => {});
  }, 500);
}

function startTraffic(details) {
  void restoreDev.then(() => {
    if (!dev?.recording || dev.tabId !== details.tabId) return;
    const url = new URL(details.url);
    if (details.type === "main_frame" && url.origin !== dev.origin) return;
    traffic.delete(details.requestId);
    traffic.set(details.requestId, {
      url: (url.origin + url.pathname).slice(0, 2048),
      method: details.method,
      type: details.type,
      startedAt: new Date(details.timeStamp).toISOString()
    });
    if (traffic.size > trafficLimit) traffic.delete(traffic.keys().next().value);
    saveTraffic();
  });
}

function finishTraffic(details) {
  void restoreDev.then(() => {
    const entry = dev?.tabId === details.tabId && traffic.get(details.requestId);
    if (!entry) return;
    entry.durationMs = Math.round(details.timeStamp - Date.parse(entry.startedAt));
    if (details.error) entry.error = details.error;
    else entry.status = details.statusCode;
    saveTraffic();
  });
}

const trafficFilter = { urls: ["http://*/*", "https://*/*"] };
chrome.webRequest.onBeforeRequest.addListener(startTraffic, trafficFilter);
chrome.webRequest.onCompleted.addListener(finishTraffic, trafficFilter);
chrome.webRequest.onErrorOccurred.addListener(finishTraffic, trafficFilter);
