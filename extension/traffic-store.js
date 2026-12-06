let trafficDatabase;

function openTrafficDatabase() {
  return trafficDatabase ||= new Promise((resolve, reject) => {
    const request = indexedDB.open("nihilist-traffic", 1);
    request.onupgradeneeded = () => request.result.createObjectStore("events", { autoIncrement: true });
    request.onsuccess = () => resolve(request.result);
    request.onerror = () => reject(request.error);
  });
}

async function writeTraffic(events, clear = false) {
  const db = await openTrafficDatabase();
  return new Promise((resolve, reject) => {
    const transaction = db.transaction("events", "readwrite");
    transaction.oncomplete = resolve;
    transaction.onabort = () => reject(transaction.error);
    const store = transaction.objectStore("events");
    if (clear) store.clear();
    for (const event of events) store.add(event);
  });
}

async function buildTrafficExport() {
  const db = await openTrafficDatabase();
  return new Promise((resolve, reject) => {
    const parts = ['{"format":"nihilist-network-v1","events":['];
    let batch = "";
    let separator = "";
    const request = db.transaction("events").objectStore("events").openCursor();
    request.onerror = () => reject(request.error);
    request.onsuccess = () => {
      const cursor = request.result;
      if (!cursor) {
        parts.push(batch, "]}");
        resolve(new Blob(parts, { type: "application/json" }));
        return;
      }
      batch += separator + JSON.stringify(cursor.value);
      separator = ",";
      if (batch.length >= 256 * 1024) {
        parts.push(new Blob([batch]));
        batch = "";
      }
      cursor.continue();
    };
  });
}
