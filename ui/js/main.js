import {
  els,
  appState,
  DEFAULT_PRESETS,
  t,
  formatBytes,
  parentDirOf,
  showToast,
  updateSliderFill,
  updateAllSliderFills,
  getCompressionMode,
  setCompressionMode,
  parseSrcsetWidths,
  normalizeHexInput,
  compareSemver,
  invoke,
  listen,
  getCurrentWebview,
} from "./state.js";
import {
  onLocaleChange,
  setActiveView,
  applyThemeMode,
  applyLanguageSetting,
  updateTransformDot,
  updateOutputDirLabels,
  updateReminders,
  renderStatsBox,
  updateSaveModeUi,
  confirmAndSetSaveMode,
  bindThemeLangEvents,
} from "./theme-lang.js";
import {
  setWmPosition,
  updateWatermarkUi,
  bindWatermarkEvents,
} from "./watermark-preview.js";
import {
  bindToolsEvents,
  refreshAiModelsStatus,
  refreshFaviconDirLabel,
  refreshSocialDirLabel,
  refreshToolsTabDesc,
} from "./tools.js";
import { addDocPaths, bindDocCropEvents, isDocCropOpen, refreshDocCropUi, setDocDragging } from "./doc-crop.js";
import { bindSvgCleanEvents, refreshSvgCleanUi } from "./svg-clean.js";
import { openExifModal, closeExifModal, bindExifModalEvents } from "./exif-modal.js";
import { bindPresetEvents } from "./presets.js";
import {
  populateAutomationPresetSelects,
  renderWatchOutputDirLabel,
  renderApiTokenUi,
  renderWatchStatus,
  renderApiStatus,
  refreshWatchStatus,
  refreshApiStatus,
  bindAutomationEvents,
} from "./automation.js";
import {
  updateSamplePreviewBanner,
  clearSamplePreview,
  scheduleSamplePreviewRefresh,
  refreshSamplePreview,
  openCompareModal,
  closeCompareModal,
  bindCompareModalEvents,
  handleCompareKeyDown,
} from "./compare-modal.js";
import {
  itemsInScope,
  renderResultsTable,
  scheduleResultsTableRender,
  upsertResultItem,
  resetAllResults,
  bindResultsTableEvents,
} from "./results-table.js";

let presetControllers = null;

function describeOutputDestination(opts) {
  if (opts.overwrite_original || opts.output_mode === "overwrite") {
    return t("dlg.destOverwrite");
  }
  if (opts.output_mode === "sibling") {
    return t("dlg.destSibling");
  }
  const dir = opts.output_dir || appState.defaultOutputDir || t("opt.dedicatedDefaultShort");
  return t("dlg.destDedicated", { dir });
}

function describeCompressionSummary(opts) {
  const fmtMap = {
    original: t("opt.fmt.original"),
    auto: t("opt.fmt.auto"),
    jpeg: "JPEG",
    png: "PNG",
    webp: "WebP",
    avif: "AVIF",
  };
  const parts = [fmtMap[opts.output_format] || String(opts.output_format || "original").toUpperCase()];
  if (opts.target_size_kb) parts.push(`Max ${opts.target_size_kb} KB`);
  else if (opts.dssim_enabled) parts.push(`DSSIM ${opts.dssim_target}`);
  else parts.push(`Quality ${opts.quality}%`);
  if (opts.max_width || opts.max_height) {
    parts.push(`Resize ${opts.max_width || "∞"}×${opts.max_height || "∞"}`);
  }
  if (opts.rotate_deg) parts.push(`${opts.rotate_deg}°`);
  if (opts.flip_horizontal) parts.push("Flip H");
  if (opts.flip_vertical) parts.push("Flip V");
  if (opts.crop_aspect) parts.push(`Crop ${opts.crop_aspect}`);
  if (opts.auto_trim) parts.push("Auto-Trim");
  if (opts.watermark?.enabled) parts.push("Watermark");
  if (opts.srcset_enabled) parts.push("srcset");
  return parts.join(" • ");
}

function syncAutomationAndTransformDots() {
  updateTransformDot();
  if (els.navDotAutomation) {
    els.navDotAutomation.classList.toggle("hidden", !appState.watchRunning && !appState.apiRunning);
  }
}

function updateInspectorBadges() {
  const fmt = els.outputFormat?.value || "original";
  const fmtLabelMap = {
    original: t("opt.fmtShort.original"),
    auto: t("opt.fmtShort.auto"),
    jpeg: "JPEG",
    png: "PNG",
    webp: "WebP",
    avif: "AVIF",
  };
  const mode = getCompressionMode();
  const readout =
    mode === "dssim"
      ? `DSSIM ${els.dssimTarget?.value || "0.006"}`
      : mode === "target-kb"
        ? `≤${els.targetSizeKb?.value || 200}KB`
        : `${els.qualitySlider?.value || 80}%`;
  if (els.insCompReadout) els.insCompReadout.textContent = readout;
  if (els.badgeComp) {
    const shortQ =
      mode === "manual" ? `Q${els.qualitySlider?.value || 80}` : readout;
    els.badgeComp.textContent = `${fmtLabelMap[fmt] || fmt.toUpperCase()} · ${shortQ}`;
  }

  const mw = els.maxWidth?.value.trim();
  const mh = els.maxHeight?.value.trim();
  const crop = els.cropAspect?.value;
  const trim = Boolean(els.autoTrim?.checked);
  const rotDeg = appState.currentConfig.rotate_deg || 0;
  const flipH = Boolean(appState.currentConfig.flip_horizontal);
  const flipV = Boolean(appState.currentConfig.flip_vertical);
  if (els.badgeGeo) {
    const parts = [];
    if (mw || mh) parts.push(`${mw || "∞"}×${mh || "∞"}`);
    if (crop) parts.push(crop);
    if (rotDeg) parts.push(`${rotDeg}°`);
    if (flipH) parts.push("⇄");
    if (flipV) parts.push("⇅");
    if (trim) parts.push("Trim");
    els.badgeGeo.textContent = parts.length > 0 ? parts.join(" · ") : t("ins.geoBadgeNone");
    els.badgeGeo.className = `badge ${parts.length > 0 ? "badge-info" : "badge-neutral"} tabular-nums`;
  }

  if (els.badgeColor) {
    const srgb = els.normalizeSrgb?.checked !== false ? "sRGB" : "ICC";
    const pngP = els.pngPresetSlider?.value || 2;
    els.badgeColor.textContent = `${srgb} · PNG L${pngP}`;
  }

  const saveMode = els.saveModeSelect?.value || "dedicated";
  if (els.badgeOut) {
    if (saveMode === "overwrite") {
      els.badgeOut.textContent = t("ins.outOverwrite");
      els.badgeOut.className = "badge badge-danger";
    } else if (saveMode === "sibling") {
      els.badgeOut.textContent = t("ins.outSibling");
      els.badgeOut.className = "badge badge-warn";
    } else {
      els.badgeOut.textContent = t("ins.outDedicated");
      els.badgeOut.className = "badge badge-success";
    }
  }

  if (els.footerDestPath) {
    if (saveMode === "overwrite") {
      els.footerDestPath.textContent = t("dlg.destOverwrite");
    } else if (saveMode === "sibling") {
      els.footerDestPath.textContent = "<folder>_optimized/";
    } else {
      els.footerDestPath.textContent =
        appState.currentConfig.output_dir ||
        appState.defaultOutputDir ||
        "RustPix_Output/";
    }
  }
}

function syncOrientationChipsUi() {
  const rot = Number(appState.currentConfig.rotate_deg || 0);
  document.querySelectorAll(".rotate-deg-btn").forEach((btn) => {
    const active = Number(btn.dataset.rotateDeg || 0) === rot;
    btn.classList.toggle("active", active);
    btn.setAttribute("aria-pressed", active ? "true" : "false");
  });
  const fh = Boolean(appState.currentConfig.flip_horizontal);
  const fv = Boolean(appState.currentConfig.flip_vertical);
  if (els.flipHorizontal) {
    els.flipHorizontal.classList.toggle("active", fh);
    els.flipHorizontal.setAttribute("aria-pressed", fh ? "true" : "false");
  }
  if (els.flipVertical) {
    els.flipVertical.classList.toggle("active", fv);
    els.flipVertical.setAttribute("aria-pressed", fv ? "true" : "false");
  }
}

function syncConditionalUi() {
  const mode = getCompressionMode();
  els.compWrapManual?.classList.toggle("hidden", mode !== "manual");
  els.compWrapDssim?.classList.toggle("hidden", mode !== "dssim");
  els.compWrapKb?.classList.toggle("hidden", mode !== "target-kb");

  const isAvifDssim = (els.outputFormat?.value || "original") === "avif" && mode === "dssim";
  els.avifDssimHint?.classList.toggle("hidden", !isAvifDssim);

  const lockMaxH =
    els.resizeMode?.value === "longest-edge" && Boolean(els.maxWidth?.value.trim());
  if (els.maxHeight) {
    els.maxHeight.disabled = lockMaxH;
  }
  els.maxHeightLongestHint?.classList.toggle("hidden", !lockMaxH);

  const saveMode = els.saveModeSelect?.value || "dedicated";
  const isOverwrite = saveMode === "overwrite";
  if (els.preserveFolderStructure) {
    els.preserveFolderStructure.disabled = isOverwrite;
  }
  els.treeSwitchCard?.classList.toggle("is-disabled", isOverwrite);
  els.treeOverwriteHint?.classList.toggle("hidden", !isOverwrite);

  const srcsetOn = Boolean(els.srcsetEnabled?.checked);
  if (els.srcsetWidths) {
    els.srcsetWidths.disabled = !srcsetOn;
    els.srcsetWidths.style.opacity = srcsetOn ? "1" : "0.5";
  }

  updateWatermarkUi();
  updateSaveModeUi(saveMode);
  updateOutputDirLabels();
  updateInspectorBadges();
  syncAutomationAndTransformDots();
  updateAllSliderFills();
}

function readOptionsFromUi() {
  const rawMaxW = parseInt(els.maxWidth?.value.trim() || "", 10);
  const rawMaxH = parseInt(els.maxHeight?.value.trim() || "", 10);
  const rawTargetKb = parseInt(els.targetSizeKb?.value.trim() || "", 10);
  const rawDssim = parseFloat(els.dssimTarget?.value || "0.006");
  const saveMode = els.saveModeSelect?.value || "dedicated";
  const compMode = getCompressionMode();

  return {
    output_format: els.outputFormat?.value || "original",
    quality: Math.min(100, Math.max(1, parseInt(els.qualitySlider?.value || "80", 10) || 80)),
    max_width: Number.isFinite(rawMaxW) && rawMaxW > 0 ? rawMaxW : null,
    max_height: Number.isFinite(rawMaxH) && rawMaxH > 0 ? rawMaxH : null,
    resize_mode: els.resizeMode?.value === "longest-edge" ? "longest-edge" : "fit",
    crop_aspect: els.cropAspect?.value ? els.cropAspect.value : null,
    auto_trim: Boolean(els.autoTrim?.checked),
    rotate_deg: [0, 90, 180, 270].includes(Number(appState.currentConfig.rotate_deg))
      ? Number(appState.currentConfig.rotate_deg)
      : 0,
    flip_horizontal: Boolean(appState.currentConfig.flip_horizontal),
    flip_vertical: Boolean(appState.currentConfig.flip_vertical),
    target_size_kb:
      compMode === "target-kb"
        ? Number.isFinite(rawTargetKb) && rawTargetKb > 0
          ? rawTargetKb
          : 200
        : null,
    jpeg_bg_color: normalizeHexInput(els.jpegBgColor?.value),
    rename_pattern: els.renamePattern?.value.trim() || "{name}",
    preserve_folder_structure: Boolean(els.preserveFolderStructure?.checked),
    output_mode: saveMode,
    overwrite_original: saveMode === "overwrite",
    output_dir: appState.currentConfig.output_dir || null,
    png_preset: Math.min(6, Math.max(0, parseInt(els.pngPresetSlider?.value || "2", 10) || 2)),
    normalize_srgb: Boolean(els.normalizeSrgb?.checked),
    preserve_copyright: Boolean(els.preserveCopyright?.checked),
    dssim_enabled: compMode === "dssim",
    dssim_target: Number.isFinite(rawDssim)
      ? Math.min(0.05, Math.max(0.0005, rawDssim))
      : 0.006,
    srcset_enabled: Boolean(els.srcsetEnabled?.checked),
    srcset_widths: parseSrcsetWidths(els.srcsetWidths?.value || ""),
    watermark: {
      enabled: Boolean(els.watermarkEnabled?.checked),
      mode: els.wmMode?.value === "image" ? "image" : "text",
      text: els.wmText?.value || "© RustPix",
      image_path: appState.currentConfig.watermark?.image_path || null,
      position: appState.currentConfig.watermark?.position || "bottom-right",
      opacity: Math.min(100, Math.max(1, parseInt(els.wmOpacity?.value || "45", 10) || 45)),
      scale_percent: Math.min(50, Math.max(5, parseInt(els.wmScale?.value || "18", 10) || 18)),
      margin_px: Math.min(200, Math.max(0, parseInt(els.wmMargin?.value || "24", 10) || 24)),
    },
    watch_folder: {
      enabled: Boolean(els.watchEnabled?.checked),
      folder_path: appState.currentConfig.watch_folder?.folder_path || null,
      recursive: Boolean(els.watchRecursive?.checked),
      preset_id: els.watchPresetSelect?.value || appState.currentConfig.watch_folder?.preset_id || null,
      output_dir: appState.currentConfig.watch_folder?.output_dir || null,
    },
    active_preset_id: appState.currentConfig.active_preset_id || null,
    presets:
      Array.isArray(appState.currentConfig.presets) && appState.currentConfig.presets.length > 0
        ? appState.currentConfig.presets
        : structuredClone(DEFAULT_PRESETS),
    http_api: {
      enabled: Boolean(els.apiEnabled?.checked),
      host: appState.currentConfig.http_api?.host || "127.0.0.1",
      port: Math.min(65535, Math.max(1024, parseInt(els.apiPort?.value || "3845", 10) || 3845)),
      api_token: appState.currentConfig.http_api?.api_token || "",
      allow_paths_endpoint: Boolean(els.apiAllowPaths?.checked),
      default_preset_id:
        els.apiPresetSelect?.value || appState.currentConfig.http_api?.default_preset_id || null,
    },
    minimize_to_tray: Boolean(els.minimizeToTray?.checked),
    theme: appState.currentConfig.theme || "system",
    language: appState.currentConfig.language || "auto",
    stats: appState.currentConfig.stats || {
      total_images: 0,
      total_original_bytes: 0,
      total_saved_bytes: 0,
    },
  };
}

function applyConfigToUi(cfg) {
  appState.currentConfig = {
    ...appState.currentConfig,
    ...cfg,
    watermark: { ...appState.currentConfig.watermark, ...(cfg?.watermark || {}) },
    watch_folder: { ...appState.currentConfig.watch_folder, ...(cfg?.watch_folder || {}) },
    http_api: { ...appState.currentConfig.http_api, ...(cfg?.http_api || {}) },
    stats: { ...appState.currentConfig.stats, ...(cfg?.stats || {}) },
    presets:
      Array.isArray(cfg?.presets) && cfg.presets.length > 0
        ? cfg.presets
        : appState.currentConfig.presets,
  };
  const c = appState.currentConfig;

  if (els.outputFormat) els.outputFormat.value = c.output_format || "original";
  const q = Math.min(100, Math.max(1, c.quality ?? 80));
  if (els.qualitySlider) els.qualitySlider.value = String(q);
  if (els.qualityValue) els.qualityValue.textContent = `${q}%`;
  if (els.maxWidth) els.maxWidth.value = c.max_width ? String(c.max_width) : "";
  if (els.maxHeight) els.maxHeight.value = c.max_height ? String(c.max_height) : "";
  if (els.resizeMode) els.resizeMode.value = c.resize_mode === "longest-edge" ? "longest-edge" : "fit";
  if (els.cropAspect) els.cropAspect.value = c.crop_aspect || "";
  if (els.autoTrim) els.autoTrim.checked = Boolean(c.auto_trim);
  appState.currentConfig.rotate_deg = [0, 90, 180, 270].includes(Number(c.rotate_deg))
    ? Number(c.rotate_deg)
    : 0;
  appState.currentConfig.flip_horizontal = Boolean(c.flip_horizontal);
  appState.currentConfig.flip_vertical = Boolean(c.flip_vertical);
  syncOrientationChipsUi();
  if (els.targetSizeKb) els.targetSizeKb.value = c.target_size_kb ? String(c.target_size_kb) : "";

  const bgHex = normalizeHexInput(c.jpeg_bg_color);
  if (els.jpegBgColor) els.jpegBgColor.value = bgHex;
  if (els.jpegBgPicker) els.jpegBgPicker.value = bgHex;
  if (els.renamePattern) els.renamePattern.value = c.rename_pattern || "{name}";
  if (els.preserveFolderStructure) {
    els.preserveFolderStructure.checked = c.preserve_folder_structure !== false;
  }

  let saveMode = "dedicated";
  if (c.overwrite_original || c.output_mode === "overwrite") saveMode = "overwrite";
  else if (c.output_mode === "sibling") saveMode = "sibling";
  if (els.saveModeSelect) els.saveModeSelect.value = saveMode;

  const pngP = Math.min(6, Math.max(0, c.png_preset ?? 2));
  if (els.pngPresetSlider) els.pngPresetSlider.value = String(pngP);
  if (els.pngPresetVal) els.pngPresetVal.textContent = t("tf.png.val", { val: pngP });

  if (els.normalizeSrgb) els.normalizeSrgb.checked = c.normalize_srgb !== false;
  if (els.preserveCopyright) els.preserveCopyright.checked = Boolean(c.preserve_copyright);
  if (els.minimizeToTray) els.minimizeToTray.checked = c.minimize_to_tray !== false;
  if (els.dssimTarget) els.dssimTarget.value = String(c.dssim_target ?? 0.006);

  if (c.target_size_kb && c.target_size_kb > 0) setCompressionMode("target-kb");
  else if (c.dssim_enabled) setCompressionMode("dssim");
  else setCompressionMode("manual");

  if (els.srcsetEnabled) els.srcsetEnabled.checked = Boolean(c.srcset_enabled);
  if (els.srcsetWidths) els.srcsetWidths.value = (c.srcset_widths || [480, 768, 1200]).join(", ");

  const wm = c.watermark;
  if (els.watermarkEnabled) els.watermarkEnabled.checked = Boolean(wm.enabled);
  if (els.wmMode) els.wmMode.value = wm.mode || "text";
  if (els.wmText) els.wmText.value = wm.text ?? "© RustPix";
  if (els.wmOpacity) els.wmOpacity.value = String(wm.opacity ?? 45);
  if (els.wmScale) els.wmScale.value = String(wm.scale_percent ?? 18);
  if (els.wmMargin) els.wmMargin.value = String(wm.margin_px ?? 24);
  setWmPosition(wm.position || "bottom-right");

  const wf = c.watch_folder;
  if (els.watchEnabled) els.watchEnabled.checked = Boolean(wf.enabled);
  if (els.watchRecursive) els.watchRecursive.checked = wf.recursive !== false;
  if (els.watchFolderPath) {
    els.watchFolderPath.textContent = wf.folder_path || t("auto.watch.noFolder");
    els.watchFolderPath.title = wf.folder_path || "";
  }
  renderWatchOutputDirLabel();

  const apiCfg = c.http_api;
  if (els.apiEnabled) els.apiEnabled.checked = Boolean(apiCfg.enabled);
  if (els.apiPort) els.apiPort.value = String(apiCfg.port ?? 3845);
  if (els.apiAllowPaths) els.apiAllowPaths.checked = Boolean(apiCfg.allow_paths_endpoint);

  applyLanguageSetting(c.language || "auto");
  applyThemeMode(c.theme || "system");
  renderStatsBox(c.stats);
  renderApiTokenUi();
  populateAutomationPresetSelects();
  syncConditionalUi();
  window.RustPixUI?.syncAllSelects?.();
  presetControllers?.refreshPresetsUi();
}

function scheduleSaveConfig(clearActivePreset = false) {
  if (clearActivePreset) {
    appState.currentConfig.active_preset_id = null;
    presetControllers?.refreshPresetsUi();
  }
  syncConditionalUi();
  scheduleSamplePreviewRefresh(readOptionsFromUi);
  if (!invoke) return;

  clearTimeout(appState.saveTimer);
  appState.saveTimer = setTimeout(async () => {
    try {
      const cfg = readOptionsFromUi();
      appState.currentConfig = cfg;
      const path = await invoke("save_config", { config: cfg });
      if (path && els.configPath) els.configPath.textContent = path;
    } catch (err) {
      console.error("save_config error:", err);
    }
  }, 220);
}

function setBusyState(busy) {
  appState.isProcessing = busy;
  if (els.btnPickFiles) els.btnPickFiles.disabled = busy;
  if (els.btnPickFolder) els.btnPickFolder.disabled = busy;
  if (els.btnPasteClipboard) els.btnPasteClipboard.disabled = busy;
  if (els.btnReoptimize) els.btnReoptimize.disabled = busy;
  if (els.btnStartBatch) els.btnStartBatch.disabled = busy;
  if (els.btnRetryFailed) {
    const errCount = itemsInScope().filter((x) => x.res.status === "error").length;
    els.btnRetryFailed.disabled = busy;
    els.btnRetryFailed.classList.toggle("hidden", busy || errCount === 0);
  }
}

async function confirmBatchRun({
  count,
  title = t("dlg.batchTitle"),
  confirmText = t("dlg.batchConfirm"),
  opts,
}) {
  if (!window.RustPixUI?.confirm) return true;
  const isOverwrite = Boolean(opts.overwrite_original || opts.output_mode === "overwrite");
  const lines = [
    t("dlg.lineCount", { count }),
    t("dlg.lineConfig", { summary: describeCompressionSummary(opts) }),
    t("dlg.lineDest", { dest: describeOutputDestination(opts) }),
  ];
  if (isOverwrite) lines.push(t("dlg.overwriteDangerNote"));

  return window.RustPixUI.confirm({
    title,
    message: lines.join("\n"),
    tone: isOverwrite ? "danger" : "info",
    confirmText: isOverwrite ? t("dlg.batchConfirmOverwrite", { btn: confirmText }) : confirmText,
    cancelText: t("dlg.cancel"),
  });
}

async function startOptimization(paths, queueItems = null, confirmMeta = {}) {
  if (!invoke) {
    await window.RustPixUI?.alert({
      title: t("dlg.previewModeTitle"),
      message: t("dlg.previewModeOptMsg"),
      tone: "info",
    });
    return;
  }
  if ((!paths || paths.length === 0) && (!queueItems || queueItems.length === 0)) return;
  if (appState.isProcessing) return;

  setActiveView("optimize");
  const options = readOptionsFromUi();
  const count =
    Array.isArray(queueItems) && queueItems.length > 0
      ? queueItems.length
      : Array.isArray(paths)
        ? paths.length
        : 0;
  const confirmed = await confirmBatchRun({
    count,
    title: confirmMeta.title || t("dlg.batchTitle"),
    confirmText: confirmMeta.confirmText || t("dlg.batchConfirm"),
    opts: options,
  });
  if (!confirmed) return;

  setBusyState(true);
  els.progressPanel?.classList.remove("hidden");
  els.btnCancelBatch?.classList.remove("hidden");
  if (els.btnCancelBatch) els.btnCancelBatch.disabled = false;
  if (els.progressLabel) els.progressLabel.textContent = t("prog.scanning");
  if (els.progressCount) els.progressCount.textContent = "0 / 0";
  if (els.progressBar) els.progressBar.style.width = "0%";

  try {
    const summary = await invoke("optimize_images", {
      paths: paths || [],
      queueItems,
      options,
    });
    if (summary && summary.total_files === 0) {
      if (els.progressLabel) els.progressLabel.textContent = t("prog.noValid");
    } else if (summary?.cancelled) {
      if (els.progressLabel) {
        els.progressLabel.textContent = t("prog.cancelled", {
          done: summary.succeeded + summary.kept_original,
          total: summary.total_files,
        });
      }
    } else if (summary) {
      if (els.progressLabel) {
        els.progressLabel.textContent = t("prog.done", {
          sec: (summary.elapsed_ms / 1000).toFixed(2),
        });
      }
      if (els.progressBar) els.progressBar.style.width = "100%";
    }
  } catch (err) {
    console.error("optimize_images failed:", err);
    if (els.progressLabel) els.progressLabel.textContent = t("prog.error", { err });
  } finally {
    els.btnCancelBatch?.classList.add("hidden");
    setBusyState(false);
    renderResultsTable(updateSamplePreviewBanner);
  }
}

/** Fills in the image sizes that the ratio filter needs. The list stays usable meanwhile. */
async function loadDimensions(items) {
  let sizes = [];
  try {
    sizes = await invoke("read_image_dimensions", { paths: items.map((x) => x.res.input_path) });
  } catch (err) {
    console.error("read_image_dimensions failed:", err);
  }
  items.forEach((item, i) => {
    item.dims = sizes[i] ?? null;
  });
  renderResultsTable(updateSamplePreviewBanner);
}

async function enqueueInputPaths(paths) {
  if (!invoke) {
    await window.RustPixUI?.alert({
      title: t("dlg.previewModeTitle"),
      message: t("dlg.previewModeScanMsg"),
      tone: "info",
    });
    return;
  }
  if (!paths || paths.length === 0) return;

  try {
    const scanned = await invoke("scan_input_paths", {
      paths,
      options: readOptionsFromUi(),
    });
    if (!Array.isArray(scanned) || scanned.length === 0) {
      showToast(t("toast.scanNone"), "info");
      return;
    }

    const added = [];
    let firstNewPath = null;
    for (const item of scanned) {
      if (!item.input_path) continue;
      const alreadyInList = appState.resultItems.some(
        (x) => x.res.input_path === item.input_path && x.res.status === "queued",
      );
      if (alreadyInList) continue;

      if (!firstNewPath) firstNewPath = item.input_path;
      appState.orderCounter += 1;
      added.push({
        res: {
          file_name: item.file_name,
          input_path: item.input_path,
          output_path: "",
          original_size: item.original_size || 0,
          new_size: 0,
          saved_bytes: 0,
          saved_percent: 0,
          original_format: item.original_format || "IMAGE",
          output_format: "",
          orig_width: 0,
          orig_height: 0,
          width: 0,
          height: 0,
          kept_original: false,
          target_kb_unmet: false,
          resized: false,
          cropped: false,
          trimmed: false,
          exif_rotated: false,
          srgb_converted: false,
          content_type: "unknown",
          used_quality: 0,
          measured_dssim: null,
          watermark_applied: false,
          srcset_variants: [],
          srcset_attr: null,
          status: "queued",
          error: null,
          duration_ms: 0,
        },
        sourceTag: "queue",
        relDir: item.rel_dir || null,
        sourceRoot: item.source_root || null,
        order: appState.orderCounter,
      });
    }

    appState.resultItems.push(...added);
    renderResultsTable(updateSamplePreviewBanner);

    if (added.length > 0) {
      loadDimensions(added);
      if (!appState.samplePreviewPath) appState.samplePreviewPath = firstNewPath;
      refreshSamplePreview(appState.samplePreviewPath, readOptionsFromUi);
      showToast(t("toast.enqueued", { count: added.length }), "info");
    } else {
      showToast(t("toast.alreadyQueued"), "info");
    }
  } catch (err) {
    showToast(t("toast.scanErr", { err }), "error");
  }
}

async function startQueuedBatch() {
  if (appState.isProcessing) return;
  const queuedItems = [];
  for (const item of itemsInScope()) {
    if (item.res.status === "queued" && item.res.input_path) {
      queuedItems.push({
        file_name: item.res.file_name,
        input_path: item.res.input_path,
        original_size: item.res.original_size || 0,
        original_format: item.res.original_format || "IMAGE",
        rel_dir: item.relDir || null,
        source_root: item.sourceRoot || null,
      });
    }
  }
  if (queuedItems.length === 0) {
    showToast(t("toast.noQueued"), "info");
    return;
  }
  await startOptimization(
    queuedItems.map((x) => x.input_path),
    queuedItems,
    { title: t("dlg.batchTitle"), confirmText: t("dlg.batchConfirm") },
  );
}

async function reoptimizeCurrentList() {
  if (appState.isProcessing) return;
  const queueItems = [];
  const seen = new Set();
  for (const item of itemsInScope()) {
    if (item.res.input_path && item.sourceTag !== "clipboard" && !seen.has(item.res.input_path)) {
      seen.add(item.res.input_path);
      queueItems.push({
        file_name: item.res.file_name,
        input_path: item.res.input_path,
        original_size: item.res.original_size || 0,
        original_format: item.res.original_format || "IMAGE",
        rel_dir: item.relDir || null,
        source_root: item.sourceRoot || null,
      });
    }
  }
  if (queueItems.length === 0) {
    showToast(t("toast.noReopt"), "info");
    return;
  }
  await startOptimization(
    queueItems.map((x) => x.input_path),
    queueItems,
    { title: t("dlg.reoptTitle"), confirmText: t("dlg.reoptConfirm") },
  );
}

async function retryFailedItems() {
  if (appState.isProcessing) return;
  const queueItems = [];
  const seen = new Set();
  for (const item of itemsInScope()) {
    if (
      item.res.status === "error" &&
      item.res.input_path &&
      item.sourceTag !== "clipboard" &&
      !seen.has(item.res.input_path)
    ) {
      seen.add(item.res.input_path);
      queueItems.push({
        file_name: item.res.file_name,
        input_path: item.res.input_path,
        original_size: item.res.original_size || 0,
        original_format: item.res.original_format || "IMAGE",
        rel_dir: item.relDir || null,
        source_root: item.sourceRoot || null,
      });
    }
  }
  if (queueItems.length === 0) {
    showToast(t("toast.noRetryFailed"), "info");
    return;
  }
  await startOptimization(
    queueItems.map((x) => x.input_path),
    queueItems,
    { title: t("dlg.batchTitle"), confirmText: t("dlg.batchConfirm") },
  );
}

async function handleClipboardPaste() {
  if (!invoke) {
    showToast(t("toast.clipNeedTauri"), "error");
    return;
  }
  if (appState.isProcessing) return;

  setBusyState(true);
  try {
    const options = readOptionsFromUi();
    const res = await invoke("optimize_clipboard", { options });
    setActiveView("optimize");
    upsertResultItem(res, {
      sourceTag: "clipboard",
      onQueuedCountChange: updateSamplePreviewBanner,
    });
    showToast(
      t("toast.clipDone", {
        orig: formatBytes(res.original_size),
        newSize: formatBytes(res.new_size),
        pct: res.saved_percent.toFixed(1),
      }),
      "success",
    );
  } catch (err) {
    showToast(`${err}`, "error");
  } finally {
    setBusyState(false);
  }
}

async function pickImagesDialog() {
  if (!invoke || appState.isProcessing) return;
  try {
    const files = await invoke("pick_files", { title: t("picker.filesTitle") });
    if (files && files.length > 0) enqueueInputPaths(files);
  } catch (err) {
    console.error("pick_files error:", err);
  }
}

async function pickFolderDialog() {
  if (!invoke || appState.isProcessing) return;
  try {
    const folder = await invoke("pick_folder", { title: t("picker.folderTitle") });
    if (folder) enqueueInputPaths([folder]);
  } catch (err) {
    console.error("pick_folder error:", err);
  }
}

async function pickCustomOutputDir() {
  if (!invoke) return;
  try {
    const folder = await invoke("pick_folder", { title: t("picker.outputDirTitle") });
    if (folder) {
      appState.currentConfig.output_dir = folder;
      updateSaveModeUi("dedicated");
      scheduleSaveConfig(false);
      showToast(t("toast.pickDir", { dir: folder }), "success");
    }
  } catch (err) {
    showToast(t("toast.pickDirErr", { err }), "error");
  }
}

async function setupTauriListeners() {
  if (!listen || !getCurrentWebview) return;

  await listen("optimization-started", (event) => {
    const total = event.payload?.total || 0;
    els.progressPanel?.classList.remove("hidden");
    els.btnCancelBatch?.classList.remove("hidden");
    if (els.progressCount) els.progressCount.textContent = `0 / ${total}`;
    if (els.progressBar) els.progressBar.style.width = "0%";
    if (els.progressLabel) {
      els.progressLabel.textContent = total > 0 ? t("prog.parallel") : t("prog.none");
    }
  });

  await listen("optimization-progress", (event) => {
    const p = event.payload;
    if (!p) return;
    const pct = p.total > 0 ? Math.round((p.completed / p.total) * 100) : 0;
    if (els.progressCount) els.progressCount.textContent = `${p.completed} / ${p.total}`;
    if (els.progressBar) els.progressBar.style.width = `${pct}%`;
    const itemResult = p.result || p.latest;
    if (itemResult) {
      upsertResultItem(itemResult, { onQueuedCountChange: updateSamplePreviewBanner });
    }
  });

  await listen("optimization-finished", (event) => {
    const summary = event.payload;
    els.btnCancelBatch?.classList.add("hidden");
    if (summary) {
      if (summary.cancelled) {
        if (els.progressLabel) {
          els.progressLabel.textContent = t("prog.cancelled", {
            done: summary.succeeded + summary.kept_original,
            total: summary.total_files,
          });
        }
      } else {
        if (els.progressLabel) {
          els.progressLabel.textContent = t("prog.doneSummary", {
            total: summary.total_files,
            sec: (summary.elapsed_ms / 1000).toFixed(2),
          });
        }
        if (els.progressBar) els.progressBar.style.width = "100%";
      }
    }
    scheduleResultsTableRender(updateSamplePreviewBanner);
  });

  await listen("clipboard-tray-processed", (event) => {
    const res = event.payload;
    if (!res) return;
    upsertResultItem(res, {
      sourceTag: "clipboard",
      onQueuedCountChange: updateSamplePreviewBanner,
    });
    showToast(t("toast.trayClipDone", { pct: res.saved_percent.toFixed(1) }), "success");
  });

  await listen("clipboard-tray-error", (event) => {
    showToast(t("toast.trayClipErr", { err: event.payload }), "error");
  });

  await listen("watch-status", (event) => {
    renderWatchStatus(event.payload, syncAutomationAndTransformDots);
  });

  await listen("api-status", (event) => {
    renderApiStatus(event.payload, syncAutomationAndTransformDots);
  });

  await listen("stats-updated", (event) => {
    if (event.payload) {
      appState.currentConfig.stats = event.payload;
      renderStatsBox(event.payload);
    }
  });

  await listen("watch-file-processed", (event) => {
    const res = event.payload;
    if (!res) return;
    upsertResultItem(res, {
      sourceTag: "watch",
      onQueuedCountChange: updateSamplePreviewBanner,
    });
    if (res.status !== "error") {
      showToast(
        t("toast.watchProcessed", { name: res.file_name, pct: res.saved_percent.toFixed(1) }),
        "success",
      );
    }
  });

  await listen("startup-paths", (event) => {
    const paths = event.payload;
    if (Array.isArray(paths) && paths.length > 0) {
      setActiveView("optimize");
      enqueueInputPaths(paths);
    }
  });

  await listen("dismiss-active-overlay", () => {
    if (appState.cmpState.open) {
      closeCompareModal();
      showToast(t("toast.cmpDismissedByClose"), "info");
      return;
    }
    if (els.presetModal && !els.presetModal.classList.contains("hidden")) {
      presetControllers?.closePresetModal?.();
      showToast(t("toast.presetDismissedByClose"), "info");
      return;
    }
    if (els.exifModal && !els.exifModal.classList.contains("hidden")) {
      closeExifModal();
      showToast(t("toast.exifDismissedByClose"), "info");
    }
  });

  await getCurrentWebview().onDragDropEvent((event) => {
    const type = event.payload?.type;
    if (isDocCropOpen()) {
      setDocDragging(type === "enter" || type === "over");
      if (type === "drop") addDocPaths(event.payload?.paths);
      return;
    }
    if (type === "enter" || type === "over") {
      setActiveView("optimize");
      els.optimizeView?.classList.add("drag-active");
    } else if (type === "leave") {
      els.optimizeView?.classList.remove("drag-active");
    } else if (type === "drop") {
      els.optimizeView?.classList.remove("drag-active");
      const paths = event.payload?.paths || [];
      if (paths.length > 0) enqueueInputPaths(paths);
    }
  });
}

async function loadConfig() {
  if (!invoke) {
    if (els.configPath) els.configPath.textContent = "Preview mode (cargo tauri dev)";
    applyConfigToUi(appState.currentConfig);
    renderResultsTable(updateSamplePreviewBanner);
    return;
  }
  try {
    const resp = await invoke("get_config");
    if (resp?.default_output_dir) appState.defaultOutputDir = resp.default_output_dir;
    if (resp?.config) applyConfigToUi(resp.config);
    if (resp?.config_path && els.configPath) els.configPath.textContent = resp.config_path;

    await Promise.all([
      refreshWatchStatus(syncAutomationAndTransformDots),
      refreshApiStatus(syncAutomationAndTransformDots),
    ]);

    try {
      const ctxInstalled = await invoke("get_context_menu_status");
      if (els.contextMenuEnabled) els.contextMenuEnabled.checked = Boolean(ctxInstalled);
      if (els.contextMenuStatus) {
        els.contextMenuStatus.textContent = ctxInstalled ? t("set.port.ctxOn") : t("set.port.ctxOff");
      }
    } catch {}

    try {
      const ver = await invoke("get_app_version");
      if (ver && els.appVersionLabel) els.appVersionLabel.textContent = `v${ver}`;
    } catch {}

    renderResultsTable(updateSamplePreviewBanner);
  } catch (err) {
    console.error("get_config failed:", err);
  }
}

function bindWorkspaceAndSettingsEvents() {
  els.outputFormat?.addEventListener("change", () => scheduleSaveConfig(true));

  els.qualitySlider?.addEventListener("input", () => {
    if (els.qualityValue) els.qualityValue.textContent = `${els.qualitySlider.value}%`;
    updateSliderFill(els.qualitySlider);
    scheduleSaveConfig(true);
  });

  document.querySelectorAll('input[name="compression-mode"]').forEach((r) => {
    r.addEventListener("change", () => {
      if (r.checked) {
        setCompressionMode(r.value);
        scheduleSaveConfig(true);
      }
    });
  });

  els.dssimTarget?.addEventListener("input", () => scheduleSaveConfig(true));
  document.querySelectorAll(".dssim-chip-btn").forEach((btn) => {
    btn.addEventListener("click", () => {
      if (els.dssimTarget) els.dssimTarget.value = btn.dataset.dssim || "0.006";
      setCompressionMode("dssim");
      scheduleSaveConfig(true);
    });
  });

  els.targetSizeKb?.addEventListener("input", () => scheduleSaveConfig(true));
  document.querySelectorAll(".kb-chip-btn").forEach((btn) => {
    btn.addEventListener("click", () => {
      if (els.targetSizeKb) els.targetSizeKb.value = btn.dataset.kb || "200";
      setCompressionMode("target-kb");
      scheduleSaveConfig(true);
    });
  });

  els.maxWidth?.addEventListener("input", () => scheduleSaveConfig(true));
  els.maxHeight?.addEventListener("input", () => scheduleSaveConfig(true));
  els.resizeMode?.addEventListener("change", () => scheduleSaveConfig(true));
  els.cropAspect?.addEventListener("change", () => scheduleSaveConfig(true));
  els.autoTrim?.addEventListener("change", () => scheduleSaveConfig(true));
  document.querySelectorAll(".rotate-deg-btn").forEach((btn) => {
    btn.addEventListener("click", () => {
      appState.currentConfig.rotate_deg = parseInt(btn.dataset.rotateDeg || "0", 10) || 0;
      syncOrientationChipsUi();
      scheduleSaveConfig(true);
    });
  });
  els.flipHorizontal?.addEventListener("click", () => {
    appState.currentConfig.flip_horizontal = !Boolean(appState.currentConfig.flip_horizontal);
    syncOrientationChipsUi();
    scheduleSaveConfig(true);
  });
  els.flipVertical?.addEventListener("click", () => {
    appState.currentConfig.flip_vertical = !Boolean(appState.currentConfig.flip_vertical);
    syncOrientationChipsUi();
    scheduleSaveConfig(true);
  });
  els.preserveFolderStructure?.addEventListener("change", () => scheduleSaveConfig(true));
  els.renamePattern?.addEventListener("input", () => scheduleSaveConfig(true));
  document.querySelectorAll(".rename-chip-btn").forEach((btn) => {
    btn.addEventListener("click", () => {
      if (els.renamePattern) els.renamePattern.value = btn.dataset.pattern || "{name}";
      scheduleSaveConfig(true);
    });
  });

  els.jpegBgPicker?.addEventListener("input", () => {
    const hex = normalizeHexInput(els.jpegBgPicker.value);
    if (els.jpegBgColor) els.jpegBgColor.value = hex;
    scheduleSaveConfig(true);
  });
  els.jpegBgColor?.addEventListener("change", () => {
    const hex = normalizeHexInput(els.jpegBgColor.value);
    els.jpegBgColor.value = hex;
    if (els.jpegBgPicker) els.jpegBgPicker.value = hex;
    scheduleSaveConfig(true);
  });
  document.querySelectorAll(".bg-quick-btn").forEach((btn) => {
    btn.addEventListener("click", () => {
      const hex = normalizeHexInput(btn.dataset.color || "#FFFFFF");
      if (els.jpegBgColor) els.jpegBgColor.value = hex;
      if (els.jpegBgPicker) els.jpegBgPicker.value = hex;
      scheduleSaveConfig(true);
    });
  });

  els.normalizeSrgb?.addEventListener("change", () => scheduleSaveConfig(true));
  els.preserveCopyright?.addEventListener("change", () => scheduleSaveConfig(true));
  els.pngPresetSlider?.addEventListener("input", () => {
    if (els.pngPresetVal) {
      els.pngPresetVal.textContent = t("tf.png.val", { val: els.pngPresetSlider.value });
    }
    updateSliderFill(els.pngPresetSlider);
    scheduleSaveConfig(true);
  });

  els.srcsetEnabled?.addEventListener("change", () => scheduleSaveConfig(true));
  els.srcsetWidths?.addEventListener("input", () => scheduleSaveConfig(true));
  document.querySelectorAll(".srcset-quick-btn").forEach((btn) => {
    btn.addEventListener("click", () => {
      if (els.srcsetWidths) els.srcsetWidths.value = btn.dataset.widths || "480, 768, 1200";
      if (els.srcsetEnabled) els.srcsetEnabled.checked = true;
      scheduleSaveConfig(true);
    });
  });

  els.saveModeSelect?.addEventListener("change", () => {
    confirmAndSetSaveMode(
      els.saveModeSelect.value,
      () => scheduleSaveConfig(false),
      () => scheduleSamplePreviewRefresh(readOptionsFromUi),
    );
  });

  els.btnPickOutputDirInline?.addEventListener("click", pickCustomOutputDir);
  els.btnOpenOutputDirInline?.addEventListener("click", async () => {
    if (!invoke) return;
    const dir = appState.currentConfig.output_dir || appState.defaultOutputDir;
    if (!dir) {
      showToast(t("toast.noOutDir"), "info");
      return;
    }
    try {
      await invoke("reveal_in_explorer", { path: dir });
    } catch (err) {
      showToast(t("toast.openDirErr", { err }), "error");
    }
  });
  els.btnClearOutputDirInline?.addEventListener("click", () => {
    appState.currentConfig.output_dir = null;
    updateSaveModeUi("dedicated");
    scheduleSaveConfig(false);
    showToast(t("toast.resetDir"), "info");
  });

  els.btnCancelBatch?.addEventListener("click", async () => {
    if (!invoke) return;
    els.btnCancelBatch.disabled = true;
    if (els.progressLabel) els.progressLabel.textContent = t("prog.cancelling");
    await invoke("cancel_optimization");
  });

  els.btnPasteClipboard?.addEventListener("click", handleClipboardPaste);
  els.btnPickFiles?.addEventListener("click", pickImagesDialog);
  els.btnAddMore?.addEventListener("click", pickImagesDialog);
  els.btnPickFolder?.addEventListener("click", pickFolderDialog);

  const setAccordionOpen = (acc, isOpen) => {
    if (!acc) return;
    const val = isOpen ? "true" : "false";
    acc.dataset.open = val;
    const directTrigger = acc.querySelector(":scope > button.rp-acc-trigger");
    directTrigger?.setAttribute("aria-expanded", val);
    acc.querySelectorAll("[data-acc-inner]").forEach((btn) => {
      btn.setAttribute("aria-expanded", val);
    });
  };

  document.querySelectorAll(".rp-acc").forEach((acc) => {
    setAccordionOpen(acc, acc.dataset.open === "true");
    const directTrigger = acc.querySelector(":scope > button.rp-acc-trigger");
    directTrigger?.addEventListener("click", () => {
      setAccordionOpen(acc, acc.dataset.open !== "true");
    });
    acc.querySelectorAll("[data-acc-inner]").forEach((btn) => {
      btn.addEventListener("click", () => {
        setAccordionOpen(acc, acc.dataset.open !== "true");
      });
    });
  });

  els.watermarkEnabled?.addEventListener("change", () => {
    if (els.watermarkEnabled.checked) {
      setAccordionOpen(document.querySelector('.rp-acc[data-acc="watermark"]'), true);
    }
  });
  els.btnStartBatch?.addEventListener("click", startQueuedBatch);
  els.btnSampleCompare?.addEventListener("click", () => {
    const item =
      appState.resultItems.find((x) => x.res.input_path === appState.samplePreviewPath) ||
      appState.resultItems.find((x) => x.res.status === "queued" && x.res.input_path);
    if (item) openCompareModal(item.res, readOptionsFromUi);
  });

  els.btnResetStats?.addEventListener("click", async () => {
    if (!invoke) return;
    const ok = await window.RustPixUI?.confirm({
      title: t("dlg.resetStatsTitle"),
      message: t("dlg.resetStatsMsg"),
      tone: "warning",
      confirmText: t("dlg.resetStatsBtn"),
    });
    if (!ok) return;
    try {
      const stats = await invoke("reset_usage_stats");
      appState.currentConfig.stats = stats;
      renderStatsBox(stats);
      showToast(t("toast.statsReset"), "info");
    } catch (err) {
      showToast(t("toast.statsResetErr", { err }), "error");
    }
  });

  els.contextMenuEnabled?.addEventListener("change", async () => {
    if (!invoke) return;
    const target = Boolean(els.contextMenuEnabled.checked);
    try {
      const actual = await invoke("set_context_menu_enabled", {
        enabled: target,
        label: t("set.port.ctxMenuLabel"),
      });
      els.contextMenuEnabled.checked = Boolean(actual);
      if (els.contextMenuStatus) {
        els.contextMenuStatus.textContent = actual ? t("set.port.ctxOn") : t("set.port.ctxOff");
      }
      showToast(actual ? t("toast.ctxOn") : t("toast.ctxOff"), "success");
    } catch (err) {
      els.contextMenuEnabled.checked = !target;
      showToast(`${err}`, "error");
    }
  });

  els.btnCheckUpdate?.addEventListener("click", async () => {
    els.btnCheckUpdate.disabled = true;
    if (els.updateStatusText) els.updateStatusText.textContent = t("set.upd.checking");
    try {
      const resp = await fetch(
        "https://api.github.com/repos/chuotbeo8x/RustPix/releases/latest",
        { headers: { Accept: "application/vnd.github+json" } },
      );
      if (resp.status === 404) {
        if (els.updateStatusText) els.updateStatusText.textContent = t("set.upd.none");
        return;
      }
      if (!resp.ok) throw new Error(`HTTP ${resp.status}`);
      const rel = await resp.json();
      const latestTag = String(rel.tag_name || "").replace(/^v/i, "");
      const currVer = (els.appVersionLabel?.textContent || "0.1.0").replace(/^v/i, "");
      if (latestTag && compareSemver(latestTag, currVer) > 0) {
        appState.latestReleaseUrl = rel.html_url || null;
        if (els.updateStatusText) {
          els.updateStatusText.textContent = t("set.upd.available", {
            ver: latestTag,
            url: rel.html_url,
          });
        }
        showToast(t("toast.updateAvail", { ver: latestTag }), "success");
      } else {
        if (els.updateStatusText) {
          els.updateStatusText.textContent = t("set.upd.latest", { ver: currVer });
        }
        showToast(t("toast.updateLatest"), "success");
      }
    } catch (err) {
      if (els.updateStatusText) els.updateStatusText.textContent = t("set.upd.err", { err });
    } finally {
      els.btnCheckUpdate.disabled = false;
    }
  });

  els.minimizeToTray?.addEventListener("change", () => scheduleSaveConfig(false));

  els.btnOpenPortableDir?.addEventListener("click", async () => {
    if (!invoke) return;
    try {
      await invoke("open_portable_dir");
    } catch (err) {
      showToast(t("toast.portableOpenErr", { err }), "error");
    }
  });

  els.btnResetConfig?.addEventListener("click", async () => {
    if (!invoke) return;
    const ok = await window.RustPixUI?.confirm({
      title: t("dlg.resetCfgTitle"),
      message: t("dlg.resetCfgMsg"),
      tone: "danger",
      confirmText: t("dlg.resetCfgBtn"),
    });
    if (!ok) return;
    try {
      const resp = await invoke("reset_config");
      if (resp?.default_output_dir) appState.defaultOutputDir = resp.default_output_dir;
      if (resp?.config) applyConfigToUi(resp.config);
      if (resp?.config_path && els.configPath) els.configPath.textContent = resp.config_path;
      await Promise.all([
        refreshWatchStatus(syncAutomationAndTransformDots),
        refreshApiStatus(syncAutomationAndTransformDots),
      ]);
      showToast(t("toast.cfgReset"), "success");
    } catch (err) {
      showToast(t("toast.cfgResetErr", { err }), "error");
    }
  });

  window.addEventListener("keydown", (e) => {
    if (window.RustPixUI?.isDialogOpen?.()) return;
    if (els.presetModal && !els.presetModal.classList.contains("hidden") && e.key === "Escape") {
      presetControllers?.closePresetModal?.();
      return;
    }
    if (els.exifModal && !els.exifModal.classList.contains("hidden") && e.key === "Escape") {
      closeExifModal();
      return;
    }
    if (handleCompareKeyDown(e)) return;

    const activeEl = document.activeElement;
    const isEditingField =
      activeEl &&
      (activeEl.tagName === "INPUT" ||
        activeEl.tagName === "TEXTAREA" ||
        activeEl.isContentEditable);

    if (!isEditingField && (e.ctrlKey || e.metaKey)) {
      const k = e.key.toLowerCase();
      if (k === "v") {
        e.preventDefault();
        handleClipboardPaste();
      } else if (k === "o" && e.shiftKey) {
        e.preventDefault();
        pickFolderDialog();
      } else if (k === "o") {
        e.preventDefault();
        pickImagesDialog();
      }
    }
  });
}

async function initApp() {
  window.RustPixUI?.enhanceSelects?.();
  setActiveView("optimize");
  // Explorer's right-click menu exists only on Windows.
  if (window.RustPixI18n?.isMac) els.contextMenuCard?.classList.add("hidden");

  onLocaleChange(() => {
    presetControllers?.refreshPresetsUi();
    populateAutomationPresetSelects();
    renderWatchOutputDirLabel();
    refreshFaviconDirLabel();
    refreshSocialDirLabel();
    refreshToolsTabDesc();
    refreshSvgCleanUi();
    refreshDocCropUi();
    refreshAiModelsStatus();
    renderApiTokenUi();
    updateInspectorBadges();
    renderResultsTable(updateSamplePreviewBanner);
    if (appState.samplePreviewCache && els.samplePreviewStats) {
      const pct = Number(appState.samplePreviewCache.saved_percent || 0);
      els.samplePreviewStats.textContent = appState.samplePreviewCache.kept_original
        ? t("sample.keptOriginal")
        : t("sample.stats", {
            orig: formatBytes(appState.samplePreviewCache.original_size),
            newSize: formatBytes(appState.samplePreviewCache.new_size),
            pct: pct.toFixed(1),
            fmt: appState.samplePreviewCache.output_format,
            q: appState.samplePreviewCache.used_quality,
          });
    }
    if (invoke) {
      refreshWatchStatus(syncAutomationAndTransformDots);
      refreshApiStatus(syncAutomationAndTransformDots);
    } else {
      if (els.headerWatchText) els.headerWatchText.textContent = t("auto.watch.pillOff");
      if (els.watchStatusBadge) els.watchStatusBadge.textContent = t("auto.watch.waiting");
      if (els.headerApiText) els.headerApiText.textContent = t("auto.api.pillOff");
      if (els.apiStatusBadge) els.apiStatusBadge.textContent = t("auto.api.off");
    }
  });

  bindThemeLangEvents((clearPreset) => scheduleSaveConfig(Boolean(clearPreset)));
  bindWatermarkEvents({
    scheduleSave: () => scheduleSaveConfig(true),
    onConfigChanged: () => scheduleSaveConfig(true),
    onPickLogo: async () => {
      if (!invoke) return;
      try {
        const path = await invoke("pick_watermark_image", { title: t("picker.logoTitle") });
        if (path) {
          appState.currentConfig.watermark.image_path = path;
          updateWatermarkUi();
          scheduleSaveConfig(true);
        }
      } catch (err) {
        console.error("pick_watermark_image error:", err);
      }
    },
  });

  bindExifModalEvents();
  bindToolsEvents({ openExifModal });
  bindSvgCleanEvents();
  bindDocCropEvents();
  bindCompareModalEvents({
    readOptionsFromUi,
    scheduleSaveConfig,
    scheduleSamplePreview: () => scheduleSamplePreviewRefresh(readOptionsFromUi),
  });

  let autoControllers = null;
  presetControllers = bindPresetEvents({
    readOptionsFromUi,
    applyConfigToUi,
    scheduleSaveConfig,
    setActiveView,
    onPresetsChanged: ({ clearedWatch, clearedApi } = {}) => {
      populateAutomationPresetSelects();
      if (clearedWatch && els.watchEnabled?.checked) autoControllers?.syncWatchFolder?.();
      if (clearedApi && els.apiEnabled?.checked) autoControllers?.syncHttpApi?.();
    },
  });

  autoControllers = bindAutomationEvents({
    readOptionsFromUi,
    scheduleSaveConfig,
    describeOutputDestination,
    formatPresetSummary: describeCompressionSummary,
    setActiveView,
    onSyncDots: syncAutomationAndTransformDots,
    onBindingsChanged: () => presetControllers?.refreshPresetsUi(),
  });

  bindResultsTableEvents({
    onOpenCompare: (res) => openCompareModal(res, readOptionsFromUi),
    onOpenExif: openExifModal,
    onSelectQueuedPreview: (path, refreshNow) => {
      appState.samplePreviewPath = path;
      if (!path) clearSamplePreview();
      else if (refreshNow) refreshSamplePreview(path, readOptionsFromUi);
      else refreshSamplePreview(path, readOptionsFromUi);
    },
    onQueuedCountChange: updateSamplePreviewBanner,
    onRetryFailed: retryFailedItems,
    onReoptimize: reoptimizeCurrentList,
    onResetPreview: clearSamplePreview,
  });

  bindWorkspaceAndSettingsEvents();
  await setupTauriListeners();
  await loadConfig();

  if (invoke) {
    try {
      const startupPaths = await invoke("take_startup_paths");
      if (Array.isArray(startupPaths) && startupPaths.length > 0) {
        await enqueueInputPaths(startupPaths);
      }
    } catch (err) {
      console.error("take_startup_paths error:", err);
    }
  }
}

if (document.readyState === "loading") {
  document.addEventListener("DOMContentLoaded", initApp);
} else {
  initApp();
}
