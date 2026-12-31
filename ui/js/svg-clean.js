import { t, formatBytes, escapeHtml, showToast, invoke } from "./state.js";
import { createSvgMatcher, svgDataUrl } from "./svg-compare.js";
import { toHtmlSnippet, toReactSnippet } from "./svg-snippets.js";

const SETTINGS_KEY = "rustpix_svg_clean";
const MAX_FILES = 1000;
const $ = (id) => document.getElementById(id);

const items = [];
let selectedId = null;
let nextId = 1;
let pasteCount = 0;
let outputDir = null;
let codeFormat = "svg";
/** Changes whenever settings change, so results of an older run are ignored. */
let runToken = 0;
let running = false;
let saving = false;

function readOptions() {
  return {
    level: document.querySelector('input[name="svg-level"]:checked')?.value || "balanced",
    strip_remote: $("svg-strip-remote").checked,
    keep_author: $("svg-keep-author").checked,
    current_color: $("svg-current-color").checked,
    add_view_box: $("svg-add-viewbox").checked,
  };
}

function saveSettings() {
  try {
    localStorage.setItem(SETTINGS_KEY, JSON.stringify({ ...readOptions(), output_dir: outputDir }));
  } catch {}
}

function loadSettings() {
  try {
    const saved = JSON.parse(localStorage.getItem(SETTINGS_KEY) || "{}");
    const level = document.querySelector(`input[name="svg-level"][value="${CSS.escape(saved.level || "")}"]`);
    if (level) level.checked = true;
    for (const [id, key] of [
      ["svg-strip-remote", "strip_remote"],
      ["svg-keep-author", "keep_author"],
      ["svg-current-color", "current_color"],
      ["svg-add-viewbox", "add_view_box"],
    ]) {
      if (typeof saved[key] === "boolean") $(id).checked = saved[key];
    }
    outputDir = typeof saved.output_dir === "string" ? saved.output_dir : null;
  } catch {}
}

const byteSize = (text) => new Blob([text]).size;

/** Code copied from a web page often lacks these, and cannot be drawn without them. */
function withNamespaces(svg) {
  return svg.replace(/<svg\b[^>]*/, (tag) => {
    const add =
      (/\sxmlns=/.test(tag) ? "" : ' xmlns="http://www.w3.org/2000/svg"') +
      (/\sxmlns:xlink=/.test(tag) ? "" : ' xmlns:xlink="http://www.w3.org/1999/xlink"');
    return tag.replace("<svg", `<svg${add}`);
  });
}

/** Picks the smallest version that still looks like the source. */
async function chooseVersion(res) {
  const { original, reference, candidates, removed } = res;
  const originalSize = byteSize(original);
  let state = "same";

  if (removed.animated) {
    state = "animated";
  } else if (res.look_changed) {
    state = "changed";
  } else {
    if (!(await (await createSvgMatcher(withNamespaces(original)))(reference))) {
      if (!res.must_change) return { state: "kept", svg: original, originalSize };
      state = "changed";
    }
  }

  let svg = reference;
  if (candidates.length > 0) {
    const matches = await createSvgMatcher(reference);
    for (const candidate of candidates) {
      if (await matches(candidate.svg)) {
        svg = candidate.svg;
        break;
      }
    }
  }
  if (!res.must_change && byteSize(svg) >= originalSize) {
    return { state: "lean", svg: original, originalSize };
  }
  return { state, svg, originalSize };
}

async function processItem(item, options, token) {
  let next;
  try {
    const res = await invoke("svg_clean", {
      inputPath: item.path,
      code: item.code,
      options,
    });
    const picked = await chooseVersion(res);
    next = {
      ...picked,
      size: byteSize(picked.svg),
      original: res.original,
      removed: res.removed,
      color: res.color,
      viewBox: res.view_box,
    };
  } catch (err) {
    console.error("SVG clean failed", item.name, err);
    next = { state: "error" };
  }
  if (token !== runToken) return;
  item.result = next;
}

async function runQueue() {
  if (running || !invoke) return;
  running = true;
  try {
    let item;
    while ((item = items.find((i) => !i.result))) {
      const token = runToken;
      await processItem(item, readOptions(), token);
      renderRow(item);
      renderSummary();
      if (item.id === selectedId) renderDetail();
    }
  } finally {
    running = false;
    renderSummary();
  }
}

function restart() {
  runToken += 1;
  for (const item of items) item.result = null;
  saveSettings();
  render();
  runQueue();
}

function addItems(list) {
  const known = new Set(items.map((i) => i.path).filter(Boolean));
  const fresh = list.filter((f) => !f.path || !known.has(f.path));
  const room = MAX_FILES - items.length;
  for (const file of fresh.slice(0, room)) {
    items.push({ id: nextId++, path: null, code: null, result: null, ...file });
  }
  if (fresh.length > room) showToast(t("svg.tooMany", { max: MAX_FILES }), "warning");
  if (selectedId === null && items.length > 0) selectedId = items[0].id;
  render();
  runQueue();
}

async function addPaths(paths) {
  if (!paths?.length) return;
  const found = await invoke("svg_scan_files", { paths });
  if (found.files.length === 0) {
    showToast(t("svg.noneFound"), "info");
    return;
  }
  if (found.truncated) showToast(t("svg.tooMany", { max: MAX_FILES }), "warning");
  addItems(found.files.map(({ path, name }) => ({ path, name })));
}

function addPastedCode() {
  const code = $("svg-paste-input").value.trim();
  if (!code) return;
  pasteCount += 1;
  const name = pasteCount === 1 ? "icon.svg" : `icon-${pasteCount}.svg`;
  $("svg-paste-input").value = "";
  addItems([{ code, name }]);
  selectItem(items[items.length - 1].id);
}

function stateLabel(state) {
  switch (state) {
    case "same":
      return [t("svg.state.same"), "badge-success"];
    case "changed":
      return [t("svg.state.changed"), "badge-info"];
    case "lean":
      return [t("svg.state.lean"), "badge-neutral"];
    case "kept":
      return [t("svg.state.kept"), "badge-warn"];
    case "animated":
      return [t("svg.state.animated"), "badge-info"];
    case "error":
      return [t("svg.state.error"), "badge-danger"];
    default:
      return [t("svg.state.waiting"), "badge-neutral"];
  }
}

function sizeChange(result) {
  const percent = Math.round((result.size / result.originalSize - 1) * 1000) / 10;
  return `${percent > 0 ? "+" : ""}${percent}%`;
}

function rowHtml(item) {
  const [label, badge] = stateLabel(item.result?.state);
  const size =
    item.result && item.result.state !== "error"
      ? `${formatBytes(item.result.originalSize)} → ${formatBytes(item.result.size)}`
      : "";
  return (
    `<span class="svg-row-name truncate">${escapeHtml(item.name)}</span>` +
    `<span class="text-xs-muted tabular-nums">${escapeHtml(size)}</span>` +
    `<span class="badge ${badge}">${escapeHtml(label)}</span>`
  );
}

function renderRow(item) {
  const row = $("svg-list").querySelector(`[data-svg-id="${item.id}"]`);
  if (row) row.innerHTML = rowHtml(item);
}

function renderSummary() {
  const done = items.filter((i) => i.result);
  const ready = done.filter((i) => i.result.state !== "error");
  const total = ready.reduce((sum, i) => sum + i.result.originalSize, 0);
  const now = ready.reduce((sum, i) => sum + i.result.size, 0);
  $("svg-summary").textContent =
    items.length === 0
      ? ""
      : done.length < items.length
        ? t("svg.progress", { done: done.length, total: items.length })
        : t("svg.summary", { count: ready.length, before: formatBytes(total), after: formatBytes(now) });
  $("btn-svg-save").disabled = saving || ready.length === 0 || done.length < items.length;
  $("btn-svg-clear").disabled = saving || items.length === 0;
}

function removedLines(result) {
  const r = result.removed;
  const lines = [];
  const add = (count, text) => {
    if (count > 0) lines.push(`${text}: ${count}`);
  };
  add(r.scripts + r.event_handlers, t("svg.removed.scripts"));
  add(r.unsafe_links + r.unsafe_css, t("svg.removed.unsafe"));
  add(r.embedded_html, t("svg.removed.html"));
  add(r.remote_links, t("svg.removed.remote"));
  add(r.metadata, t("svg.removed.metadata"));
  add(r.editor_data, t("svg.removed.editor"));
  add(r.comments, t("svg.removed.comments"));
  return lines;
}

function noteLines(result) {
  const lines = [];
  if (result.color === "changed") lines.push(t("svg.note.color"));
  if (result.color === "already") lines.push(t("svg.note.colorAlready"));
  if (result.color === "multicolor") lines.push(t("svg.note.multicolor"));
  if (result.viewBox === "added") lines.push(t("svg.note.viewBox"));
  if (result.viewBox === "missing") lines.push(t("svg.note.viewBoxMissing"));
  return lines;
}

const listHtml = (lines) => lines.map((l) => `<li>${escapeHtml(l)}</li>`).join("");

function renderDetail() {
  const item = items.find((i) => i.id === selectedId);
  const result = item?.result;
  const usable = Boolean(result) && result.state !== "error";
  $("svg-detail-empty").classList.toggle("hidden", Boolean(item));
  $("svg-detail").classList.toggle("hidden", !item);
  $("svg-detail-body").classList.toggle("hidden", !usable);
  $("svg-detail-error").classList.toggle("hidden", result?.state !== "error");
  if (!item) return;

  $("svg-detail-name").textContent = item.name;
  const [label, badge] = stateLabel(result?.state);
  $("svg-detail-state").textContent = label;
  $("svg-detail-state").className = `badge ${badge}`;
  if (!usable) return;

  $("svg-img-before").src = svgDataUrl(result.original);
  $("svg-img-after").src = svgDataUrl(result.svg);
  $("svg-size-before").textContent = formatBytes(result.originalSize);
  $("svg-size-after").textContent = `${formatBytes(result.size)} (${sizeChange(result)})`;

  // The untouched original still contains everything the cleanup would have removed.
  const untouched = result.state === "kept" || result.state === "lean";
  const removed = untouched ? [] : removedLines(result);
  $("svg-removed").innerHTML = listHtml(removed.length > 0 ? removed : [t("svg.removed.none")]);
  const notes = untouched ? [] : noteLines(result);
  $("svg-notes").innerHTML = listHtml(notes);
  $("svg-notes").classList.toggle("hidden", notes.length === 0);
}

function render() {
  $("svg-list").innerHTML = items
    .map(
      (item) =>
        `<button type="button" class="svg-row" role="option" data-svg-id="${item.id}" aria-selected="${item.id === selectedId}">${rowHtml(item)}</button>`,
    )
    .join("");
  $("svg-list").classList.toggle("hidden", items.length === 0);
  $("svg-empty").classList.toggle("hidden", items.length > 0);
  renderSummary();
  renderDetail();
}

function selectItem(id) {
  selectedId = id;
  $("svg-list")
    .querySelectorAll("[data-svg-id]")
    .forEach((row) => row.setAttribute("aria-selected", String(Number(row.dataset.svgId) === id)));
  renderDetail();
}

function renderOutputDir() {
  $("svg-output-dir").textContent = outputDir || t("svg.defaultDir");
  $("svg-output-dir").title = outputDir || "";
  $("btn-svg-clear-dir").classList.toggle("hidden", !outputDir);
}

async function pickOutputDir() {
  const folder = await invoke("pick_folder", { title: t("svg.pickDirTitle") });
  if (!folder) return false;
  outputDir = folder;
  saveSettings();
  renderOutputDir();
  return true;
}

async function saveAll() {
  const ready = items.filter((i) => i.result && i.result.state !== "error");
  if (ready.length === 0 || saving) return;
  // Pasted code has no folder of its own.
  if (!outputDir && ready.some((i) => !i.path) && !(await pickOutputDir())) return;

  saving = true;
  renderSummary();
  let saved = 0;
  let lastPath = null;
  try {
    for (const item of ready) {
      try {
        lastPath = await invoke("svg_save_clean", {
          svg: item.result.svg,
          fileName: item.name,
          inputPath: item.path,
          outputDir,
        });
        saved += 1;
      } catch (err) {
        console.error("SVG save failed", item.name, err);
      }
    }
  } finally {
    saving = false;
    renderSummary();
  }
  if (saved > 0) showToast(t("svg.saved", { count: saved }), "success");
  if (saved < ready.length) showToast(t("svg.saveFailed", { count: ready.length - saved }), "error");
  const openBtn = $("btn-svg-open");
  openBtn.classList.toggle("hidden", !lastPath);
  openBtn.dataset.path = lastPath || "";
}

async function copyCode() {
  const item = items.find((i) => i.id === selectedId);
  if (!item?.result?.svg) return;
  const { svg } = item.result;
  const code =
    codeFormat === "react"
      ? toReactSnippet(svg, item.name)
      : codeFormat === "html"
        ? toHtmlSnippet(svg, item.name)
        : svg;
  try {
    if (!code) throw new Error("No code to copy");
    await navigator.clipboard.writeText(code);
    showToast(t("svg.copied"), "success");
  } catch {
    showToast(t("svg.copyFailed"), "error");
  }
}

/** Runs a click handler and shows one plain message when the system dialog or scan fails. */
function guarded(action) {
  return async () => {
    if (!invoke) return;
    try {
      await action();
    } catch (err) {
      console.error("SVG tool action failed", err);
      showToast(t("svg.actionFailed"), "error");
    }
  };
}

export function refreshSvgCleanUi() {
  renderOutputDir();
  render();
}

/** Adds files or folders dropped on the tool. */
export function addSvgPaths(paths) {
  return guarded(() => addPaths(paths))();
}

export function bindSvgCleanEvents() {
  loadSettings();
  refreshSvgCleanUi();

  $("btn-svg-pick").addEventListener(
    "click",
    guarded(async () => addPaths(await invoke("pick_svg_files", { title: t("svg.pickTitle") }))),
  );
  $("btn-svg-pick-folder").addEventListener(
    "click",
    guarded(async () => {
      const folder = await invoke("pick_folder", { title: t("svg.pickFolderTitle") });
      if (folder) await addPaths([folder]);
    }),
  );
  $("btn-svg-paste").addEventListener("click", () => {
    const hidden = $("svg-paste-box").classList.toggle("hidden");
    $("btn-svg-paste").setAttribute("aria-expanded", String(!hidden));
    if (!hidden) $("svg-paste-input").focus();
  });
  $("btn-svg-paste-add").addEventListener("click", addPastedCode);
  $("svg-paste-input").addEventListener("paste", (e) => {
    // Let the text land in the box first; a complete SVG needs no extra click.
    e.stopPropagation();
    setTimeout(() => {
      if (/<svg[\s>][\s\S]*(<\/svg>|\/>)\s*$/i.test($("svg-paste-input").value)) addPastedCode();
    }, 0);
  });

  document.querySelectorAll('input[name="svg-level"]').forEach((el) => el.addEventListener("change", restart));
  for (const id of ["svg-strip-remote", "svg-keep-author", "svg-current-color", "svg-add-viewbox"]) {
    $(id).addEventListener("change", restart);
  }

  $("btn-svg-pick-dir").addEventListener("click", guarded(pickOutputDir));
  $("btn-svg-clear-dir").addEventListener("click", () => {
    outputDir = null;
    saveSettings();
    renderOutputDir();
  });
  $("btn-svg-save").addEventListener("click", guarded(saveAll));
  $("btn-svg-open").addEventListener(
    "click",
    guarded(() => invoke("reveal_in_explorer", { path: $("btn-svg-open").dataset.path })),
  );
  $("btn-svg-clear").addEventListener("click", () => {
    runToken += 1;
    items.length = 0;
    selectedId = null;
    render();
  });

  $("svg-list").addEventListener("click", (e) => {
    const row = e.target.closest("[data-svg-id]");
    if (row) selectItem(Number(row.dataset.svgId));
  });
  $("svg-list").addEventListener("keydown", (e) => {
    if (e.key !== "ArrowDown" && e.key !== "ArrowUp") return;
    const row = e.target.closest("[data-svg-id]");
    const next = e.key === "ArrowDown" ? row?.nextElementSibling : row?.previousElementSibling;
    if (!next) return;
    e.preventDefault();
    next.focus();
    selectItem(Number(next.dataset.svgId));
  });

  document.querySelectorAll('input[name="svg-preview-bg"]').forEach((el) =>
    el.addEventListener("change", () => {
      document.querySelectorAll(".svg-preview-stage").forEach((stage) => {
        stage.classList.toggle("is-dark", el.value === "dark");
      });
    }),
  );
  document.querySelectorAll('input[name="svg-code-format"]').forEach((el) =>
    el.addEventListener("change", () => {
      codeFormat = el.value;
    }),
  );
  $("btn-svg-copy").addEventListener("click", copyCode);
}
