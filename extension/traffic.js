let recording;

function isRecording(tabId) {
  return recording?.target.tabId === tabId;
}

async function trafficState(tabId) {
  if (isRecording(tabId)) return { recording: true, count: recording.count, hasLog: true };
  const { trafficSummary } = await chrome.storage.session.get("trafficSummary");
  return { recording: false, count: trafficSummary?.count || 0, hasLog: Boolean(trafficSummary) };
}

async function enableNetwork(target) {
  await chrome.debugger.sendCommand(target, "Network.enable");
  await chrome.debugger.sendCommand(target, "Target.setAutoAttach", {
    autoAttach: true, waitForDebuggerOnStart: false, flatten: true,
    filter: [{ type: "iframe" }, { type: "worker" }, { type: "shared_worker" }, { type: "service_worker" }]
  }).catch(() => {});
}

async function startTraffic(tabId, url, notifyError) {
  const target = { tabId };
  await chrome.debugger.attach(target, "1.3");
  const session = {
    target, notifyError, count: 0, accepting: true, resources: new Map(),
    pending: new Set(), buffer: [], writes: Promise.resolve()
  };
  try {
    await writeTraffic([{ event: "recordingStarted", url, time: new Date().toISOString() }], true);
    await chrome.storage.session.remove("trafficSummary");
    recording = session;
    await enableNetwork(target);
  } catch (error) {
    recording = undefined;
    await chrome.debugger.detach(target).catch(() => {});
    throw error;
  }
}

function flushTraffic(session) {
  clearTimeout(session.timer);
  session.timer = undefined;
  const batch = session.buffer.splice(0);
  if (!batch.length) return;
  session.writes = session.writes.then(() => writeTraffic(batch)).catch((error) => {
    session.writeError = error.message || String(error);
    if (!session.finishing) {
      session.notifyError(session.writeError);
      void stopTraffic("storageError").catch(() => {});
    }
  });
}

function addTraffic(session, event, fields = {}) {
  session.buffer.push({ event, ...fields });
  if (session.buffer.length >= 32) flushTraffic(session);
  else if (!session.timer) session.timer = setTimeout(() => flushTraffic(session), 100);
}

function trackTraffic(session, promise) {
  session.pending.add(promise);
  void promise.finally(() => session.pending.delete(promise)).catch(() => {});
  return promise;
}

function stopTraffic(reason = "stopped", detached = false) {
  const session = recording;
  if (!session) return;
  if (session.finishing) return session.finishing;
  session.accepting = false;
  session.finishing = (async () => {
    await Promise.allSettled(session.pending);
    for (const resource of session.resources.values()) {
      addTraffic(session, "resourceIncomplete", resource.identity);
    }
    addTraffic(session, "recordingStopped", { reason, time: new Date().toISOString() });
    flushTraffic(session);
    await session.writes;
    if (!detached) await chrome.debugger.detach(session.target).catch(() => {});
    await chrome.storage.session.set({ trafficSummary: { count: session.count } });
    if (session.writeError) throw new Error(session.writeError);
  })().finally(() => {
    if (recording === session) recording = undefined;
  });
  return session.finishing;
}

const networkEvents = new Set([
  "requestWillBeSent", "requestWillBeSentExtraInfo", "requestServedFromCache",
  "responseReceived", "responseReceivedExtraInfo", "loadingFinished", "loadingFailed",
  "eventSourceMessageReceived", "webSocketCreated", "webSocketWillSendHandshakeRequest",
  "webSocketHandshakeResponseReceived", "webSocketFrameReceived", "webSocketFrameSent",
  "webSocketFrameError", "webSocketClosed", "webTransportCreated",
  "webTransportConnectionEstablished", "webTransportClosed"
]);

chrome.debugger.onEvent.addListener((target, method, params) => {
  const session = recording;
  if (!session?.accepting || target.tabId !== session.target.tabId) return;
  if (method === "Target.attachedToTarget") {
    void enableNetwork({ tabId: target.tabId, sessionId: params.sessionId }).catch(() => {});
    return;
  }
  if (!method.startsWith("Network.")) return;
  const event = method.slice("Network.".length);
  const identity = { sessionId: target.sessionId || null, requestId: params.requestId };
  const key = JSON.stringify([identity.sessionId, identity.requestId]);
  let resource = session.resources.get(key);

  if (event === "dataReceived") {
    if (params.data) {
      if (resource) resource.hasBody = true;
      addTraffic(session, "responseBodyChunk", { ...identity, base64: params.data });
    }
    return;
  }
  if (!networkEvents.has(event)) return;
  addTraffic(session, event, { ...identity, params });

  if (event === "requestWillBeSent") {
    session.count++;
    resource = { identity };
    session.resources.set(key, resource);
    if (params.request.hasPostData && !params.request.postData && !params.request.postDataEntries) {
      trackTraffic(session, chrome.debugger.sendCommand(target, "Network.getRequestPostData", {
        requestId: params.requestId
      }).then(({ postData }) => addTraffic(session, "requestBody", { ...identity, postData }))
        .catch((error) => addTraffic(session, "requestBodyUnavailable", { ...identity, reason: error.message })));
    }
  } else if (event === "webSocketCreated" || event === "webTransportCreated") {
    session.count++;
  } else if (event === "responseReceived") {
    resource ||= { identity };
    session.resources.set(key, resource);
    resource.stream = trackTraffic(session, chrome.debugger.sendCommand(target, "Network.streamResourceContent", {
      requestId: params.requestId
    }).then(({ bufferedData }) => {
      if (!bufferedData) return;
      resource.hasBody = true;
      addTraffic(session, "responseBodyPrefix", { ...identity, base64: bufferedData });
    }).catch(() => {}));
  } else if (event === "loadingFinished") {
    session.resources.delete(key);
    trackTraffic(session, (async () => {
      await resource?.stream;
      if (resource?.hasBody) return;
      try {
        const body = await chrome.debugger.sendCommand(target, "Network.getResponseBody", { requestId: params.requestId });
        addTraffic(session, "responseBody", { ...identity, ...body });
      } catch (error) {
        addTraffic(session, "responseBodyUnavailable", { ...identity, reason: error.message });
      }
    })());
  } else if (event === "loadingFailed") {
    session.resources.delete(key);
  }
});

chrome.debugger.onDetach.addListener(({ tabId }, reason) => {
  if (!isRecording(tabId) || recording.finishing) return;
  recording.notifyError(reason);
  void stopTraffic(reason, true).catch(() => {});
});
