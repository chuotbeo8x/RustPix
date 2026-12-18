import {
  els,
  appState,
  t,
  formatBytes,
  showToast,
  updateSliderFill,
  setCompressionMode,
  invoke,
  syncOverlayStateToBackend,
} from "./state.js";

let releaseCompareTrap = null;

export function updateSamplePreviewBanner(queuedCount) {
  if (els.btnStartBatch) {
    els.btnStartBatch.classList.toggle("hidden", queuedCount === 0);
    els.btnStartBatch.textContent = t("sample.startCount", { count: queuedCount });
    els.btnStartBatch.disabled = appState.isProcessing || queuedCount === 0;
  }
  if (!els.samplePreviewCard) return;
  if (queuedCount === 0) {
    els.samplePreviewCard.classList.add("hidden");
    return;
  }
  els.samplePreviewCard.classList.remove("hidden");
  if (els.samplePreviewPill) {
    els.samplePreviewPill.className = "badge badge-info";
    els.samplePreviewPill.textContent = t("sample.pillRam");
  }
}

export function clearSamplePreview() {
  appState.samplePreviewPath = null;
  appState.samplePreviewCache = null;
  clearTimeout(appState.samplePreviewTimer);
  els.samplePreviewCard?.classList.add("hidden");
}

export function scheduleSamplePreviewRefresh(readOptionsFromUi) {
  if (!invoke || appState.isProcessing) return;
  const hasQueued = appState.resultItems.some((x) => x.res.status === "queued" && x.res.input_path);
  if (!hasQueued) return;
  clearTimeout(appState.samplePreviewTimer);
  appState.samplePreviewTimer = setTimeout(() => {
    refreshSamplePreview(appState.samplePreviewPath, readOptionsFromUi);
  }, 260);
}

export async function refreshSamplePreview(pathOverride = null, readOptionsFromUi) {
  if (!invoke) return;
  const queuedItem = pathOverride
    ? appState.resultItems.find((x) => x.res.input_path === pathOverride)
    : appState.resultItems.find((x) => x.res.status === "queued" && x.res.input_path);
  const fallbackItem =
    queuedItem || appState.resultItems.find((x) => x.res.status === "queued" && x.res.input_path);
  if (!fallbackItem) {
    clearSamplePreview();
    return;
  }

  const targetPath = fallbackItem.res.input_path;
  appState.samplePreviewPath = targetPath;
  const seq = ++appState.samplePreviewSeq;

  els.samplePreviewCard?.classList.remove("hidden");
  if (els.samplePreviewName) {
    els.samplePreviewName.textContent = fallbackItem.res.file_name;
    els.samplePreviewName.title = targetPath;
  }
  if (els.samplePreviewStats) {
    els.samplePreviewStats.textContent = t("sample.loadingFile", {
      name: fallbackItem.res.file_name,
    });
  }

  try {
    const live = await invoke("preview_live_comparison", {
      inputPath: targetPath,
      options: readOptionsFromUi(),
      includeFullImages: false,
    });
    if (seq !== appState.samplePreviewSeq || appState.samplePreviewPath !== targetPath) return;

    appState.samplePreviewCache = {
      ...live,
      input_path: targetPath,
      has_full_images: false,
    };
    if (els.samplePreviewThumb) {
      els.samplePreviewThumb.src = live.thumb_data_url || live.after_data_url || live.before_data_url || "";
    }
    const pct = Number(live.saved_percent || 0);
    const statusTxt = live.kept_original
      ? t("sample.keptOriginal")
      : t("sample.stats", {
          orig: formatBytes(live.original_size),
          newSize: formatBytes(live.new_size),
          pct: pct.toFixed(1),
          fmt: live.output_format,
          q: live.used_quality,
        });
    if (els.samplePreviewStats) els.samplePreviewStats.textContent = statusTxt;
  } catch (err) {
    if (seq !== appState.samplePreviewSeq || appState.samplePreviewPath !== targetPath) return;
    if (els.samplePreviewStats) els.samplePreviewStats.textContent = t("sample.error", { err });
  }
}

export function updateCompareTransform() {
  const { cmpState } = appState;
  if (!els.cmpCanvas || !els.cmpStage || !els.cmpDivider) return;

  els.cmpCanvas.style.transform = `translate(${cmpState.panX}px, ${cmpState.panY}px) scale(${cmpState.zoom})`;
  if (els.cmpZoomLabel) els.cmpZoomLabel.textContent = `${Math.round(cmpState.zoom * 100)}%`;

  const stageRect = els.cmpStage.getBoundingClientRect();
  if (stageRect.width <= 0) return;

  const splitX = stageRect.left + cmpState.splitScreenRatio * stageRect.width;
  els.cmpDivider.style.left = `${cmpState.splitScreenRatio * 100}%`;

  const canvasRect = els.cmpCanvas.getBoundingClientRect();
  let imageSplitPct = 50;
  if (canvasRect.width > 0) {
    imageSplitPct = ((splitX - canvasRect.left) / canvasRect.width) * 100;
    imageSplitPct = Math.min(100, Math.max(0, imageSplitPct));
  }
  els.cmpCanvas.style.setProperty("--split", `${imageSplitPct}%`);
}

export function setCompareZoom(newZoom, resetPan = false) {
  const { cmpState } = appState;
  cmpState.zoom = Math.min(8, Math.max(0.15, newZoom));
  if (resetPan) {
    cmpState.panX = 0;
    cmpState.panY = 0;
  }
  updateCompareTransform();
}

export function computeFitZoom() {
  const { cmpState } = appState;
  if (!els.cmpStage) return 1;
  const rect = els.cmpStage.getBoundingClientRect();
  if (rect.width <= 0 || rect.height <= 0) return 1;
  const pad = 48;
  const zx = (rect.width - pad) / cmpState.naturalW;
  const zy = (rect.height - pad) / cmpState.naturalH;
  return Math.min(1, zx, zy);
}

function applyCompareCanvasSize(bw, bh, aw, ah) {
  const { cmpState } = appState;
  const safeBw = bw || aw || 800;
  const safeBh = bh || ah || 600;
  const safeAw = aw || safeBw;
  const safeAh = ah || safeBh;
  const aspectMismatch =
    Math.abs(safeBw / Math.max(1, safeBh) - safeAw / Math.max(1, safeAh)) > 0.015;

  cmpState.aspectMismatch = aspectMismatch;
  cmpState.naturalW = aspectMismatch ? Math.max(safeBw, safeAw) : safeAw;
  cmpState.naturalH = aspectMismatch ? Math.max(safeBh, safeAh) : safeAh;

  if (els.cmpCanvas) {
    els.cmpCanvas.style.width = `${cmpState.naturalW}px`;
    els.cmpCanvas.style.height = `${cmpState.naturalH}px`;
  }
}

export function closeCompareModal() {
  const { cmpState } = appState;
  cmpState.open = false;
  cmpState.currentRes = null;
  cmpState.draggingSplit = false;
  cmpState.panning = false;
  cmpState.livePreviewSeq += 1;
  clearTimeout(cmpState.livePreviewTimer);

  if (releaseCompareTrap) {
    const rel = releaseCompareTrap;
    releaseCompareTrap = null;
    rel();
  }

  els.compareModal?.classList.add("hidden");
  syncOverlayStateToBackend();
  if (els.cmpAfterImg) els.cmpAfterImg.src = "";
  if (els.cmpBeforeImg) els.cmpBeforeImg.src = "";
}

export async function openCompareModal(res, readOptionsFromUi) {
  if (!invoke || !els.compareModal) return;
  const { cmpState, currentConfig } = appState;
  cmpState.open = true;
  cmpState.currentRes = res;
  cmpState.splitScreenRatio = 0.5;
  cmpState.panX = 0;
  cmpState.panY = 0;
  const seq = ++cmpState.livePreviewSeq;

  const fmt =
    (currentConfig.output_format || "original") === "auto"
      ? "original"
      : currentConfig.output_format || "original";
  if (els.cmpLiveFormat) {
    els.cmpLiveFormat.value = fmt;
    window.RustPixUI?.syncSelect?.(els.cmpLiveFormat);
  }
  const initQ = res.used_quality > 0 ? res.used_quality : (currentConfig.quality ?? 80);
  if (els.cmpLiveQuality) {
    els.cmpLiveQuality.value = String(initQ);
    updateSliderFill(els.cmpLiveQuality);
  }
  if (els.cmpLiveQval) els.cmpLiveQval.textContent = `${initQ}%`;
  if (els.cmpLiveKb) {
    els.cmpLiveKb.value = currentConfig.target_size_kb ? String(currentConfig.target_size_kb) : "";
  }
  if (els.cmpLiveResult) {
    els.cmpLiveResult.textContent = `${formatBytes(res.new_size)} (${res.saved_percent.toFixed(1)}%)`;
  }

  els.compareModal.classList.remove("hidden");
  syncOverlayStateToBackend();
  if (els.cmpLoading) {
    els.cmpLoading.classList.remove("hidden");
    els.cmpLoading.textContent = t("cmp.loading");
  }
  els.cmpCanvas?.classList.add("hidden");
  els.cmpDivider?.classList.add("hidden");

  if (releaseCompareTrap) releaseCompareTrap();
  const compareDialog = els.compareModal.querySelector(".compare-dialog") || els.compareModal;
  releaseCompareTrap = window.RustPixUI?.trapFocus?.(compareDialog, closeCompareModal) || null;

  if (els.cmpTitle) els.cmpTitle.textContent = res.file_name;
  if (res.status === "queued") {
    if (els.cmpMeta) {
      els.cmpMeta.textContent = `${formatBytes(res.original_size)} • ${t("cmp.liveTempRam")}`;
    }
    if (els.cmpLiveResult) els.cmpLiveResult.textContent = t("cmp.liveCalculating");
  } else if (els.cmpMeta) {
    const dssimTxt =
      typeof res.measured_dssim === "number" ? ` • DSSIM ${res.measured_dssim.toFixed(4)}` : "";
    els.cmpMeta.textContent = `${formatBytes(res.original_size)} → ${formatBytes(res.new_size)} (${res.saved_percent.toFixed(1)}%)${dssimTxt}`;
  }

  try {
    let preview;
    if (res.status === "queued") {
      if (
        appState.samplePreviewCache &&
        appState.samplePreviewCache.input_path === res.input_path &&
        appState.samplePreviewCache.has_full_images &&
        appState.samplePreviewCache.before_data_url &&
        appState.samplePreviewCache.after_data_url
      ) {
        preview = appState.samplePreviewCache;
      } else {
        preview = await invoke("preview_live_comparison", {
          inputPath: res.input_path,
          options: readOptionsFromUi(),
          includeFullImages: true,
        });
        appState.samplePreviewCache = {
          ...preview,
          input_path: res.input_path,
          has_full_images: true,
        };
      }
      if (seq !== cmpState.livePreviewSeq || !cmpState.open) return;

      const dssimTxt =
        typeof preview.measured_dssim === "number"
          ? ` • DSSIM ${preview.measured_dssim.toFixed(4)}`
          : "";
      if (els.cmpMeta) {
        els.cmpMeta.textContent = `${formatBytes(preview.original_size)} → ${formatBytes(preview.new_size)} (${preview.saved_percent.toFixed(1)}%)${dssimTxt} [${t("cmp.tempTag")}]`;
      }
      if (els.cmpLiveResult) {
        els.cmpLiveResult.textContent = `${preview.output_format} Q${preview.used_quality} → ${formatBytes(preview.new_size)} (${preview.saved_percent.toFixed(1)}%)`;
      }
      if (preview.used_quality > 0 && els.cmpLiveQuality) {
        els.cmpLiveQuality.value = String(preview.used_quality);
        if (els.cmpLiveQval) els.cmpLiveQval.textContent = `${preview.used_quality}%`;
        updateSliderFill(els.cmpLiveQuality);
      }
    } else {
      preview = await invoke("get_comparison_preview", {
        inputPath: res.input_path,
        outputPath: res.output_path,
      });
    }

    if (seq !== cmpState.livePreviewSeq || !cmpState.open) return;

    applyCompareCanvasSize(
      preview.before_width,
      preview.before_height,
      preview.after_width,
      preview.after_height,
    );

    if (els.cmpAfterImg) els.cmpAfterImg.src = preview.after_data_url;
    if (els.cmpBeforeImg) els.cmpBeforeImg.src = preview.before_data_url;

    els.cmpLoading?.classList.add("hidden");
    els.cmpCanvas?.classList.remove("hidden");
    els.cmpDivider?.classList.remove("hidden");

    cmpState.fitZoom = computeFitZoom();
    setCompareZoom(cmpState.fitZoom, true);
  } catch (err) {
    if (seq !== cmpState.livePreviewSeq || !cmpState.open) return;
    if (els.cmpLoading) els.cmpLoading.textContent = t("cmp.loadErr", { err });
  }
}

export function bindCompareModalEvents({
  readOptionsFromUi,
  scheduleSaveConfig,
  scheduleSamplePreview,
}) {
  const { cmpState } = appState;

  function scheduleLivePreview() {
    if (!invoke || !cmpState.open || !cmpState.currentRes?.input_path) return;
    clearTimeout(cmpState.livePreviewTimer);
    if (els.cmpLiveResult) els.cmpLiveResult.textContent = t("cmp.liveCalculating");
    const seq = ++cmpState.livePreviewSeq;

    cmpState.livePreviewTimer = setTimeout(async () => {
      try {
        const opts = readOptionsFromUi();
        opts.output_format = els.cmpLiveFormat?.value || "original";
        opts.quality = Math.min(100, Math.max(1, parseInt(els.cmpLiveQuality?.value, 10) || 80));
        const kbVal = parseInt(els.cmpLiveKb?.value.trim() || "", 10);
        opts.target_size_kb = Number.isFinite(kbVal) && kbVal > 0 ? kbVal : null;
        opts.dssim_enabled = false;

        const live = await invoke("preview_live_optimize", {
          inputPath: cmpState.currentRes.input_path,
          options: opts,
        });
        if (seq !== cmpState.livePreviewSeq || !cmpState.open) return;
        if (els.cmpAfterImg) els.cmpAfterImg.src = live.after_data_url;
        if (els.cmpLiveResult) {
          els.cmpLiveResult.textContent = `${live.output_format} Q${live.used_quality} → ${formatBytes(live.new_size)} (${live.saved_percent.toFixed(1)}%)`;
        }
        if (els.cmpMeta) {
          els.cmpMeta.textContent = `${formatBytes(live.original_size)} → ${formatBytes(live.new_size)} (${live.saved_percent.toFixed(1)}%) [Live]`;
        }
      } catch (err) {
        if (seq !== cmpState.livePreviewSeq || !cmpState.open) return;
        if (els.cmpLiveResult) els.cmpLiveResult.textContent = t("cmp.liveErr", { err });
      }
    }, 180);
  }

  els.cmpLiveFormat?.addEventListener("change", scheduleLivePreview);
  els.cmpLiveQuality?.addEventListener("input", () => {
    if (els.cmpLiveQval) els.cmpLiveQval.textContent = `${els.cmpLiveQuality.value}%`;
    updateSliderFill(els.cmpLiveQuality);
    scheduleLivePreview();
  });
  els.cmpLiveKb?.addEventListener("input", scheduleLivePreview);

  els.cmpLiveApply?.addEventListener("click", () => {
    if (els.outputFormat && els.cmpLiveFormat) {
      els.outputFormat.value = els.cmpLiveFormat.value || "original";
    }
    if (els.qualitySlider && els.cmpLiveQuality) {
      els.qualitySlider.value = els.cmpLiveQuality.value;
      updateSliderFill(els.qualitySlider);
    }
    if (els.qualityValue && els.cmpLiveQuality) {
      els.qualityValue.textContent = `${els.cmpLiveQuality.value}%`;
    }
    const kbVal = parseInt(els.cmpLiveKb?.value.trim() || "", 10);
    if (Number.isFinite(kbVal) && kbVal > 0) {
      if (els.targetSizeKb) els.targetSizeKb.value = String(kbVal);
      setCompressionMode("target-kb");
    } else {
      if (els.targetSizeKb) els.targetSizeKb.value = "";
      setCompressionMode("manual");
    }
    window.RustPixUI?.syncAllSelects?.();
    scheduleSaveConfig?.(true);
    scheduleSamplePreview?.();
    closeCompareModal();

    const hasQueued = appState.resultItems.some((x) => x.res.status === "queued");
    showToast(hasQueued ? t("toast.liveAppliedQueued") : t("toast.liveApplied"), "success");
  });

  els.cmpBack?.addEventListener("click", closeCompareModal);
  els.cmpClose?.addEventListener("click", closeCompareModal);

  let backdropPointerDown = false;
  els.compareModal?.addEventListener("pointerdown", (e) => {
    backdropPointerDown = e.target === els.compareModal;
  });
  els.compareModal?.addEventListener("click", (e) => {
    if (backdropPointerDown && e.target === els.compareModal) {
      closeCompareModal();
    }
    backdropPointerDown = false;
  });
  els.cmpZoomIn?.addEventListener("click", () => setCompareZoom(cmpState.zoom * 1.25));
  els.cmpZoomOut?.addEventListener("click", () => setCompareZoom(cmpState.zoom / 1.25));

  document.querySelectorAll(".cmp-preset").forEach((btn) => {
    btn.addEventListener("click", () => {
      const val = btn.dataset.zoom;
      if (val === "fit") {
        cmpState.fitZoom = computeFitZoom();
        setCompareZoom(cmpState.fitZoom, true);
      } else {
        setCompareZoom(parseFloat(val) || 1, true);
      }
    });
  });

  els.cmpBgSwitcher?.querySelectorAll(".cmp-bg-btn").forEach((btn) => {
    btn.addEventListener("click", () => {
      const bg = btn.dataset.bg;
      els.cmpBgSwitcher.querySelectorAll(".cmp-bg-btn").forEach((b) => {
        b.classList.toggle("active", b === btn);
      });
      els.cmpStage?.classList.remove("stage-checker", "stage-dark", "stage-light");
      els.cmpStage?.classList.add(
        bg === "dark" ? "stage-dark" : bg === "light" ? "stage-light" : "stage-checker",
      );
    });
  });

  els.cmpDivider?.addEventListener("pointerdown", (e) => {
    e.stopPropagation();
    cmpState.draggingSplit = true;
    els.cmpDivider.setPointerCapture(e.pointerId);
  });

  els.cmpStage?.addEventListener("pointerdown", (e) => {
    if (!cmpState.open || e.target === els.cmpDivider || e.target === els.cmpHandle) return;
    cmpState.panning = true;
    cmpState.panStartX = e.clientX;
    cmpState.panStartY = e.clientY;
    cmpState.panOriginX = cmpState.panX;
    cmpState.panOriginY = cmpState.panY;
    els.cmpStage.setPointerCapture(e.pointerId);
  });

  window.addEventListener("pointermove", (e) => {
    if (!cmpState.open) return;
    if (cmpState.draggingSplit && els.cmpStage) {
      const rect = els.cmpStage.getBoundingClientRect();
      if (rect.width > 0) {
        cmpState.splitScreenRatio = Math.min(1, Math.max(0, (e.clientX - rect.left) / rect.width));
        updateCompareTransform();
      }
    } else if (cmpState.panning) {
      cmpState.panX = cmpState.panOriginX + (e.clientX - cmpState.panStartX);
      cmpState.panY = cmpState.panOriginY + (e.clientY - cmpState.panStartY);
      updateCompareTransform();
    }
  });

  window.addEventListener("pointerup", () => {
    cmpState.draggingSplit = false;
    cmpState.panning = false;
  });

  els.cmpStage?.addEventListener(
    "wheel",
    (e) => {
      if (!cmpState.open) return;
      e.preventDefault();
      const factor = e.deltaY < 0 ? 1.15 : 1 / 1.15;
      setCompareZoom(cmpState.zoom * factor);
    },
    { passive: false },
  );

  window.addEventListener("resize", () => {
    if (cmpState.open) updateCompareTransform();
  });
}

export function handleCompareKeyDown(e) {
  if (!appState.cmpState.open) return false;
  if (e.key === "Escape") {
    closeCompareModal();
    return true;
  }
  if (e.key === "+" || e.key === "=") {
    setCompareZoom(appState.cmpState.zoom * 1.25);
    return true;
  }
  if (e.key === "-") {
    setCompareZoom(appState.cmpState.zoom / 1.25);
    return true;
  }
  if (e.key === "0") {
    appState.cmpState.fitZoom = computeFitZoom();
    setCompareZoom(appState.cmpState.fitZoom, true);
    return true;
  }
  return false;
}
