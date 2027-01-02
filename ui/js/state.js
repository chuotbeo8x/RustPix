const tauri = window.__TAURI__;

/** Commands that write the user's files. An update waits for them before it restarts the app. */
const FILE_COMMANDS =
  /^(optimize_|doc_save|svg_save|generate_favicon|generate_social|strip_metadata|images_to_pdf|create_image_collage|ai_|download_ai|import_ai|save_text_file)/;
let fileCommandsRunning = 0;
let lastFileCommandAt = -Infinity;

export const invoke = tauri?.core?.invoke
  ? async (command, args) => {
      if (!FILE_COMMANDS.test(command)) return tauri.core.invoke(command, args);
      fileCommandsRunning += 1;
      try {
        return await tauri.core.invoke(command, args);
      } finally {
        fileCommandsRunning -= 1;
        lastFileCommandAt = performance.now();
      }
    }
  : undefined;

/** Saving a list calls one command per file, so a short pause does not count as finished. */
export function isWorkingOnFiles() {
  return (
    appState.isProcessing || fileCommandsRunning > 0 || performance.now() - lastFileCommandAt < 1000
  );
}

export const listen = tauri?.event?.listen;
export const getCurrentWebview = tauri?.webview?.getCurrentWebview;

export const VIEW_TITLES = {
  optimize: "optimize",
  automation: "automation",
  tools: "tools",
  settings: "settings",
};

export const t = (key, vars) => (window.RustPixI18n ? window.RustPixI18n.t(key, vars) : key);

export function getPresetDisplayName(preset) {
  if (preset?.builtin && preset.id && window.RustPixI18n?.hasKey(`pre.builtin.${preset.id}.name`)) {
    return t(`pre.builtin.${preset.id}.name`);
  }
  return preset?.name || "";
}

export function getPresetDisplayDesc(preset) {
  if (preset?.builtin && preset.id && window.RustPixI18n?.hasKey(`pre.builtin.${preset.id}.desc`)) {
    return t(`pre.builtin.${preset.id}.desc`);
  }
  return preset?.description || t("pre.customDescFallback");
}

export const DEFAULT_PRESETS = [
  {
    id: "web-blog",
    name: "Web Blog",
    description: "WebP + DSSIM 0.006 + srcset 480/768/1200 + max 1600px",
    builtin: true,
    settings: {
      output_format: "webp",
      quality: 80,
      max_width: 1600,
      max_height: null,
      resize_mode: "fit",
      crop_aspect: null,
      auto_trim: false,
      rotate_deg: 0,
      flip_horizontal: false,
      flip_vertical: false,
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
    description: "MozJPEG 72% + max 1200px, lightweight attachments",
    builtin: true,
    settings: {
      output_format: "jpeg",
      quality: 72,
      max_width: 1200,
      max_height: null,
      resize_mode: "fit",
      crop_aspect: null,
      auto_trim: false,
      rotate_deg: 0,
      flip_horizontal: false,
      flip_vertical: false,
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
    name: "Archive",
    description: "Keep format & dimensions, DSSIM 0.002 near-lossless quality",
    builtin: true,
    settings: {
      output_format: "original",
      quality: 92,
      max_width: null,
      max_height: null,
      resize_mode: "fit",
      crop_aspect: null,
      auto_trim: false,
      rotate_deg: 0,
      flip_horizontal: false,
      flip_vertical: false,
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

export const els = {
  // Navigation & Top Chrome
  navDotAutomation: document.getElementById("nav-dot-automation"),
  pillWatchNav: document.getElementById("pill-watch-nav"),
  headerWatchDot: document.getElementById("header-watch-dot"),
  headerWatchText: document.getElementById("header-watch-text"),
  pillApiNav: document.getElementById("pill-api-nav"),
  headerApiDot: document.getElementById("header-api-dot"),
  headerApiText: document.getElementById("header-api-text"),
  btnThemeCycle: document.getElementById("btn-theme-cycle"),
  themeCycleIcon: document.getElementById("theme-cycle-icon"),

  // View 1: Optimize Studio (Left Pane + Right Inspector)
  optimizeView: document.getElementById("view-optimize"),
  stageEmpty: document.getElementById("stage-empty"),
  stagePopulated: document.getElementById("stage-populated"),
  insPresetSelect: document.getElementById("ins-preset"),
  btnManagePresets: document.getElementById("btn-manage-presets"),
  badgeComp: document.getElementById("badge-comp"),
  badgeGeo: document.getElementById("badge-geo"),
  badgeColor: document.getElementById("badge-color"),
  badgeOut: document.getElementById("badge-out"),
  insCompReadout: document.getElementById("ins-comp-readout"),
  outputFormat: document.getElementById("output-format"),
  qualitySlider: document.getElementById("quality-slider"),
  qualityValue: document.getElementById("quality-value"),
  compWrapManual: document.getElementById("comp-wrap-manual"),
  compWrapDssim: document.getElementById("comp-wrap-dssim"),
  compWrapKb: document.getElementById("comp-wrap-kb"),
  dssimTarget: document.getElementById("dssim-target"),
  avifDssimHint: document.getElementById("avif-dssim-hint"),
  targetSizeKb: document.getElementById("target-size-kb"),
  maxWidth: document.getElementById("max-width"),
  saveModeSelect: document.getElementById("save-mode-select"),
  customDirInline: document.getElementById("custom-dir-inline"),
  customDirInlineLabel: document.getElementById("custom-dir-inline-label"),
  btnPickOutputDirInline: document.getElementById("btn-pick-output-dir-inline"),
  btnOpenOutputDirInline: document.getElementById("btn-open-output-dir-inline"),
  btnClearOutputDirInline: document.getElementById("btn-clear-output-dir-inline"),
  overwriteWarningBox: document.getElementById("overwrite-warning-box"),

  dropZone: document.getElementById("drop-zone"),
  btnPasteClipboard: document.getElementById("btn-paste-clipboard"),
  btnPickFiles: document.getElementById("btn-pick-files"),
  btnPickFolder: document.getElementById("btn-pick-folder"),

  samplePreviewCard: document.getElementById("sample-preview-card"),
  samplePreviewThumb: document.getElementById("sample-preview-thumb"),
  samplePreviewName: document.getElementById("sample-preview-name"),
  samplePreviewPill: document.getElementById("sample-preview-pill"),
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
  resultsSearch: document.getElementById("results-search"),
  btnAddMore: document.getElementById("btn-add-more"),
  btnRetryFailed: document.getElementById("btn-retry-failed"),
  btnReoptimize: document.getElementById("btn-reoptimize"),
  btnOpenResultsDir: document.getElementById("btn-open-results-dir"),
  btnClear: document.getElementById("btn-clear"),
  sortIndName: document.getElementById("sort-ind-name"),
  sortIndOriginal: document.getElementById("sort-ind-original"),
  sortIndNew: document.getElementById("sort-ind-new"),
  sortIndSaved: document.getElementById("sort-ind-saved"),
  resultsBody: document.getElementById("results-body"),
  emptyRow: document.getElementById("empty-row"),
  studioFooter: document.getElementById("studio-footer"),
  footerSummary: document.getElementById("footer-summary"),
  footerDest: document.getElementById("footer-dest"),
  footerDestPath: document.getElementById("footer-dest-path"),

  // View 2: Transform & Output Rules
  maxHeight: document.getElementById("max-height"),
  maxHeightLongestHint: document.getElementById("max-height-longest-hint"),
  resizeMode: document.getElementById("resize-mode"),
  cropAspect: document.getElementById("crop-aspect"),
  flipHorizontal: document.getElementById("flip-horizontal"),
  flipVertical: document.getElementById("flip-vertical"),
  jpegBgPicker: document.getElementById("jpeg-bg-picker"),
  jpegBgColor: document.getElementById("jpeg-bg-color"),
  autoTrim: document.getElementById("auto-trim"),
  treeSwitchCard: document.getElementById("tree-switch-card"),
  preserveFolderStructure: document.getElementById("preserve-folder-structure"),
  treeOverwriteHint: document.getElementById("tree-overwrite-hint"),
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
  wmBgSwitcher: document.getElementById("wm-bg-switcher"),
  wmPreviewStage: document.getElementById("wm-preview-stage"),
  wmPreviewStamp: document.getElementById("wm-preview-stamp"),
  srcsetEnabled: document.getElementById("srcset-enabled"),
  srcsetWidths: document.getElementById("srcset-widths"),

  // View 3: Standalone Tools
  favAppName: document.getElementById("fav-app-name"),
  favThemePicker: document.getElementById("fav-theme-picker"),
  favThemeColor: document.getElementById("fav-theme-color"),
  btnPickFavDir: document.getElementById("btn-pick-fav-dir"),
  favOutputDirLabel: document.getElementById("fav-output-dir-label"),
  btnClearFavDir: document.getElementById("btn-clear-fav-dir"),
  btnGenFavicon: document.getElementById("btn-gen-favicon"),
  faviconResult: document.getElementById("favicon-result"),
  faviconFilesList: document.getElementById("favicon-files-list"),
  faviconHtmlSnippet: document.getElementById("favicon-html-snippet"),
  btnCopyFaviconHtml: document.getElementById("btn-copy-favicon-html"),
  btnOpenFaviconDir: document.getElementById("btn-open-favicon-dir"),
  btnPickExifFile: document.getElementById("btn-pick-exif-file"),
  stripMode: document.getElementById("strip-mode"),
  btnStripMetadata: document.getElementById("btn-strip-metadata"),
  stripResult: document.getElementById("strip-result"),
  stripResultText: document.getElementById("strip-result-text"),
  btnOpenStripFile: document.getElementById("btn-open-strip-file"),
  paletteCount: document.getElementById("palette-count"),
  btnExtractPalette: document.getElementById("btn-extract-palette"),
  paletteResult: document.getElementById("palette-result"),
  paletteSwatches: document.getElementById("palette-swatches"),
  btnCopyPaletteCss: document.getElementById("btn-copy-palette-css"),
  btnCopyPaletteTw: document.getElementById("btn-copy-palette-tw"),
  pdfPageMode: document.getElementById("pdf-page-mode"),
  pdfQuality: document.getElementById("pdf-quality"),
  pdfQualityVal: document.getElementById("pdf-quality-val"),
  btnImagesToPdf: document.getElementById("btn-images-to-pdf"),
  pdfResult: document.getElementById("pdf-result"),
  pdfResultText: document.getElementById("pdf-result-text"),
  btnOpenPdf: document.getElementById("btn-open-pdf"),
  embedFormat: document.getElementById("embed-format"),
  embedMaxWidth: document.getElementById("embed-max-width"),
  embedQuality: document.getElementById("embed-quality"),
  embedQualityVal: document.getElementById("embed-quality-val"),
  btnGenEmbed: document.getElementById("btn-gen-embed"),
  embedResult: document.getElementById("embed-result"),
  embedStatsText: document.getElementById("embed-stats-text"),
  embedPreviewCode: document.getElementById("embed-preview-code"),
  btnCopyEmbedUri: document.getElementById("btn-copy-embed-uri"),
  btnCopyEmbedCss: document.getElementById("btn-copy-embed-css"),
  btnCopyEmbedHtml: document.getElementById("btn-copy-embed-html"),
  socialFormat: document.getElementById("social-format"),
  socialQuality: document.getElementById("social-quality"),
  socialQualityVal: document.getElementById("social-quality-val"),
  socialOutputDirLabel: document.getElementById("social-output-dir-label"),
  btnPickSocialDir: document.getElementById("btn-pick-social-dir"),
  btnClearSocialDir: document.getElementById("btn-clear-social-dir"),
  btnGenSocial: document.getElementById("btn-gen-social"),
  socialResult: document.getElementById("social-result"),
  socialResultText: document.getElementById("social-result-text"),
  socialKitList: document.getElementById("social-kit-list"),
  btnCopySocialMeta: document.getElementById("btn-copy-social-meta"),
  btnOpenSocialDir: document.getElementById("btn-open-social-dir"),
  collageLayout: document.getElementById("collage-layout"),
  collageFormat: document.getElementById("collage-format"),
  collageColumns: document.getElementById("collage-columns"),
  collageGap: document.getElementById("collage-gap"),
  collageCellSize: document.getElementById("collage-cell-size"),
  collageBgPicker: document.getElementById("collage-bg-picker"),
  collageBgColor: document.getElementById("collage-bg-color"),
  btnCreateCollage: document.getElementById("btn-create-collage"),
  collageResult: document.getElementById("collage-result"),
  collageResultText: document.getElementById("collage-result-text"),
  btnOpenCollage: document.getElementById("btn-open-collage"),
  aiBgStatusBadge: document.getElementById("ai-bg-status-badge"),
  btnAiBgDownload: document.getElementById("btn-ai-bg-download"),
  btnAiBgImport: document.getElementById("btn-ai-bg-import"),
  btnAiBgDelete: document.getElementById("btn-ai-bg-delete"),
  aiBgProgressWrap: document.getElementById("ai-bg-progress-wrap"),
  aiBgProgressBar: document.getElementById("ai-bg-progress-bar"),
  aiBgProgressLabel: document.getElementById("ai-bg-progress-label"),
  aiBgMode: document.getElementById("ai-bg-mode"),
  aiBgFormat: document.getElementById("ai-bg-format"),
  aiBgColorWrap: document.getElementById("ai-bg-color-wrap"),
  aiBgColorPicker: document.getElementById("ai-bg-color-picker"),
  aiBgColor: document.getElementById("ai-bg-color"),
  btnAiRemoveBg: document.getElementById("btn-ai-remove-bg"),
  aiBgResult: document.getElementById("ai-bg-result"),
  aiBgResultText: document.getElementById("ai-bg-result-text"),
  btnOpenAiBg: document.getElementById("btn-open-ai-bg"),
  aiUpStatusBadge: document.getElementById("ai-up-status-badge"),
  btnAiUpDownload: document.getElementById("btn-ai-up-download"),
  btnAiUpImport: document.getElementById("btn-ai-up-import"),
  btnAiUpDelete: document.getElementById("btn-ai-up-delete"),
  aiUpProgressWrap: document.getElementById("ai-up-progress-wrap"),
  aiUpProgressBar: document.getElementById("ai-up-progress-bar"),
  aiUpProgressLabel: document.getElementById("ai-up-progress-label"),
  aiUpScale: document.getElementById("ai-up-scale"),
  aiUpFormat: document.getElementById("ai-up-format"),
  btnAiUpscale: document.getElementById("btn-ai-upscale"),
  aiUpResult: document.getElementById("ai-up-result"),
  aiUpResultText: document.getElementById("ai-up-result-text"),
  btnOpenAiUp: document.getElementById("btn-open-ai-up"),
  exifStripBtn: document.getElementById("exif-strip-btn"),

  // View 4: Automation
  watchEnabled: document.getElementById("watch-enabled"),
  btnPickWatch: document.getElementById("btn-pick-watch"),
  watchFolderPath: document.getElementById("watch-folder-path"),
  watchRecursive: document.getElementById("watch-recursive"),
  watchPresetSelect: document.getElementById("watch-preset-select"),
  btnPickWatchOut: document.getElementById("btn-pick-watch-out"),
  watchOutputDirPath: document.getElementById("watch-output-dir-path"),
  btnClearWatchOut: document.getElementById("btn-clear-watch-out"),
  watchStatusBadge: document.getElementById("watch-status-badge"),
  apiEnabled: document.getElementById("api-enabled"),
  apiPort: document.getElementById("api-port"),
  apiUrlDisplay: document.getElementById("api-url-display"),
  btnCopyApiUrl: document.getElementById("btn-copy-api-url"),
  btnTestApi: document.getElementById("btn-test-api"),
  apiPresetSelect: document.getElementById("api-preset-select"),
  apiTokenDisplay: document.getElementById("api-token-display"),
  btnToggleApiToken: document.getElementById("btn-toggle-api-token"),
  btnCopyApiToken: document.getElementById("btn-copy-api-token"),
  btnRegenApiToken: document.getElementById("btn-regen-api-token"),
  apiAllowPaths: document.getElementById("api-allow-paths"),
  apiStatusBadge: document.getElementById("api-status-badge"),
  apiCurlBinary: document.getElementById("api-curl-binary"),
  btnCopyCurlBinary: document.getElementById("btn-copy-curl-binary"),
  apiCurlPaths: document.getElementById("api-curl-paths"),
  btnCopyCurlPaths: document.getElementById("btn-copy-curl-paths"),

  // View 5: Presets (Modal)
  presetModal: document.getElementById("preset-modal"),
  presetModalClose: document.getElementById("preset-modal-close"),
  newPresetName: document.getElementById("new-preset-name"),
  newPresetDesc: document.getElementById("new-preset-desc"),
  btnSavePreset: document.getElementById("btn-save-preset"),
  presetList: document.getElementById("preset-list"),
  btnExportPresets: document.getElementById("btn-export-presets"),
  btnImportPresets: document.getElementById("btn-import-presets"),
  importPresetsFile: document.getElementById("import-presets-file"),

  // View 6: Settings
  themeSegmented: document.getElementById("theme-segmented"),
  langSegmented: document.getElementById("lang-segmented"),
  minimizeToTray: document.getElementById("minimize-to-tray"),
  configPath: document.getElementById("config-path"),
  btnOpenPortableDir: document.getElementById("btn-open-portable-dir"),
  btnResetConfig: document.getElementById("btn-reset-config"),
  statTotalImages: document.getElementById("stat-total-images"),
  statTotalOrig: document.getElementById("stat-total-orig"),
  statTotalSaved: document.getElementById("stat-total-saved"),
  btnResetStats: document.getElementById("btn-reset-stats"),
  contextMenuCard: document.getElementById("context-menu-card"),
  contextMenuEnabled: document.getElementById("context-menu-enabled"),
  contextMenuStatus: document.getElementById("context-menu-status"),
  appVersionLabel: document.getElementById("app-version-label"),

  // Comparison Modal
  compareModal: document.getElementById("compare-modal"),
  cmpBack: document.getElementById("cmp-back"),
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

export const appState = {
  activeView: "optimize",
  isProcessing: false,
  saveTimer: null,
  resultItems: [],
  orderCounter: 0,
  activeFilter: "all",
  searchQuery: "",
  sortState: { key: "order", dir: "desc" },
  watchRunning: false,
  apiRunning: false,
  apiTokenVisible: false,
  faviconOutputDir: null,
  lastFaviconDir: null,
  lastSaveMode: "dedicated",
  sidebarUserToggled: false,
  defaultOutputDir: "",
  samplePreviewPath: null,
  samplePreviewCache: null,
  samplePreviewTimer: null,
  samplePreviewSeq: 0,
  wmBgMode: "dark",
  wmLogoCache: new Map(),
  socialOutputDir: null,
  lastSocialDir: null,
  lastSocialMetaSnippet: "",
  lastStripOutputPath: null,
  lastPdfPath: null,
  lastCollagePath: null,
  lastPaletteCss: "",
  lastPaletteTw: "",
  lastEmbedResult: null,
  aiModelsStatus: [],
  lastAiBgPath: null,
  lastAiUpPath: null,
  currentConfig: {
    output_format: "original",
    quality: 80,
    max_width: null,
    max_height: null,
    resize_mode: "fit",
    crop_aspect: null,
    auto_trim: false,
    rotate_deg: 0,
    flip_horizontal: false,
    flip_vertical: false,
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
      preset_id: null,
      output_dir: null,
    },
    active_preset_id: null,
    presets: structuredClone(DEFAULT_PRESETS),
    http_api: {
      enabled: false,
      host: "127.0.0.1",
      port: 3845,
      api_token: "",
      allow_paths_endpoint: false,
      default_preset_id: null,
    },
    minimize_to_tray: true,
    theme: "system",
    language: "auto",
    stats: {
      total_images: 0,
      total_original_bytes: 0,
      total_saved_bytes: 0,
    },
  },
  cmpState: {
    open: false,
    currentRes: null,
    zoom: 1,
    fitZoom: 1,
    panX: 0,
    panY: 0,
    splitScreenRatio: 0.5,
    naturalW: 1,
    naturalH: 1,
    aspectMismatch: false,
    draggingSplit: false,
    panning: false,
    panStartX: 0,
    panStartY: 0,
    panOriginX: 0,
    panOriginY: 0,
    livePreviewTimer: null,
    livePreviewSeq: 0,
    liveTouched: false,
    lastRestoreFocus: null,
  },
};

export function formatBytes(bytes) {
  if (!Number.isFinite(bytes) || bytes <= 0) return "0 B";
  const units = ["B", "KB", "MB", "GB"];
  const i = Math.min(Math.floor(Math.log(bytes) / Math.log(1024)), units.length - 1);
  const val = bytes / Math.pow(1024, i);
  return `${val >= 100 || i === 0 ? val.toFixed(0) : val.toFixed(2)} ${units[i]}`;
}

export function escapeHtml(str) {
  return String(str ?? "")
    .replace(/&/g, "&amp;")
    .replace(/</g, "&lt;")
    .replace(/>/g, "&gt;")
    .replace(/"/g, "&quot;")
    .replace(/'/g, "&#39;");
}

export function parentDirOf(filePath) {
  if (!filePath) return null;
  const norm = String(filePath);
  const idx = Math.max(norm.lastIndexOf("\\"), norm.lastIndexOf("/"));
  return idx > 0 ? norm.slice(0, idx) : null;
}

export function showToast(message, kind = "info") {
  window.RustPixUI?.toast?.(message, kind);
}

export function updateSliderFill(slider) {
  if (!slider) return;
  const min = parseFloat(slider.min || "0");
  const max = parseFloat(slider.max || "100");
  const val = parseFloat(slider.value || "0");
  const pct = max > min ? ((val - min) / (max - min)) * 100 : 0;
  slider.style.setProperty("--pct", `${Math.min(100, Math.max(0, pct)).toFixed(1)}%`);
}

export function updateAllSliderFills() {
  document.querySelectorAll("input.range-slider").forEach(updateSliderFill);
}

export function getCompressionMode() {
  const checked = document.querySelector('input[name="compression-mode"]:checked');
  return checked ? checked.value : "manual";
}

export function setCompressionMode(mode) {
  const clean = mode === "dssim" || mode === "target-kb" ? mode : "manual";
  const target = document.querySelector(`input[name="compression-mode"][value="${clean}"]`);
  if (target) target.checked = true;
  els.compWrapManual?.classList.toggle("hidden", clean !== "manual");
  els.compWrapDssim?.classList.toggle("hidden", clean !== "dssim");
  els.compWrapKb?.classList.toggle("hidden", clean !== "target-kb");
}

export function parseSrcsetWidths(raw) {
  const parsed = String(raw || "")
    .split(/[\s,;]+/)
    .map((s) => parseInt(s.trim(), 10))
    .filter((n) => Number.isFinite(n) && n > 0 && n <= 16384);
  const unique = Array.from(new Set(parsed)).sort((a, b) => a - b);
  return unique.length > 0 ? unique : [480, 768, 1200];
}

export function normalizeHexInput(raw) {
  const s = String(raw || "").trim().replace(/^#/, "");
  return /^[0-9a-fA-F]{6}$/.test(s) ? `#${s.toUpperCase()}` : "#FFFFFF";
}

export function syncOverlayStateToBackend() {
  if (!invoke) return;
  const hasOpen =
    Boolean(appState.cmpState?.open) ||
    Boolean(els.presetModal && !els.presetModal.classList.contains("hidden")) ||
    Boolean(els.exifModal && !els.exifModal.classList.contains("hidden"));
  invoke("set_overlay_open", { open: hasOpen }).catch(() => {});
}
