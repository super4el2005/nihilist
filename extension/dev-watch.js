const channel = new BroadcastChannel("nihilist-dev-file");
let watched;

async function readFile(handle) {
  const file = await handle.getFile();
  if (!/\.js$/i.test(file.name) || file.size > 256 * 1024) throw new Error("invalidFile");
  return file.text();
}

async function send(message) {
  const result = await chrome.runtime.sendMessage(message);
  if (!result?.ok) throw new Error(result?.error || "targetClosed");
  return result.value;
}

function stop() {
  clearTimeout(watched?.timer);
  watched = undefined;
}

async function check(file) {
  let delay = 750;
  try {
    const code = await readFile(file.handle);
    if (watched !== file || code === file.code) return;
    await send({ op: "dev-source", token: file.token, code });
    file.code = code;
  } catch (error) {
    if (watched === file) {
      if (error.message === "targetClosed") stop();
      else {
        void send({ op: "dev-watch-error", token: file.token, error: error.message }).catch(() => {});
        delay = 3000;
      }
    }
  } finally {
    if (watched === file) file.timer = setTimeout(() => check(file), delay);
  }
}

channel.onmessage = async ({ data: { handle, token } }) => {
  if (!handle || !token) return;
  try {
    const code = await readFile(handle);
    await send({ op: "dev-source", token, code });
    stop();
    const file = { handle, token, code };
    watched = file;
    file.timer = setTimeout(() => check(file), 750);
    channel.postMessage({ token, ok: true });
  } catch (error) {
    channel.postMessage({ token, error: error.message });
  }
};

chrome.runtime.onMessage.addListener((message, sender, respond) => {
  if (message?.op !== "dev-read-file" || sender.id !== chrome.runtime.id || sender.tab ||
      !watched || message.token !== watched.token) return false;
  readFile(watched.handle).then(
    (code) => respond({ ok: true, code }),
    (error) => respond({ ok: false, error: error.message })
  );
  return true;
});

chrome.runtime.onMessage.addListener((message, sender, respond) => {
  if (message?.op !== "traffic-export" || sender.id !== chrome.runtime.id || sender.tab) return false;
  buildTrafficExport().then((blob) => {
    const url = URL.createObjectURL(blob);
    setTimeout(() => URL.revokeObjectURL(url), 60000);
    respond({ url });
  }, (error) => respond({ error: error.message }));
  return true;
});
