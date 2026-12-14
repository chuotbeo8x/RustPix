(() => {
  const tauri = window.__TAURI__;
  const invoke = tauri?.core?.invoke;
  const listen = tauri?.event?.listen;
  const getCurrentWebview = tauri?.webview?.getCurrentWebview;

  const DEFAULT_PRESETS = [
    {
      id: "web-blog",
      name: "Web Blog",
      description: "WebP + DSSIM 0.006 + srcset 480/768/1200 + tối đa 1600px",
      builtin: true,
      settings: {
        output_format: "webp",
        quality: 80,
        max_width: 1600,
        overwrite_original: false,
        png_preset: 2,
        normalize_srgb: true,
        dssim_enabled: true,
        dssim_target: 0.006,
        srcset_enabled: true,
        srcset_widths: [480, 768, 1200],
        watermark: { enabled: false, mode: "text", text: "© RustPix", image_path: null, position: "bottom-right", opacity: 45, scale_percent: 18, margin_px: 24 },
      },
    },
    {
      id: "email",
      name: "Email",
      description: "JPEG MozJPEG 72% + tối đa 1200px, dung lượng siêu nhẹ để gửi mail",
      builtin: true,
      settings: {
        output_format: "jpeg",
        quality: 72,
        max_width: 1200,
        overwrite_original: false,
        png_preset: 2,
        normalize_srgb: true,
        dssim_enabled: false,
        dssim_target: 0.006,
        srcset_enabled: false,
        srcset_widths: [480, 768, 1200],
        watermark: { enabled: false, mode: "text", text: "© RustPix", image_path: null, position: "bottom-right", opacity: 45, scale_percent: 18, margin_px: 24 },
      },
    },
    {
      id: "archive",
      name: "Lưu trữ",
      description: "Giữ định dạng & kích thước gốc, DSSIM 0.002 bảo toàn tối đa chi tiết",
      builtin: true,
      settings: {
        output_format: "original",
        quality: 92,
        max_width: null,
        overwrite_original: false,
        png_preset: 4,
        normalize_srgb: true,
        dssim_enabled: true,
        dssim_target: 0.002,
        srcset_enabled: false,
        srcset_widths: [480, 768, 1200],
        watermark: { enabled: false, mode: "text", text: "© RustPix", image_path: null, position: "bottom-right", opacity: 45, scale_percent: 18, margin_px: 24 },
      },
    },
  ];

  const els = {
    configPath: document.getElementById("config-path"),
    headerWatchDot: document.getElementById("header-watch-dot"),
    headerWatchText: document.getElementById("header-watch-text"),
    headerApiDot: document.getElementById("header-api-dot"),
    headerApiText: document.getElementById("header-api-text"),
    btnOpenPresets: document.getElementById("btn-open-presets"),
    activePresetBadge: document.getElementById("active-preset-badge"),
    outputFormat: document.getElementById("output-format"),
    qualitySlider: document.getElementById("quality-slider"),
    qualityValue: document.getElementById("quality-value"),
    qualityDssimHint: document.getElementById("quality-dssim-hint"),
    maxWidth: document.getElementById("max-width"),
    overwriteOriginal: document.getElementById("overwrite-original"),
    normalizeSrgb: document.getElementById("normalize-srgb"),
    preserveCopyright: document.getElementById("preserve-copyright"),
    minimizeToTray: document.getElementById("minimize-to-tray"),
    dssimEnabled: document.getElementById("dssim-enabled"),
    dssimTarget: document.getElementById("dssim-target"),
    srcsetEnabled: document.getElementById("srcset-enabled"),
    srcsetWidths: document.getElementById("srcset-widths"),
    watermarkEnabled: document.getElementById("watermark-enabled"),
    watermarkPanel: document.getElementById("watermark-panel"),
    wmMode: document.getElementById("wm-mode"),
    wmTextWrap: document.getElementById("wm-text-wrap"),
    wmText: document.getElementById("wm-text"),
    wmImageWrap: document.getElementById("wm-image-wrap"),
    btnPickWm: document.getElementById("btn-pick-wm"),
    wmImageLabel: document.getElementById("wm-image-label"),
    wmPosition: document.getElementById("wm-position"),
    wmOpacity: document.getElementById("wm-opacity"),
    wmOpacityVal: document.getElementById("wm-opacity-val"),
    wmScale: document.getElementById("wm-scale"),
    wmScaleVal: document.getElementById("wm-scale-val"),
    watchEnabled: document.getElementById("watch-enabled"),
    btnPickWatch: document.getElementById("btn-pick-watch"),
    watchFolderPath: document.getElementById("watch-folder-path"),
    watchRecursive: document.getElementById("watch-recursive"),
    watchStatusBadge: document.getElementById("watch-status-badge"),
    apiEnabled: document.getElementById("api-enabled"),
    apiPort: document.getElementById("api-port"),
    apiUrlDisplay: document.getElementById("api-url-display"),
    btnCopyApiUrl: document.getElementById("btn-copy-api-url"),
    apiStatusBadge: document.getElementById("api-status-badge"),
    dropZone: document.getElementById("drop-zone"),
    btnPasteClipboard: document.getElementById("btn-paste-clipboard"),
    btnPickFiles: document.getElementById("btn-pick-files"),
    btnPickFolder: document.getElementById("btn-pick-folder"),
    btnClear: document.getElementById("btn-clear"),
    progressPanel: document.getElementById("progress-panel"),
    progressLabel: document.getElementById("progress-label"),
    progressCount: document.getElementById("progress-count"),
    progressBar: document.getElementById("progress-bar"),
    btnCancelBatch: document.getElementById("btn-cancel-batch"),
    resultsBody: document.getElementById("results-body"),
    emptyRow: document.getElementById("empty-row"),
    summaryBadge: document.getElementById("summary-badge"),
    summaryFooter: document.getElementById("summary-footer"),
    footerStats: document.getElementById("footer-stats"),
    footerSaved: document.getElementById("footer-saved"),
    // Presets Drawer
    presetBackdrop: document.getElementById("preset-backdrop"),
    presetDrawer: document.getElementById("preset-drawer"),
    btnClosePresets: document.getElementById("btn-close-presets"),
    presetList: document.getElementById("preset-list"),
    newPresetName: document.getElementById("new-preset-name"),
    newPresetDesc: document.getElementById("new-preset-desc"),
    btnSavePreset: document.getElementById("btn-save-preset"),
    // Comparison Modal
    compareModal: document.getElementById("compare-modal"),
    cmpTitle: document.getElementById("cmp-title"),
    cmpMeta: document.getElementById("cmp-meta"),
    cmpZoomOut: document.getElementById("cmp-zoom-out"),
    cmpZoomIn: document.getElementById("cmp-zoom-in"),
    cmpZoomLabel: document.getElementById("cmp-zoom-label"),
    cmpClose: document.getElementById("cmp-close"),
    cmpStage: document.getElementById("cmp-stage"),
    cmpLoading: document.getElementById("cmp-loading"),
    cmpCanvas: document.getElementById("cmp-canvas"),
    cmpBeforeImg: document.getElementById("cmp-before-img"),
    cmpAfterImg: document.getElementById("cmp-after-img"),
    cmpDivider: document.getElementById("cmp-divider"),
    cmpHandle: document.getElementById("cmp-handle"),
    toastContainer: document.getElementById("toast-container"),
  };

  let isProcessing = false;
  let saveTimer = null;
  let presetDrawerOpen = false;
  let currentConfig = {
    output_format: "original",
    quality: 80,
    max_width: null,
    overwrite_original: false,
    png_preset: 2,
    normalize_srgb: true,
    preserve_copyright: false,
    dssim_enabled: false,
    dssim_target: 0.006,
    srcset_enabled: false,
    srcset_widths: [480, 768, 1200],
    watermark: {
      enabled: false,
      mode: "text",
      text: "© RustPix",
      image_path: null,
      position: "bottom-right",
      opacity: 45,
      scale_percent: 18,
      margin_px: 24,
    },
    watch_folder: {
      enabled: false,
      folder_path: null,
      recursive: true,
    },
    active_preset_id: null,
    presets: structuredClone(DEFAULT_PRESETS),
    http_api: {
      enabled: false,
      host: "127.0.0.1",
      port: 3845,
    },
    minimize_to_tray: true,
  };

  let batchTotals = { count: 0, original: 0, compressed: 0 };

  const cmpState = {
    open: false,
    zoom: 1,
    fitZoom: 1,
    panX: 0,
    panY: 0,
    splitScreenRatio: 0.5,
    naturalW: 1,
    naturalH: 1,
    draggingSplit: false,
    panning: false,
    panStartX: 0,
    panStartY: 0,
    panOriginX: 0,
    panOriginY: 0,
  };

  function formatBytes(bytes) {
    if (!Number.isFinite(bytes) || bytes <= 0) return "0 B";
    const units = ["B", "KB", "MB", "GB"];
    const i = Math.min(Math.floor(Math.log(bytes) / Math.log(1024)), units.length - 1);
    const val = bytes / Math.pow(1024, i);
    return `${val >= 100 || i === 0 ? val.toFixed(0) : val.toFixed(2)} ${units[i]}`;
  }

  function escapeHtml(str) {
    return String(str ?? "")
      .replace(/&/g, "&amp;")
      .replace(/</g, "&lt;")
      .replace(/>/g, "&gt;")
      .replace(/"/g, "&quot;")
      .replace(/'/g, "&#39;");
  }

  function showToast(message, kind = "info") {
    const toast = document.createElement("div");
    const colorMap = {
      success: "border-emerald-500/40 bg-emerald-950/90 text-emerald-100",
      error: "border-rose-500/40 bg-rose-950/90 text-rose-100",
      info: "border-slate-700 bg-slate-900/95 text-slate-100",
    };
    toast.className = `toast-enter pointer-events-auto px-3.5 py-2.5 rounded-xl border shadow-xl text-xs backdrop-blur ${colorMap[kind] || colorMap.info}`;
    toast.textContent = message;
    els.toastContainer.appendChild(toast);
    setTimeout(() => {
      toast.style.opacity = "0";
      toast.style.transition = "opacity 0.2s ease";
      setTimeout(() => toast.remove(), 220);
    }, 3200);
  }

  function parseSrcsetWidths(raw) {
    const parsed = String(raw || "")
      .split(/[\s,;]+/)
      .map((s) => parseInt(s.trim(), 10))
      .filter((n) => Number.isFinite(n) && n > 0 && n <= 16384);
    const unique = Array.from(new Set(parsed)).sort((a, b) => a - b);
    return unique.length > 0 ? unique : [480, 768, 1200];
  }

  function syncConditionalUi() {
    const dssimOn = Boolean(els.dssimEnabled.checked);
    els.qualityDssimHint.classList.toggle("hidden", !dssimOn);
    els.dssimTarget.disabled = !dssimOn;
    els.dssimTarget.classList.toggle("opacity-50", !dssimOn);

    const srcsetOn = Boolean(els.srcsetEnabled.checked);
    els.srcsetWidths.disabled = !srcsetOn;
    els.srcsetWidths.classList.toggle("opacity-50", !srcsetOn);

    const wmOn = Boolean(els.watermarkEnabled.checked);
    els.watermarkPanel.classList.toggle("hidden", !wmOn);

    const isImgMode = els.wmMode.value === "image";
    els.wmTextWrap.classList.toggle("hidden", isImgMode);
    els.wmImageWrap.classList.toggle("hidden", !isImgMode);
  }

  function updateActivePresetBadge() {
    const active = (currentConfig.presets || []).find((p) => p.id === currentConfig.active_preset_id);
    if (active) {
      els.activePresetBadge.textContent = active.name;
      els.activePresetBadge.classList.remove("hidden");
    } else {
      els.activePresetBadge.classList.add("hidden");
    }
  }

  function readOptionsFromUi() {
    const rawMaxW = parseInt(els.maxWidth.value.trim(), 10);
    const rawDssim = parseFloat(els.dssimTarget.value);
    return {
      output_format: els.outputFormat.value || "original",
      quality: Math.min(100, Math.max(1, parseInt(els.qualitySlider.value, 10) || 80)),
      max_width: Number.isFinite(rawMaxW) && rawMaxW > 0 ? rawMaxW : null,
      overwrite_original: Boolean(els.overwriteOriginal.checked),
      png_preset: currentConfig.png_preset ?? 2,
      normalize_srgb: Boolean(els.normalizeSrgb.checked),
      preserve_copyright: Boolean(els.preserveCopyright.checked),
      dssim_enabled: Boolean(els.dssimEnabled.checked),
      dssim_target: Number.isFinite(rawDssim) ? Math.min(0.05, Math.max(0.0005, rawDssim)) : 0.006,
      srcset_enabled: Boolean(els.srcsetEnabled.checked),
      srcset_widths: parseSrcsetWidths(els.srcsetWidths.value),
      watermark: {
        enabled: Boolean(els.watermarkEnabled.checked),
        mode: els.wmMode.value === "image" ? "image" : "text",
        text: els.wmText.value || "© RustPix",
        image_path: currentConfig.watermark?.image_path || null,
        position: els.wmPosition.value || "bottom-right",
        opacity: Math.min(100, Math.max(1, parseInt(els.wmOpacity.value, 10) || 45)),
        scale_percent: Math.min(50, Math.max(5, parseInt(els.wmScale.value, 10) || 18)),
        margin_px: currentConfig.watermark?.margin_px ?? 24,
      },
      watch_folder: {
        enabled: Boolean(els.watchEnabled.checked),
        folder_path: currentConfig.watch_folder?.folder_path || null,
        recursive: Boolean(els.watchRecursive.checked),
      },
      active_preset_id: currentConfig.active_preset_id || null,
      presets: Array.isArray(currentConfig.presets) && currentConfig.presets.length > 0
        ? currentConfig.presets
        : structuredClone(DEFAULT_PRESETS),
      http_api: {
        enabled: Boolean(els.apiEnabled.checked),
        host: currentConfig.http_api?.host || "127.0.0.1",
        port: Math.min(65535, Math.max(1024, parseInt(els.apiPort.value, 10) || 3845)),
      },
      minimize_to_tray: Boolean(els.minimizeToTray.checked),
    };
  }

  function applyConfigToUi(cfg) {
    currentConfig = {
      ...currentConfig,
      ...cfg,
      watermark: { ...currentConfig.watermark, ...(cfg?.watermark || {}) },
      watch_folder: { ...currentConfig.watch_folder, ...(cfg?.watch_folder || {}) },
      http_api: { ...currentConfig.http_api, ...(cfg?.http_api || {}) },
      presets: Array.isArray(cfg?.presets) && cfg.presets.length > 0 ? cfg.presets : currentConfig.presets,
    };

    els.outputFormat.value = currentConfig.output_format || "original";
    const q = Math.min(100, Math.max(1, currentConfig.quality ?? 80));
    els.qualitySlider.value = String(q);
    els.qualityValue.textContent = `${q}%`;
    els.maxWidth.value = currentConfig.max_width ? String(currentConfig.max_width) : "";
    els.overwriteOriginal.checked = Boolean(currentConfig.overwrite_original);

    els.normalizeSrgb.checked = currentConfig.normalize_srgb !== false;
    els.preserveCopyright.checked = Boolean(currentConfig.preserve_copyright);
    els.minimizeToTray.checked = currentConfig.minimize_to_tray !== false;
    els.dssimEnabled.checked = Boolean(currentConfig.dssim_enabled);
    els.dssimTarget.value = String(currentConfig.dssim_target ?? 0.006);
    els.srcsetEnabled.checked = Boolean(currentConfig.srcset_enabled);
    els.srcsetWidths.value = (currentConfig.srcset_widths || [480, 768, 1200]).join(", ");

    const wm = currentConfig.watermark;
    els.watermarkEnabled.checked = Boolean(wm.enabled);
    els.wmMode.value = wm.mode || "text";
    els.wmText.value = wm.text ?? "© RustPix";
    els.wmPosition.value = wm.position || "bottom-right";
    els.wmOpacity.value = String(wm.opacity ?? 45);
    els.wmOpacityVal.textContent = `${wm.opacity ?? 45}%`;
    els.wmScale.value = String(wm.scale_percent ?? 18);
    els.wmScaleVal.textContent = `${wm.scale_percent ?? 18}%`;

    if (wm.image_path) {
      const name = wm.image_path.split(/[\\/]/).pop();
      els.wmImageLabel.textContent = name || wm.image_path;
      els.wmImageLabel.title = wm.image_path;
    } else {
      els.wmImageLabel.textContent = "Chưa chọn ảnh";
      els.wmImageLabel.title = "";
    }

    const wf = currentConfig.watch_folder;
    els.watchEnabled.checked = Boolean(wf.enabled);
    els.watchRecursive.checked = wf.recursive !== false;
    els.watchFolderPath.textContent = wf.folder_path || "Chưa chọn thư mục";
    els.watchFolderPath.title = wf.folder_path || "";

    const apiCfg = currentConfig.http_api;
    els.apiEnabled.checked = Boolean(apiCfg.enabled);
    els.apiPort.value = String(apiCfg.port ?? 3845);
    els.apiUrlDisplay.textContent = `http://${apiCfg.host || "127.0.0.1"}:${apiCfg.port ?? 3845}/optimize`;

    syncConditionalUi();
    updateActivePresetBadge();
    renderPresetList();
  }

  function scheduleSaveConfig(clearActivePreset = false) {
    if (clearActivePreset) {
      currentConfig.active_preset_id = null;
      updateActivePresetBadge();
      renderPresetList();
    }
    syncConditionalUi();
    if (!invoke) return;
    clearTimeout(saveTimer);
    saveTimer = setTimeout(async () => {
      try {
        const cfg = readOptionsFromUi();
        currentConfig = cfg;
        const path = await invoke("save_config", { config: cfg });
        if (path) els.configPath.textContent = path;
      } catch (err) {
        console.error("save_config error:", err);
      }
    }, 220);
  }

  function setBusyState(busy) {
    isProcessing = busy;
    els.btnPickFiles.disabled = busy;
    els.btnPickFolder.disabled = busy;
    els.btnPasteClipboard.disabled = busy;
  }

  function updateFooterTotals() {
    if (batchTotals.count === 0) {
      els.summaryFooter.classList.add("hidden");
      els.summaryBadge.classList.add("hidden");
      return;
    }

    const saved = batchTotals.original - batchTotals.compressed;
    const pct = batchTotals.original > 0 ? (saved / batchTotals.original) * 100 : 0;

    els.summaryFooter.classList.remove("hidden");
    els.summaryBadge.classList.remove("hidden");
    els.summaryBadge.textContent = `${batchTotals.count} ảnh`;
    els.footerStats.innerHTML = `
      <span>Tổng gốc: <strong class="text-slate-100">${formatBytes(batchTotals.original)}</strong></span>
      <span>Tổng mới: <strong class="text-slate-100">${formatBytes(batchTotals.compressed)}</strong></span>
    `;
    els.footerSaved.textContent = `Tiết kiệm ${formatBytes(Math.max(0, saved))} (${pct.toFixed(1)}%)`;
  }

  function buildMetaPills(res, sourceTag) {
    const pills = [];
    if (sourceTag === "clipboard") {
      pills.push(`<span class="px-1.5 py-0.5 rounded bg-amber-500/20 text-amber-300 text-[10px] font-medium">Clipboard</span>`);
    } else if (sourceTag === "watch") {
      pills.push(`<span class="px-1.5 py-0.5 rounded bg-emerald-500/20 text-emerald-300 text-[10px] font-medium">Watch</span>`);
    }
    if (res.content_type && res.content_type !== "unknown") {
      const map = {
        graphic: { label: "Graphic", cls: "bg-sky-500/15 text-sky-300" },
        photo: { label: "Photo", cls: "bg-slate-800 text-slate-300" },
        gif: { label: "GIF", cls: "bg-fuchsia-500/15 text-fuchsia-300" },
        svg: { label: "SVG", cls: "bg-lime-500/15 text-lime-300" },
      };
      const meta = map[res.content_type] || map.photo;
      pills.push(`<span class="px-1.5 py-0.5 rounded ${meta.cls} text-[10px]">${meta.label}</span>`);
    }
    if (res.used_quality > 0 && !res.kept_original) {
      pills.push(`<span class="px-1.5 py-0.5 rounded bg-slate-800 text-slate-300 text-[10px] tabular-nums">Q${res.used_quality}</span>`);
    }
    if (typeof res.measured_dssim === "number") {
      pills.push(`<span class="px-1.5 py-0.5 rounded bg-indigo-500/15 text-indigo-300 text-[10px] tabular-nums">DSSIM ${res.measured_dssim.toFixed(4)}</span>`);
    }
    if (res.exif_rotated) {
      pills.push(`<span class="px-1.5 py-0.5 rounded bg-teal-500/15 text-teal-300 text-[10px]">EXIF</span>`);
    }
    if (res.srgb_converted) {
      pills.push(`<span class="px-1.5 py-0.5 rounded bg-violet-500/15 text-violet-300 text-[10px]">sRGB</span>`);
    }
    if (res.resized) {
      pills.push(`<span class="px-1.5 py-0.5 rounded bg-blue-500/15 text-blue-300 text-[10px]">Resized</span>`);
    }
    if (res.watermark_applied) {
      pills.push(`<span class="px-1.5 py-0.5 rounded bg-emerald-500/15 text-emerald-300 text-[10px]">WM</span>`);
    }
    if (Array.isArray(res.srcset_variants) && res.srcset_variants.length > 0) {
      pills.push(`<span class="px-1.5 py-0.5 rounded bg-cyan-500/15 text-cyan-300 text-[10px] tabular-nums">srcset ×${res.srcset_variants.length}</span>`);
    }
    return pills.join("");
  }

  function appendResultRow(res, { prepend = false, sourceTag = null } = {}) {
    if (els.emptyRow && els.emptyRow.parentElement) {
      els.emptyRow.remove();
    }

    const tr = document.createElement("tr");
    const canCompare = res.status !== "error" && Boolean(res.output_path);
    tr.className = `hover:bg-slate-800/40 transition-colors ${canCompare ? "cursor-pointer" : ""}`;

    let badgeHtml = `<span class="px-1.5 py-0.5 rounded bg-slate-800 text-slate-300 text-[10px] font-medium">${escapeHtml(res.output_format)}</span>`;
    let savedHtml = "";

    if (res.status === "error") {
      badgeHtml = `<span class="px-1.5 py-0.5 rounded bg-rose-500/15 text-rose-300 border border-rose-500/30 text-[10px] font-medium">Lỗi</span>`;
      savedHtml = `<span class="text-rose-400 text-xs">${escapeHtml(res.error || "Thất bại")}</span>`;
    } else if (res.kept_original) {
      badgeHtml = `<span class="px-1.5 py-0.5 rounded bg-amber-500/15 text-amber-300 border border-amber-500/30 text-[10px] font-medium">Giữ nguyên</span>`;
      savedHtml = `<span class="text-amber-300 font-medium tabular-nums">0.0%</span>`;
    } else {
      const pct = Number(res.saved_percent || 0);
      const colorClass = pct > 0 ? "text-emerald-400" : "text-slate-300";
      savedHtml = `<span class="${colorClass} font-semibold tabular-nums">${pct.toFixed(1)}%</span>`;
    }

    const metaPills = res.status !== "error" ? buildMetaPills(res, sourceTag) : "";
    const copyImgBtn = canCompare
      ? `<button type="button" class="btn-copy-img px-2 py-1 rounded-lg bg-slate-800 hover:bg-amber-500 hover:text-slate-950 text-[11px] text-amber-200 font-medium transition-colors cursor-pointer" title="Copy ảnh kết quả vào Clipboard">Copy</button>`
      : "";
    const revealBtn = canCompare
      ? `<button type="button" class="btn-reveal px-2 py-1 rounded-lg bg-slate-800 hover:bg-slate-700 text-[11px] text-slate-300 font-medium transition-colors cursor-pointer" title="Mở thư mục chứa file">Mở</button>`
      : "";
    const compareBtn = canCompare
      ? `<button type="button" class="btn-compare px-2.5 py-1 rounded-lg bg-slate-800 hover:bg-emerald-500 hover:text-slate-950 text-xs text-slate-200 font-medium transition-colors cursor-pointer">So sánh</button>`
      : "";
    const copySrcsetBtn = res.srcset_attr
      ? `<button type="button" class="btn-copy-srcset px-2 py-1 rounded-lg bg-slate-800 hover:bg-cyan-500 hover:text-slate-950 text-[11px] text-cyan-300 font-medium transition-colors cursor-pointer" title="Copy thuộc tính HTML srcset">srcset</button>`
      : "";

    tr.innerHTML = `
      <td class="py-2.5 px-4 max-w-xs sm:max-w-md">
        <div class="flex items-center gap-2 min-w-0">
          <span class="truncate font-medium text-slate-100" title="${escapeHtml(res.output_path || res.input_path)}">${escapeHtml(res.file_name)}</span>
          ${badgeHtml}
        </div>
        ${metaPills ? `<div class="flex flex-wrap items-center gap-1 mt-1">${metaPills}</div>` : ""}
      </td>
      <td class="py-2.5 px-4 text-right text-slate-300 tabular-nums">${formatBytes(res.original_size)}</td>
      <td class="py-2.5 px-4 text-right text-slate-100 font-medium tabular-nums">${res.status === "error" ? "—" : formatBytes(res.new_size)}</td>
      <td class="py-2.5 px-4 text-right">${savedHtml}</td>
      <td class="py-2.5 px-4 text-right">
        <div class="inline-flex items-center gap-1.5">${copySrcsetBtn}${copyImgBtn}${revealBtn}${compareBtn}</div>
      </td>
    `;

    if (canCompare) {
      tr.addEventListener("click", (e) => {
        if (
          e.target.closest(".btn-copy-srcset")
          || e.target.closest(".btn-copy-img")
          || e.target.closest(".btn-reveal")
        ) return;
        openCompareModal(res);
      });
    }

    if (res.srcset_attr) {
      const copyBtn = tr.querySelector(".btn-copy-srcset");
      copyBtn?.addEventListener("click", async (e) => {
        e.stopPropagation();
        try {
          await navigator.clipboard.writeText(res.srcset_attr);
          const old = copyBtn.textContent;
          copyBtn.textContent = "Đã copy!";
          setTimeout(() => { copyBtn.textContent = old; }, 1200);
        } catch (err) {
          console.error("Clipboard error:", err);
        }
      });
    }

    const copyImgBtnEl = tr.querySelector(".btn-copy-img");
    copyImgBtnEl?.addEventListener("click", async (e) => {
      e.stopPropagation();
      if (!invoke) return;
      try {
        await invoke("copy_image_to_clipboard", { path: res.output_path });
        const old = copyImgBtnEl.textContent;
        copyImgBtnEl.textContent = "Đã copy!";
        showToast(`Đã copy "${res.file_name}" vào Clipboard.`, "success");
        setTimeout(() => { copyImgBtnEl.textContent = old; }, 1200);
      } catch (err) {
        showToast(`Không thể copy ảnh: ${err}`, "error");
      }
    });

    const revealBtnEl = tr.querySelector(".btn-reveal");
    revealBtnEl?.addEventListener("click", async (e) => {
      e.stopPropagation();
      if (!invoke) return;
      try {
        await invoke("reveal_in_explorer", { path: res.output_path });
      } catch (err) {
        showToast(`Không thể mở thư mục: ${err}`, "error");
      }
    });

    if (prepend && els.resultsBody.firstChild) {
      els.resultsBody.insertBefore(tr, els.resultsBody.firstChild);
    } else {
      els.resultsBody.appendChild(tr);
    }

    if (res.status !== "error") {
      batchTotals.count += 1;
      batchTotals.original += Number(res.original_size || 0);
      batchTotals.compressed += Number(res.new_size || 0);
      updateFooterTotals();
    }
  }

  function clearResults() {
    batchTotals = { count: 0, original: 0, compressed: 0 };
    els.resultsBody.innerHTML = "";
    els.resultsBody.appendChild(els.emptyRow);
    updateFooterTotals();
  }

  // --- Presets Drawer ---
  function openPresetDrawer() {
    presetDrawerOpen = true;
    renderPresetList();
    els.presetBackdrop.classList.remove("hidden");
    requestAnimationFrame(() => {
      els.presetDrawer.classList.remove("translate-x-full");
    });
  }

  function closePresetDrawer() {
    presetDrawerOpen = false;
    els.presetDrawer.classList.add("translate-x-full");
    setTimeout(() => {
      if (!presetDrawerOpen) els.presetBackdrop.classList.add("hidden");
    }, 200);
  }

  function summarizePresetSettings(s) {
    const tags = [];
    const fmtMap = { original: "Gốc", auto: "Tự động", jpeg: "JPEG", png: "PNG", webp: "WebP", avif: "AVIF" };
    tags.push(fmtMap[s.output_format] || s.output_format);
    tags.push(s.dssim_enabled ? `DSSIM ${s.dssim_target}` : `Q${s.quality}`);
    if (s.max_width) tags.push(`Max ${s.max_width}px`);
    if (s.srcset_enabled && Array.isArray(s.srcset_widths)) tags.push(`srcset ×${s.srcset_widths.length}`);
    if (s.watermark?.enabled) tags.push("Watermark");
    return tags;
  }

  function applyPreset(preset) {
    const s = preset.settings || {};
    const next = {
      ...readOptionsFromUi(),
      ...s,
      watermark: { ...currentConfig.watermark, ...(s.watermark || {}) },
      active_preset_id: preset.id,
    };
    applyConfigToUi(next);
    scheduleSaveConfig(false);
    showToast(`Đã áp dụng Preset "${preset.name}".`, "success");
    closePresetDrawer();
  }

  function deleteCustomPreset(id) {
    currentConfig.presets = (currentConfig.presets || []).filter((p) => p.builtin || p.id !== id);
    if (currentConfig.active_preset_id === id) {
      currentConfig.active_preset_id = null;
      updateActivePresetBadge();
    }
    renderPresetList();
    scheduleSaveConfig(false);
    showToast("Đã xóa Preset tùy chỉnh.", "info");
  }

  function renderPresetList() {
    if (!els.presetList) return;
    const list = currentConfig.presets || DEFAULT_PRESETS;
    els.presetList.innerHTML = "";

    for (const preset of list) {
      const isActive = currentConfig.active_preset_id === preset.id;
      const card = document.createElement("div");
      card.className = `rounded-2xl border p-3.5 transition-all cursor-pointer ${
        isActive
          ? "border-emerald-500/70 bg-emerald-500/10 shadow-lg shadow-emerald-500/10"
          : "border-slate-800 bg-slate-950/60 hover:border-slate-700 hover:bg-slate-800/40"
      }`;

      const tagsHtml = summarizePresetSettings(preset.settings || {})
        .map((t) => `<span class="px-1.5 py-0.5 rounded bg-slate-800 text-slate-300 text-[10px] tabular-nums">${escapeHtml(t)}</span>`)
        .join("");

      const badge = preset.builtin
        ? `<span class="px-1.5 py-0.5 rounded bg-indigo-500/15 text-indigo-300 text-[10px]">Mặc định</span>`
        : `<button type="button" class="btn-del-preset px-1.5 py-0.5 rounded bg-rose-500/15 hover:bg-rose-500/30 text-rose-300 text-[10px] cursor-pointer">Xóa</button>`;

      card.innerHTML = `
        <div class="flex items-start justify-between gap-2">
          <div>
            <div class="flex items-center gap-2">
              <span class="text-sm font-semibold text-white">${escapeHtml(preset.name)}</span>
              ${isActive ? `<span class="px-1.5 py-0.5 rounded bg-emerald-500/20 text-emerald-300 text-[10px] font-medium">Đang dùng</span>` : ""}
            </div>
            <p class="text-xs text-slate-400 mt-1">${escapeHtml(preset.description || "Cấu hình tùy chỉnh")}</p>
          </div>
          ${badge}
        </div>
        <div class="flex flex-wrap gap-1.5 mt-2.5">${tagsHtml}</div>
      `;

      card.addEventListener("click", (e) => {
        if (e.target.closest(".btn-del-preset")) return;
        applyPreset(preset);
      });

      const delBtn = card.querySelector(".btn-del-preset");
      delBtn?.addEventListener("click", (e) => {
        e.stopPropagation();
        deleteCustomPreset(preset.id);
      });

      els.presetList.appendChild(card);
    }
  }

  function saveNewCustomPreset() {
    const name = els.newPresetName.value.trim();
    if (!name) {
      showToast("Vui lòng nhập tên Preset.", "error");
      return;
    }
    const desc = els.newPresetDesc.value.trim() || "Cấu hình lưu từ bảng điều khiển";
    const opts = readOptionsFromUi();
    const id = `custom-${Date.now()}`;
    const newItem = {
      id,
      name,
      description: desc,
      builtin: false,
      settings: {
        output_format: opts.output_format,
        quality: opts.quality,
        max_width: opts.max_width,
        overwrite_original: opts.overwrite_original,
        png_preset: opts.png_preset,
        normalize_srgb: opts.normalize_srgb,
        preserve_copyright: opts.preserve_copyright,
        dssim_enabled: opts.dssim_enabled,
        dssim_target: opts.dssim_target,
        srcset_enabled: opts.srcset_enabled,
        srcset_widths: opts.srcset_widths,
        watermark: opts.watermark,
      },
    };

    currentConfig.presets = [...(currentConfig.presets || DEFAULT_PRESETS), newItem];
    currentConfig.active_preset_id = id;
    els.newPresetName.value = "";
    els.newPresetDesc.value = "";
    updateActivePresetBadge();
    renderPresetList();
    scheduleSaveConfig(false);
    showToast(`Đã lưu Preset "${name}".`, "success");
  }

  // --- Watch Folder UI ---
  function renderWatchStatus(st) {
    if (!st) return;
    if (st.folder_path) {
      els.watchFolderPath.textContent = st.folder_path;
      els.watchFolderPath.title = st.folder_path;
    }
    els.watchEnabled.checked = Boolean(st.active);
    els.watchRecursive.checked = st.recursive !== false;

    if (st.error) {
      els.headerWatchDot.className = "w-2 h-2 rounded-full bg-rose-400 shrink-0";
      els.headerWatchText.textContent = "Watch: Lỗi";
      els.watchStatusBadge.innerHTML = `<span class="text-rose-400">${escapeHtml(st.error)}</span>`;
      return;
    }

    if (st.active) {
      const folderName = (st.folder_path || "").split(/[\\/]/).pop() || "Folder";
      els.headerWatchDot.className = "w-2 h-2 rounded-full bg-emerald-400 animate-pulse shrink-0";
      els.headerWatchText.textContent = `Watch: ${folderName} (${st.processed_count})`;
      els.watchStatusBadge.innerHTML = `<span class="text-emerald-400 font-medium">Đang giám sát</span> &bull; Đã nén ${st.processed_count} ảnh`;
    } else {
      els.headerWatchDot.className = "w-2 h-2 rounded-full bg-slate-500 shrink-0";
      els.headerWatchText.textContent = "Watch: Tắt";
      els.watchStatusBadge.textContent = st.processed_count > 0 ? `Tạm dừng (${st.processed_count} ảnh)` : "Chờ kích hoạt";
    }
  }

  async function syncWatchFolder(watchOverride = null) {
    if (!invoke) return;
    const opts = readOptionsFromUi();
    const watch = watchOverride || opts.watch_folder;
    opts.watch_folder = watch;
    currentConfig = opts;
    try {
      const status = await invoke("configure_watch_folder", { watch, options: opts });
      renderWatchStatus(status);
      if (status.active) {
        showToast("Đã bật Watch Folder chạy ngầm.", "success");
      }
    } catch (err) {
      els.watchEnabled.checked = false;
      currentConfig.watch_folder.enabled = false;
      renderWatchStatus({ active: false, folder_path: watch.folder_path, recursive: watch.recursive, processed_count: 0, error: String(err) });
      showToast(`Watch Folder: ${err}`, "error");
    }
  }

  // --- Local HTTP API UI ---
  function renderApiStatus(st) {
    if (!st) return;
    els.apiEnabled.checked = Boolean(st.active);
    if (st.port) els.apiPort.value = String(st.port);
    if (st.url) els.apiUrlDisplay.textContent = `${st.url}/optimize`;

    if (st.error) {
      els.headerApiDot.className = "w-2 h-2 rounded-full bg-rose-400 shrink-0";
      els.headerApiText.textContent = "API: Lỗi";
      els.apiStatusBadge.innerHTML = `<span class="text-rose-400">${escapeHtml(st.error)}</span>`;
      return;
    }

    if (st.active) {
      els.headerApiDot.className = "w-2 h-2 rounded-full bg-indigo-400 animate-pulse shrink-0";
      els.headerApiText.textContent = `API: :${st.port} (${st.request_count})`;
      els.apiStatusBadge.innerHTML = `<span class="text-indigo-300 font-medium">Đang chạy</span> &bull; ${st.request_count} request`;
    } else {
      els.headerApiDot.className = "w-2 h-2 rounded-full bg-slate-500 shrink-0";
      els.headerApiText.textContent = "API: Tắt";
      els.apiStatusBadge.textContent = "Đang tắt";
    }
  }

  async function syncHttpApi() {
    if (!invoke) return;
    const opts = readOptionsFromUi();
    currentConfig = opts;
    try {
      const status = await invoke("configure_http_api", { api: opts.http_api, options: opts });
      renderApiStatus(status);
      if (status.active) {
        showToast(`Local HTTP API đang lắng nghe tại ${status.url}`, "success");
      }
    } catch (err) {
      els.apiEnabled.checked = false;
      currentConfig.http_api.enabled = false;
      renderApiStatus({
        active: false,
        host: opts.http_api.host,
        port: opts.http_api.port,
        url: `http://${opts.http_api.host}:${opts.http_api.port}`,
        request_count: 0,
        error: String(err),
      });
      showToast(`HTTP API: ${err}`, "error");
    }
  }

  // --- Clipboard Paste ---
  async function handleClipboardPaste() {
    if (!invoke) {
      showToast("Chức năng Clipboard cần chạy trong cửa sổ Tauri.", "error");
      return;
    }
    if (isProcessing) return;

    setBusyState(true);
    try {
      const options = readOptionsFromUi();
      const res = await invoke("optimize_clipboard", { options });
      appendResultRow(res, { prepend: true, sourceTag: "clipboard" });
      showToast(
        `Đã nén ảnh Clipboard (${formatBytes(res.original_size)} → ${formatBytes(res.new_size)}, tiết kiệm ${res.saved_percent.toFixed(1)}%) & copy lại vào Clipboard!`,
        "success",
      );
    } catch (err) {
      showToast(`${err}`, "error");
    } finally {
      setBusyState(false);
    }
  }

  // --- Before/After Split Slider + Zoom & Pan Modal ---
  function updateCompareTransform() {
    els.cmpCanvas.style.transform = `translate(${cmpState.panX}px, ${cmpState.panY}px) scale(${cmpState.zoom})`;
    els.cmpZoomLabel.textContent = `${Math.round(cmpState.zoom * 100)}%`;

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

  function setCompareZoom(newZoom, resetPan = false) {
    cmpState.zoom = Math.min(8, Math.max(0.15, newZoom));
    if (resetPan) {
      cmpState.panX = 0;
      cmpState.panY = 0;
    }
    updateCompareTransform();
  }

  function computeFitZoom() {
    const rect = els.cmpStage.getBoundingClientRect();
    if (rect.width <= 0 || rect.height <= 0) return 1;
    const pad = 48;
    const zx = (rect.width - pad) / cmpState.naturalW;
    const zy = (rect.height - pad) / cmpState.naturalH;
    return Math.min(1, zx, zy);
  }

  async function openCompareModal(res) {
    if (!invoke) return;
    cmpState.open = true;
    cmpState.splitScreenRatio = 0.5;
    cmpState.panX = 0;
    cmpState.panY = 0;

    els.compareModal.classList.remove("hidden");
    els.cmpLoading.classList.remove("hidden");
    els.cmpCanvas.classList.add("hidden");
    els.cmpDivider.classList.add("hidden");

    els.cmpTitle.textContent = res.file_name;
    const dssimTxt = typeof res.measured_dssim === "number" ? ` • DSSIM ${res.measured_dssim.toFixed(4)}` : "";
    els.cmpMeta.textContent = `${formatBytes(res.original_size)} → ${formatBytes(res.new_size)} (${res.saved_percent.toFixed(1)}%)${dssimTxt}`;

    try {
      const preview = await invoke("get_comparison_preview", {
        inputPath: res.input_path,
        outputPath: res.output_path,
      });

      if (!cmpState.open) return;

      cmpState.naturalW = preview.after_width || preview.before_width || 800;
      cmpState.naturalH = preview.after_height || preview.before_height || 600;

      els.cmpCanvas.style.width = `${cmpState.naturalW}px`;
      els.cmpCanvas.style.height = `${cmpState.naturalH}px`;
      els.cmpAfterImg.style.width = `${cmpState.naturalW}px`;
      els.cmpAfterImg.style.height = `${cmpState.naturalH}px`;
      els.cmpBeforeImg.style.width = `${cmpState.naturalW}px`;
      els.cmpBeforeImg.style.height = `${cmpState.naturalH}px`;

      els.cmpAfterImg.src = preview.after_data_url;
      els.cmpBeforeImg.src = preview.before_data_url;

      els.cmpLoading.classList.add("hidden");
      els.cmpCanvas.classList.remove("hidden");
      els.cmpDivider.classList.remove("hidden");

      cmpState.fitZoom = computeFitZoom();
      setCompareZoom(cmpState.fitZoom, true);
    } catch (err) {
      els.cmpLoading.textContent = `Không thể tải ảnh so sánh: ${err}`;
    }
  }

  function closeCompareModal() {
    cmpState.open = false;
    cmpState.draggingSplit = false;
    cmpState.panning = false;
    els.compareModal.classList.add("hidden");
    els.cmpAfterImg.src = "";
    els.cmpBeforeImg.src = "";
  }

  els.cmpClose.addEventListener("click", closeCompareModal);
  els.cmpZoomIn.addEventListener("click", () => setCompareZoom(cmpState.zoom * 1.25));
  els.cmpZoomOut.addEventListener("click", () => setCompareZoom(cmpState.zoom / 1.25));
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

  els.cmpDivider.addEventListener("pointerdown", (e) => {
    e.stopPropagation();
    cmpState.draggingSplit = true;
    els.cmpDivider.setPointerCapture(e.pointerId);
  });

  els.cmpStage.addEventListener("pointerdown", (e) => {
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
    if (cmpState.draggingSplit) {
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

  els.cmpStage.addEventListener("wheel", (e) => {
    if (!cmpState.open) return;
    e.preventDefault();
    const factor = e.deltaY < 0 ? 1.15 : 1 / 1.15;
    setCompareZoom(cmpState.zoom * factor);
  }, { passive: false });

  window.addEventListener("keydown", (e) => {
    if (cmpState.open) {
      if (e.key === "Escape") closeCompareModal();
      else if (e.key === "+" || e.key === "=") setCompareZoom(cmpState.zoom * 1.25);
      else if (e.key === "-") setCompareZoom(cmpState.zoom / 1.25);
      else if (e.key === "0") {
        cmpState.fitZoom = computeFitZoom();
        setCompareZoom(cmpState.fitZoom, true);
      }
      return;
    }

    if (presetDrawerOpen && e.key === "Escape") {
      closePresetDrawer();
      return;
    }

    const activeEl = document.activeElement;
    const isEditingField =
      activeEl &&
      (activeEl.tagName === "INPUT" || activeEl.tagName === "TEXTAREA" || activeEl.isContentEditable);

    if (!isEditingField && (e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "v") {
      e.preventDefault();
      handleClipboardPaste();
    }
  });

  window.addEventListener("resize", () => {
    if (cmpState.open) updateCompareTransform();
  });

  // --- Batch Optimization Pipeline ---
  async function startOptimization(paths) {
    if (!invoke) {
      alert("Ứng dụng cần chạy trong cửa sổ Tauri (`cargo tauri dev`).");
      return;
    }
    if (!paths || paths.length === 0 || isProcessing) return;

    setBusyState(true);
    const options = readOptionsFromUi();

    els.progressPanel.classList.remove("hidden");
    els.btnCancelBatch.classList.remove("hidden");
    els.btnCancelBatch.disabled = false;
    els.progressLabel.textContent = "Đang quét ảnh...";
    els.progressCount.textContent = "0 / 0";
    els.progressBar.style.width = "0%";

    try {
      const summary = await invoke("optimize_images", { paths, options });
      if (summary && summary.total_files === 0) {
        els.progressLabel.textContent = "Không tìm thấy ảnh hợp lệ trong đường dẫn đã chọn.";
      } else if (summary?.cancelled) {
        els.progressLabel.textContent = `Đã hủy tác vụ (${summary.succeeded + summary.kept_original}/${summary.total_files} ảnh)`;
      } else if (summary) {
        els.progressLabel.textContent = `Hoàn tất trong ${(summary.elapsed_ms / 1000).toFixed(2)}s`;
        els.progressBar.style.width = "100%";
      }
    } catch (err) {
      console.error("optimize_images failed:", err);
      els.progressLabel.textContent = `Lỗi: ${err}`;
    } finally {
      els.btnCancelBatch.classList.add("hidden");
      setBusyState(false);
    }
  }

  async function initTauriEvents() {
    if (!listen || !getCurrentWebview) return;

    await listen("optimization-started", (event) => {
      const total = event.payload?.total ?? 0;
      els.progressPanel.classList.remove("hidden");
      els.progressLabel.textContent = total > 0 ? "Đang tối ưu song song..." : "Không có ảnh nào.";
      els.progressCount.textContent = `0 / ${total}`;
      els.progressBar.style.width = "0%";
    });

    await listen("optimization-progress", (event) => {
      const { completed, total, result } = event.payload || {};
      if (result) appendResultRow(result);
      if (total > 0) {
        const pct = Math.min(100, Math.round((completed / total) * 100));
        els.progressCount.textContent = `${completed} / ${total}`;
        els.progressBar.style.width = `${pct}%`;
      }
    });

    await listen("optimization-finished", (event) => {
      const summary = event.payload;
      els.btnCancelBatch.classList.add("hidden");
      if (summary && summary.total_files > 0) {
        if (summary.cancelled) {
          els.progressLabel.textContent = `Đã hủy (${summary.succeeded + summary.kept_original}/${summary.total_files} ảnh)`;
        } else {
          els.progressLabel.textContent = `Hoàn tất ${summary.total_files} ảnh trong ${(summary.elapsed_ms / 1000).toFixed(2)}s`;
          els.progressBar.style.width = "100%";
        }
      }
    });

    await listen("clipboard-tray-processed", (event) => {
      const res = event.payload;
      if (!res) return;
      appendResultRow(res, { prepend: true, sourceTag: "clipboard" });
      showToast(`Tray đã nén ảnh Clipboard (-${res.saved_percent.toFixed(1)}%) & copy lại!`, "success");
    });

    await listen("clipboard-tray-error", (event) => {
      showToast(`Clipboard Tray: ${event.payload}`, "error");
    });

    await listen("watch-status", (event) => {
      renderWatchStatus(event.payload);
    });

    await listen("api-status", (event) => {
      renderApiStatus(event.payload);
    });

    await listen("watch-file-processed", (event) => {
      const res = event.payload;
      if (!res) return;
      appendResultRow(res, { prepend: true, sourceTag: "watch" });
      if (res.status !== "error") {
        showToast(`Watch Folder đã nén "${res.file_name}" (-${res.saved_percent.toFixed(1)}%).`, "success");
      }
    });

    await getCurrentWebview().onDragDropEvent((event) => {
      const type = event.payload?.type;
      if (type === "enter" || type === "over") {
        els.dropZone.classList.add("drag-active");
      } else if (type === "leave") {
        els.dropZone.classList.remove("drag-active");
      } else if (type === "drop") {
        els.dropZone.classList.remove("drag-active");
        const paths = event.payload?.paths || [];
        if (paths.length > 0) {
          startOptimization(paths);
        }
      }
    });
  }

  async function loadConfig() {
    if (!invoke) {
      els.configPath.textContent = "Preview mode (chạy qua cargo tauri dev)";
      syncConditionalUi();
      renderPresetList();
      return;
    }
    try {
      const resp = await invoke("get_config");
      if (resp?.config) applyConfigToUi(resp.config);
      if (resp?.config_path) els.configPath.textContent = resp.config_path;
      const watchStatus = await invoke("get_watch_status");
      renderWatchStatus(watchStatus);
      const apiStatus = await invoke("get_api_status");
      renderApiStatus(apiStatus);
    } catch (err) {
      console.error("get_config failed:", err);
    }
  }

  // Bind UI controls
  els.qualitySlider.addEventListener("input", () => {
    els.qualityValue.textContent = `${els.qualitySlider.value}%`;
    scheduleSaveConfig(true);
  });
  els.outputFormat.addEventListener("change", () => scheduleSaveConfig(true));
  els.maxWidth.addEventListener("input", () => scheduleSaveConfig(true));
  els.overwriteOriginal.addEventListener("change", () => scheduleSaveConfig(true));
  els.normalizeSrgb.addEventListener("change", () => scheduleSaveConfig(true));
  els.preserveCopyright.addEventListener("change", () => scheduleSaveConfig(true));
  els.minimizeToTray.addEventListener("change", () => scheduleSaveConfig(false));
  els.btnCancelBatch.addEventListener("click", async () => {
    if (!invoke) return;
    els.btnCancelBatch.disabled = true;
    els.progressLabel.textContent = "Đang hủy tác vụ...";
    await invoke("cancel_optimization");
  });
  els.dssimEnabled.addEventListener("change", () => scheduleSaveConfig(true));
  els.dssimTarget.addEventListener("input", () => scheduleSaveConfig(true));
  els.srcsetEnabled.addEventListener("change", () => scheduleSaveConfig(true));
  els.srcsetWidths.addEventListener("input", () => scheduleSaveConfig(true));
  els.watermarkEnabled.addEventListener("change", () => scheduleSaveConfig(true));
  els.wmMode.addEventListener("change", () => scheduleSaveConfig(true));
  els.wmText.addEventListener("input", () => scheduleSaveConfig(true));
  els.wmPosition.addEventListener("change", () => scheduleSaveConfig(true));

  els.wmOpacity.addEventListener("input", () => {
    els.wmOpacityVal.textContent = `${els.wmOpacity.value}%`;
    scheduleSaveConfig(true);
  });
  els.wmScale.addEventListener("input", () => {
    els.wmScaleVal.textContent = `${els.wmScale.value}%`;
    scheduleSaveConfig(true);
  });

  // Watch Folder controls
  els.watchEnabled.addEventListener("change", () => syncWatchFolder());

  // Local HTTP API controls
  els.apiEnabled.addEventListener("change", () => syncHttpApi());
  els.apiPort.addEventListener("change", () => {
    if (els.apiEnabled.checked) syncHttpApi();
    else {
      els.apiUrlDisplay.textContent = `http://${currentConfig.http_api?.host || "127.0.0.1"}:${els.apiPort.value || 3845}/optimize`;
      scheduleSaveConfig(false);
    }
  });
  els.btnCopyApiUrl.addEventListener("click", async () => {
    try {
      await navigator.clipboard.writeText(els.apiUrlDisplay.textContent);
      showToast("Đã copy URL Local HTTP API.", "success");
    } catch (err) {
      console.error("Copy API URL error:", err);
    }
  });
  els.watchRecursive.addEventListener("change", () => {
    if (els.watchEnabled.checked) syncWatchFolder();
    else scheduleSaveConfig(false);
  });
  els.btnPickWatch.addEventListener("click", async () => {
    if (!invoke) return;
    try {
      const folder = await invoke("pick_folder");
      if (folder) {
        currentConfig.watch_folder.folder_path = folder;
        els.watchFolderPath.textContent = folder;
        els.watchFolderPath.title = folder;
        els.watchEnabled.checked = true;
        await syncWatchFolder({
          enabled: true,
          folder_path: folder,
          recursive: Boolean(els.watchRecursive.checked),
        });
      }
    } catch (err) {
      showToast(`Không thể chọn thư mục: ${err}`, "error");
    }
  });

  // Presets drawer controls
  els.btnOpenPresets.addEventListener("click", openPresetDrawer);
  els.btnClosePresets.addEventListener("click", closePresetDrawer);
  els.presetBackdrop.addEventListener("click", closePresetDrawer);
  els.btnSavePreset.addEventListener("click", saveNewCustomPreset);

  els.btnPickWm.addEventListener("click", async () => {
    if (!invoke) return;
    try {
      const path = await invoke("pick_watermark_image");
      if (path) {
        currentConfig.watermark.image_path = path;
        const name = path.split(/[\\/]/).pop();
        els.wmImageLabel.textContent = name || path;
        els.wmImageLabel.title = path;
        scheduleSaveConfig(true);
      }
    } catch (err) {
      console.error("pick_watermark_image error:", err);
    }
  });

  els.btnPasteClipboard.addEventListener("click", handleClipboardPaste);

  els.btnPickFiles.addEventListener("click", async () => {
    if (!invoke || isProcessing) return;
    try {
      const files = await invoke("pick_files");
      if (files && files.length > 0) startOptimization(files);
    } catch (err) {
      console.error("pick_files error:", err);
    }
  });

  els.btnPickFolder.addEventListener("click", async () => {
    if (!invoke || isProcessing) return;
    try {
      const folder = await invoke("pick_folder");
      if (folder) startOptimization([folder]);
    } catch (err) {
      console.error("pick_folder error:", err);
    }
  });

  els.btnClear.addEventListener("click", clearResults);

  document.addEventListener("DOMContentLoaded", async () => {
    await loadConfig();
    await initTauriEvents();
  });
})();
