(() => {
  const tauri = window.__TAURI__;
  const invoke = tauri?.core?.invoke;
  const listen = tauri?.event?.listen;
  const getCurrentWebview = tauri?.webview?.getCurrentWebview;

  const VIEW_TITLES = {
    optimize: "optimize",
    transform: "transform",
    automation: "automation",
    presets: "presets",
    settings: "settings",
  };
  const t = (key, vars) => (window.RustPixI18n ? window.RustPixI18n.t(key, vars) : key);
  const getPresetDisplayName = (preset) => {
    if (preset?.builtin && preset.id && window.RustPixI18n?.hasKey(`pre.builtin.${preset.id}.name`)) {
      return t(`pre.builtin.${preset.id}.name`);
    }
    return preset?.name || "";
  };
  const getPresetDisplayDesc = (preset) => {
    if (preset?.builtin && preset.id && window.RustPixI18n?.hasKey(`pre.builtin.${preset.id}.desc`)) {
      return t(`pre.builtin.${preset.id}.desc`);
    }
    return preset?.description || t("pre.customDescFallback");
  };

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
        max_height: null,
        resize_mode: "fit",
        crop_aspect: null,
        auto_trim: false,
        target_size_kb: null,
        jpeg_bg_color: "#FFFFFF",
        rename_pattern: "{name}",
        preserve_folder_structure: true,
        overwrite_original: false,
        png_preset: 2,
        normalize_srgb: true,
        preserve_copyright: false,
        dssim_enabled: true,
        dssim_target: 0.006,
        srcset_enabled: true,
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
        max_height: null,
        resize_mode: "fit",
        crop_aspect: null,
        auto_trim: false,
        target_size_kb: null,
        jpeg_bg_color: "#FFFFFF",
        rename_pattern: "{name}",
        preserve_folder_structure: true,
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
        max_height: null,
        resize_mode: "fit",
        crop_aspect: null,
        auto_trim: false,
        target_size_kb: null,
        jpeg_bg_color: "#FFFFFF",
        rename_pattern: "{name}",
        preserve_folder_structure: true,
        overwrite_original: false,
        png_preset: 4,
        normalize_srgb: true,
        preserve_copyright: true,
        dssim_enabled: true,
        dssim_target: 0.002,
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
      },
    },
  ];

  const els = {
    // Navigation & Sidebar
    appSidebar: document.getElementById("app-sidebar"),
    btnToggleSidebar: document.getElementById("btn-toggle-sidebar"),
    navDotTransform: document.getElementById("nav-dot-transform"),
    navDotAutomation: document.getElementById("nav-dot-automation"),
    pillWatchNav: document.getElementById("pill-watch-nav"),
    headerWatchDot: document.getElementById("header-watch-dot"),
    headerWatchText: document.getElementById("header-watch-text"),
    pillApiNav: document.getElementById("pill-api-nav"),
    headerApiDot: document.getElementById("header-api-dot"),
    headerApiText: document.getElementById("header-api-text"),
    btnThemeCycle: document.getElementById("btn-theme-cycle"),
    themeCycleIcon: document.getElementById("theme-cycle-icon"),
    themeCycleLabel: document.getElementById("theme-cycle-label"),

    // Topbar
    topbarViewTitle: document.getElementById("topbar-view-title"),
    quickPresetStrip: document.getElementById("quick-preset-strip"),
    remWatermark: document.getElementById("rem-watermark"),
    remSrcset: document.getElementById("rem-srcset"),
    remCustomDir: document.getElementById("rem-custom-dir"),
    remOverwrite: document.getElementById("rem-overwrite"),

    // View 1: Optimize Workspace
    outputFormat: document.getElementById("output-format"),
    qualitySlider: document.getElementById("quality-slider"),
    qualityValue: document.getElementById("quality-value"),
    compWrapManual: document.getElementById("comp-wrap-manual"),
    compWrapDssim: document.getElementById("comp-wrap-dssim"),
    compWrapKb: document.getElementById("comp-wrap-kb"),
    dssimTarget: document.getElementById("dssim-target"),
    targetSizeKb: document.getElementById("target-size-kb"),
    maxWidth: document.getElementById("max-width"),
    saveModeSelect: document.getElementById("save-mode-select"),
    customDirInline: document.getElementById("custom-dir-inline"),
    customDirInlineLabel: document.getElementById("custom-dir-inline-label"),
    btnPickOutputDirInline: document.getElementById("btn-pick-output-dir-inline"),
    btnOpenOutputDirInline: document.getElementById("btn-open-output-dir-inline"),
    overwriteWarningBox: document.getElementById("overwrite-warning-box"),

    dropZone: document.getElementById("drop-zone"),
    btnPasteClipboard: document.getElementById("btn-paste-clipboard"),
    btnPickFiles: document.getElementById("btn-pick-files"),
    btnPickFolder: document.getElementById("btn-pick-folder"),

    samplePreviewCard: document.getElementById("sample-preview-card"),
    samplePreviewThumb: document.getElementById("sample-preview-thumb"),
    samplePreviewName: document.getElementById("sample-preview-name"),
    samplePreviewStats: document.getElementById("sample-preview-stats"),
    btnSampleCompare: document.getElementById("btn-sample-compare"),
    btnStartBatch: document.getElementById("btn-start-batch"),

    progressPanel: document.getElementById("progress-panel"),
    progressLabel: document.getElementById("progress-label"),
    progressCount: document.getElementById("progress-count"),
    btnCancelBatch: document.getElementById("btn-cancel-batch"),
    progressBar: document.getElementById("progress-bar"),

    countAll: document.getElementById("count-all"),
    countQueued: document.getElementById("count-queued"),
    countOk: document.getElementById("count-ok"),
    countKept: document.getElementById("count-kept"),
    countErr: document.getElementById("count-err"),
    btnReoptimize: document.getElementById("btn-reoptimize"),
    btnOpenResultsDir: document.getElementById("btn-open-results-dir"),
    btnClear: document.getElementById("btn-clear"),
    sortIndName: document.getElementById("sort-ind-name"),
    sortIndOriginal: document.getElementById("sort-ind-original"),
    sortIndNew: document.getElementById("sort-ind-new"),
    sortIndSaved: document.getElementById("sort-ind-saved"),
    resultsBody: document.getElementById("results-body"),
    emptyRow: document.getElementById("empty-row"),
    summaryFooter: document.getElementById("summary-footer"),
    footerStats: document.getElementById("footer-stats"),
    footerSaved: document.getElementById("footer-saved"),

    // View 2: Transform & Quality
    maxHeight: document.getElementById("max-height"),
    resizeMode: document.getElementById("resize-mode"),
    cropAspect: document.getElementById("crop-aspect"),
    jpegBgPicker: document.getElementById("jpeg-bg-picker"),
    jpegBgColor: document.getElementById("jpeg-bg-color"),
    autoTrim: document.getElementById("auto-trim"),
    preserveFolderStructure: document.getElementById("preserve-folder-structure"),
    renamePattern: document.getElementById("rename-pattern"),
    normalizeSrgb: document.getElementById("normalize-srgb"),
    preserveCopyright: document.getElementById("preserve-copyright"),
    pngPresetSlider: document.getElementById("png-preset-slider"),
    pngPresetVal: document.getElementById("png-preset-val"),
    watermarkEnabled: document.getElementById("watermark-enabled"),
    watermarkPanel: document.getElementById("watermark-panel"),
    wmMode: document.getElementById("wm-mode"),
    wmTextWrap: document.getElementById("wm-text-wrap"),
    wmText: document.getElementById("wm-text"),
    wmImageWrap: document.getElementById("wm-image-wrap"),
    btnPickWm: document.getElementById("btn-pick-wm"),
    wmImageLabel: document.getElementById("wm-image-label"),
    wmOpacity: document.getElementById("wm-opacity"),
    wmOpacityVal: document.getElementById("wm-opacity-val"),
    wmScale: document.getElementById("wm-scale"),
    wmScaleVal: document.getElementById("wm-scale-val"),
    wmMargin: document.getElementById("wm-margin"),
    wmMarginVal: document.getElementById("wm-margin-val"),
    wmPosGrid: document.getElementById("wm-pos-grid"),
    wmPreviewStage: document.getElementById("wm-preview-stage"),
    wmPreviewStamp: document.getElementById("wm-preview-stamp"),
    srcsetEnabled: document.getElementById("srcset-enabled"),
    srcsetWidths: document.getElementById("srcset-widths"),
    btnGenFavicon: document.getElementById("btn-gen-favicon"),
    faviconResult: document.getElementById("favicon-result"),
    faviconFilesList: document.getElementById("favicon-files-list"),
    faviconHtmlSnippet: document.getElementById("favicon-html-snippet"),
    btnCopyFaviconHtml: document.getElementById("btn-copy-favicon-html"),
    btnOpenFaviconDir: document.getElementById("btn-open-favicon-dir"),

    // View 3: Automation
    watchEnabled: document.getElementById("watch-enabled"),
    btnPickWatch: document.getElementById("btn-pick-watch"),
    watchFolderPath: document.getElementById("watch-folder-path"),
    watchRecursive: document.getElementById("watch-recursive"),
    watchStatusBadge: document.getElementById("watch-status-badge"),
    apiEnabled: document.getElementById("api-enabled"),
    apiPort: document.getElementById("api-port"),
    apiUrlDisplay: document.getElementById("api-url-display"),
    btnCopyApiUrl: document.getElementById("btn-copy-api-url"),
    btnTestApi: document.getElementById("btn-test-api"),
    apiStatusBadge: document.getElementById("api-status-badge"),
    apiCurlBinary: document.getElementById("api-curl-binary"),
    btnCopyCurlBinary: document.getElementById("btn-copy-curl-binary"),
    apiCurlPaths: document.getElementById("api-curl-paths"),
    btnCopyCurlPaths: document.getElementById("btn-copy-curl-paths"),

    // View 4: Presets
    newPresetName: document.getElementById("new-preset-name"),
    newPresetDesc: document.getElementById("new-preset-desc"),
    btnSavePreset: document.getElementById("btn-save-preset"),
    presetList: document.getElementById("preset-list"),
    btnExportPresets: document.getElementById("btn-export-presets"),
    btnImportPresets: document.getElementById("btn-import-presets"),
    importPresetsFile: document.getElementById("import-presets-file"),

    // View 5: Settings
    themeSegmented: document.getElementById("theme-segmented"),
    langSegmented: document.getElementById("lang-segmented"),
    settingsOutputDir: document.getElementById("settings-output-dir"),
    btnPickOutputDir: document.getElementById("btn-pick-output-dir"),
    btnClearOutputDir: document.getElementById("btn-clear-output-dir"),
    minimizeToTray: document.getElementById("minimize-to-tray"),
    configPath: document.getElementById("config-path"),
    btnOpenPortableDir: document.getElementById("btn-open-portable-dir"),
    btnResetConfig: document.getElementById("btn-reset-config"),
    statTotalImages: document.getElementById("stat-total-images"),
    statTotalOrig: document.getElementById("stat-total-orig"),
    statTotalSaved: document.getElementById("stat-total-saved"),
    btnResetStats: document.getElementById("btn-reset-stats"),
    contextMenuEnabled: document.getElementById("context-menu-enabled"),
    contextMenuStatus: document.getElementById("context-menu-status"),
    appVersionLabel: document.getElementById("app-version-label"),
    btnCheckUpdate: document.getElementById("btn-check-update"),
    updateStatusText: document.getElementById("update-status-text"),

    // Comparison Modal
    compareModal: document.getElementById("compare-modal"),
    cmpTitle: document.getElementById("cmp-title"),
    cmpMeta: document.getElementById("cmp-meta"),
    cmpBgSwitcher: document.getElementById("cmp-bg-switcher"),
    cmpZoomOut: document.getElementById("cmp-zoom-out"),
    cmpZoomIn: document.getElementById("cmp-zoom-in"),
    cmpZoomLabel: document.getElementById("cmp-zoom-label"),
    cmpClose: document.getElementById("cmp-close"),
    cmpLiveFormat: document.getElementById("cmp-live-format"),
    cmpLiveQuality: document.getElementById("cmp-live-quality"),
    cmpLiveQval: document.getElementById("cmp-live-qval"),
    cmpLiveKb: document.getElementById("cmp-live-kb"),
    cmpLiveResult: document.getElementById("cmp-live-result"),
    cmpLiveApply: document.getElementById("cmp-live-apply"),
    cmpStage: document.getElementById("cmp-stage"),
    cmpLoading: document.getElementById("cmp-loading"),
    cmpCanvas: document.getElementById("cmp-canvas"),
    cmpAfterImg: document.getElementById("cmp-after-img"),
    cmpBeforeImg: document.getElementById("cmp-before-img"),
    cmpDivider: document.getElementById("cmp-divider"),
    cmpHandle: document.getElementById("cmp-handle"),

    // EXIF Modal
    exifModal: document.getElementById("exif-modal"),
    exifTitle: document.getElementById("exif-title"),
    exifClose: document.getElementById("exif-close"),
    exifGpsAlert: document.getElementById("exif-gps-alert"),
    exifSummaryGrid: document.getElementById("exif-summary-grid"),
    exifTagsBody: document.getElementById("exif-tags-body"),

    toastContainer: document.getElementById("toast-container"),
  };

  let activeView = "optimize";
  let isProcessing = false;
  let saveTimer = null;
  let resultItems = []; // { res, sourceTag, relDir, sourceRoot, order }
  let orderCounter = 0;
  let activeFilter = "all"; // all | queued | ok | kept_original | error
  let sortState = { key: "order", dir: "desc" };
  let watchRunning = false;
  let apiRunning = false;
  let lastFaviconDir = null;
  let livePreviewTimer = null;
  let lastSaveMode = "dedicated";
  let sidebarUserToggled = false;
  let defaultOutputDir = "";
  let samplePreviewPath = null;
  let samplePreviewCache = null;
  let samplePreviewTimer = null;

  let currentConfig = {
    output_format: "original",
    quality: 80,
    max_width: null,
    max_height: null,
    resize_mode: "fit",
    crop_aspect: null,
    auto_trim: false,
    target_size_kb: null,
    jpeg_bg_color: "#FFFFFF",
    rename_pattern: "{name}",
    preserve_folder_structure: true,
    output_mode: "dedicated",
    overwrite_original: false,
    output_dir: null,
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
    theme: "system",
    language: "auto",
    stats: {
      total_images: 0,
      total_original_bytes: 0,
      total_saved_bytes: 0,
    },
  };

  const cmpState = {
    open: false,
    currentRes: null,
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

  const systemDarkQuery = window.matchMedia("(prefers-color-scheme: dark)");

  // --- Helpers ---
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

  function parentDirOf(filePath) {
    if (!filePath) return null;
    const norm = String(filePath);
    const idx = Math.max(norm.lastIndexOf("\\"), norm.lastIndexOf("/"));
    return idx > 0 ? norm.slice(0, idx) : null;
  }

  function showToast(message, kind = "info") {
    if (window.RustPixUI?.toast) {
      window.RustPixUI.toast(message, kind);
    }
  }

  function updateSliderFill(slider) {
    if (!slider) return;
    const min = parseFloat(slider.min || "0");
    const max = parseFloat(slider.max || "100");
    const val = parseFloat(slider.value || "0");
    const pct = max > min ? ((val - min) / (max - min)) * 100 : 0;
    slider.style.setProperty("--pct", `${Math.min(100, Math.max(0, pct)).toFixed(1)}%`);
  }

  function updateAllSliderFills() {
    document.querySelectorAll("input.range-slider").forEach(updateSliderFill);
  }

  function getCompressionMode() {
    const checked = document.querySelector('input[name="compression-mode"]:checked');
    return checked ? checked.value : "manual";
  }

  function setCompressionMode(mode) {
    const clean = mode === "dssim" || mode === "target-kb" ? mode : "manual";
    const target = document.querySelector(`input[name="compression-mode"][value="${clean}"]`);
    if (target) target.checked = true;
    els.compWrapManual.classList.toggle("hidden", clean !== "manual");
    els.compWrapDssim.classList.toggle("hidden", clean !== "dssim");
    els.compWrapKb.classList.toggle("hidden", clean !== "target-kb");
  }

  function syncSidebarResponsive() {
    if (!els.appSidebar) return;
    if (window.innerWidth <= 920 && !sidebarUserToggled) {
      els.appSidebar.classList.add("collapsed");
    } else if (window.innerWidth > 920 && !sidebarUserToggled) {
      try {
        const saved = localStorage.getItem("rustpix_sidebar_collapsed") === "1";
        els.appSidebar.classList.toggle("collapsed", saved);
      } catch (_) {}
    }
  }

  function parseSrcsetWidths(raw) {
    const parsed = String(raw || "")
      .split(/[\s,;]+/)
      .map((s) => parseInt(s.trim(), 10))
      .filter((n) => Number.isFinite(n) && n > 0 && n <= 16384);
    const unique = Array.from(new Set(parsed)).sort((a, b) => a - b);
    return unique.length > 0 ? unique : [480, 768, 1200];
  }

  // --- Navigation & Views ---
  function switchView(viewName) {
    if (!VIEW_TITLES[viewName]) return;
    activeView = viewName;
    els.topbarViewTitle.textContent = t(`nav.${viewName}`);

    document.querySelectorAll(".nav-item[data-view]").forEach((btn) => {
      btn.classList.toggle("active", btn.dataset.view === viewName);
    });

    Object.keys(VIEW_TITLES).forEach((name) => {
      const panel = document.getElementById(`view-${name}`);
      if (panel) panel.classList.toggle("hidden", name !== viewName);
    });
  }

  // --- Theme Manager (System / Light / Dark) ---
  function applyTheme(mode) {
    const cleanMode = mode === "light" || mode === "dark" ? mode : "system";
    currentConfig.theme = cleanMode;
    try {
      localStorage.setItem("rustpix_theme", cleanMode);
    } catch (_) {}

    const resolvedDark =
      cleanMode === "dark" || (cleanMode === "system" && systemDarkQuery.matches);
    document.documentElement.setAttribute("data-theme", resolvedDark ? "dark" : "light");

    const metaMap = {
      system: { icon: "🌓", label: t("theme.system") },
      light: { icon: "☀️", label: t("theme.light") },
      dark: { icon: "🌙", label: t("theme.dark") },
    };
    els.themeCycleIcon.textContent = metaMap[cleanMode].icon;
    els.themeCycleLabel.textContent = metaMap[cleanMode].label;

    els.themeSegmented.querySelectorAll('input[name="theme-mode"]').forEach((inp) => {
      inp.checked = inp.value === cleanMode;
    });
  }

  function cycleTheme() {
    const order = ["system", "light", "dark"];
    const next = order[(order.indexOf(currentConfig.theme || "system") + 1) % order.length];
    applyTheme(next);
    scheduleSaveConfig(false);
  }

  systemDarkQuery.addEventListener("change", () => {
    if ((currentConfig.theme || "system") === "system") {
      applyTheme("system");
    }
  });

  // --- Watermark Preview & Position Buttons ---
  function setWatermarkPosition(pos) {
    currentConfig.watermark.position = pos || "bottom-right";
    els.wmPosGrid.querySelectorAll(".wm-pos-btn[data-pos]").forEach((btn) => {
      btn.classList.toggle("active", btn.dataset.pos === currentConfig.watermark.position);
    });
    renderWatermarkPreview();
  }

  function renderWatermarkPreview() {
    const stage = els.wmPreviewStage;
    const stamp = els.wmPreviewStamp;
    if (!stage || !stamp) return;

    const wm = currentConfig.watermark;
    const opacity = (Math.min(100, Math.max(1, parseInt(els.wmOpacity.value, 10) || 45))) / 100;
    const scale = Math.min(50, Math.max(5, parseInt(els.wmScale.value, 10) || 18));
    const marginPx = Math.min(200, Math.max(0, parseInt(els.wmMargin.value, 10) || 24));
    const marginScaled = Math.round((marginPx / 200) * 24) + 6;

    const text =
      els.wmMode.value === "image"
        ? `[Logo: ${els.wmImageLabel.textContent || "PNG"}]`
        : els.wmText.value.trim() || "© RustPix";

    const fontPx = Math.round(9 + (scale / 50) * 14);
    const pos = wm.position || "bottom-right";

    // Clear previous tile clones if any
    stage.querySelectorAll(".wm-preview-tile").forEach((el) => el.remove());

    if (pos === "tile") {
      stamp.classList.add("hidden");
      const tile = document.createElement("div");
      tile.className = "wm-preview-tile";
      tile.style.opacity = String(opacity);
      tile.style.fontSize = `${Math.max(9, fontPx - 2)}px`;
      for (let i = 0; i < 6; i += 1) {
        const span = document.createElement("span");
        span.textContent = text;
        tile.appendChild(span);
      }
      stage.appendChild(tile);
      return;
    }

    stamp.classList.remove("hidden");
    stamp.textContent = text;
    stamp.style.opacity = String(opacity);
    stamp.style.fontSize = `${fontPx}px`;
    stamp.style.top = "";
    stamp.style.bottom = "";
    stamp.style.left = "";
    stamp.style.right = "";
    stamp.style.transform = "";

    if (pos === "top-left") {
      stamp.style.top = `${marginScaled}px`;
      stamp.style.left = `${marginScaled}px`;
    } else if (pos === "top-right") {
      stamp.style.top = `${marginScaled}px`;
      stamp.style.right = `${marginScaled}px`;
    } else if (pos === "bottom-left") {
      stamp.style.bottom = `${marginScaled}px`;
      stamp.style.left = `${marginScaled}px`;
    } else if (pos === "center") {
      stamp.style.top = "50%";
      stamp.style.left = "50%";
      stamp.style.transform = "translate(-50%, -50%)";
    } else {
      stamp.style.bottom = `${marginScaled}px`;
      stamp.style.right = `${marginScaled}px`;
    }
  }

  function applyLanguage(mode) {
    const clean = mode === "vi" || mode === "en" ? mode : "auto";
    currentConfig.language = clean;
    window.RustPixI18n?.setLanguage(clean);

    document.querySelectorAll('input[name="lang-mode"]').forEach((inp) => {
      inp.checked = inp.value === clean;
    });

    if (els.topbarViewTitle) {
      els.topbarViewTitle.textContent = t(`nav.${activeView}`);
    }
    applyTheme(currentConfig.theme || "system");
    renderUsageStats(currentConfig.stats);
    syncConditionalUi();
    if (els.pngPresetSlider && els.pngPresetVal) {
      els.pngPresetVal.textContent = t("tf.png.val", { val: els.pngPresetSlider.value });
    }
    if (els.contextMenuStatus && els.contextMenuEnabled) {
      els.contextMenuStatus.textContent = els.contextMenuEnabled.checked
        ? t("set.port.ctxOn")
        : t("set.port.ctxOff");
    }
    renderQuickPresetStrip();
    renderPresetList();
    renderResultsTable();

    if (samplePreviewCache && els.samplePreviewStats) {
      const pct = Number(samplePreviewCache.saved_percent || 0);
      els.samplePreviewStats.textContent = samplePreviewCache.kept_original
        ? t("sample.keptOriginal")
        : t("sample.stats", {
            orig: formatBytes(samplePreviewCache.original_size),
            newSize: formatBytes(samplePreviewCache.new_size),
            pct: pct.toFixed(1),
            fmt: samplePreviewCache.output_format,
            q: samplePreviewCache.used_quality,
          });
    }

    if (invoke) {
      if (typeof refreshWatchStatus === "function") refreshWatchStatus();
      if (typeof refreshApiStatus === "function") refreshApiStatus();
    } else {
      if (els.headerWatchText) els.headerWatchText.textContent = t("auto.watch.pillOff");
      if (els.watchStatusBadge) els.watchStatusBadge.textContent = t("auto.watch.waiting");
      if (els.headerApiText) els.headerApiText.textContent = t("auto.api.pillOff");
      if (els.apiStatusBadge) els.apiStatusBadge.textContent = t("auto.api.off");
    }
  }

  // --- Conditional UI, Reminders, Stats & Save Mode ---
  function renderUsageStats(stats) {
    const s = stats || currentConfig.stats || {};
    els.statTotalImages.textContent = t("set.stats.imgUnit", { count: Number(s.total_images || 0) });
    els.statTotalOrig.textContent = formatBytes(Number(s.total_original_bytes || 0));
    els.statTotalSaved.textContent = formatBytes(Number(s.total_saved_bytes || 0));
  }

  function syncConditionalUi() {
    const mode = getCompressionMode();
    els.compWrapManual.classList.toggle("hidden", mode !== "manual");
    els.compWrapDssim.classList.toggle("hidden", mode !== "dssim");
    els.compWrapKb.classList.toggle("hidden", mode !== "target-kb");

    const srcsetOn = Boolean(els.srcsetEnabled.checked);
    els.srcsetWidths.disabled = !srcsetOn;
    els.srcsetWidths.style.opacity = srcsetOn ? "1" : "0.5";

    const wmOn = Boolean(els.watermarkEnabled.checked);
    els.watermarkPanel.classList.toggle("hidden", !wmOn);

    const isImgMode = els.wmMode.value === "image";
    els.wmTextWrap.classList.toggle("hidden", isImgMode);
    els.wmImageWrap.classList.toggle("hidden", !isImgMode);

    const saveMode = els.saveModeSelect.value;
    lastSaveMode = saveMode;
    document.querySelectorAll('input[name="settings-save-mode"]').forEach((inp) => {
      inp.checked = inp.value === saveMode;
    });
    els.customDirInline.classList.toggle("hidden", saveMode !== "dedicated");
    els.overwriteWarningBox.classList.toggle("hidden", saveMode !== "overwrite");

    const effectiveDedicated =
      currentConfig.output_dir || defaultOutputDir || t("opt.dedicatedDefaultShort");
    const hasCustomDir = saveMode === "dedicated" && Boolean(currentConfig.output_dir);
    els.customDirInlineLabel.textContent = effectiveDedicated;
    els.customDirInlineLabel.title = effectiveDedicated;
    els.settingsOutputDir.textContent = currentConfig.output_dir
      ? currentConfig.output_dir
      : defaultOutputDir
        ? t("opt.dedicatedDefaultLabel", { dir: defaultOutputDir })
        : t("opt.dedicatedDefaultFallback");
    els.settingsOutputDir.title = effectiveDedicated;

    // Topbar reminders & sidebar dots
    els.remWatermark.classList.toggle("hidden", !wmOn);
    els.remSrcset.classList.toggle("hidden", !srcsetOn);
    els.remCustomDir.classList.toggle("hidden", !hasCustomDir);
    els.remOverwrite.classList.toggle("hidden", saveMode !== "overwrite");
    const transformActive =
      wmOn || srcsetOn || Boolean(els.cropAspect.value) || Boolean(els.autoTrim.checked);
    els.navDotTransform.classList.toggle("hidden", !transformActive);
    els.navDotAutomation.classList.toggle("hidden", !watchRunning && !apiRunning);

    renderWatermarkPreview();
    updateAllSliderFills();
  }

  function updateApiSnippets(host, port) {
    const base = `http://${host || "127.0.0.1"}:${port || 3845}`;
    els.apiUrlDisplay.textContent = `${base}/optimize`;
    els.apiCurlBinary.textContent = `curl -X POST "${base}/optimize?format=webp&quality=80" --data-binary "@photo.jpg" -o out.webp`;
    els.apiCurlPaths.textContent = `curl -X POST "${base}/optimize-paths" -H "Content-Type: application/json" -d "{\\"paths\\":[\\"D:/images\\"]}"`;
  }

  // --- Config Read / Apply / Save ---
  function normalizeHexInput(raw) {
    const s = String(raw || "").trim().replace(/^#/, "");
    return /^[0-9a-fA-F]{6}$/.test(s) ? `#${s.toUpperCase()}` : "#FFFFFF";
  }

  function readOptionsFromUi() {
    const rawMaxW = parseInt(els.maxWidth.value.trim(), 10);
    const rawMaxH = parseInt(els.maxHeight.value.trim(), 10);
    const rawTargetKb = parseInt(els.targetSizeKb.value.trim(), 10);
    const rawDssim = parseFloat(els.dssimTarget.value);
    const saveMode = els.saveModeSelect.value;
    const compMode = getCompressionMode();

    return {
      output_format: els.outputFormat.value || "original",
      quality: Math.min(100, Math.max(1, parseInt(els.qualitySlider.value, 10) || 80)),
      max_width: Number.isFinite(rawMaxW) && rawMaxW > 0 ? rawMaxW : null,
      max_height: Number.isFinite(rawMaxH) && rawMaxH > 0 ? rawMaxH : null,
      resize_mode: els.resizeMode.value === "longest-edge" ? "longest-edge" : "fit",
      crop_aspect: els.cropAspect.value ? els.cropAspect.value : null,
      auto_trim: Boolean(els.autoTrim.checked),
      target_size_kb:
        compMode === "target-kb"
          ? Number.isFinite(rawTargetKb) && rawTargetKb > 0
            ? rawTargetKb
            : 200
          : null,
      jpeg_bg_color: normalizeHexInput(els.jpegBgColor.value),
      rename_pattern: els.renamePattern.value.trim() || "{name}",
      preserve_folder_structure: Boolean(els.preserveFolderStructure.checked),
      output_mode: saveMode,
      overwrite_original: saveMode === "overwrite",
      output_dir: currentConfig.output_dir || null,
      png_preset: Math.min(6, Math.max(0, parseInt(els.pngPresetSlider.value, 10) || 2)),
      normalize_srgb: Boolean(els.normalizeSrgb.checked),
      preserve_copyright: Boolean(els.preserveCopyright.checked),
      dssim_enabled: compMode === "dssim",
      dssim_target: Number.isFinite(rawDssim)
        ? Math.min(0.05, Math.max(0.0005, rawDssim))
        : 0.006,
      srcset_enabled: Boolean(els.srcsetEnabled.checked),
      srcset_widths: parseSrcsetWidths(els.srcsetWidths.value),
      watermark: {
        enabled: Boolean(els.watermarkEnabled.checked),
        mode: els.wmMode.value === "image" ? "image" : "text",
        text: els.wmText.value || "© RustPix",
        image_path: currentConfig.watermark?.image_path || null,
        position: currentConfig.watermark?.position || "bottom-right",
        opacity: Math.min(100, Math.max(1, parseInt(els.wmOpacity.value, 10) || 45)),
        scale_percent: Math.min(50, Math.max(5, parseInt(els.wmScale.value, 10) || 18)),
        margin_px: Math.min(200, Math.max(0, parseInt(els.wmMargin.value, 10) || 24)),
      },
      watch_folder: {
        enabled: Boolean(els.watchEnabled.checked),
        folder_path: currentConfig.watch_folder?.folder_path || null,
        recursive: Boolean(els.watchRecursive.checked),
      },
      active_preset_id: currentConfig.active_preset_id || null,
      presets:
        Array.isArray(currentConfig.presets) && currentConfig.presets.length > 0
          ? currentConfig.presets
          : structuredClone(DEFAULT_PRESETS),
      http_api: {
        enabled: Boolean(els.apiEnabled.checked),
        host: currentConfig.http_api?.host || "127.0.0.1",
        port: Math.min(65535, Math.max(1024, parseInt(els.apiPort.value, 10) || 3845)),
      },
      minimize_to_tray: Boolean(els.minimizeToTray.checked),
      theme: currentConfig.theme || "system",
      language: currentConfig.language || "auto",
      stats: currentConfig.stats || { total_images: 0, total_original_bytes: 0, total_saved_bytes: 0 },
    };
  }

  function applyConfigToUi(cfg) {
    currentConfig = {
      ...currentConfig,
      ...cfg,
      watermark: { ...currentConfig.watermark, ...(cfg?.watermark || {}) },
      watch_folder: { ...currentConfig.watch_folder, ...(cfg?.watch_folder || {}) },
      http_api: { ...currentConfig.http_api, ...(cfg?.http_api || {}) },
      stats: { ...currentConfig.stats, ...(cfg?.stats || {}) },
      presets:
        Array.isArray(cfg?.presets) && cfg.presets.length > 0
          ? cfg.presets
          : currentConfig.presets,
    };

    els.outputFormat.value = currentConfig.output_format || "original";
    const q = Math.min(100, Math.max(1, currentConfig.quality ?? 80));
    els.qualitySlider.value = String(q);
    els.qualityValue.textContent = `${q}%`;
    els.maxWidth.value = currentConfig.max_width ? String(currentConfig.max_width) : "";
    els.maxHeight.value = currentConfig.max_height ? String(currentConfig.max_height) : "";
    els.resizeMode.value = currentConfig.resize_mode === "longest-edge" ? "longest-edge" : "fit";
    els.cropAspect.value = currentConfig.crop_aspect || "";
    els.autoTrim.checked = Boolean(currentConfig.auto_trim);
    els.targetSizeKb.value = currentConfig.target_size_kb ? String(currentConfig.target_size_kb) : "";
    const bgHex = normalizeHexInput(currentConfig.jpeg_bg_color);
    els.jpegBgColor.value = bgHex;
    els.jpegBgPicker.value = bgHex;
    els.renamePattern.value = currentConfig.rename_pattern || "{name}";
    els.preserveFolderStructure.checked = currentConfig.preserve_folder_structure !== false;

    if (currentConfig.overwrite_original || currentConfig.output_mode === "overwrite") {
      els.saveModeSelect.value = "overwrite";
    } else if (currentConfig.output_mode === "sibling") {
      els.saveModeSelect.value = "sibling";
    } else {
      els.saveModeSelect.value = "dedicated";
    }

    const pngP = Math.min(6, Math.max(0, currentConfig.png_preset ?? 2));
    els.pngPresetSlider.value = String(pngP);
    els.pngPresetVal.textContent = t("tf.png.val", { val: pngP });

    els.normalizeSrgb.checked = currentConfig.normalize_srgb !== false;
    els.preserveCopyright.checked = Boolean(currentConfig.preserve_copyright);
    els.minimizeToTray.checked = currentConfig.minimize_to_tray !== false;
    els.dssimTarget.value = String(currentConfig.dssim_target ?? 0.006);
    if (currentConfig.target_size_kb && currentConfig.target_size_kb > 0) {
      setCompressionMode("target-kb");
    } else if (currentConfig.dssim_enabled) {
      setCompressionMode("dssim");
    } else {
      setCompressionMode("manual");
    }
    els.srcsetEnabled.checked = Boolean(currentConfig.srcset_enabled);
    els.srcsetWidths.value = (currentConfig.srcset_widths || [480, 768, 1200]).join(", ");

    const wm = currentConfig.watermark;
    els.watermarkEnabled.checked = Boolean(wm.enabled);
    els.wmMode.value = wm.mode || "text";
    els.wmText.value = wm.text ?? "© RustPix";
    els.wmOpacity.value = String(wm.opacity ?? 45);
    els.wmOpacityVal.textContent = `${wm.opacity ?? 45}%`;
    els.wmScale.value = String(wm.scale_percent ?? 18);
    els.wmScaleVal.textContent = `${wm.scale_percent ?? 18}%`;
    els.wmMargin.value = String(wm.margin_px ?? 24);
    els.wmMarginVal.textContent = `${wm.margin_px ?? 24}px`;

    if (wm.image_path) {
      const name = wm.image_path.split(/[\\/]/).pop();
      els.wmImageLabel.textContent = name || wm.image_path;
      els.wmImageLabel.title = wm.image_path;
    } else {
      els.wmImageLabel.textContent = t("tf.wm.noLogo");
      els.wmImageLabel.title = "";
    }
    setWatermarkPosition(wm.position || "bottom-right");

    const wf = currentConfig.watch_folder;
    els.watchEnabled.checked = Boolean(wf.enabled);
    els.watchRecursive.checked = wf.recursive !== false;
    els.watchFolderPath.textContent = wf.folder_path || t("auto.watch.noFolder");
    els.watchFolderPath.title = wf.folder_path || "";

    const apiCfg = currentConfig.http_api;
    els.apiEnabled.checked = Boolean(apiCfg.enabled);
    els.apiPort.value = String(apiCfg.port ?? 3845);
    updateApiSnippets(apiCfg.host || "127.0.0.1", apiCfg.port ?? 3845);

    applyLanguage(currentConfig.language || "auto");
    applyTheme(currentConfig.theme || "system");
    renderUsageStats(currentConfig.stats);
    syncConditionalUi();
    window.RustPixUI?.syncAllSelects();
    renderQuickPresetStrip();
    renderPresetList();
  }

  function scheduleSaveConfig(clearActivePreset = false) {
    if (clearActivePreset) {
      currentConfig.active_preset_id = null;
      renderQuickPresetStrip();
      renderPresetList();
    }
    syncConditionalUi();
    scheduleSamplePreviewRefresh();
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
    els.btnReoptimize.disabled = busy;
    if (els.btnStartBatch) els.btnStartBatch.disabled = busy;
  }

  // --- Results Table (Filter, Sort, Re-optimize, Reveal Folder) ---
  function updateResultCountersAndFooter() {
    let queuedCount = 0;
    let okCount = 0;
    let keptCount = 0;
    let errCount = 0;
    let totalOrig = 0;
    let totalNew = 0;

    for (const item of resultItems) {
      const r = item.res;
      if (r.status === "queued") {
        queuedCount += 1;
      } else if (r.status === "error") {
        errCount += 1;
      } else {
        if (r.kept_original) keptCount += 1;
        else okCount += 1;
        totalOrig += Number(r.original_size || 0);
        totalNew += Number(r.new_size || 0);
      }
    }

    els.countAll.textContent = String(resultItems.length);
    if (els.countQueued) els.countQueued.textContent = String(queuedCount);
    els.countOk.textContent = String(okCount);
    els.countKept.textContent = String(keptCount);
    els.countErr.textContent = String(errCount);

    const hasReoptimizable = resultItems.some(
      (x) => x.res.status !== "queued" && x.res.input_path && x.sourceTag !== "clipboard",
    );
    els.btnReoptimize.classList.toggle("hidden", !hasReoptimizable);

    const hasValidOutput = resultItems.some(
      (x) => x.res.status !== "queued" && x.res.status !== "error" && x.res.output_path,
    );
    els.btnOpenResultsDir.classList.toggle("hidden", !hasValidOutput);

    updateSamplePreviewBanner(queuedCount);

    if (okCount + keptCount === 0) {
      els.summaryFooter.classList.add("hidden");
      return;
    }

    const saved = totalOrig - totalNew;
    const pct = totalOrig > 0 ? (saved / totalOrig) * 100 : 0;
    els.summaryFooter.classList.remove("hidden");
    els.footerStats.innerHTML = `
      <span>${t("footer.count")} <strong>${okCount + keptCount}</strong></span>
      <span>${t("footer.orig")} <strong>${formatBytes(totalOrig)}</strong></span>
      <span>${t("footer.new")} <strong>${formatBytes(totalNew)}</strong></span>
    `;
    els.footerSaved.textContent = t("footer.saved", { size: formatBytes(Math.max(0, saved)), pct: pct.toFixed(1) });
  }

  function buildMetaPills(res, sourceTag) {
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
    return pills.join("");
  }

  function updateSortIndicators() {
    const arrow = sortState.dir === "asc" ? "▲" : "▼";
    els.sortIndName.textContent = sortState.key === "name" ? arrow : "";
    els.sortIndOriginal.textContent = sortState.key === "original" ? arrow : "";
    els.sortIndNew.textContent = sortState.key === "new" ? arrow : "";
    els.sortIndSaved.textContent = sortState.key === "saved" ? arrow : "";
  }

  function renderResultsTable() {
    updateSortIndicators();
    updateResultCountersAndFooter();

    const filtered = resultItems.filter((item) => {
      if (activeFilter === "all") return true;
      if (activeFilter === "queued") return item.res.status === "queued";
      if (activeFilter === "ok") {
        return item.res.status !== "queued" && item.res.status !== "error" && !item.res.kept_original;
      }
      if (activeFilter === "kept_original") {
        return item.res.status !== "queued" && item.res.status !== "error" && Boolean(item.res.kept_original);
      }
      if (activeFilter === "error") return item.res.status === "error";
      return true;
    });

    const sorted = [...filtered].sort((a, b) => {
      const mul = sortState.dir === "asc" ? 1 : -1;
      if (sortState.key === "name") {
        return a.res.file_name.localeCompare(b.res.file_name) * mul;
      }
      if (sortState.key === "original") {
        return ((a.res.original_size || 0) - (b.res.original_size || 0)) * mul;
      }
      if (sortState.key === "new") {
        return ((a.res.new_size || 0) - (b.res.new_size || 0)) * mul;
      }
      if (sortState.key === "saved") {
        return ((a.res.saved_percent || 0) - (b.res.saved_percent || 0)) * mul;
      }
      return (a.order - b.order) * mul;
    });

    els.resultsBody.innerHTML = "";
    if (sorted.length === 0) {
      els.resultsBody.appendChild(els.emptyRow);
      return;
    }

    for (const item of sorted) {
      const { res, sourceTag } = item;
      const tr = document.createElement("tr");
      const isQueued = res.status === "queued";
      const canCompare = isQueued || (res.status !== "error" && Boolean(res.output_path));
      tr.className = canCompare ? "row-clickable" : "";

      let badgeHtml = `<span class="badge badge-neutral">${escapeHtml(res.output_format)}</span>`;
      let savedHtml = "";

      if (isQueued) {
        badgeHtml = `<span class="badge badge-info">${t("tbl.statusQueued")}</span>`;
        savedHtml = `<span style="color:var(--text-muted);font-size:12px;">${t("tbl.awaitingConfirm")}</span>`;
      } else if (res.status === "error") {
        badgeHtml = `<span class="badge badge-danger">${t("tbl.statusError")}</span>`;
        savedHtml = `<span style="color:var(--danger-text);font-size:12px;">${escapeHtml(res.error || t("tbl.statusFailed"))}</span>`;
      } else if (res.kept_original) {
        badgeHtml = `<span class="badge badge-warn">${t("tbl.statusKept")}</span>`;
        savedHtml = `<span class="tabular-nums" style="color:var(--warning-text);font-weight:600;">0.0%</span>`;
      } else {
        const pct = Number(res.saved_percent || 0);
        const color = pct > 0 ? "var(--success-text)" : "var(--text-secondary)";
        savedHtml = `<span class="tabular-nums" style="color:${color};font-weight:700;">${pct.toFixed(1)}%</span>`;
      }

      const metaPills =
        isQueued && res.original_format
          ? `<span class="badge badge-neutral">${escapeHtml(res.original_format)}</span>`
          : res.status !== "error"
            ? buildMetaPills(res, sourceTag)
            : "";
      const copyImgBtn =
        !isQueued && canCompare
          ? `<button type="button" class="btn btn-sm btn-copy-img" title="${t("tbl.btnCopyTitle")}">${t("tbl.btnCopy")}</button>`
          : "";
      const copyB64Btn =
        !isQueued && canCompare
          ? `<button type="button" class="btn btn-sm btn-copy-b64" title="${t("tbl.btnB64Title")}">B64</button>`
          : "";
      const exifBtn = res.input_path
        ? `<button type="button" class="btn btn-sm btn-exif" title="${t("tbl.btnExifTitle")}">EXIF</button>`
        : "";
      const revealBtn =
        !isQueued && canCompare
          ? `<button type="button" class="btn btn-sm btn-reveal" title="${t("tbl.btnRevealTitle")}">${t("tbl.btnReveal")}</button>`
          : "";
      const compareBtn = canCompare
        ? `<button type="button" class="btn btn-sm btn-primary btn-compare">${isQueued ? t("tbl.btnPreview") : t("tbl.btnCompare")}</button>`
        : "";
      const removeQueueBtn = isQueued
        ? `<button type="button" class="btn btn-sm btn-danger-soft btn-remove-queue" title="${t("tbl.btnRemoveQueueTitle")}">×</button>`
        : "";
      const copySrcsetBtn =
        !isQueued && res.srcset_attr
          ? `<button type="button" class="btn btn-sm btn-copy-srcset" title="${t("tbl.btnCopySrcsetTitle")}">srcset</button>`
          : "";

      tr.innerHTML = `
        <td style="max-width:340px;">
          <div style="display:flex;align-items:center;gap:7px;min-width:0;">
            <span class="truncate" style="font-weight:600;color:var(--text-primary);" title="${escapeHtml(res.output_path || res.input_path)}">${escapeHtml(res.file_name)}</span>
            ${badgeHtml}
          </div>
          ${metaPills ? `<div class="meta-pills">${metaPills}</div>` : ""}
        </td>
        <td class="text-right tabular-nums" style="color:var(--text-secondary);">${formatBytes(res.original_size)}</td>
        <td class="text-right tabular-nums" style="font-weight:600;color:var(--text-primary);">${res.status === "error" || isQueued ? "—" : formatBytes(res.new_size)}</td>
        <td class="text-right">${savedHtml}</td>
        <td class="text-right">
          <div class="inline-group" style="justify-content:flex-end;gap:5px;">${copySrcsetBtn}${copyImgBtn}${copyB64Btn}${exifBtn}${revealBtn}${compareBtn}${removeQueueBtn}</div>
        </td>
      `;

      if (canCompare) {
        tr.addEventListener("click", (e) => {
          if (
            e.target.closest(".btn-copy-srcset") ||
            e.target.closest(".btn-copy-img") ||
            e.target.closest(".btn-copy-b64") ||
            e.target.closest(".btn-exif") ||
            e.target.closest(".btn-reveal") ||
            e.target.closest(".btn-remove-queue")
          ) {
            return;
          }
          if (isQueued && res.input_path) {
            samplePreviewPath = res.input_path;
            refreshSamplePreview(res.input_path);
          }
          openCompareModal(res);
        });
      }

      const removeBtnEl = tr.querySelector(".btn-remove-queue");
      removeBtnEl?.addEventListener("click", (e) => {
        e.stopPropagation();
        resultItems = resultItems.filter((x) => x !== item);
        if (samplePreviewPath === res.input_path) {
          const nextQueued = resultItems.find((x) => x.res.status === "queued" && x.res.input_path);
          samplePreviewPath = nextQueued ? nextQueued.res.input_path : null;
          samplePreviewCache = null;
          if (samplePreviewPath) refreshSamplePreview(samplePreviewPath);
        }
        renderResultsTable();
      });

      if (res.srcset_attr) {
        const copyBtn = tr.querySelector(".btn-copy-srcset");
        copyBtn?.addEventListener("click", async (e) => {
          e.stopPropagation();
          try {
            await navigator.clipboard.writeText(res.srcset_attr);
            const old = copyBtn.textContent;
            copyBtn.textContent = t("tbl.btnCopied");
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
          copyImgBtnEl.textContent = t("tbl.btnCopied");
          showToast(t("toast.copyImg", { name: res.file_name }), "success");
          setTimeout(() => { copyImgBtnEl.textContent = old; }, 1200);
        } catch (err) {
          showToast(t("toast.copyImgErr", { err }), "error");
        }
      });

      const copyB64BtnEl = tr.querySelector(".btn-copy-b64");
      copyB64BtnEl?.addEventListener("click", async (e) => {
        e.stopPropagation();
        if (!invoke) return;
        try {
          const dataUri = await invoke("get_file_base64_data_uri", { path: res.output_path });
          await navigator.clipboard.writeText(dataUri);
          const old = copyB64BtnEl.textContent;
          copyB64BtnEl.textContent = "OK!";
          showToast(t("toast.copyB64", { name: res.file_name }), "success");
          setTimeout(() => { copyB64BtnEl.textContent = old; }, 1200);
        } catch (err) {
          showToast(t("toast.copyB64Err", { err }), "error");
        }
      });

      const exifBtnEl = tr.querySelector(".btn-exif");
      exifBtnEl?.addEventListener("click", (e) => {
        e.stopPropagation();
        openExifModal(res);
      });

      const revealBtnEl = tr.querySelector(".btn-reveal");
      revealBtnEl?.addEventListener("click", async (e) => {
        e.stopPropagation();
        if (!invoke) return;
        try {
          await invoke("reveal_in_explorer", { path: res.output_path });
        } catch (err) {
          showToast(t("toast.openDirErr", { err }), "error");
        }
      });

      els.resultsBody.appendChild(tr);
    }
  }

  function addResultItem(res, { sourceTag = null } = {}) {
    if (sourceTag !== "clipboard" && sourceTag !== "watch" && res.input_path) {
      const existing = resultItems.find(
        (x) => x.res.input_path === res.input_path && x.sourceTag !== "clipboard",
      );
      if (existing) {
        existing.res = res;
        existing.sourceTag = sourceTag;
        renderResultsTable();
        return;
      }
    }
    orderCounter += 1;
    resultItems.push({ res, sourceTag, relDir: null, sourceRoot: null, order: orderCounter });
    renderResultsTable();
  }

  function clearResults() {
    resultItems = [];
    samplePreviewPath = null;
    samplePreviewCache = null;
    clearTimeout(samplePreviewTimer);
    renderResultsTable();
  }

  async function reoptimizeCurrentList() {
    if (isProcessing) return;
    const queueItems = [];
    const seen = new Set();
    for (const item of resultItems) {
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

  async function openLatestResultsDir() {
    if (!invoke) return;
    let targetDir = null;
    for (let i = resultItems.length - 1; i >= 0; i -= 1) {
      const out = resultItems[i].res?.output_path;
      if (out) {
        targetDir = parentDirOf(out);
        if (targetDir) break;
      }
    }
    if (!targetDir && els.saveModeSelect.value === "dedicated") {
      targetDir = currentConfig.output_dir || defaultOutputDir || null;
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
  }

  // --- Presets (Quick Strip + Full Card Grid) ---
  function summarizePresetSettings(s) {
    const tags = [];
    const fmtMap = {
      original: t("opt.fmtShort.original"),
      auto: t("opt.fmtShort.auto"),
      jpeg: "JPEG",
      png: "PNG",
      webp: "WebP",
      avif: "AVIF",
    };
    tags.push(fmtMap[s.output_format] || s.output_format);
    if (s.target_size_kb) tags.push(`≤${s.target_size_kb}KB`);
    else tags.push(s.dssim_enabled ? `DSSIM ${s.dssim_target}` : `Q${s.quality}`);
    if (s.max_width || s.max_height) tags.push(`Max ${s.max_width || "∞"}×${s.max_height || "∞"}`);
    if (s.crop_aspect) tags.push(`Crop ${s.crop_aspect}`);
    if (s.auto_trim) tags.push("Trim");
    if (s.srcset_enabled && Array.isArray(s.srcset_widths)) tags.push(`srcset ×${s.srcset_widths.length}`);
    if (s.watermark?.enabled) tags.push("Watermark");
    if (s.preserve_copyright) tags.push("Copyright");
    return tags;
  }

  function applyPreset(preset) {
    const s = preset.settings || {};
    const base = readOptionsFromUi();
    const next = {
      ...base,
      ...s,
      watermark: { ...currentConfig.watermark, ...(s.watermark || {}) },
      active_preset_id: preset.id,
    };
    if (next.overwrite_original) {
      next.output_mode = "overwrite";
    } else if (next.output_mode === "overwrite") {
      next.output_mode = "dedicated";
    }
    applyConfigToUi(next);
    scheduleSaveConfig(false);
    showToast(t("toast.presetApplied", { name: getPresetDisplayName(preset) }), "success");
  }

  function renderQuickPresetStrip() {
    if (!els.quickPresetStrip) return;
    const list = currentConfig.presets || DEFAULT_PRESETS;
    els.quickPresetStrip.innerHTML = "";
    for (const preset of list.slice(0, 6)) {
      const btn = document.createElement("button");
      btn.type = "button";
      btn.className = `preset-chip ${currentConfig.active_preset_id === preset.id ? "active" : ""}`;
      btn.textContent = getPresetDisplayName(preset);
      btn.title = getPresetDisplayDesc(preset) || getPresetDisplayName(preset);
      btn.addEventListener("click", () => applyPreset(preset));
      els.quickPresetStrip.appendChild(btn);
    }
  }

  function duplicatePreset(preset) {
    const id = `custom-${Date.now()}`;
    const displayName = getPresetDisplayName(preset);
    const displayDesc = getPresetDisplayDesc(preset);
    const copy = {
      id,
      name: `${displayName} ${t("pre.copySuffix")}`,
      description: displayDesc || t("pre.dupDescFallback"),
      builtin: false,
      settings: structuredClone(preset.settings || {}),
    };
    currentConfig.presets = [...(currentConfig.presets || DEFAULT_PRESETS), copy];
    renderQuickPresetStrip();
    renderPresetList();
    scheduleSaveConfig(false);
    showToast(t("toast.presetDuplicated", { name: displayName }), "success");
  }

  async function deleteCustomPreset(id) {
    const preset = (currentConfig.presets || []).find((p) => p.id === id);
    const ok = await window.RustPixUI.confirm({
      title: t("dlg.delPresetTitle"),
      message: t("dlg.delPresetMsg", { name: preset ? getPresetDisplayName(preset) : id }),
      tone: "danger",
      confirmText: t("dlg.delPresetBtn"),
    });
    if (!ok) return;

    currentConfig.presets = (currentConfig.presets || []).filter((p) => p.builtin || p.id !== id);
    if (currentConfig.active_preset_id === id) {
      currentConfig.active_preset_id = null;
    }
    renderQuickPresetStrip();
    renderPresetList();
    scheduleSaveConfig(false);
    showToast(t("toast.presetDeleted"), "info");
  }

  function renderPresetList() {
    if (!els.presetList) return;
    const list = currentConfig.presets || DEFAULT_PRESETS;
    els.presetList.innerHTML = "";

    for (const preset of list) {
      const isActive = currentConfig.active_preset_id === preset.id;
      const card = document.createElement("div");
      card.className = `preset-card ${isActive ? "active" : ""}`;

      const tagsHtml = summarizePresetSettings(preset.settings || {})
        .map((tag) => `<span class="badge badge-neutral tabular-nums">${escapeHtml(tag)}</span>`)
        .join("");

      const originBadge = preset.builtin
        ? `<span class="badge badge-info">${t("pre.defaultBadge")}</span>`
        : `<span class="badge badge-violet">${t("pre.customBadge")}</span>`;

      const delBtnHtml = preset.builtin
        ? ""
        : `<button type="button" class="btn btn-sm btn-danger-soft btn-del-preset">${t("pre.del")}</button>`;

      card.innerHTML = `
        <div>
          <div style="display:flex;align-items:center;justify-content:space-between;gap:8px;">
            <strong style="font-size:14px;color:var(--text-primary);">${escapeHtml(getPresetDisplayName(preset))}</strong>
            <div class="inline-group" style="gap:4px;">
              ${isActive ? `<span class="badge badge-success">${t("pre.inUse")}</span>` : ""}
              ${originBadge}
            </div>
          </div>
          <p style="margin:6px 0 0;font-size:12px;color:var(--text-muted);">${escapeHtml(getPresetDisplayDesc(preset))}</p>
          <div class="meta-pills" style="margin-top:8px;">${tagsHtml}</div>
        </div>
        <div class="inline-group" style="justify-content:flex-end;gap:6px;padding-top:4px;border-top:1px solid var(--border-subtle);">
          <button type="button" class="btn btn-sm btn-dup-preset">${t("pre.dup")}</button>
          ${delBtnHtml}
          <button type="button" class="btn btn-sm btn-primary btn-apply-preset">${t("pre.apply")}</button>
        </div>
      `;

      card.querySelector(".btn-apply-preset")?.addEventListener("click", () => {
        applyPreset(preset);
        switchView("optimize");
      });
      card.querySelector(".btn-dup-preset")?.addEventListener("click", () => duplicatePreset(preset));
      card.querySelector(".btn-del-preset")?.addEventListener("click", () => deleteCustomPreset(preset.id));

      els.presetList.appendChild(card);
    }
  }

  function saveNewCustomPreset() {
    const name = els.newPresetName.value.trim();
    if (!name) {
      showToast(t("toast.presetNeedName"), "error");
      return;
    }
    const desc = els.newPresetDesc.value.trim() || t("pre.savedDescFallback");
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
        max_height: opts.max_height,
        resize_mode: opts.resize_mode,
        crop_aspect: opts.crop_aspect,
        auto_trim: opts.auto_trim,
        target_size_kb: opts.target_size_kb,
        jpeg_bg_color: opts.jpeg_bg_color,
        rename_pattern: opts.rename_pattern,
        preserve_folder_structure: opts.preserve_folder_structure,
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
    renderQuickPresetStrip();
    renderPresetList();
    scheduleSaveConfig(false);
    showToast(t("toast.presetSaved", { name }), "success");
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
    watchRunning = Boolean(st.active);

    if (st.error) {
      els.headerWatchDot.className = "dot dot-err";
      els.headerWatchText.textContent = t("auto.watch.pillErr");
      els.pillWatchNav.title = els.headerWatchText.textContent;
      els.watchStatusBadge.innerHTML = `<span style="color:var(--danger-text);font-weight:600;">${escapeHtml(st.error)}</span>`;
      syncConditionalUi();
      return;
    }

    if (st.active) {
      const folderName = (st.folder_path || "").split(/[\\/]/).pop() || "Folder";
      els.headerWatchDot.className = "dot dot-ok";
      els.headerWatchText.textContent = t("auto.watch.pillActive", { name: folderName, count: st.processed_count });
      els.pillWatchNav.title = els.headerWatchText.textContent;
      els.watchStatusBadge.innerHTML = `<span style="color:var(--success-text);font-weight:700;">${t("auto.watch.activeHtml")}</span> &bull; ${t("auto.watch.activeCount", { count: st.processed_count })}`;
    } else {
      els.headerWatchDot.className = "dot dot-idle";
      els.headerWatchText.textContent = t("auto.watch.pillOff");
      els.pillWatchNav.title = els.headerWatchText.textContent;
      els.watchStatusBadge.textContent =
        st.processed_count > 0 ? t("auto.watch.paused", { count: st.processed_count }) : t("auto.watch.waiting");
    }
    syncConditionalUi();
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
      if (status.active) showToast(t("toast.watchEnabled"), "success");
    } catch (err) {
      els.watchEnabled.checked = false;
      currentConfig.watch_folder.enabled = false;
      renderWatchStatus({
        active: false,
        folder_path: watch.folder_path,
        recursive: watch.recursive,
        processed_count: 0,
        error: String(err),
      });
      showToast(`Watch Folder: ${err}`, "error");
    }
  }

  // --- Local HTTP API UI ---
  function renderApiStatus(st) {
    if (!st) return;
    els.apiEnabled.checked = Boolean(st.active);
    if (st.port) els.apiPort.value = String(st.port);
    updateApiSnippets(st.host || "127.0.0.1", st.port || 3845);
    apiRunning = Boolean(st.active);

    if (st.error) {
      els.headerApiDot.className = "dot dot-err";
      els.headerApiText.textContent = t("auto.api.pillErr");
      els.pillApiNav.title = els.headerApiText.textContent;
      els.apiStatusBadge.innerHTML = `<span style="color:var(--danger-text);font-weight:600;">${escapeHtml(st.error)}</span>`;
      syncConditionalUi();
      return;
    }

    if (st.active) {
      els.headerApiDot.className = "dot dot-info";
      els.headerApiText.textContent = t("auto.api.pillActive", { port: st.port, count: st.request_count });
      els.pillApiNav.title = els.headerApiText.textContent;
      els.apiStatusBadge.innerHTML = `<span style="color:var(--info-text);font-weight:700;">${t("auto.api.runningHtml")}</span> &bull; ${st.request_count} request`;
    } else {
      els.headerApiDot.className = "dot dot-idle";
      els.headerApiText.textContent = t("auto.api.pillOff");
      els.pillApiNav.title = els.headerApiText.textContent;
      els.apiStatusBadge.textContent = t("auto.api.off");
    }
    syncConditionalUi();
  }

  async function syncHttpApi() {
    if (!invoke) return;
    const opts = readOptionsFromUi();
    currentConfig = opts;
    try {
      const status = await invoke("configure_http_api", { api: opts.http_api, options: opts });
      renderApiStatus(status);
      if (status.active) {
        showToast(t("toast.apiListening", { url: status.url }), "success");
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

  async function testLocalApiHealth() {
    const port = Math.min(65535, Math.max(1024, parseInt(els.apiPort.value, 10) || 3845));
    const host = currentConfig.http_api?.host || "127.0.0.1";
    const url = `http://${host}:${port}/health`;
    try {
      const resp = await fetch(url);
      if (!resp.ok) throw new Error(`HTTP ${resp.status}`);
      const data = await resp.json();
      showToast(t("toast.apiHealthy", { app: data.app, ver: data.version }), "success");
    } catch (err) {
      showToast(t("toast.apiConnectErr", { url, err }), "error");
    }
  }

  // --- Clipboard Paste ---
  async function handleClipboardPaste() {
    if (!invoke) {
      showToast(t("toast.clipNeedTauri"), "error");
      return;
    }
    if (isProcessing) return;

    setBusyState(true);
    try {
      const options = readOptionsFromUi();
      const res = await invoke("optimize_clipboard", { options });
      switchView("optimize");
      addResultItem(res, { sourceTag: "clipboard" });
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
    cmpState.currentRes = res;
    cmpState.splitScreenRatio = 0.5;
    cmpState.panX = 0;
    cmpState.panY = 0;

    // Seed Live Tuning bar from current settings / result
    const fmt = (currentConfig.output_format || "original") === "auto" ? "original" : (currentConfig.output_format || "original");
    els.cmpLiveFormat.value = fmt;
    const initQ = res.used_quality > 0 ? res.used_quality : (currentConfig.quality ?? 80);
    els.cmpLiveQuality.value = String(initQ);
    els.cmpLiveQval.textContent = `${initQ}%`;
    els.cmpLiveKb.value = currentConfig.target_size_kb ? String(currentConfig.target_size_kb) : "";
    els.cmpLiveResult.textContent = `${formatBytes(res.new_size)} (${res.saved_percent.toFixed(1)}%)`;

    els.compareModal.classList.remove("hidden");
    els.cmpLoading.classList.remove("hidden");
    els.cmpLoading.textContent = t("cmp.loading");
    els.cmpCanvas.classList.add("hidden");
    els.cmpDivider.classList.add("hidden");

    els.cmpTitle.textContent = res.file_name;
    if (res.status === "queued") {
      els.cmpMeta.textContent = `${formatBytes(res.original_size)} • ${t("cmp.liveTempRam")}`;
      els.cmpLiveResult.textContent = t("cmp.liveCalculating");
    } else {
      const dssimTxt =
        typeof res.measured_dssim === "number" ? ` • DSSIM ${res.measured_dssim.toFixed(4)}` : "";
      els.cmpMeta.textContent = `${formatBytes(res.original_size)} → ${formatBytes(res.new_size)} (${res.saved_percent.toFixed(1)}%)${dssimTxt}`;
    }

    try {
      let preview;
      if (res.status === "queued") {
        if (samplePreviewCache && samplePreviewCache.input_path === res.input_path) {
          preview = samplePreviewCache;
        } else {
          preview = await invoke("preview_live_comparison", {
            inputPath: res.input_path,
            options: readOptionsFromUi(),
          });
          samplePreviewCache = { ...preview, input_path: res.input_path };
        }
        const dssimTxt =
          typeof preview.measured_dssim === "number"
            ? ` • DSSIM ${preview.measured_dssim.toFixed(4)}`
            : "";
        els.cmpMeta.textContent = `${formatBytes(preview.original_size)} → ${formatBytes(preview.new_size)} (${preview.saved_percent.toFixed(1)}%)${dssimTxt} [${t("cmp.tempTag")}]`;
        els.cmpLiveResult.textContent = `${preview.output_format} Q${preview.used_quality} → ${formatBytes(preview.new_size)} (${preview.saved_percent.toFixed(1)}%)`;
        if (preview.used_quality > 0) {
          els.cmpLiveQuality.value = String(preview.used_quality);
          els.cmpLiveQval.textContent = `${preview.used_quality}%`;
          updateSliderFill(els.cmpLiveQuality);
        }
      } else {
        preview = await invoke("get_comparison_preview", {
          inputPath: res.input_path,
          outputPath: res.output_path,
        });
      }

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
      els.cmpLoading.textContent = t("cmp.loadErr", { err });
    }
  }

  function scheduleLivePreview() {
    if (!invoke || !cmpState.open || !cmpState.currentRes?.input_path) return;
    clearTimeout(livePreviewTimer);
    els.cmpLiveResult.textContent = t("cmp.liveCalculating");
    livePreviewTimer = setTimeout(async () => {
      try {
        const opts = readOptionsFromUi();
        opts.output_format = els.cmpLiveFormat.value || "original";
        opts.quality = Math.min(100, Math.max(1, parseInt(els.cmpLiveQuality.value, 10) || 80));
        const kbVal = parseInt(els.cmpLiveKb.value.trim(), 10);
        opts.target_size_kb = Number.isFinite(kbVal) && kbVal > 0 ? kbVal : null;
        opts.dssim_enabled = false;

        const live = await invoke("preview_live_optimize", {
          inputPath: cmpState.currentRes.input_path,
          options: opts,
        });
        if (!cmpState.open) return;
        els.cmpAfterImg.src = live.after_data_url;
        els.cmpLiveResult.textContent = `${live.output_format} Q${live.used_quality} → ${formatBytes(live.new_size)} (${live.saved_percent.toFixed(1)}%)`;
        els.cmpMeta.textContent = `${formatBytes(live.original_size)} → ${formatBytes(live.new_size)} (${live.saved_percent.toFixed(1)}%) [Live]`;
      } catch (err) {
        els.cmpLiveResult.textContent = t("cmp.liveErr", { err });
      }
    }, 180);
  }

  function closeCompareModal() {
    cmpState.open = false;
    cmpState.currentRes = null;
    cmpState.draggingSplit = false;
    cmpState.panning = false;
    clearTimeout(livePreviewTimer);
    els.compareModal.classList.add("hidden");
    els.cmpAfterImg.src = "";
    els.cmpBeforeImg.src = "";
  }

  // --- EXIF / GPS Metadata Inspector Modal ---
  async function openExifModal(res) {
    if (!invoke || !res?.input_path) return;
    els.exifModal.classList.remove("hidden");
    els.exifTitle.textContent = t("exif.titleFile", { name: res.file_name });
    els.exifGpsAlert.classList.add("hidden");
    els.exifSummaryGrid.innerHTML = `<div class="shortcut-item"><span>${t("exif.loading")}</span></div>`;
    els.exifTagsBody.innerHTML = "";

    try {
      const info = await invoke("inspect_image_metadata", { path: res.input_path });
      els.exifGpsAlert.classList.toggle("hidden", !info.has_gps);
      const summaryItems = [
        [t("exif.kFormat"), `${info.format} (${info.width}×${info.height})`],
        [t("exif.kSize"), formatBytes(info.file_size)],
        [t("exif.kIcc"), info.has_icc ? t("exif.vYes", { size: formatBytes(info.icc_size) }) : t("exif.vNo")],
        [t("exif.kOrient"), info.orientation ? `Orientation ${info.orientation}` : t("exif.vOrientStd")],
        [t("exif.kCam"), [info.camera_make, info.camera_model].filter(Boolean).join(" ") || t("exif.vEmpty")],
        [t("exif.kDate"), info.date_taken || t("exif.vEmpty")],
        [t("exif.kAuthor"), info.artist || t("exif.vEmpty")],
        [t("exif.kCopy"), info.copyright || t("exif.vEmpty")],
      ];
      els.exifSummaryGrid.innerHTML = summaryItems
        .map(([k, v]) => `<div class="shortcut-item"><span style="color:var(--text-muted);">${escapeHtml(k)}</span><strong>${escapeHtml(v)}</strong></div>`)
        .join("");

      if (info.tags && info.tags.length > 0) {
        els.exifTagsBody.innerHTML = info.tags
          .map((tag) => `<tr><td style="font-weight:600;width:36%;">${escapeHtml(tag.tag)}</td><td style="word-break:break-word;">${escapeHtml(tag.value)}</td></tr>`)
          .join("");
      } else {
        els.exifTagsBody.innerHTML = `<tr><td colspan="2" class="empty-cell" style="padding:18px !important;">${t("exif.none")}</td></tr>`;
      }
    } catch (err) {
      els.exifSummaryGrid.innerHTML = `<div class="shortcut-item"><span style="color:var(--danger-text);">${escapeHtml(String(err))}</span></div>`;
    }
  }

  function closeExifModal() {
    els.exifModal.classList.add("hidden");
  }

  els.exifClose.addEventListener("click", closeExifModal);
  els.exifModal.addEventListener("click", (e) => {
    if (e.target === els.exifModal) closeExifModal();
  });

  els.cmpLiveFormat.addEventListener("change", scheduleLivePreview);
  els.cmpLiveQuality.addEventListener("input", () => {
    els.cmpLiveQval.textContent = `${els.cmpLiveQuality.value}%`;
    updateSliderFill(els.cmpLiveQuality);
    scheduleLivePreview();
  });
  els.cmpLiveKb.addEventListener("input", scheduleLivePreview);
  els.cmpLiveApply.addEventListener("click", () => {
    els.outputFormat.value = els.cmpLiveFormat.value || "original";
    els.qualitySlider.value = els.cmpLiveQuality.value;
    els.qualityValue.textContent = `${els.cmpLiveQuality.value}%`;
    const kbVal = parseInt(els.cmpLiveKb.value.trim(), 10);
    if (Number.isFinite(kbVal) && kbVal > 0) {
      els.targetSizeKb.value = String(kbVal);
      setCompressionMode("target-kb");
    } else {
      els.targetSizeKb.value = "";
      setCompressionMode("manual");
    }
    window.RustPixUI?.syncAllSelects();
    scheduleSaveConfig(true);
    closeCompareModal();
    const hasQueued = resultItems.some((x) => x.res.status === "queued");
    showToast(
      hasQueued
        ? t("toast.liveAppliedQueued")
        : t("toast.liveApplied"),
      "success",
    );
  });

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

  els.cmpBgSwitcher.querySelectorAll(".cmp-bg-btn").forEach((btn) => {
    btn.addEventListener("click", () => {
      const bg = btn.dataset.bg;
      els.cmpBgSwitcher.querySelectorAll(".cmp-bg-btn").forEach((b) => {
        b.classList.toggle("active", b === btn);
      });
      els.cmpStage.classList.remove("stage-checker", "stage-dark", "stage-light");
      els.cmpStage.classList.add(
        bg === "dark" ? "stage-dark" : bg === "light" ? "stage-light" : "stage-checker",
      );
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

  els.cmpStage.addEventListener(
    "wheel",
    (e) => {
      if (!cmpState.open) return;
      e.preventDefault();
      const factor = e.deltaY < 0 ? 1.15 : 1 / 1.15;
      setCompareZoom(cmpState.zoom * factor);
    },
    { passive: false },
  );

  // --- Staging Queue, Temporary Sample Preview & Batch Optimization Pipeline ---
  function updateSamplePreviewBanner(queuedCount) {
    if (!els.samplePreviewCard) return;
    if (queuedCount === 0) {
      els.samplePreviewCard.classList.add("hidden");
      return;
    }
    els.samplePreviewCard.classList.remove("hidden");
    els.btnStartBatch.textContent = t("sample.startCount", { count: queuedCount });
    els.btnStartBatch.disabled = isProcessing;
  }

  function scheduleSamplePreviewRefresh() {
    if (!invoke || isProcessing) return;
    const hasQueued = resultItems.some((x) => x.res.status === "queued" && x.res.input_path);
    if (!hasQueued) return;
    clearTimeout(samplePreviewTimer);
    samplePreviewTimer = setTimeout(() => {
      refreshSamplePreview(samplePreviewPath);
    }, 260);
  }

  async function refreshSamplePreview(pathOverride = null) {
    if (!invoke) return;
    const queuedItem = pathOverride
      ? resultItems.find((x) => x.res.input_path === pathOverride)
      : resultItems.find((x) => x.res.status === "queued" && x.res.input_path);
    const fallbackItem = queuedItem || resultItems.find((x) => x.res.status === "queued" && x.res.input_path);
    if (!fallbackItem) {
      samplePreviewPath = null;
      samplePreviewCache = null;
      els.samplePreviewCard.classList.add("hidden");
      return;
    }

    const targetPath = fallbackItem.res.input_path;
    samplePreviewPath = targetPath;
    els.samplePreviewCard.classList.remove("hidden");
    els.samplePreviewName.textContent = fallbackItem.res.file_name;
    els.samplePreviewName.title = targetPath;
    els.samplePreviewStats.textContent = t("sample.loadingFile", { name: fallbackItem.res.file_name });

    try {
      const live = await invoke("preview_live_comparison", {
        inputPath: targetPath,
        options: readOptionsFromUi(),
      });
      if (samplePreviewPath !== targetPath) return;
      samplePreviewCache = { ...live, input_path: targetPath };
      els.samplePreviewThumb.src = live.after_data_url || live.before_data_url;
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
      els.samplePreviewStats.textContent = statusTxt;
    } catch (err) {
      if (samplePreviewPath !== targetPath) return;
      els.samplePreviewStats.textContent = t("sample.error", { err });
    }
  }

  async function enqueueInputPaths(paths) {
    if (!invoke) {
      await window.RustPixUI.alert({
        title: t("dlg.previewModeTitle"),
        message: t("dlg.previewModeScanMsg"),
        tone: "info",
      });
      return;
    }
    if (!paths || paths.length === 0 || isProcessing) return;

    switchView("optimize");
    try {
      const scanned = await invoke("scan_input_paths", {
        paths,
        options: readOptionsFromUi(),
      });
      if (!Array.isArray(scanned) || scanned.length === 0) {
        showToast(t("toast.scanNone"), "info");
        return;
      }

      let addedCount = 0;
      let firstNewPath = null;
      for (const item of scanned) {
        if (!item.input_path) continue;
        const alreadyInList = resultItems.some(
          (x) => x.res.input_path === item.input_path && x.res.status === "queued",
        );
        if (alreadyInList) continue;

        if (!firstNewPath) firstNewPath = item.input_path;
        addedCount += 1;
        orderCounter += 1;
        resultItems.push({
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
            kept_original: false,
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
          order: orderCounter,
        });
      }

      renderResultsTable();

      if (addedCount > 0) {
        if (!samplePreviewPath) {
          samplePreviewPath = firstNewPath;
        }
        refreshSamplePreview(samplePreviewPath);
        showToast(
          t("toast.enqueued", { count: addedCount }),
          "info",
        );
      } else {
        showToast(t("toast.alreadyQueued"), "info");
      }
    } catch (err) {
      console.error("scan_input_paths failed:", err);
      showToast(t("toast.scanErr", { err }), "error");
    }
  }

  async function startQueuedBatch() {
    if (isProcessing) return;
    const queuedItems = [];
    for (const item of resultItems) {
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

  function describeOutputDestination(opts) {
    if (opts.overwrite_original || opts.output_mode === "overwrite") {
      return t("dlg.destOverwrite");
    }
    if (opts.output_mode === "sibling") {
      return t("dlg.destSibling");
    }
    const dir = opts.output_dir || defaultOutputDir || t("opt.dedicatedDefaultShort");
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
    if (opts.crop_aspect) parts.push(`Crop ${opts.crop_aspect}`);
    if (opts.auto_trim) parts.push("Auto-Trim");
    if (opts.watermark?.enabled) parts.push("Watermark");
    if (opts.srcset_enabled) parts.push("srcset");
    return parts.join(" • ");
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
    if (isOverwrite) {
      lines.push(t("dlg.overwriteDangerNote"));
    }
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
      await window.RustPixUI.alert({
        title: t("dlg.previewModeTitle"),
        message: t("dlg.previewModeOptMsg"),
        tone: "info",
      });
      return;
    }
    if ((!paths || paths.length === 0) && (!queueItems || queueItems.length === 0)) return;
    if (isProcessing) return;

    switchView("optimize");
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

    els.progressPanel.classList.remove("hidden");
    els.btnCancelBatch.classList.remove("hidden");
    els.btnCancelBatch.disabled = false;
    els.progressLabel.textContent = t("prog.scanning");
    els.progressCount.textContent = "0 / 0";
    els.progressBar.style.width = "0%";

    try {
      const summary = await invoke("optimize_images", {
        paths: paths || [],
        queueItems,
        options,
      });
      if (summary && summary.total_files === 0) {
        els.progressLabel.textContent = t("prog.noValid");
      } else if (summary?.cancelled) {
        els.progressLabel.textContent = t("prog.cancelled", {
          done: summary.succeeded + summary.kept_original,
          total: summary.total_files,
        });
      } else if (summary) {
        els.progressLabel.textContent = t("prog.done", { sec: (summary.elapsed_ms / 1000).toFixed(2) });
        els.progressBar.style.width = "100%";
      }
    } catch (err) {
      console.error("optimize_images failed:", err);
      els.progressLabel.textContent = t("prog.error", { err });
    } finally {
      els.btnCancelBatch.classList.add("hidden");
      setBusyState(false);
      updateResultCountersAndFooter();
    }
  }

  async function pickCustomOutputDir() {
    if (!invoke) return;
    try {
      const folder = await invoke("pick_folder");
      if (folder) {
        currentConfig.output_dir = folder;
        els.saveModeSelect.value = "dedicated";
        window.RustPixUI?.syncSelect(els.saveModeSelect);
        scheduleSaveConfig(false);
        showToast(t("toast.pickDir", { dir: folder }), "success");
      }
    } catch (err) {
      showToast(t("toast.pickDirErr", { err }), "error");
    }
  }

  async function pickImagesDialog() {
    if (!invoke || isProcessing) return;
    try {
      const files = await invoke("pick_files");
      if (files && files.length > 0) enqueueInputPaths(files);
    } catch (err) {
      console.error("pick_files error:", err);
    }
  }

  async function pickFolderDialog() {
    if (!invoke || isProcessing) return;
    try {
      const folder = await invoke("pick_folder");
      if (folder) enqueueInputPaths([folder]);
    } catch (err) {
      console.error("pick_folder error:", err);
    }
  }

  // --- Tauri Events ---
  async function initTauriEvents() {
    if (!listen || !getCurrentWebview) return;

    await listen("optimization-started", (event) => {
      const total = event.payload?.total ?? 0;
      els.progressPanel.classList.remove("hidden");
      els.progressLabel.textContent = total > 0 ? t("prog.parallel") : t("prog.none");
      els.progressCount.textContent = `0 / ${total}`;
      els.progressBar.style.width = "0%";
    });

    await listen("optimization-progress", (event) => {
      const { completed, total, result } = event.payload || {};
      if (result) addResultItem(result);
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
          els.progressLabel.textContent = t("prog.cancelled", {
            done: summary.succeeded + summary.kept_original,
            total: summary.total_files,
          });
        } else {
          els.progressLabel.textContent = t("prog.doneSummary", {
            total: summary.total_files,
            sec: (summary.elapsed_ms / 1000).toFixed(2),
          });
          els.progressBar.style.width = "100%";
        }
      }
    });

    await listen("clipboard-tray-processed", (event) => {
      const res = event.payload;
      if (!res) return;
      addResultItem(res, { sourceTag: "clipboard" });
      showToast(t("toast.trayClipDone", { pct: res.saved_percent.toFixed(1) }), "success");
    });

    await listen("clipboard-tray-error", (event) => {
      showToast(t("toast.trayClipErr", { err: event.payload }), "error");
    });

    await listen("watch-status", (event) => {
      renderWatchStatus(event.payload);
    });

    await listen("api-status", (event) => {
      renderApiStatus(event.payload);
    });

    await listen("stats-updated", (event) => {
      if (event.payload) {
        currentConfig.stats = event.payload;
        renderUsageStats(event.payload);
      }
    });

    await listen("watch-file-processed", (event) => {
      const res = event.payload;
      if (!res) return;
      addResultItem(res, { sourceTag: "watch" });
      if (res.status !== "error") {
        showToast(
          t("toast.watchProcessed", { name: res.file_name, pct: res.saved_percent.toFixed(1) }),
          "success",
        );
      }
    });

    await getCurrentWebview().onDragDropEvent((event) => {
      const type = event.payload?.type;
      if (type === "enter" || type === "over") {
        switchView("optimize");
        els.dropZone.classList.add("drag-active");
      } else if (type === "leave") {
        els.dropZone.classList.remove("drag-active");
      } else if (type === "drop") {
        els.dropZone.classList.remove("drag-active");
        const paths = event.payload?.paths || [];
        if (paths.length > 0) enqueueInputPaths(paths);
      }
    });
  }

  async function loadConfig() {
    if (!invoke) {
      els.configPath.textContent = "Preview mode (cargo tauri dev)";
      applyConfigToUi(currentConfig);
      renderResultsTable();
      return;
    }
    try {
      const resp = await invoke("get_config");
      if (resp?.default_output_dir) defaultOutputDir = resp.default_output_dir;
      if (resp?.config) applyConfigToUi(resp.config);
      if (resp?.config_path) els.configPath.textContent = resp.config_path;
      const watchStatus = await invoke("get_watch_status");
      renderWatchStatus(watchStatus);
      const apiStatus = await invoke("get_api_status");
      renderApiStatus(apiStatus);
      try {
        const ctxInstalled = await invoke("get_context_menu_status");
        els.contextMenuEnabled.checked = Boolean(ctxInstalled);
        els.contextMenuStatus.textContent = ctxInstalled ? t("set.port.ctxOn") : t("set.port.ctxOff");
      } catch (_) {}
      try {
        const ver = await invoke("get_app_version");
        if (ver) els.appVersionLabel.textContent = `v${ver}`;
      } catch (_) {}
      renderResultsTable();
    } catch (err) {
      console.error("get_config failed:", err);
    }
  }

  // --- Event Bindings ---
  document.querySelectorAll(".nav-item[data-view]").forEach((btn) => {
    btn.addEventListener("click", () => switchView(btn.dataset.view));
  });
  els.pillWatchNav.addEventListener("click", () => switchView("automation"));
  els.pillApiNav.addEventListener("click", () => switchView("automation"));
  els.remWatermark.addEventListener("click", () => switchView("transform"));
  els.remSrcset.addEventListener("click", () => switchView("transform"));
  els.remCustomDir.addEventListener("click", () => switchView("settings"));
  els.remOverwrite.addEventListener("click", () => switchView("optimize"));

  els.btnToggleSidebar.addEventListener("click", () => {
    sidebarUserToggled = true;
    const collapsed = els.appSidebar.classList.toggle("collapsed");
    try {
      localStorage.setItem("rustpix_sidebar_collapsed", collapsed ? "1" : "0");
    } catch (_) {}
  });

  els.btnThemeCycle.addEventListener("click", cycleTheme);
  els.themeSegmented.querySelectorAll('input[name="theme-mode"]').forEach((inp) => {
    inp.addEventListener("change", () => {
      if (!inp.checked) return;
      applyTheme(inp.value);
      scheduleSaveConfig(false);
    });
  });

  async function handleSaveModeChange(nextMode) {
    if (nextMode === "overwrite" && lastSaveMode !== "overwrite") {
      const ok = await window.RustPixUI.confirm({
        title: t("dlg.overwriteModeTitle"),
        message: t("dlg.overwriteModeMsg"),
        tone: "warning",
        confirmText: t("dlg.overwriteModeBtn"),
      });
      if (!ok) {
        els.saveModeSelect.value = lastSaveMode;
        window.RustPixUI?.syncSelect(els.saveModeSelect);
        syncConditionalUi();
        return;
      }
    }

    els.saveModeSelect.value = nextMode;
    window.RustPixUI?.syncSelect(els.saveModeSelect);
    scheduleSaveConfig(true);
  }

  // Quick compression & save mode
  document.querySelectorAll('input[name="compression-mode"]').forEach((inp) => {
    inp.addEventListener("change", () => {
      if (!inp.checked) return;
      setCompressionMode(inp.value);
      scheduleSaveConfig(true);
    });
  });
  document.querySelectorAll(".dssim-chip-btn").forEach((btn) => {
    btn.addEventListener("click", () => {
      els.dssimTarget.value = btn.dataset.dssim || "0.006";
      setCompressionMode("dssim");
      scheduleSaveConfig(true);
    });
  });
  document.querySelectorAll(".kb-chip-btn").forEach((btn) => {
    btn.addEventListener("click", () => {
      els.targetSizeKb.value = btn.dataset.kb || "200";
      setCompressionMode("target-kb");
      scheduleSaveConfig(true);
    });
  });

  els.qualitySlider.addEventListener("input", () => {
    els.qualityValue.textContent = `${els.qualitySlider.value}%`;
    updateSliderFill(els.qualitySlider);
    scheduleSaveConfig(true);
  });
  els.outputFormat.addEventListener("change", () => scheduleSaveConfig(true));
  els.maxWidth.addEventListener("input", () => scheduleSaveConfig(true));
  els.targetSizeKb.addEventListener("input", () => scheduleSaveConfig(true));
  els.dssimTarget.addEventListener("input", () => scheduleSaveConfig(true));
  els.saveModeSelect.addEventListener("change", () => handleSaveModeChange(els.saveModeSelect.value));
  document.querySelectorAll('input[name="settings-save-mode"]').forEach((inp) => {
    inp.addEventListener("change", () => {
      if (inp.checked) handleSaveModeChange(inp.value);
    });
  });
  els.btnPickOutputDirInline.addEventListener("click", pickCustomOutputDir);
  els.btnOpenOutputDirInline.addEventListener("click", async () => {
    if (!invoke) return;
    const dir = currentConfig.output_dir || defaultOutputDir;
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
  els.btnPickOutputDir.addEventListener("click", pickCustomOutputDir);
  els.btnClearOutputDir.addEventListener("click", () => {
    currentConfig.output_dir = null;
    scheduleSaveConfig(false);
    showToast(t("toast.resetDir"), "info");
  });

  // Transform & Quality
  els.maxHeight.addEventListener("input", () => scheduleSaveConfig(true));
  els.resizeMode.addEventListener("change", () => scheduleSaveConfig(true));
  els.cropAspect.addEventListener("change", () => scheduleSaveConfig(true));
  els.autoTrim.addEventListener("change", () => scheduleSaveConfig(true));
  els.preserveFolderStructure.addEventListener("change", () => scheduleSaveConfig(true));
  els.renamePattern.addEventListener("input", () => scheduleSaveConfig(true));
  document.querySelectorAll(".rename-chip-btn").forEach((btn) => {
    btn.addEventListener("click", () => {
      els.renamePattern.value = btn.dataset.pattern || "{name}";
      scheduleSaveConfig(true);
    });
  });
  els.jpegBgPicker.addEventListener("input", () => {
    els.jpegBgColor.value = els.jpegBgPicker.value.toUpperCase();
    scheduleSaveConfig(true);
  });
  els.jpegBgColor.addEventListener("change", () => {
    const clean = normalizeHexInput(els.jpegBgColor.value);
    els.jpegBgColor.value = clean;
    els.jpegBgPicker.value = clean;
    scheduleSaveConfig(true);
  });
  document.querySelectorAll(".bg-quick-btn").forEach((btn) => {
    btn.addEventListener("click", () => {
      const clean = normalizeHexInput(btn.dataset.color);
      els.jpegBgColor.value = clean;
      els.jpegBgPicker.value = clean;
      scheduleSaveConfig(true);
    });
  });
  els.normalizeSrgb.addEventListener("change", () => scheduleSaveConfig(true));
  els.preserveCopyright.addEventListener("change", () => scheduleSaveConfig(true));
  els.pngPresetSlider.addEventListener("input", () => {
    els.pngPresetVal.textContent = t("tf.png.val", { val: els.pngPresetSlider.value });
    scheduleSaveConfig(true);
  });
  els.watermarkEnabled.addEventListener("change", () => scheduleSaveConfig(true));
  els.wmMode.addEventListener("change", () => scheduleSaveConfig(true));
  els.wmText.addEventListener("input", () => scheduleSaveConfig(true));
  els.wmOpacity.addEventListener("input", () => {
    els.wmOpacityVal.textContent = `${els.wmOpacity.value}%`;
    scheduleSaveConfig(true);
  });
  els.wmScale.addEventListener("input", () => {
    els.wmScaleVal.textContent = `${els.wmScale.value}%`;
    scheduleSaveConfig(true);
  });
  els.wmMargin.addEventListener("input", () => {
    els.wmMarginVal.textContent = `${els.wmMargin.value}px`;
    scheduleSaveConfig(true);
  });
  els.wmPosGrid.querySelectorAll(".wm-pos-btn[data-pos]").forEach((btn) => {
    btn.addEventListener("click", () => {
      setWatermarkPosition(btn.dataset.pos);
      scheduleSaveConfig(true);
    });
  });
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

  els.srcsetEnabled.addEventListener("change", () => scheduleSaveConfig(true));
  els.srcsetWidths.addEventListener("input", () => scheduleSaveConfig(true));
  document.querySelectorAll(".srcset-quick-btn").forEach((btn) => {
    btn.addEventListener("click", () => {
      els.srcsetWidths.value = btn.dataset.widths || "480, 768, 1200";
      els.srcsetEnabled.checked = true;
      scheduleSaveConfig(true);
    });
  });

  // Favicon Bundle Generator
  els.btnGenFavicon.addEventListener("click", async () => {
    if (!invoke) return;
    try {
      const files = await invoke("pick_files");
      if (!files || files.length === 0) return;

      const srcPath = files[0];
      const srcName = srcPath.split(/[\\/]/).pop() || srcPath;
      const targetBase =
        els.saveModeSelect.value === "dedicated"
          ? currentConfig.output_dir || defaultOutputDir || null
          : null;
      const destPreview = `${targetBase || parentDirOf(srcPath) || "."}/rustpix_favicons`;

      const ok = await window.RustPixUI.confirm({
        title: t("dlg.favTitle"),
        message: t("dlg.favMsg", { name: srcName, dest: destPreview }),
        tone: "info",
        confirmText: t("dlg.favBtn"),
      });
      if (!ok) return;

      els.btnGenFavicon.disabled = true;
      els.btnGenFavicon.textContent = t("tf.fav.generating");
      const res = await invoke("generate_favicon_bundle", {
        inputPath: srcPath,
        outputDir: targetBase,
      });
      lastFaviconDir = res.output_dir;
      els.faviconResult.classList.remove("hidden");
      els.faviconFilesList.textContent = t("tf.fav.doneText", { count: res.files.length, dir: res.output_dir });
      els.faviconHtmlSnippet.textContent = res.html_snippet;
      showToast(t("toast.favDone", { count: res.files.length }), "success");
    } catch (err) {
      showToast(t("toast.favErr", { err }), "error");
    } finally {
      els.btnGenFavicon.disabled = false;
      els.btnGenFavicon.textContent = t("tf.fav.btn");
    }
  });
  els.btnCopyFaviconHtml.addEventListener("click", async () => {
    try {
      await navigator.clipboard.writeText(els.faviconHtmlSnippet.textContent);
      showToast(t("toast.favCopyHtml"), "success");
    } catch (err) {
      console.error("Copy favicon HTML error:", err);
    }
  });
  els.btnOpenFaviconDir.addEventListener("click", async () => {
    if (!invoke || !lastFaviconDir) return;
    try {
      await invoke("reveal_in_explorer", { path: lastFaviconDir });
    } catch (err) {
      showToast(t("toast.favOpenErr", { err }), "error");
    }
  });

  // Watch Folder & Local HTTP API
  els.watchEnabled.addEventListener("change", async () => {
    if (!els.watchEnabled.checked) {
      await syncWatchFolder();
      return;
    }
    const folder = currentConfig.watch_folder?.folder_path;
    if (!folder) {
      els.watchEnabled.checked = false;
      showToast(t("toast.watchNeedFolder"), "warning");
      return;
    }
    const opts = readOptionsFromUi();
    const ok = await window.RustPixUI.confirm({
      title: t("dlg.watchTitle"),
      message: t("dlg.watchMsg", {
        folder,
        summary: describeCompressionSummary(opts),
        dest: describeOutputDestination(opts),
      }),
      tone: opts.overwrite_original ? "danger" : "warning",
      confirmText: t("dlg.watchBtn"),
    });
    if (!ok) {
      els.watchEnabled.checked = false;
      return;
    }
    await syncWatchFolder();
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
        if (els.watchEnabled.checked) {
          await syncWatchFolder({
            enabled: true,
            folder_path: folder,
            recursive: Boolean(els.watchRecursive.checked),
          });
        } else {
          scheduleSaveConfig(false);
          showToast(t("toast.watchPicked"), "info");
        }
      }
    } catch (err) {
      showToast(t("toast.pickDirErr", { err }), "error");
    }
  });

  els.apiEnabled.addEventListener("change", async () => {
    if (!els.apiEnabled.checked) {
      await syncHttpApi();
      return;
    }
    const opts = readOptionsFromUi();
    const port = opts.http_api?.port || 3845;
    const host = opts.http_api?.host || "127.0.0.1";
    const ok = await window.RustPixUI.confirm({
      title: t("dlg.apiTitle"),
      message: t("dlg.apiMsg", {
        url: `http://${host}:${port}`,
        dest: describeOutputDestination(opts),
      }),
      tone: opts.overwrite_original ? "danger" : "info",
      confirmText: t("dlg.apiBtn"),
    });
    if (!ok) {
      els.apiEnabled.checked = false;
      return;
    }
    await syncHttpApi();
  });
  els.apiPort.addEventListener("change", () => {
    const port = Math.min(65535, Math.max(1024, parseInt(els.apiPort.value, 10) || 3845));
    updateApiSnippets(currentConfig.http_api?.host || "127.0.0.1", port);
    if (els.apiEnabled.checked) syncHttpApi();
    else scheduleSaveConfig(false);
  });
  els.btnCopyApiUrl.addEventListener("click", async () => {
    try {
      await navigator.clipboard.writeText(els.apiUrlDisplay.textContent);
      showToast(t("toast.apiCopyUrl"), "success");
    } catch (err) {
      console.error("Copy API URL error:", err);
    }
  });
  els.btnCopyCurlBinary.addEventListener("click", async () => {
    try {
      await navigator.clipboard.writeText(els.apiCurlBinary.textContent);
      showToast(t("toast.copyCurl"), "success");
    } catch (err) {
      console.error("Copy curl error:", err);
    }
  });
  els.btnCopyCurlPaths.addEventListener("click", async () => {
    try {
      await navigator.clipboard.writeText(els.apiCurlPaths.textContent);
      showToast(t("toast.copyCurl"), "success");
    } catch (err) {
      console.error("Copy curl error:", err);
    }
  });
  els.btnTestApi.addEventListener("click", testLocalApiHealth);

  // Presets & Settings
  els.btnSavePreset.addEventListener("click", saveNewCustomPreset);
  els.btnExportPresets.addEventListener("click", () => {
    const customOnly = (currentConfig.presets || []).filter((p) => !p.builtin);
    const payload = JSON.stringify(
      customOnly.length > 0 ? customOnly : currentConfig.presets || DEFAULT_PRESETS,
      null,
      2,
    );
    const blob = new Blob([payload], { type: "application/json" });
    const url = URL.createObjectURL(blob);
    const a = document.createElement("a");
    a.href = url;
    a.download = "rustpix-presets.json";
    a.click();
    URL.revokeObjectURL(url);
    showToast(t("toast.presetsExported"), "success");
  });
  els.btnImportPresets.addEventListener("click", () => els.importPresetsFile.click());
  els.importPresetsFile.addEventListener("change", async (e) => {
    const file = e.target.files?.[0];
    if (!file) return;
    try {
      const text = await file.text();
      const parsed = JSON.parse(text);
      if (!Array.isArray(parsed)) throw new Error(t("toast.presetsInvalidJson"));
      let added = 0;
      const existingIds = new Set((currentConfig.presets || []).map((p) => p.id));
      const next = [...(currentConfig.presets || DEFAULT_PRESETS)];
      for (const item of parsed) {
        if (!item || !item.name || !item.settings) continue;
        let id = item.id && !existingIds.has(item.id) ? String(item.id) : `custom-${Date.now()}-${added}`;
        existingIds.add(id);
        next.push({
          id,
          name: String(item.name),
          description: String(item.description || t("pre.importDescFallback")),
          builtin: false,
          settings: item.settings,
        });
        added += 1;
      }
      currentConfig.presets = next;
      renderQuickPresetStrip();
      renderPresetList();
      scheduleSaveConfig(false);
      showToast(t("toast.presetsImported", { count: added }), "success");
    } catch (err) {
      showToast(t("toast.presetsImportErr", { err }), "error");
    } finally {
      e.target.value = "";
    }
  });

  els.btnResetStats.addEventListener("click", async () => {
    if (!invoke) return;
    const ok = await window.RustPixUI.confirm({
      title: t("dlg.resetStatsTitle"),
      message: t("dlg.resetStatsMsg"),
      tone: "warning",
      confirmText: t("dlg.resetStatsBtn"),
    });
    if (!ok) return;
    try {
      const stats = await invoke("reset_usage_stats");
      currentConfig.stats = stats;
      renderUsageStats(stats);
      showToast(t("toast.statsReset"), "info");
    } catch (err) {
      showToast(t("toast.statsResetErr", { err }), "error");
    }
  });

  els.contextMenuEnabled.addEventListener("change", async () => {
    if (!invoke) return;
    const target = Boolean(els.contextMenuEnabled.checked);
    try {
      const actual = await invoke("set_context_menu_enabled", { enabled: target });
      els.contextMenuEnabled.checked = Boolean(actual);
      els.contextMenuStatus.textContent = actual ? t("set.port.ctxOn") : t("set.port.ctxOff");
      showToast(
        actual
          ? t("toast.ctxOn")
          : t("toast.ctxOff"),
        "success",
      );
    } catch (err) {
      els.contextMenuEnabled.checked = !target;
      showToast(`${err}`, "error");
    }
  });

  els.btnCheckUpdate.addEventListener("click", async () => {
    els.btnCheckUpdate.disabled = true;
    els.updateStatusText.textContent = t("set.upd.checking");
    try {
      const resp = await fetch("https://api.github.com/repos/chuotbeo8x/RustPix/releases/latest", {
        headers: { Accept: "application/vnd.github+json" },
      });
      if (resp.status === 404) {
        els.updateStatusText.textContent = t("set.upd.none");
        return;
      }
      if (!resp.ok) throw new Error(`HTTP ${resp.status}`);
      const rel = await resp.json();
      const latestTag = String(rel.tag_name || "").replace(/^v/i, "");
      const currVer = els.appVersionLabel.textContent.replace(/^v/i, "");
      if (latestTag && latestTag !== currVer) {
        els.updateStatusText.textContent = t("set.upd.available", { ver: latestTag, url: rel.html_url });
        showToast(t("toast.updateAvail", { ver: latestTag }), "success");
      } else {
        els.updateStatusText.textContent = t("set.upd.latest", { ver: currVer });
        showToast(t("toast.updateLatest"), "success");
      }
    } catch (err) {
      els.updateStatusText.textContent = t("set.upd.err", { err });
    } finally {
      els.btnCheckUpdate.disabled = false;
    }
  });

  els.minimizeToTray.addEventListener("change", () => scheduleSaveConfig(false));
  els.btnOpenPortableDir.addEventListener("click", async () => {
    if (!invoke) return;
    try {
      await invoke("open_portable_dir");
    } catch (err) {
      showToast(t("toast.portableOpenErr", { err }), "error");
    }
  });
  els.btnResetConfig.addEventListener("click", async () => {
    if (!invoke) return;
    const ok = await window.RustPixUI.confirm({
      title: t("dlg.resetCfgTitle"),
      message: t("dlg.resetCfgMsg"),
      tone: "danger",
      confirmText: t("dlg.resetCfgBtn"),
    });
    if (!ok) return;
    try {
      const resp = await invoke("reset_config");
      if (resp?.default_output_dir) defaultOutputDir = resp.default_output_dir;
      if (resp?.config) applyConfigToUi(resp.config);
      if (resp?.config_path) els.configPath.textContent = resp.config_path;
      showToast(t("toast.cfgReset"), "success");
    } catch (err) {
      showToast(t("toast.cfgResetErr", { err }), "error");
    }
  });

  // Table Filters, Sort & Batch Actions
  document.querySelectorAll(".filter-pill[data-filter]").forEach((btn) => {
    btn.addEventListener("click", () => {
      activeFilter = btn.dataset.filter || "all";
      document.querySelectorAll(".filter-pill[data-filter]").forEach((b) => {
        b.classList.toggle("active", b === btn);
      });
      renderResultsTable();
    });
  });

  document.querySelectorAll(".th-sort[data-sort]").forEach((th) => {
    th.addEventListener("click", () => {
      const key = th.dataset.sort;
      if (sortState.key === key) {
        sortState.dir = sortState.dir === "asc" ? "desc" : "asc";
      } else {
        sortState.key = key;
        sortState.dir = key === "name" ? "asc" : "desc";
      }
      renderResultsTable();
    });
  });

  els.btnCancelBatch.addEventListener("click", async () => {
    if (!invoke) return;
    els.btnCancelBatch.disabled = true;
    els.progressLabel.textContent = t("prog.cancelling");
    await invoke("cancel_optimization");
  });
  els.btnPasteClipboard.addEventListener("click", handleClipboardPaste);
  els.btnPickFiles.addEventListener("click", pickImagesDialog);
  els.btnPickFolder.addEventListener("click", pickFolderDialog);
  els.btnSampleCompare.addEventListener("click", () => {
    const item =
      resultItems.find((x) => x.res.input_path === samplePreviewPath) ||
      resultItems.find((x) => x.res.status === "queued" && x.res.input_path);
    if (item) openCompareModal(item.res);
  });
  els.btnStartBatch.addEventListener("click", startQueuedBatch);
  els.btnReoptimize.addEventListener("click", reoptimizeCurrentList);
  els.btnOpenResultsDir.addEventListener("click", openLatestResultsDir);
  els.btnClear.addEventListener("click", clearResults);

  // Keyboard shortcuts
  window.addEventListener("keydown", (e) => {
    if (window.RustPixUI?.isDialogOpen()) return;
    if (!els.exifModal.classList.contains("hidden") && e.key === "Escape") {
      closeExifModal();
      return;
    }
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

  window.addEventListener("resize", () => {
    syncSidebarResponsive();
    if (cmpState.open) updateCompareTransform();
  });

  document.querySelectorAll('input[name="lang-mode"]').forEach((radio) => {
    radio.addEventListener("change", () => {
      if (!radio.checked) return;
      applyLanguage(radio.value);
      scheduleSaveConfig(false);
    });
  });

  document.addEventListener("DOMContentLoaded", async () => {
    window.RustPixUI?.enhanceSelects();
    applyLanguage(localStorage.getItem("rustpix_lang") || "auto");
    syncSidebarResponsive();
    await loadConfig();
    await initTauriEvents();
    updateAllSliderFills();
    if (invoke) {
      try {
        const startupPaths = await invoke("take_startup_paths");
        if (Array.isArray(startupPaths) && startupPaths.length > 0) {
          enqueueInputPaths(startupPaths);
        }
      } catch (err) {
        console.error("take_startup_paths error:", err);
      }
    }
  });
})();
