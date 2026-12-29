// The photo with the four draggable corners. Positions are fractions of the photo.
import { t } from "./state.js";

const { isConvex } = window.DocGeometry;
/** Corners may leave the photo a little, for documents that were not fully in the picture. */
const OUTSIDE = 0.1;
const LOUPE_SIZE = 132;
const LOUPE_ZOOM = 3;

const $ = (id) => document.getElementById(id);
const limit = (v) => Math.min(1 + OUTSIDE, Math.max(-OUTSIDE, v));

let quad = null;
let onChange = () => {};
let onPick = () => {};

function cornerLabel(index) {
  switch (index) {
    case 0:
      return t("doc.corner.topLeft");
    case 1:
      return t("doc.corner.topRight");
    case 2:
      return t("doc.corner.bottomRight");
    default:
      return t("doc.corner.bottomLeft");
  }
}

const pointsOf = (points) => points.map((p) => `${p.x},${p.y}`).join(" ");

function draw() {
  const outline = $("doc-outline");
  const handles = $("doc-photo").querySelectorAll(".doc-handle");
  outline.classList.toggle("hidden", !quad);
  $("doc-shade").classList.toggle("hidden", !quad);
  handles.forEach((handle, i) => {
    handle.classList.toggle("hidden", !quad);
    if (!quad) return;
    handle.style.left = `${quad[i].x * 100}%`;
    handle.style.top = `${quad[i].y * 100}%`;
  });
  if (!quad) return;
  outline.setAttribute("points", pointsOf(quad));
  const [a, b, c, d] = quad;
  $("doc-shade").setAttribute(
    "d",
    `M-1,-1H2V2H-1Z M${a.x},${a.y}L${b.x},${b.y}L${c.x},${c.y}L${d.x},${d.y}Z`,
  );
}

function drawLoupe(index) {
  const img = $("doc-img");
  const loupe = $("doc-loupe");
  const p = quad[index];
  const ratio = window.devicePixelRatio || 1;
  const size = Math.round(LOUPE_SIZE * ratio);
  if (loupe.width !== size) {
    loupe.width = size;
    loupe.height = size;
  }
  const ctx = loupe.getContext("2d");
  const scale = (LOUPE_ZOOM * ratio * img.clientWidth) / img.naturalWidth;
  const at = (q) => [
    size / 2 + (q.x - p.x) * img.naturalWidth * scale,
    size / 2 + (q.y - p.y) * img.naturalHeight * scale,
  ];
  ctx.fillStyle = "#000000";
  ctx.fillRect(0, 0, size, size);
  const [x, y] = at({ x: 0, y: 0 });
  ctx.drawImage(img, x, y, img.naturalWidth * scale, img.naturalHeight * scale);
  ctx.strokeStyle = getComputedStyle($("doc-outline")).stroke;
  ctx.lineWidth = 2 * ratio;
  ctx.beginPath();
  ctx.moveTo(...at(quad[(index + 3) % 4]));
  ctx.lineTo(size / 2, size / 2);
  ctx.lineTo(...at(quad[(index + 1) % 4]));
  ctx.stroke();
  // Keep the magnifier away from the finger or pointer.
  loupe.classList.toggle("is-right", p.x < 0.5);
}

/** Moves one corner; refuses positions where the sides would cross. */
function moveCorner(index, x, y) {
  const next = quad.map((p, i) => (i === index ? { x: limit(x), y: limit(y) } : p));
  if (!isConvex(next)) return;
  quad = next;
  draw();
}

function bindHandle(handle, index) {
  let start = null;
  handle.addEventListener("pointerdown", (e) => {
    if (!quad || e.button !== 0) return;
    e.preventDefault();
    handle.focus();
    handle.setPointerCapture(e.pointerId);
    // Remember where inside the handle it was grabbed, so the corner does not jump.
    start = { x: e.clientX, y: e.clientY, corner: quad[index] };
    $("doc-loupe").classList.remove("hidden");
    drawLoupe(index);
  });
  handle.addEventListener("pointermove", (e) => {
    if (!start) return;
    const box = $("doc-img").getBoundingClientRect();
    moveCorner(
      index,
      start.corner.x + (e.clientX - start.x) / box.width,
      start.corner.y + (e.clientY - start.y) / box.height,
    );
    drawLoupe(index);
    onChange(quad, false);
  });
  const finish = () => {
    if (!start) return;
    start = null;
    $("doc-loupe").classList.add("hidden");
    onChange(quad, true);
  };
  handle.addEventListener("pointerup", finish);
  handle.addEventListener("pointercancel", finish);
  handle.addEventListener("keydown", (e) => {
    const dir = { ArrowLeft: [-1, 0], ArrowRight: [1, 0], ArrowUp: [0, -1], ArrowDown: [0, 1] }[e.key];
    if (!dir || !quad) return;
    e.preventDefault();
    const box = $("doc-img").getBoundingClientRect();
    const step = e.shiftKey ? 10 : 1;
    moveCorner(index, quad[index].x + (dir[0] * step) / box.width, quad[index].y + (dir[1] * step) / box.height);
    onChange(quad, true);
  });
}

/** `others` are further documents found in the photo; clicking one selects it. */
export function setQuad(next, others = []) {
  quad = next;
  draw();
  const group = $("doc-others");
  group.replaceChildren(
    ...others.map((points, i) => {
      const shape = document.createElementNS("http://www.w3.org/2000/svg", "polygon");
      shape.setAttribute("points", pointsOf(points));
      shape.addEventListener("click", () => onPick(i));
      return shape;
    }),
  );
}

export function refreshEditorLabels() {
  $("doc-photo")
    .querySelectorAll(".doc-handle")
    .forEach((handle, i) => handle.setAttribute("aria-label", cornerLabel(i)));
}

export function bindEditor(handlers) {
  onChange = handlers.onChange;
  onPick = handlers.onPick;
  $("doc-photo").querySelectorAll(".doc-handle").forEach(bindHandle);
  refreshEditorLabels();
}
