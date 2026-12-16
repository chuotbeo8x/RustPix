import {
  els,
  appState,
  t,
  parentDirOf,
  normalizeHexInput,
  showToast,
  invoke,
} from "./state.js";

export function refreshFaviconDirLabel() {
  if (els.favOutputDirLabel) {
    const customDir = appState.faviconOutputDir;
    els.favOutputDirLabel.textContent = customDir || t("tools.fav.defaultDir");
    els.favOutputDirLabel.title = customDir || "";
  }
  if (els.btnClearFavDir) {
    els.btnClearFavDir.classList.toggle("hidden", !appState.faviconOutputDir);
  }
}

export function bindToolsEvents({ openExifModal }) {
  refreshFaviconDirLabel();

  els.favThemePicker?.addEventListener("input", () => {
    const hex = normalizeHexInput(els.favThemePicker.value);
    if (els.favThemeColor) els.favThemeColor.value = hex;
  });

  els.favThemeColor?.addEventListener("change", () => {
    const hex = normalizeHexInput(els.favThemeColor.value);
    els.favThemeColor.value = hex;
    if (els.favThemePicker) els.favThemePicker.value = hex;
  });

  els.btnPickFavDir?.addEventListener("click", async () => {
    if (!invoke) return;
    try {
      const folder = await invoke("pick_folder", { title: t("picker.favDirTitle") });
      if (folder) {
        appState.faviconOutputDir = folder;
        refreshFaviconDirLabel();
      }
    } catch (err) {
      showToast(t("toast.pickDirErr", { err }), "error");
    }
  });

  els.btnClearFavDir?.addEventListener("click", () => {
    appState.faviconOutputDir = null;
    refreshFaviconDirLabel();
  });

  els.btnGenFavicon?.addEventListener("click", async () => {
    if (!invoke) return;
    try {
      const files = await invoke("pick_files", { title: t("picker.faviconTitle") });
      if (!files || files.length === 0) return;

      const srcPath = files[0];
      const srcName = srcPath.split(/[/\\]/).pop() || srcPath;
      const targetBase = appState.faviconOutputDir || null;
      const destPreview = `${targetBase || parentDirOf(srcPath) || "."}/rustpix_favicons`;

      const ok = await window.RustPixUI?.confirm({
        title: t("dlg.favTitle"),
        message: t("dlg.favMsg", { name: srcName, dest: destPreview }),
        tone: "info",
        confirmText: t("dlg.favBtn"),
      });
      if (!ok) return;

      els.btnGenFavicon.disabled = true;
      els.btnGenFavicon.textContent = t("tf.fav.generating");

      const appName = els.favAppName?.value.trim() || null;
      const themeColor = normalizeHexInput(els.favThemeColor?.value || "#C2410C");
      const res = await invoke("generate_favicon_bundle", {
        inputPath: srcPath,
        outputDir: targetBase,
        appName,
        themeColor,
      });

      appState.lastFaviconDir = res.output_dir;
      els.faviconResult?.classList.remove("hidden");
      if (els.faviconFilesList) {
        els.faviconFilesList.textContent = t("tf.fav.doneText", {
          count: res.files.length,
          dir: res.output_dir,
        });
      }
      if (els.faviconHtmlSnippet) els.faviconHtmlSnippet.textContent = res.html_snippet;
      showToast(t("toast.favDone", { count: res.files.length }), "success");
    } catch (err) {
      showToast(t("toast.favErr", { err }), "error");
    } finally {
      if (els.btnGenFavicon) {
        els.btnGenFavicon.disabled = false;
        els.btnGenFavicon.textContent = t("tf.fav.btn");
      }
    }
  });

  els.btnCopyFaviconHtml?.addEventListener("click", async () => {
    try {
      await navigator.clipboard.writeText(els.faviconHtmlSnippet?.textContent || "");
      showToast(t("toast.favCopyHtml"), "success");
    } catch {}
  });

  els.btnOpenFaviconDir?.addEventListener("click", async () => {
    if (!invoke || !appState.lastFaviconDir) return;
    try {
      await invoke("reveal_in_explorer", { path: appState.lastFaviconDir });
    } catch (err) {
      showToast(t("toast.favOpenErr", { err }), "error");
    }
  });

  els.btnPickExifFile?.addEventListener("click", async () => {
    if (!invoke) return;
    try {
      const files = await invoke("pick_files", { title: t("picker.exifTitle") });
      if (!files || files.length === 0) return;
      await openExifModal?.(files[0]);
    } catch (err) {
      showToast(t("toast.scanErr", { err }), "error");
    }
  });
}
