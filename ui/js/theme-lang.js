import { els, appState, VIEW_TITLES, t, formatBytes, invoke } from "./state.js";

const THEME_ICONS = {
  system:
    '<svg width="15" height="15" fill="none" viewBox="0 0 24 24" stroke="currentColor" stroke-width="2"><rect x="3" y="4" width="18" height="12" rx="2"/><path stroke-linecap="round" d="M8 20h8M12 16v4"/></svg>',
  light:
    '<svg width="15" height="15" fill="none" viewBox="0 0 24 24" stroke="currentColor" stroke-width="2"><circle cx="12" cy="12" r="4"/><path stroke-linecap="round" d="M12 2v2m0 16v2M4.93 4.93l1.41 1.41m11.32 11.32l1.41 1.41M2 12h2m16 0h2M4.93 19.07l1.41-1.41m11.32-11.32l1.41-1.41"/></svg>',
  dark:
    '<svg width="15" height="15" fill="none" viewBox="0 0 24 24" stroke="currentColor" stroke-width="2"><path stroke-linecap="round" stroke-linejoin="round" d="M21 12.79A9 9 0 1111.21 3a7 7 0 009.79 9.79z"/></svg>',
};

const localeListeners = [];
let systemThemeMediaQuery = null;

export function onLocaleChange(fn) {
  if (typeof fn === "function") localeListeners.push(fn);
}

export function setActiveView(viewName, scrollTargetId = null) {
  appState.activeView = VIEW_TITLES[viewName] ? viewName : "optimize";
  document.querySelectorAll(".nav-item").forEach((btn) => {
    btn.classList.toggle("active", btn.dataset.view === appState.activeView);
  });
  document.querySelectorAll(".view-panel").forEach((panel) => {
    panel.classList.toggle("hidden", panel.id !== `view-${appState.activeView}`);
  });
  if (els.topbarViewTitle) {
    els.topbarViewTitle.textContent = t(`nav.${appState.activeView}`);
  }
  if (scrollTargetId) {
    requestAnimationFrame(() => {
      document.getElementById(scrollTargetId)?.scrollIntoView({
        behavior: "smooth",
        block: "start",
      });
    });
  }
}

export function updateSidebarResponsive(forceCollapse = null) {
  if (!els.appSidebar) return;
  if (forceCollapse !== null) {
    els.appSidebar.classList.toggle("collapsed", Boolean(forceCollapse));
    return;
  }
  const narrow = window.innerWidth < 860 && window.innerWidth > 720;
  let savedCollapsed = false;
  try {
    savedCollapsed = localStorage.getItem("rustpix_sidebar_collapsed") === "1";
  } catch {}
  els.appSidebar.classList.toggle("collapsed", appState.sidebarUserToggled ? savedCollapsed : savedCollapsed || narrow);
}

function themeLabel(mode) {
  if (mode === "light") return t("theme.light");
  if (mode === "dark") return t("theme.dark");
  return t("theme.system");
}

export function applyThemeMode(mode) {
  const cleanMode = ["system", "light", "dark"].includes(mode) ? mode : "system";
  appState.currentConfig.theme = cleanMode;
  try {
    localStorage.setItem("rustpix_theme", cleanMode);
  } catch {}

  const prefersDark =
    window.matchMedia && window.matchMedia("(prefers-color-scheme: dark)").matches;
  const resolvedDark = cleanMode === "dark" || (cleanMode === "system" && prefersDark);
  document.documentElement.setAttribute("data-theme", resolvedDark ? "dark" : "light");

  if (els.themeCycleIcon) {
    els.themeCycleIcon.innerHTML = THEME_ICONS[cleanMode] || THEME_ICONS.system;
  }
  if (els.themeCycleLabel) {
    els.themeCycleLabel.textContent = themeLabel(cleanMode);
  }
  if (els.themeSegmented) {
    els.themeSegmented.querySelectorAll('input[name="theme-mode"]').forEach((r) => {
      r.checked = r.value === cleanMode;
    });
  }
}

export function applyLanguageSetting(mode) {
  const cleanMode = ["auto", "vi", "en"].includes(mode) ? mode : "auto";
  appState.currentConfig.language = cleanMode;

  if (window.RustPixI18n) {
    window.RustPixI18n.setLanguage(cleanMode);
    document.title = window.RustPixI18n.t("app.docTitle");
    document.documentElement.lang = window.RustPixI18n.getLang();
  }

  if (els.langSegmented) {
    els.langSegmented.querySelectorAll('input[name="lang-mode"]').forEach((r) => {
      r.checked = r.value === cleanMode;
    });
  }

  if (els.topbarViewTitle) {
    els.topbarViewTitle.textContent = t(`nav.${appState.activeView}`);
  }
  if (els.themeCycleLabel) {
    els.themeCycleLabel.textContent = themeLabel(appState.currentConfig.theme || "system");
  }
  if (els.pngPresetVal) {
    els.pngPresetVal.textContent = t("tf.png.val", { val: els.pngPresetSlider?.value || 2 });
  }
  if (els.contextMenuStatus && els.contextMenuEnabled) {
    els.contextMenuStatus.textContent = els.contextMenuEnabled.checked
      ? t("set.port.ctxOn")
      : t("set.port.ctxOff");
  }

  window.RustPixUI?.syncAllSelects?.();
  updateOutputDirLabels();
  updateReminders();
  renderStatsBox(appState.currentConfig.stats);

  for (const cb of localeListeners) {
    try {
      cb(cleanMode);
    } catch {}
  }

  if (invoke && window.RustPixI18n) {
    invoke("update_tray_language", { lang: window.RustPixI18n.getLang() }).catch(() => {});
  }
}

function hasCustomRenamePattern() {
  const pat = els.renamePattern?.value.trim() || "{name}";
  return Boolean(pat && pat !== "{name}");
}

function hasAdvancedResize() {
  const hasMaxH = Boolean(els.maxHeight?.value.trim()) && els.resizeMode?.value !== "longest-edge";
  const isLongest = els.resizeMode?.value === "longest-edge";
  return hasMaxH || isLongest;
}

export function updateTransformDot() {
  if (!els.navDotTransform) return;
  const active = Boolean(
    els.watermarkEnabled?.checked ||
      els.srcsetEnabled?.checked ||
      els.autoTrim?.checked ||
      (els.cropAspect && els.cropAspect.value) ||
      hasAdvancedResize() ||
      hasCustomRenamePattern(),
  );
  els.navDotTransform.classList.toggle("hidden", !active);
}

export function updateOutputDirLabels() {
  const customDir = appState.currentConfig.output_dir;
  if (els.customDirInlineLabel) {
    els.customDirInlineLabel.textContent =
      customDir ||
      (appState.defaultOutputDir
        ? t("opt.dedicatedDefaultLabel", { dir: appState.defaultOutputDir })
        : t("opt.dedicatedDefaultShort"));
    els.customDirInlineLabel.title = customDir || appState.defaultOutputDir || "";
  }
  if (els.btnClearOutputDirInline) {
    els.btnClearOutputDirInline.classList.toggle("hidden", !customDir);
  }
}

export function updateReminders() {
  if (els.remCrop) {
    els.remCrop.classList.toggle("hidden", !els.cropAspect?.value);
  }
  if (els.remTrim) {
    els.remTrim.classList.toggle("hidden", !els.autoTrim?.checked);
  }
  if (els.remResizeAdv) {
    els.remResizeAdv.classList.toggle("hidden", !hasAdvancedResize());
  }
  if (els.remWatermark) {
    els.remWatermark.classList.toggle("hidden", !els.watermarkEnabled?.checked);
  }
  if (els.remSrcset) {
    els.remSrcset.classList.toggle("hidden", !els.srcsetEnabled?.checked);
  }
  if (els.remRename) {
    els.remRename.classList.toggle("hidden", !hasCustomRenamePattern());
  }
  const mode = els.saveModeSelect?.value || "dedicated";
  const hasCustomDir = mode === "dedicated" && Boolean(appState.currentConfig.output_dir);
  if (els.remCustomDir) {
    els.remCustomDir.classList.toggle("hidden", !hasCustomDir);
  }
  if (els.remOverwrite) {
    els.remOverwrite.classList.toggle("hidden", mode !== "overwrite");
  }
  updateTransformDot();
}

export function renderStatsBox(stats) {
  const st = stats || { total_images: 0, total_original_bytes: 0, total_saved_bytes: 0 };
  if (els.statTotalImages) {
    els.statTotalImages.textContent = t("set.stats.imgUnit", {
      count: (st.total_images || 0).toLocaleString(),
    });
  }
  if (els.statTotalOrig) {
    els.statTotalOrig.textContent = formatBytes(st.total_original_bytes || 0);
  }
  if (els.statTotalSaved) {
    els.statTotalSaved.textContent = formatBytes(st.total_saved_bytes || 0);
  }
}

export function updateSaveModeUi(mode) {
  const cleanMode = ["dedicated", "sibling", "overwrite"].includes(mode) ? mode : "dedicated";
  if (els.saveModeSelect && els.saveModeSelect.value !== cleanMode) {
    els.saveModeSelect.value = cleanMode;
    window.RustPixUI?.syncSelect?.(els.saveModeSelect);
  }
  if (els.customDirInline) {
    els.customDirInline.classList.toggle("hidden", cleanMode !== "dedicated");
  }
  if (els.overwriteWarningBox) {
    els.overwriteWarningBox.classList.toggle("hidden", cleanMode !== "overwrite");
  }
  appState.currentConfig.output_mode = cleanMode;
  appState.currentConfig.overwrite_original = cleanMode === "overwrite";
  appState.lastSaveMode = cleanMode;
  updateReminders();
}

export async function confirmAndSetSaveMode(nextMode, scheduleSave, onConfirmed) {
  const prevMode = appState.lastSaveMode || "dedicated";
  if (nextMode === "overwrite" && prevMode !== "overwrite" && window.RustPixUI) {
    const ok = await window.RustPixUI.confirm({
      title: t("dlg.overwriteModeTitle"),
      message: t("dlg.overwriteModeMsg"),
      tone: "danger",
      confirmText: t("dlg.overwriteModeBtn"),
    });
    if (!ok) {
      updateSaveModeUi(prevMode);
      return false;
    }
  }
  updateSaveModeUi(nextMode);
  scheduleSave?.();
  onConfirmed?.();
  return true;
}

export function bindThemeLangEvents(scheduleSave) {
  document.querySelectorAll(".nav-item").forEach((btn) => {
    btn.addEventListener("click", () => {
      if (btn.dataset.view) setActiveView(btn.dataset.view);
    });
  });

  if (els.btnToggleSidebar) {
    els.btnToggleSidebar.addEventListener("click", () => {
      if (!els.appSidebar) return;
      appState.sidebarUserToggled = true;
      const collapsed = !els.appSidebar.classList.contains("collapsed");
      els.appSidebar.classList.toggle("collapsed", collapsed);
      try {
        localStorage.setItem("rustpix_sidebar_collapsed", collapsed ? "1" : "0");
      } catch {}
    });
  }

  window.addEventListener("resize", () => updateSidebarResponsive(null));
  updateSidebarResponsive(null);

  if (els.btnThemeCycle) {
    els.btnThemeCycle.addEventListener("click", () => {
      const order = ["system", "light", "dark"];
      const idx = order.indexOf(appState.currentConfig.theme || "system");
      applyThemeMode(order[(idx + 1) % order.length]);
      scheduleSave?.();
    });
  }

  if (els.themeSegmented) {
    els.themeSegmented.querySelectorAll('input[name="theme-mode"]').forEach((r) => {
      r.addEventListener("change", () => {
        if (r.checked) {
          applyThemeMode(r.value);
          scheduleSave?.();
        }
      });
    });
  }

  if (els.langSegmented) {
    els.langSegmented.querySelectorAll('input[name="lang-mode"]').forEach((r) => {
      r.addEventListener("change", () => {
        if (r.checked) {
          applyLanguageSetting(r.value);
          scheduleSave?.();
        }
      });
    });
  }

  if (window.matchMedia && !systemThemeMediaQuery) {
    systemThemeMediaQuery = window.matchMedia("(prefers-color-scheme: dark)");
    systemThemeMediaQuery.addEventListener("change", () => {
      if ((appState.currentConfig.theme || "system") === "system") {
        applyThemeMode("system");
      }
    });
  }

  els.remCrop?.addEventListener("click", () => setActiveView("transform", "card-geometry"));
  els.remTrim?.addEventListener("click", () => setActiveView("transform", "card-geometry"));
  els.remResizeAdv?.addEventListener("click", () => setActiveView("transform", "card-geometry"));
  els.remWatermark?.addEventListener("click", () => setActiveView("transform", "card-watermark"));
  els.remSrcset?.addEventListener("click", () => setActiveView("transform", "card-output-rules"));
  els.remRename?.addEventListener("click", () => setActiveView("transform", "card-output-rules"));
  els.remCustomDir?.addEventListener("click", () => setActiveView("optimize", "custom-dir-inline"));
  els.remOverwrite?.addEventListener("click", () => setActiveView("optimize", "save-mode-select"));
}
