// Talks to the detection worker. One photo is searched at a time.

const TIMEOUT_MS = 60_000;

let worker = null;
let nextId = 1;
const waiting = new Map();

function stopWorker(message) {
  worker?.terminate();
  worker = null;
  for (const { reject, timer } of waiting.values()) {
    clearTimeout(timer);
    reject(new Error(message));
  }
  waiting.clear();
}

function startWorker() {
  worker = new Worker(new URL("./doc-worker.js", import.meta.url));
  worker.onmessage = ({ data }) => {
    const job = waiting.get(data.id);
    if (!job) return;
    waiting.delete(data.id);
    clearTimeout(job.timer);
    if (data.error) job.reject(new Error(data.error));
    else job.resolve(data.result);
  };
  worker.onerror = (event) => {
    event.preventDefault();
    stopWorker(event.message || "The document finder stopped");
  };
}

/** Finds documents in an ImageData. The pixels are handed over and can't be used afterwards. */
export function findDocuments(image) {
  if (!worker) startWorker();
  const id = nextId++;
  return new Promise((resolve, reject) => {
    const timer = setTimeout(() => stopWorker("The document finder took too long"), TIMEOUT_MS);
    waiting.set(id, { resolve, reject, timer });
    worker.postMessage({ id, image }, [image.data.buffer]);
  });
}

/** Frees the memory OpenCV holds. The next search starts a new worker. */
export function releaseFinder() {
  if (waiting.size === 0) stopWorker("");
}

/** Copies part of a picture (fractions of its size) into an ImageData and frees the canvas. */
export function readPixels(img, area = { x: 0, y: 0, w: 1, h: 1 }) {
  const canvas = document.createElement("canvas");
  canvas.width = Math.max(1, Math.round(img.naturalWidth * area.w));
  canvas.height = Math.max(1, Math.round(img.naturalHeight * area.h));
  const ctx = canvas.getContext("2d", { willReadFrequently: true });
  ctx.drawImage(img, -img.naturalWidth * area.x, -img.naturalHeight * area.y);
  const pixels = ctx.getImageData(0, 0, canvas.width, canvas.height);
  canvas.width = 0;
  canvas.height = 0;
  return pixels;
}

export function makeThumb(img, size = 88) {
  const canvas = document.createElement("canvas");
  const scale = size / Math.max(img.naturalWidth, img.naturalHeight);
  canvas.width = Math.max(1, Math.round(img.naturalWidth * scale));
  canvas.height = Math.max(1, Math.round(img.naturalHeight * scale));
  canvas.getContext("2d").drawImage(img, 0, 0, canvas.width, canvas.height);
  const url = canvas.toDataURL("image/jpeg", 0.8);
  canvas.width = 0;
  canvas.height = 0;
  return url;
}
