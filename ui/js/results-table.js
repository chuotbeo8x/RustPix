import { els, appState, t, formatBytes, escapeHtml, parentDirOf, showToast, invoke } from "./state.js";
import { countRatios, filterByRatio } from "./ratio-groups.js";

const rowElements = new Map();
let renderRafId = null;

function getItemRowKey(item) {
  if (item.sourceTag !== "clipboard" && item.sourceTag !== "watch" && item.res.input_path) {
    return `path:${item.res.input_path}`;
  }
  return `order:${item.order}`;
}

export function buildMetaPills(res, sourceTag) {
  const pills = [];
  if (sourceTag === "clipboard") {
    pills.push(`<span class="badge badge-warn">Clipboard</span>`);
  } else if (sourceTag === "watch") {
    pills.push(`<span class="badge badge-success">Watch</span>`);
  }
  if (res.content_type && res.content_type !== "unknown") {
    const map = {
      graphic: { label: "Graphic", cls: "badge-cyan" },
      photo: { label: "Photo", cls: "badge-neutral" },
      gif: { label: "GIF", cls: "badge-fuchsia" },
      svg: { label: "SVG", cls: "badge-success" },
    };
    const meta = map[res.content_type] || map.photo;
    pills.push(`<span class="badge ${meta.cls}">${meta.label}</span>`);
  }
  if (res.used_quality > 0 && !res.kept_original) {
    pills.push(`<span class="badge badge-neutral tabular-nums">Q${res.used_quality}</span>`);
  }
  if (typeof res.measured_dssim === "number") {
    pills.push(`<span class="badge badge-info tabular-nums">DSSIM ${res.measured_dssim.toFixed(4)}</span>`);
  }
  if (res.exif_rotated) pills.push(`<span class="badge badge-cyan">EXIF</span>`);
  if (res.srgb_converted) pills.push(`<span class="badge badge-violet">sRGB</span>`);
  if (res.trimmed) pills.push(`<span class="badge badge-warn">Trim</span>`);
  if (res.cropped) pills.push(`<span class="badge badge-fuchsia">Crop</span>`);
  if (res.resized) pills.push(`<span class="badge badge-info">Resized</span>`);
  if (res.watermark_applied) pills.push(`<span class="badge badge-success">WM</span>`);
  if (Array.isArray(res.srcset_variants) && res.srcset_variants.length > 0) {
    pills.push(`<span class="badge badge-cyan tabular-nums">srcset ×${res.srcset_variants.length}</span>`);
  }
  if (res.target_kb_unmet) {
    pills.push(
      `<span class="badge badge-warn" title="${escapeHtml(t("tbl.targetKbUnmetTitle"))}">${escapeHtml(t("tbl.targetKbUnmet"))}</span>`,
    );
  }
  return pills.join("");
}

function buildDimsText(res) {
  if (!res.width || !res.height) return "";
  if (
    res.orig_width > 0 &&
    res.orig_height > 0 &&
    (res.orig_width !== res.width || res.orig_height !== res.height)
  ) {
    return `${res.orig_width}×${res.orig_height} → ${res.width}×${res.height}`;
  }
  return `${res.width}×${res.height}`;
}

function renderRowContent(tr, item) {
  const { res, sourceTag } = item;
  const isQueued = res.status === "queued";
  const canCompare = isQueued || (res.status !== "error" && Boolean(res.output_path));
  const isSelected = Boolean(res.input_path && res.input_path === appState.samplePreviewPath);
  tr.className = `${canCompare ? "row-clickable" : ""}${isSelected ? " selected" : ""}`.trim();
  tr.dataset.rowKey = getItemRowKey(item);

  let badgeHtml = `<span class="badge badge-neutral">${escapeHtml(res.output_format)}</span>`;
  let savedHtml = "";

  if (isQueued) {
    badgeHtml = `<span class="badge badge-info">${escapeHtml(t("tbl.statusQueued"))}</span>`;
    savedHtml = `<span class="text-xs-muted">${escapeHtml(t("tbl.awaitingConfirm"))}</span>`;
  } else if (res.status === "error") {
    badgeHtml = `<span class="badge badge-danger">${escapeHtml(t("tbl.statusError"))}</span>`;
    savedHtml = `<span class="text-danger text-xs-secondary">${escapeHtml(res.error || t("tbl.statusFailed"))}</span>`;
  } else if (res.kept_original) {
    badgeHtml = `<span class="badge badge-warn">${escapeHtml(t("tbl.statusKept"))}</span>`;
    savedHtml = `<span class="tabular-nums text-xs-strong text-warning">0.0%</span>`;
  } else {
    const pct = Number(res.saved_percent || 0);
    const cls = pct > 0 ? "text-success" : "text-xs-secondary";
    savedHtml = `<span class="tabular-nums fw-700 ${cls}">${pct.toFixed(1)}%</span>`;
  }

  let dimsTxt = "";
  if (isQueued) dimsTxt = item.dims ? item.dims.join("×") : "";
  else if (res.status !== "error") dimsTxt = buildDimsText(res);
  const dimsHtml = dimsTxt ? `<span class="dim-chip">${escapeHtml(dimsTxt)}</span>` : "";

  const metaPills =
    isQueued && res.original_format
      ? `<span class="badge badge-neutral">${escapeHtml(res.original_format)}</span>`
      : res.status !== "error"
        ? buildMetaPills(res, sourceTag)
        : "";

  const copyImgBtn =
    !isQueued && canCompare
      ? `<button type="button" class="btn btn-sm btn-copy-img" title="${escapeHtml(t("tbl.btnCopyTitle"))}">${escapeHtml(t("tbl.btnCopy"))}</button>`
      : "";
  const copyB64Btn =
    !isQueued && canCompare
      ? `<button type="button" class="btn btn-sm btn-copy-b64" title="${escapeHtml(t("tbl.btnB64Title"))}">B64</button>`
      : "";
  const exifBtn = res.input_path
    ? `<button type="button" class="btn btn-sm btn-exif" title="${escapeHtml(t("tbl.btnExifTitle"))}">EXIF</button>`
    : "";
  const revealBtn =
    !isQueued && canCompare
      ? `<button type="button" class="btn btn-sm btn-reveal" title="${escapeHtml(t("tbl.btnRevealTitle"))}">${escapeHtml(t("tbl.btnReveal"))}</button>`
      : "";
  const compareBtn = canCompare
    ? `<button type="button" class="btn btn-sm btn-primary btn-compare">${escapeHtml(isQueued ? t("tbl.btnPreview") : t("tbl.btnCompare"))}</button>`
    : "";
  const removeQueueBtn = isQueued
    ? `<button type="button" class="btn btn-sm btn-danger-soft btn-remove-queue" title="${escapeHtml(t("tbl.btnRemoveQueueTitle"))}">×</button>`
    : "";
  const copySrcsetBtn =
    !isQueued && res.srcset_attr
      ? `<button type="button" class="btn btn-sm btn-copy-srcset" title="${escapeHtml(t("tbl.btnCopySrcsetTitle"))}">srcset</button>`
      : "";

  tr.innerHTML = `
    <td class="max-w-340">
      <div class="row-center gap-1q">
        <span class="truncate text-primary-strong" title="${escapeHtml(res.output_path || res.input_path)}">${escapeHtml(res.file_name)}</span>
        ${badgeHtml}${dimsHtml}
      </div>
      ${metaPills ? `<div class="meta-pills">${metaPills}</div>` : ""}
    </td>
    <td class="text-right tabular-nums text-xs-secondary">${formatBytes(res.original_size)}</td>
    <td class="text-right tabular-nums text-primary-strong">${res.status === "error" || isQueued ? "—" : formatBytes(res.new_size)}</td>
    <td class="text-right">${savedHtml}</td>
    <td class="text-right">
      <div class="inline-group gap-1h justify-end">${copySrcsetBtn}${copyImgBtn}${copyB64Btn}${exifBtn}${revealBtn}${compareBtn}${removeQueueBtn}</div>
    </td>
  `;
}

/** Items the ratio filter lets through: the ones shown, counted and compressed. */
export function itemsInScope() {
  return filterByRatio(appState.resultItems, appState.selectedRatios);
}

function renderRatioFilter() {
  const counts = countRatios(appState.resultItems);
  for (const id of appState.selectedRatios) {
    if (!counts.has(id)) appState.selectedRatios.delete(id);
  }
  // With a single ratio there is nothing to choose between.
  const isUseful = counts.size > 1 || appState.selectedRatios.size > 0;
  els.ratioFilter?.classList.toggle("hidden", !isUseful);
  els.ratioFilter?.querySelectorAll("[data-ratio]").forEach((btn) => {
    const id = btn.dataset.ratio;
    const isSelected = appState.selectedRatios.has(id);
    btn.classList.toggle("hidden", !counts.has(id));
    btn.classList.toggle("active", isSelected);
    btn.setAttribute("aria-pressed", String(isSelected));
    btn.querySelector("[data-ratio-count]").textContent = String(counts.get(id) || 0);
  });
}

export function updateResultCountersAndFooter(onQueuedCountChange) {
  let queuedCount = 0;
  let okCount = 0;
  let keptCount = 0;
  let errCount = 0;
  let totalOrig = 0;
  let totalNew = 0;
  let queuedOrig = 0;

  const scoped = itemsInScope();
  for (const item of scoped) {
    const r = item.res;
    if (r.status === "queued") {
      queuedCount += 1;
      queuedOrig += Number(r.original_size || 0);
    } else if (r.status === "error") {
      errCount += 1;
    } else {
      if (r.kept_original) keptCount += 1;
      else okCount += 1;
      totalOrig += Number(r.original_size || 0);
      totalNew += Number(r.new_size || 0);
    }
  }

  const hasItems = appState.resultItems.length > 0;
  els.stageEmpty?.classList.toggle("hidden", hasItems);
  els.stagePopulated?.classList.toggle("hidden", !hasItems);

  if (els.countAll) els.countAll.textContent = String(scoped.length);
  if (els.countQueued) els.countQueued.textContent = String(queuedCount);
  if (els.countOk) els.countOk.textContent = String(okCount);
  if (els.countKept) els.countKept.textContent = String(keptCount);
  if (els.countErr) els.countErr.textContent = String(errCount);

  if (els.btnRetryFailed) {
    els.btnRetryFailed.classList.toggle("hidden", errCount === 0 || appState.isProcessing);
  }

  const reoptimizable = new Set(
    scoped
      .filter((x) => x.res.input_path && x.sourceTag !== "clipboard")
      .map((x) => x.res.input_path),
  );
  if (els.btnReoptimize) {
    els.btnReoptimize.classList.toggle("hidden", queuedCount > 0 || reoptimizable.size === 0);
    els.btnReoptimize.textContent =
      appState.selectedRatios.size > 0
        ? t("tbl.reoptimizeCount", { count: reoptimizable.size })
        : t("tbl.reoptimize");
  }

  const hasValidOutput = appState.resultItems.some(
    (x) => x.res.status !== "queued" && x.res.status !== "error" && x.res.output_path,
  );
  els.btnOpenResultsDir?.classList.toggle("hidden", !hasValidOutput);

  onQueuedCountChange?.(queuedCount);

  if (!els.footerSummary) return;
  if (queuedCount > 0) {
    els.footerSummary.textContent = t("footer.queuedSummary", {
      count: queuedCount,
      orig: formatBytes(queuedOrig + totalOrig),
    });
  } else if (okCount + keptCount > 0) {
    const saved = totalOrig - totalNew;
    const pct = totalOrig > 0 ? (saved / totalOrig) * 100 : 0;
    els.footerSummary.textContent = t("footer.doneSummary", {
      count: okCount + keptCount,
      orig: formatBytes(totalOrig),
      newSize: formatBytes(totalNew),
      pct: pct.toFixed(1),
    });
  } else {
    els.footerSummary.textContent = "";
  }
}

function updateSortIndicators() {
  const arrow = appState.sortState.dir === "asc" ? "▲" : "▼";
  if (els.sortIndName) els.sortIndName.textContent = appState.sortState.key === "name" ? arrow : "";
  if (els.sortIndOriginal) {
    els.sortIndOriginal.textContent = appState.sortState.key === "original" ? arrow : "";
  }
  if (els.sortIndNew) els.sortIndNew.textContent = appState.sortState.key === "new" ? arrow : "";
  if (els.sortIndSaved) els.sortIndSaved.textContent = appState.sortState.key === "saved" ? arrow : "";
}

export function renderResultsTable(onQueuedCountChange) {
  if (!els.resultsBody) return;
  updateSortIndicators();
  renderRatioFilter();
  updateResultCountersAndFooter(onQueuedCountChange);

  const q = (appState.searchQuery || "").trim().toLowerCase();
  const filtered = itemsInScope().filter((item) => {
    if (q) {
      const hay = `${item.res.file_name || ""} ${item.res.output_format || ""}`.toLowerCase();
      if (!hay.includes(q)) return false;
    }
    const af = appState.activeFilter;
    if (af === "all") return true;
    if (af === "queued") return item.res.status === "queued";
    if (af === "ok") {
      return item.res.status !== "queued" && item.res.status !== "error" && !item.res.kept_original;
    }
    if (af === "kept_original") {
      return (
        item.res.status !== "queued" &&
        item.res.status !== "error" &&
        Boolean(item.res.kept_original)
      );
    }
    if (af === "error") return item.res.status === "error";
    return true;
  });

  const sorted = [...filtered].sort((a, b) => {
    const mul = appState.sortState.dir === "asc" ? 1 : -1;
    const key = appState.sortState.key;
    if (key === "name") return (a.res.file_name || "").localeCompare(b.res.file_name || "") * mul;
    if (key === "original") return ((a.res.original_size || 0) - (b.res.original_size || 0)) * mul;
    if (key === "new") return ((a.res.new_size || 0) - (b.res.new_size || 0)) * mul;
    if (key === "saved") return ((a.res.saved_percent || 0) - (b.res.saved_percent || 0)) * mul;
    return (a.order - b.order) * mul;
  });

  const validKeys = new Set(appState.resultItems.map(getItemRowKey));
  for (const [k, row] of rowElements.entries()) {
    if (!validKeys.has(k)) {
      row.remove();
      rowElements.delete(k);
    }
  }

  if (sorted.length === 0) {
    els.resultsBody.innerHTML = "";
    if (els.emptyRow) els.resultsBody.appendChild(els.emptyRow);
    return;
  }

  const frag = document.createDocumentFragment();
  for (const item of sorted) {
    const key = getItemRowKey(item);
    let tr = rowElements.get(key);
    if (!tr) {
      tr = document.createElement("tr");
      rowElements.set(key, tr);
    }
    renderRowContent(tr, item);
    frag.appendChild(tr);
  }
  els.resultsBody.replaceChildren(frag);
}

export function scheduleResultsTableRender(onQueuedCountChange) {
  if (renderRafId !== null) return;
  renderRafId = requestAnimationFrame(() => {
    renderRafId = null;
    renderResultsTable(onQueuedCountChange);
  });
}

export function upsertResultItem(res, { sourceTag = null, onQueuedCountChange } = {}) {
  if (sourceTag !== "clipboard" && sourceTag !== "watch" && res.input_path) {
    const existing = appState.resultItems.find(
      (x) => x.res.input_path === res.input_path && x.sourceTag !== "clipboard",
    );
    if (existing) {
      existing.res = res;
      existing.sourceTag = sourceTag;
      const tr = rowElements.get(getItemRowKey(existing));
      if (tr && tr.isConnected) {
        renderRowContent(tr, existing);
      }
      scheduleResultsTableRender(onQueuedCountChange);
      return;
    }
  }
  appState.orderCounter += 1;
  appState.resultItems.push({
    res,
    sourceTag,
    relDir: null,
    sourceRoot: null,
    order: appState.orderCounter,
  });
  scheduleResultsTableRender(onQueuedCountChange);
}

export function resetAllResults(onResetPreview) {
  appState.resultItems = [];
  rowElements.clear();
  if (renderRafId !== null) {
    cancelAnimationFrame(renderRafId);
    renderRafId = null;
  }
  onResetPreview?.();
  renderResultsTable();
}

export function bindResultsTableEvents({
  onOpenCompare,
  onOpenExif,
  onSelectQueuedPreview,
  onQueuedCountChange,
  onRetryFailed,
  onReoptimize,
  onResetPreview,
}) {
  const findItemByRow = (row) => {
    const key = row?.dataset?.rowKey;
    if (!key) return null;
    return appState.resultItems.find((x) => getItemRowKey(x) === key) || null;
  };

  els.resultsBody?.addEventListener("click", async (e) => {
    const row = e.target.closest("tr[data-row-key]");
    if (!row) return;
    const item = findItemByRow(row);
    if (!item) return;
    const { res } = item;

    const removeBtn = e.target.closest(".btn-remove-queue");
    if (removeBtn) {
      e.stopPropagation();
      const key = getItemRowKey(item);
      appState.resultItems = appState.resultItems.filter((x) => x !== item);
      rowElements.get(key)?.remove();
      rowElements.delete(key);
      if (appState.samplePreviewPath === res.input_path) {
        const nextQueued = itemsInScope().find(
          (x) => x.res.status === "queued" && x.res.input_path,
        );
        onSelectQueuedPreview?.(nextQueued ? nextQueued.res.input_path : null, true);
      }
      renderResultsTable(onQueuedCountChange);
      return;
    }

    const srcsetBtn = e.target.closest(".btn-copy-srcset");
    if (srcsetBtn && res.srcset_attr) {
      e.stopPropagation();
      try {
        await navigator.clipboard.writeText(res.srcset_attr);
        const old = srcsetBtn.textContent;
        srcsetBtn.textContent = t("tbl.btnCopied");
        setTimeout(() => {
          srcsetBtn.textContent = old;
        }, 1200);
      } catch {}
      return;
    }

    const copyImgBtn = e.target.closest(".btn-copy-img");
    if (copyImgBtn) {
      e.stopPropagation();
      if (!invoke || !res.output_path) return;
      try {
        await invoke("copy_image_to_clipboard", { path: res.output_path });
        const old = copyImgBtn.textContent;
        copyImgBtn.textContent = t("tbl.btnCopied");
        showToast(t("toast.copyImg", { name: res.file_name }), "success");
        setTimeout(() => {
          copyImgBtn.textContent = old;
        }, 1200);
      } catch (err) {
        showToast(t("toast.copyImgErr", { err }), "error");
      }
      return;
    }

    const copyB64Btn = e.target.closest(".btn-copy-b64");
    if (copyB64Btn) {
      e.stopPropagation();
      if (!invoke || !res.output_path) return;
      try {
        const dataUri = await invoke("get_file_base64_data_uri", { path: res.output_path });
        await navigator.clipboard.writeText(dataUri);
        const old = copyB64Btn.textContent;
        copyB64Btn.textContent = "OK!";
        showToast(t("toast.copyB64", { name: res.file_name }), "success");
        setTimeout(() => {
          copyB64Btn.textContent = old;
        }, 1200);
      } catch (err) {
        showToast(t("toast.copyB64Err", { err }), "error");
      }
      return;
    }

    const exifBtn = e.target.closest(".btn-exif");
    if (exifBtn) {
      e.stopPropagation();
      onOpenExif?.(res);
      return;
    }

    const revealBtn = e.target.closest(".btn-reveal");
    if (revealBtn) {
      e.stopPropagation();
      if (!invoke || !res.output_path) return;
      try {
        await invoke("reveal_in_explorer", { path: res.output_path });
      } catch (err) {
        showToast(t("toast.openDirErr", { err }), "error");
      }
      return;
    }

    const isQueued = res.status === "queued";
    const canCompare = isQueued || (res.status !== "error" && Boolean(res.output_path));
    if (canCompare) {
      if (isQueued && res.input_path) {
        onSelectQueuedPreview?.(res.input_path, false);
      }
      onOpenCompare?.(res);
    }
  });

  document.querySelectorAll(".filter-pill[data-filter]").forEach((btn) => {
    btn.addEventListener("click", () => {
      appState.activeFilter = btn.dataset.filter || "all";
      document.querySelectorAll(".filter-pill[data-filter]").forEach((b) => {
        b.classList.toggle("active", b === btn);
      });
      renderResultsTable(onQueuedCountChange);
    });
  });

  els.ratioFilter?.addEventListener("click", (e) => {
    const id = e.target.closest("[data-ratio]")?.dataset.ratio;
    if (!id) return;
    if (!appState.selectedRatios.delete(id)) appState.selectedRatios.add(id);

    // Keep the preview on an image that is about to be compressed.
    const queued = itemsInScope().filter((x) => x.res.status === "queued" && x.res.input_path);
    const isPreviewShown = queued.some((x) => x.res.input_path === appState.samplePreviewPath);
    if (!appState.isProcessing && queued.length > 0 && !isPreviewShown) {
      onSelectQueuedPreview?.(queued[0].res.input_path, true);
    }
    renderResultsTable(onQueuedCountChange);
  });

  els.resultsSearch?.addEventListener("input", () => {
    appState.searchQuery = els.resultsSearch.value || "";
    renderResultsTable(onQueuedCountChange);
  });

  document.querySelectorAll(".th-sort[data-sort]").forEach((th) => {
    th.addEventListener("click", () => {
      const key = th.dataset.sort;
      if (appState.sortState.key === key) {
        appState.sortState.dir = appState.sortState.dir === "asc" ? "desc" : "asc";
      } else {
        appState.sortState.key = key;
        appState.sortState.dir = key === "name" ? "asc" : "desc";
      }
      renderResultsTable(onQueuedCountChange);
    });
  });

  els.btnRetryFailed?.addEventListener("click", () => onRetryFailed?.());
  els.btnReoptimize?.addEventListener("click", () => onReoptimize?.());

  els.btnOpenResultsDir?.addEventListener("click", async () => {
    if (!invoke) return;
    let targetDir = null;
    for (let i = appState.resultItems.length - 1; i >= 0; i -= 1) {
      const out = appState.resultItems[i].res?.output_path;
      if (out) {
        targetDir = parentDirOf(out);
        if (targetDir) break;
      }
    }
    if (!targetDir && els.saveModeSelect?.value === "dedicated") {
      targetDir = appState.currentConfig.output_dir || appState.defaultOutputDir || null;
    }
    if (!targetDir) {
      showToast(t("toast.noResultDir"), "info");
      return;
    }
    try {
      await invoke("reveal_in_explorer", { path: targetDir });
    } catch (err) {
      showToast(t("toast.openDirErr", { err }), "error");
    }
  });

  els.btnClear?.addEventListener("click", async () => {
    if (appState.resultItems.length === 0) return;
    if (window.RustPixUI?.confirm) {
      const ok = await window.RustPixUI.confirm({
        title: t("dlg.clearTitle"),
        message: t("dlg.clearMsg", { count: appState.resultItems.length }),
        tone: "warning",
        confirmText: t("dlg.clearBtn"),
      });
      if (!ok) return;
    }
    resetAllResults(onResetPreview);
  });
}
