import { t, formatBytes, escapeHtml, showToast, invoke, listen, updateSliderFill } from "./state.js";
import { findDocuments, releaseFinder, readPixels, makeThumb } from "./doc-finder.js";
import { bindEditor, refreshEditorLabels, setQuad } from "./doc-editor.js";

const G = window.DocGeometry;
const SETTINGS_KEY = "rustpix_doc_crop";
const MAX_FILES = 200;
/** Starting frame when nothing was found. */
const DEFAULT_QUAD = [
  { x: 0.1, y: 0.1 },
  { x: 0.9, y: 0.1 },
  { x: 0.9, y: 0.9 },
  { x: 0.1, y: 0.9 },
];
const $ = (id) => document.getElementById(id);

/**
 * state: "waiting", "working", "ready" (found or confirmed), "check" (needs a look) or "error".
 * `auto` keeps the found corners so that they can be restored.
 */
const items = [];
let selectedId = null;
let nextId = 1;
let outputDir = null;
let running = false;
let saving = false;
let stopSaving = false;
/** One joined PDF is written in a single step and cannot be stopped halfway. */
let canStop = false;
let previewBusy = false;
let previewAgain = false;
/** Photos shown last, so switching back and forth is instant. */
const views = new Map();
const VIEWS_KEPT = 3;

const checkedValue = (name) => document.querySelector(`input[name="${name}"]:checked`)?.value;
const selectedItem = () => items.find((i) => i.id === selectedId);
const isUsable = (item) => item.state === "ready" || item.state === "check";

function readLook() {
  return {
    color: checkedValue("doc-color") || "original",
    brightness: Number($("doc-brightness").value),
    contrast: Number($("doc-contrast").value),
    sharpen: $("doc-sharpen").checked,
    denoise: $("doc-denoise").checked,
  };
}

function readExport() {
  return {
    format: checkedValue("doc-format") || "jpg",
    quality: Number($("doc-quality").value),
    max_side: Number($("doc-size").value) || null,
    a4_sheets: $("doc-a4").checked,
    output_dir: outputDir,
  };
}

function saveSettings() {
  try {
    const { format, quality, max_side: maxSide } = readExport();
    // The look is not remembered: every session starts with the original colors.
    const settings = { format, quality, maxSide, outputDir, onePdf: $("doc-one-pdf").checked, a4Sheets: $("doc-a4").checked };
    localStorage.setItem(SETTINGS_KEY, JSON.stringify(settings));
  } catch {}
}

function loadSettings() {
  try {
    const saved = JSON.parse(localStorage.getItem(SETTINGS_KEY) || "{}");
    const format = document.querySelector(`input[name="doc-format"][value="${CSS.escape(saved.format || "")}"]`);
    if (format) format.checked = true;
    if (saved.quality >= 40 && saved.quality <= 100) $("doc-quality").value = saved.quality;
    if ([...$("doc-size").options].some((o) => o.value === String(saved.maxSide))) {
      $("doc-size").value = String(saved.maxSide);
    }
    if (typeof saved.onePdf === "boolean") $("doc-one-pdf").checked = saved.onePdf;
    if (typeof saved.a4Sheets === "boolean") $("doc-a4").checked = saved.a4Sheets;
    outputDir = typeof saved.outputDir === "string" ? saved.outputDir : null;
  } catch {}
}

async function loadView(item) {
  const kept = views.get(item.path);
  if (kept) {
    views.delete(item.path);
    views.set(item.path, kept);
    return kept;
  }
  const source = await invoke("doc_load", { inputPath: item.path });
  const img = new Image();
  img.src = source.view_url;
  await img.decode();
  const view = { img, url: source.view_url, width: source.width, height: source.height };
  views.set(item.path, view);
  if (views.size > VIEWS_KEPT) views.delete(views.keys().next().value);
  return view;
}

function applyFound(item, found) {
  const [first, ...rest] = found.documents;
  item.state = found.status === "sure" ? "ready" : "check";
  item.reason = found.reason;
  item.covered = found.covered;
  item.quad = first ? first.quad : DEFAULT_QUAD;
  item.turn = first ? first.turn : 0;
  item.doubt = first ? first.doubt : null;
  item.others = rest;
  item.auto = { state: item.state, reason: item.reason, quad: item.quad, turn: item.turn, doubt: item.doubt, others: rest };
}

async function processItem(item) {
  item.state = "working";
  renderRow(item);
  try {
    const view = await loadView(item);
    item.width = view.width;
    item.height = view.height;
    item.thumb = makeThumb(view.img);
    let found;
    try {
      found = await findDocuments(readPixels(view.img));
    } catch (err) {
      // The photo itself is fine, so the corners can still be set by hand.
      console.error("Document search failed", item.name, err);
      found = { status: "none", reason: "nothing", covered: false, documents: [] };
    }
    applyFound(item, found);
  } catch (err) {
    console.error("Opening photo failed", item.name, err);
    item.state = "error";
  }
}

async function runQueue() {
  if (running) return;
  running = true;
  try {
    let item;
    while ((item = items.find((i) => i.state === "waiting"))) {
      await processItem(item);
      renderRow(item);
      renderSummary();
      if (item.id === selectedId) showSelected();
    }
  } finally {
    running = false;
    releaseFinder();
    renderSummary();
  }
}

function newItem(fields) {
  return {
    id: nextId++,
    state: "waiting",
    reason: null,
    covered: false,
    quad: null,
    turn: 0,
    shape: "auto",
    others: [],
    auto: null,
    thumb: null,
    saved: false,
    ...fields,
  };
}

export async function addDocPaths(paths) {
  if (!paths?.length) return;
  try {
    const found = await invoke("doc_scan_images", { paths });
    if (found.length === 0) {
      showToast(t("doc.noneFound"), "info");
      return;
    }
    const known = new Set(items.map((i) => i.path));
    const fresh = found.filter((f) => !known.has(f.input_path));
    const room = MAX_FILES - items.length;
    if (fresh.length > room) showToast(t("doc.tooMany", { max: MAX_FILES }), "warning");
    for (const file of fresh.slice(0, room)) {
      items.push(newItem({ path: file.input_path, name: file.file_name, size: file.original_size }));
    }
    if (!selectedItem() && items.length > 0) selectedId = items[0].id;
    render();
    runQueue();
  } catch (err) {
    console.error("Adding photos failed", err);
    showToast(t("doc.actionFailed"), "error");
  }
}

function stateLabel(item) {
  switch (item.state) {
    case "working":
      return [t("doc.state.working"), "badge-info"];
    case "ready":
      return item.saved ? [t("doc.state.saved"), "badge-success"] : [t("doc.state.ready"), "badge-success"];
    case "check":
      return [t("doc.state.check"), "badge-warn"];
    case "error":
      return [t("doc.state.error"), "badge-danger"];
    default:
      return [t("doc.state.waiting"), "badge-neutral"];
  }
}

function rowHtml(item) {
  const [label, badge] = stateLabel(item);
  const facts = [item.width ? `${item.width}×${item.height}` : "", formatBytes(item.size)].filter(Boolean).join(" · ");
  const thumb = item.thumb ? `<img src="${escapeHtml(item.thumb)}" alt="" />` : "";
  return (
    `<span class="doc-thumb">${thumb}</span>` +
    `<span class="min-w-0"><span class="doc-row-name truncate">${escapeHtml(item.name)}</span>` +
    `<span class="text-xs-muted tabular-nums">${escapeHtml(facts)}</span></span>` +
    `<span class="badge ${badge}">${escapeHtml(label)}</span>`
  );
}

function renderRow(item) {
  const row = $("doc-list").querySelector(`[data-doc-id="${item.id}"]`);
  if (row) row.innerHTML = rowHtml(item);
}

function setProgress(done, total) {
  $("doc-progress").classList.toggle("hidden", total === 0);
  $("doc-progress-bar").style.width = `${total ? (done / total) * 100 : 0}%`;
}

function renderSummary() {
  const waiting = items.filter((i) => i.state === "waiting" || i.state === "working").length;
  const ready = items.filter((i) => i.state === "ready").length;
  const check = items.filter((i) => i.state === "check").length;
  if (!saving) {
    setProgress(items.length - waiting, waiting > 0 ? items.length : 0);
    $("doc-summary").textContent =
      items.length === 0
        ? ""
        : waiting > 0
          ? t("doc.progress", { done: items.length - waiting, total: items.length })
          : check > 0
            ? t("doc.summaryCheck", { ready, check })
            : t("doc.summary", { ready });
  }
  $("btn-doc-save").disabled = saving || waiting > 0 || ready === 0;
  $("btn-doc-clear").disabled = saving || items.length === 0;
  $("btn-doc-stop").classList.toggle("hidden", !saving || !canStop);
  $("btn-doc-save-one").disabled = saving || selectedItem()?.state !== "ready";
}

function reasonText(item) {
  switch (item.reason) {
    case "several":
      return t("doc.reason.several", { count: item.others.length + 1 });
    case "cut":
      return t("doc.reason.cut");
    case "blank":
      return t("doc.reason.blank");
    case "object":
      return t("doc.reason.object");
    case "weak":
      return t("doc.reason.weak");
    default:
      return t("doc.reason.nothing");
  }
}

function renderEditorState() {
  const item = selectedItem();
  if (!item) return;
  const [label, badge] = stateLabel(item);
  $("doc-state").textContent = label;
  $("doc-state").className = `badge ${badge}`;
  const note = $("doc-note");
  const text = item.state === "check" ? reasonText(item) : item.state === "ready" && item.covered ? t("doc.covered") : "";
  note.textContent = text;
  note.classList.toggle("hidden", !text);
  $("btn-doc-confirm").classList.toggle("hidden", item.state !== "check");
  $("btn-doc-split").classList.toggle("hidden", item.others.length === 0);
  $("btn-doc-restore").disabled =
    !item.auto || (item.quad === item.auto.quad && item.turn === item.auto.turn && item.shape === "auto");
  $("btn-doc-save-one").disabled = saving || item.state !== "ready";
}

function cropOf(item, view = item) {
  return {
    input_path: item.path,
    corners: item.quad,
    aspect: G.cropAspect(G.toPixels(item.quad, view.width, view.height), view.width, view.height, item.shape),
    turn: item.turn,
  };
}

/** Draws the result for the latest corners; while one is being drawn, only the newest request waits. */
async function refreshPreview() {
  if (previewBusy) {
    previewAgain = true;
    return;
  }
  const item = selectedItem();
  if (!item || !isUsable(item)) return;
  previewBusy = true;
  try {
    const url = await invoke("doc_preview", { crop: cropOf(item), look: readLook() });
    if (item.id === selectedId) $("doc-result").src = url;
  } catch (err) {
    console.error("Document preview failed", err);
  } finally {
    previewBusy = false;
    if (previewAgain) {
      previewAgain = false;
      refreshPreview();
    }
  }
}

async function showSelected() {
  const item = selectedItem();
  $("doc-editor-empty").classList.toggle("hidden", Boolean(item));
  $("doc-editor").classList.toggle("hidden", !item);
  renderSummary();
  if (!item) {
    $("doc-img").removeAttribute("src");
    $("doc-result").removeAttribute("src");
    return;
  }
  $("doc-name").textContent = item.name;
  $("doc-shape").value = item.shape;
  window.RustPixUI?.syncAllSelects?.();
  renderEditorState();
  const usable = isUsable(item);
  $("doc-editor-body").classList.toggle("hidden", !usable);
  $("doc-working").classList.toggle("hidden", item.state !== "waiting" && item.state !== "working");
  $("doc-error").classList.toggle("hidden", item.state !== "error");
  if (!usable) return;
  try {
    const view = await loadView(item);
    if (item.id !== selectedId) return;
    const img = $("doc-img");
    if (img.src !== view.url) {
      $("doc-result").removeAttribute("src");
      img.src = view.url;
    }
    $("doc-photo").style.setProperty("--doc-ratio", String(view.width / view.height));
    setQuad(item.quad, item.others.map((o) => o.quad));
    refreshPreview();
  } catch (err) {
    console.error("Opening photo failed", item.name, err);
    item.state = "error";
    renderRow(item);
    showSelected();
  }
}

function render() {
  $("doc-list").innerHTML = items
    .map(
      (item) =>
        `<button type="button" class="doc-row" role="option" data-doc-id="${item.id}" aria-selected="${item.id === selectedId}">${rowHtml(item)}</button>`,
    )
    .join("");
  $("doc-list").classList.toggle("hidden", items.length === 0);
  showSelected();
}

function selectItem(id) {
  selectedId = id;
  $("doc-list")
    .querySelectorAll("[data-doc-id]")
    .forEach((row) => row.setAttribute("aria-selected", String(Number(row.dataset.docId) === id)));
  showSelected();
}

/** Call after every change made by hand to the selected document. */
function changed(item) {
  item.saved = false;
  renderRow(item);
  renderEditorState();
  refreshPreview();
}

function confirmSelected() {
  const item = selectedItem();
  if (!item) return;
  item.state = "ready";
  item.covered = false;
  item.others = [];
  renderRow(item);
  const next = items.find((i) => i.state === "check");
  if (next) {
    selectItem(next.id);
    $("doc-list").querySelector(`[data-doc-id="${next.id}"]`)?.scrollIntoView({ block: "nearest" });
  } else {
    showSelected();
  }
}

function restoreSelected() {
  const item = selectedItem();
  if (!item?.auto) return;
  const { state, reason, quad, turn, doubt, others } = item.auto;
  Object.assign(item, { state, reason, quad, turn, doubt, others, shape: "auto", saved: false });
  renderRow(item);
  showSelected();
}

/** Looks again, only around the current frame, so a rough frame is enough to guide the search. */
async function searchAgain() {
  const item = selectedItem();
  if (!item || !isUsable(item)) return;
  const button = $("btn-doc-again");
  button.disabled = true;
  try {
    const view = await loadView(item);
    const xs = item.quad.map((p) => p.x);
    const ys = item.quad.map((p) => p.y);
    const pad = 0.08;
    const left = Math.max(0, Math.min(...xs) - pad);
    const top = Math.max(0, Math.min(...ys) - pad);
    const area = {
      x: left,
      y: top,
      w: Math.min(1, Math.max(...xs) + pad) - left,
      h: Math.min(1, Math.max(...ys) + pad) - top,
    };
    const found = await findDocuments(readPixels(view.img, area));
    if (!items.includes(item)) return;
    const [first] = found.documents;
    if (!first) {
      showToast(t("doc.againNone"), "info");
      return;
    }
    item.quad = first.quad.map((p) => ({ x: area.x + p.x * area.w, y: area.y + p.y * area.h }));
    item.turn = first.turn;
    item.others = [];
    item.covered = found.covered;
    item.state = found.status === "sure" ? "ready" : "check";
    item.reason = found.reason === "several" ? "weak" : found.reason;
    item.saved = false;
    renderRow(item);
    if (item.id === selectedId) showSelected();
  } catch (err) {
    console.error("Document search failed", err);
    showToast(t("doc.actionFailed"), "error");
  } finally {
    button.disabled = false;
    if (!running) releaseFinder();
  }
}

/** Turns one photo with several documents into one entry per document. */
function splitSelected() {
  const item = selectedItem();
  if (!item || item.others.length === 0) return;
  const { path, size, width, height, thumb } = item;
  const all = [{ quad: item.quad, turn: item.turn, doubt: item.doubt }, ...item.others];
  const parts = all.map((doc, i) => {
    const auto = { state: doc.doubt ? "check" : "ready", reason: doc.doubt, quad: doc.quad, turn: doc.turn, others: [] };
    return newItem({ path, size, width, height, thumb, ...auto, auto, name: `${item.name} (${i + 1})` });
  });
  items.splice(items.indexOf(item), 1, ...parts);
  selectedId = parts[0].id;
  render();
}

function pickOther(index) {
  const item = selectedItem();
  if (!item) return;
  const chosen = item.others[index];
  item.others = item.others.map((o, i) => (i === index ? { quad: item.quad, turn: item.turn, doubt: item.doubt } : o));
  item.quad = chosen.quad;
  item.turn = chosen.turn;
  item.doubt = chosen.doubt;
  setQuad(item.quad, item.others.map((o) => o.quad));
  changed(item);
}

function removeSelected() {
  const index = items.findIndex((i) => i.id === selectedId);
  if (index < 0) return;
  items.splice(index, 1);
  selectedId = (items[index] || items[index - 1])?.id ?? null;
  render();
}

async function saveItems(list) {
  if (saving || list.length === 0) return;
  const options = readExport();
  const look = readLook();
  const onePdf = options.format === "pdf" && list.length > 1 && $("doc-one-pdf").checked;
  saving = true;
  canStop = !onePdf;
  stopSaving = false;
  renderSummary();
  const report = (done) => {
    setProgress(done, list.length);
    $("doc-summary").textContent = t("doc.saving", { done, total: list.length });
  };
  report(0);
  let saved = 0;
  let failed = 0;
  let lastPath = null;
  try {
    if (onePdf) {
      const unlisten = await listen("doc-pdf-page", (event) => report(event.payload));
      try {
        const file = await invoke("doc_save_pdf", { crops: list.map((i) => cropOf(i)), look, options });
        lastPath = file.path;
        saved = list.length;
        list.forEach((i) => (i.saved = true));
      } catch (err) {
        console.error("Saving PDF failed", err);
        failed = list.length;
      } finally {
        unlisten();
      }
    } else {
      for (const item of list) {
        if (stopSaving) break;
        try {
          const file = await invoke("doc_save", { crop: cropOf(item), look, options });
          lastPath = file.path;
          item.saved = true;
          saved += 1;
        } catch (err) {
          console.error("Saving document failed", item.name, err);
          failed += 1;
        }
        report(saved + failed);
      }
    }
  } finally {
    saving = false;
    list.forEach(renderRow);
    renderSummary();
    renderEditorState();
  }
  if (saved > 0) showToast(onePdf ? t("doc.savedPdf", { count: saved }) : t("doc.saved", { count: saved }), "success");
  if (failed > 0) showToast(t("doc.saveFailed", { count: failed }), "error");
  if (lastPath) {
    $("btn-doc-open").classList.remove("hidden");
    $("btn-doc-open").dataset.path = lastPath;
  }
}

function syncFormatUi() {
  const format = checkedValue("doc-format");
  $("doc-quality-field").classList.toggle("hidden", format === "png");
  $("doc-one-pdf-card").classList.toggle("hidden", format !== "pdf");
  $("doc-a4-card").classList.toggle("hidden", format !== "pdf");
}

function syncSliders() {
  $("doc-quality-val").textContent = `${$("doc-quality").value}%`;
  $("doc-brightness-val").textContent = $("doc-brightness").value;
  $("doc-contrast-val").textContent = $("doc-contrast").value;
  ["doc-quality", "doc-brightness", "doc-contrast"].forEach((id) => updateSliderFill($(id)));
}

function renderOutputDir() {
  $("doc-output-dir").textContent = outputDir || t("doc.defaultDir");
  $("doc-output-dir").title = outputDir || "";
  $("btn-doc-clear-dir").classList.toggle("hidden", !outputDir);
}

/** The document tab is on screen, so dropped photos belong here. */
export function isDocCropOpen() {
  const panel = document.querySelector('[data-tool-panel="docs"]');
  return !$("view-tools").classList.contains("hidden") && !panel.classList.contains("hidden");
}

export function setDocDragging(active) {
  $("doc-drop").classList.toggle("drag-active", active);
}

export function refreshDocCropUi() {
  renderOutputDir();
  refreshEditorLabels();
  render();
}

/** Runs a click handler and shows one plain message when the system dialog fails. */
function guarded(action) {
  return async () => {
    if (!invoke) return;
    try {
      await action();
    } catch (err) {
      console.error("Document tool action failed", err);
      showToast(t("doc.actionFailed"), "error");
    }
  };
}

function onLookChanged() {
  syncSliders();
  let changedSaved = false;
  for (const item of items) {
    changedSaved ||= item.saved;
    item.saved = false;
  }
  if (changedSaved) items.forEach(renderRow);
  renderEditorState();
  refreshPreview();
}

export function bindDocCropEvents() {
  loadSettings();
  bindEditor({
    onChange: (quad, done) => {
      const item = selectedItem();
      if (!item) return;
      item.quad = quad;
      if (done) changed(item);
      else refreshPreview();
    },
    onPick: pickOther,
  });
  syncFormatUi();
  syncSliders();
  refreshDocCropUi();

  $("btn-doc-pick").addEventListener(
    "click",
    guarded(async () => addDocPaths(await invoke("pick_files", { title: t("doc.pickTitle") }))),
  );
  $("btn-doc-pick-folder").addEventListener(
    "click",
    guarded(async () => {
      const folder = await invoke("pick_folder", { title: t("doc.pickFolderTitle") });
      if (folder) await addDocPaths([folder]);
    }),
  );
  $("btn-doc-pick-dir").addEventListener(
    "click",
    guarded(async () => {
      const folder = await invoke("pick_folder", { title: t("doc.pickDirTitle") });
      if (!folder) return;
      outputDir = folder;
      saveSettings();
      renderOutputDir();
    }),
  );
  $("btn-doc-clear-dir").addEventListener("click", () => {
    outputDir = null;
    saveSettings();
    renderOutputDir();
  });

  $("btn-doc-save").addEventListener("click", guarded(() => saveItems(items.filter((i) => i.state === "ready"))));
  $("btn-doc-save-one").addEventListener("click", guarded(() => saveItems([selectedItem()].filter(Boolean))));
  $("btn-doc-stop").addEventListener("click", () => {
    stopSaving = true;
  });
  $("btn-doc-open").addEventListener(
    "click",
    guarded(() => invoke("reveal_in_explorer", { path: $("btn-doc-open").dataset.path })),
  );
  $("btn-doc-clear").addEventListener("click", () => {
    items.length = 0;
    views.clear();
    selectedId = null;
    render();
  });

  $("btn-doc-confirm").addEventListener("click", confirmSelected);
  $("btn-doc-restore").addEventListener("click", restoreSelected);
  $("btn-doc-again").addEventListener("click", searchAgain);
  $("btn-doc-split").addEventListener("click", splitSelected);
  $("btn-doc-remove").addEventListener("click", removeSelected);
  $("btn-doc-turn").addEventListener("click", () => {
    const item = selectedItem();
    if (!item) return;
    item.turn = (item.turn + 90) % 360;
    changed(item);
  });
  $("doc-shape").addEventListener("change", () => {
    const item = selectedItem();
    if (!item) return;
    item.shape = $("doc-shape").value;
    changed(item);
  });

  document.querySelectorAll('input[name="doc-format"]').forEach((el) =>
    el.addEventListener("change", () => {
      syncFormatUi();
      saveSettings();
    }),
  );
  for (const id of ["doc-size", "doc-one-pdf", "doc-a4"]) $(id).addEventListener("change", saveSettings);
  $("doc-quality").addEventListener("input", syncSliders);
  $("doc-quality").addEventListener("change", saveSettings);
  document.querySelectorAll('input[name="doc-color"]').forEach((el) => el.addEventListener("change", onLookChanged));
  for (const id of ["doc-brightness", "doc-contrast"]) $(id).addEventListener("input", onLookChanged);
  for (const id of ["doc-sharpen", "doc-denoise"]) $(id).addEventListener("change", onLookChanged);

  $("doc-list").addEventListener("click", (e) => {
    const row = e.target.closest("[data-doc-id]");
    if (row) selectItem(Number(row.dataset.docId));
  });
  $("doc-list").addEventListener("keydown", (e) => {
    if (e.key !== "ArrowDown" && e.key !== "ArrowUp") return;
    const row = e.target.closest("[data-doc-id]");
    const next = e.key === "ArrowDown" ? row?.nextElementSibling : row?.previousElementSibling;
    if (!next) return;
    e.preventDefault();
    next.focus();
    selectItem(Number(next.dataset.docId));
  });
}
