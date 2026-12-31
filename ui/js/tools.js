import {
  els,
  appState,
  t,
  parentDirOf,
  formatBytes,
  escapeHtml,
  normalizeHexInput,
  updateSliderFill,
  updateAllSliderFills,
  showToast,
  invoke,
  listen,
} from "./state.js";

/** Tools that open on their own page and take dropped images. */
const DROP_TOOLS = {
  pdf: { button: "btnImagesToPdf", many: true },
  collage: { button: "btnCreateCollage", many: true },
  aiBg: { button: "btnAiRemoveBg", model: "u2netp" },
  aiUp: { button: "btnAiUpscale", model: "realesrgan-x4v3" },
  social: { button: "btnGenSocial" },
  exif: { button: "btnPickExifFile" },
  strip: { button: "btnStripMetadata" },
  favicon: { button: "btnGenFavicon" },
  embed: { button: "btnGenEmbed" },
  palette: { button: "btnExtractPalette" },
};

/** Same list as the "Images" filter of the pick_files dialog. */
const IMAGE_FILE = /\.(jpe?g|png|webp|avif|hei[cf]|bmp|tiff?|gif|svg)$/i;

const AI_FALLBACK_SPECS = {
  u2netp: { id: "u2netp", name: "U2Netp (Background Removal)", approx_mb: 4.7, license: "Apache-2.0", filename: "u2netp.onnx", installed: false, size_bytes: 0 },
  "realesrgan-x4v3": { id: "realesrgan-x4v3", name: "Real-ESRGAN General x4v3 (Upscale)", approx_mb: 4.8, license: "BSD-3-Clause", filename: "realesr-general-x4v3.onnx", installed: false, size_bytes: 0 },
};

let openTool = null;
let droppedPaths = null;

const toolPanels = () => Array.from(document.querySelectorAll("[data-tool-panel]"));

export function refreshToolsHeader() {
  if (!openTool) return;
  for (const part of ["title", "desc"]) {
    document.getElementById(`tools-bar-${part}`).textContent = t(`tools.${openTool}.${part}`);
  }
}

/** Shows one tool, or the list of tools when `toolId` is null. */
export function showTool(toolId) {
  const previous = openTool;
  openTool = toolId;
  const panels = toolPanels();
  const active = panels.find((panel) => panel.dataset.toolPanel === toolId);
  panels.forEach((panel) => {
    panel.classList.remove("drag-active");
    panel.classList.toggle("hidden", panel !== active);
  });
  document.getElementById("tools-home").classList.toggle("hidden", Boolean(active));
  document.getElementById("tools-bar").classList.toggle("hidden", !active);
  document
    .querySelector(".tools-shell")
    .classList.toggle("is-narrow", Boolean(active?.classList.contains("tool-single")));
  refreshToolsHeader();
  document.getElementById("view-tools").scrollTop = 0;

  if (active) {
    document.getElementById("btn-tools-back").focus({ preventScroll: true });
    window.RustPixUI?.syncAllSelects?.();
    updateAllSliderFills();
  } else if (previous) {
    document.querySelector(`[data-tool-open="${previous}"]`)?.focus();
  }
}

/** The tool on screen, or null on the list and in other views. */
export function getVisibleTool() {
  return document.getElementById("view-tools").classList.contains("hidden") ? null : openTool;
}

export function setToolDragging(active) {
  toolPanels().forEach((panel) => {
    panel.classList.toggle("drag-active", active && panel.dataset.toolPanel === openTool);
  });
}

/** Runs the open tool on dropped files, as if they were picked in its dialog. */
export function dropOnTool(paths) {
  const tool = DROP_TOOLS[openTool];
  const images = (paths || []).filter((path) => IMAGE_FILE.test(path));
  if (!tool) return;
  if (images.length === 0) {
    showToast(t("tools.dropNone"), "info");
    return;
  }
  const button = els[tool.button];
  if (button.disabled) {
    const missing =
      tool.model && !(appState.aiModelsStatus || []).some((m) => m.id === tool.model && m.installed);
    showToast(missing ? t("tools.dropNeedModel") : t("tools.dropBusy"), "info");
    return;
  }
  if (!tool.many && images.length > 1) showToast(t("tools.dropFirst"), "info");
  // The click handler reads this before its first pause.
  droppedPaths = images;
  button.click();
  droppedPaths = null;
}

async function chooseFiles(title) {
  return droppedPaths || invoke("pick_files", { title });
}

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

export function refreshSocialDirLabel() {
  if (els.socialOutputDirLabel) {
    const customDir = appState.socialOutputDir;
    els.socialOutputDirLabel.textContent = customDir || t("tools.social.defaultDir");
    els.socialOutputDirLabel.title = customDir || "";
  }
  if (els.btnClearSocialDir) {
    els.btnClearSocialDir.classList.toggle("hidden", !appState.socialOutputDir);
  }
}

export function renderAiModelsUi(list = appState.aiModelsStatus) {
  const byId = new Map((list || []).map((m) => [m.id, m]));
  const applySlot = (id, badgeEl, dlBtn, delBtn, runBtn) => {
    const st = byId.get(id) || AI_FALLBACK_SPECS[id];
    const ready = Boolean(st?.installed);
    if (badgeEl) {
      badgeEl.textContent = ready
        ? t("tools.ai.modelReady", { size: formatBytes(st.size_bytes), license: st.license })
        : t("tools.ai.modelMissing", { mb: st.approx_mb, license: st.license });
      badgeEl.className = `badge ${ready ? "badge-success" : "badge-neutral"} tabular-nums`;
    }
    if (dlBtn) {
      dlBtn.classList.toggle("hidden", ready);
      if (!dlBtn.disabled) dlBtn.textContent = t("tools.ai.downloadBtn");
    }
    if (delBtn) delBtn.classList.toggle("hidden", !ready);
    if (runBtn) runBtn.disabled = !ready;
  };

  applySlot("u2netp", els.aiBgStatusBadge, els.btnAiBgDownload, els.btnAiBgDelete, els.btnAiRemoveBg);
  applySlot("realesrgan-x4v3", els.aiUpStatusBadge, els.btnAiUpDownload, els.btnAiUpDelete, els.btnAiUpscale);
}

export async function refreshAiModelsStatus() {
  if (!invoke) {
    renderAiModelsUi([]);
    return;
  }
  try {
    const list = await invoke("get_ai_models_status");
    appState.aiModelsStatus = Array.isArray(list) ? list : [];
    renderAiModelsUi(appState.aiModelsStatus);
  } catch {
    renderAiModelsUi([]);
  }
}

export function bindToolsEvents({ openExifModal }) {
  refreshFaviconDirLabel();

  document.querySelectorAll("[data-tool-open]").forEach((row) => {
    row.addEventListener("click", () => showTool(row.dataset.toolOpen));
  });
  document.getElementById("btn-tools-back").addEventListener("click", () => showTool(null));
  // Pressing "Tools" again goes back to the list. Capture runs before the view switch.
  document.querySelector('.rp-tab-btn[data-view="tools"]')?.addEventListener(
    "click",
    () => {
      if (getVisibleTool()) showTool(null);
    },
    true,
  );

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
      const files = await chooseFiles(t("picker.faviconTitle"));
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
      const files = await chooseFiles(t("picker.exifTitle"));
      if (!files || files.length === 0) return;
      await openExifModal?.(files[0]);
    } catch (err) {
      showToast(t("toast.scanErr", { err }), "error");
    }
  });

  // 1. Lossless Metadata Stripper
  els.btnStripMetadata?.addEventListener("click", async () => {
    if (!invoke) return;
    try {
      const files = await chooseFiles(t("picker.stripTitle"));
      if (!files || files.length === 0) return;
      const srcPath = files[0];
      const srcName = srcPath.split(/[/\\]/).pop() || srcPath;
      const overwrite = els.stripMode?.value === "overwrite";

      const ok = await window.RustPixUI?.confirm({
        title: t("dlg.stripExifTitle"),
        message: overwrite
          ? t("dlg.stripOverwriteMsg", { name: srcName })
          : t("dlg.stripCopyMsg", { name: srcName }),
        tone: overwrite ? "danger" : "info",
        confirmText: t("dlg.stripExifBtn"),
      });
      if (!ok) return;

      els.btnStripMetadata.disabled = true;
      els.btnStripMetadata.textContent = t("tools.strip.working");
      const res = await invoke("strip_metadata_lossless", {
        inputPath: srcPath,
        outputPath: null,
        overwrite,
      });
      appState.lastStripOutputPath = res.output_path;
      els.stripResult?.classList.remove("hidden");
      const chunksText = res.removed_chunks?.length ? res.removed_chunks.join(", ") : "0";
      if (els.stripResultText) {
        els.stripResultText.textContent = t("tools.strip.done", {
          count: res.removed_chunks?.length || 0,
          chunks: chunksText,
          orig: formatBytes(res.original_size),
          newSize: formatBytes(res.new_size),
        });
      }
      if (res.removed_chunks && res.removed_chunks.length > 0) {
        showToast(
          t("toast.stripDone", { chunks: chunksText, saved: formatBytes(res.saved_bytes) }),
          "success",
        );
      } else {
        showToast(t("toast.stripNone", { out: res.output_path }), "info");
      }
    } catch (err) {
      showToast(t("toast.stripErr", { err }), "error");
    } finally {
      if (els.btnStripMetadata) {
        els.btnStripMetadata.disabled = false;
        els.btnStripMetadata.textContent = t("tools.strip.btn");
      }
    }
  });

  els.btnOpenStripFile?.addEventListener("click", async () => {
    if (!invoke || !appState.lastStripOutputPath) return;
    try {
      await invoke("reveal_in_explorer", { path: appState.lastStripOutputPath });
    } catch (err) {
      showToast(t("toast.openDirErr", { err }), "error");
    }
  });

  // 2. Color Palette Extractor
  els.btnExtractPalette?.addEventListener("click", async () => {
    if (!invoke) return;
    try {
      const files = await chooseFiles(t("picker.paletteTitle"));
      if (!files || files.length === 0) return;
      els.btnExtractPalette.disabled = true;
      els.btnExtractPalette.textContent = t("tools.palette.working");
      const maxColors = parseInt(els.paletteCount?.value || "6", 10) || 6;
      const res = await invoke("extract_color_palette", {
        inputPath: files[0],
        maxColors,
      });
      appState.lastPaletteCss = res.css_variables || "";
      appState.lastPaletteTw = res.tailwind_snippet || "";
      els.paletteResult?.classList.remove("hidden");
      if (els.paletteSwatches) {
        els.paletteSwatches.innerHTML = (res.colors || [])
          .map(
            (sw) =>
              `<button type="button" class="palette-swatch" data-hex="${escapeHtml(sw.hex)}" title="${escapeHtml(sw.rgb)}">` +
              `<span class="palette-swatch-color" style="background:${escapeHtml(sw.hex)}"></span>` +
              `<span class="palette-swatch-meta"><strong class="tabular-nums">${escapeHtml(sw.hex)}</strong><span class="tabular-nums">${sw.percent}%</span></span>` +
              `</button>`,
          )
          .join("");
        els.paletteSwatches.querySelectorAll(".palette-swatch").forEach((btn) => {
          btn.addEventListener("click", async () => {
            const hex = btn.getAttribute("data-hex") || "";
            try {
              await navigator.clipboard.writeText(hex);
              showToast(t("toast.paletteCopyHex", { hex }), "success");
            } catch {}
          });
        });
      }
      showToast(t("toast.paletteDone", { count: res.colors?.length || 0 }), "success");
    } catch (err) {
      showToast(t("toast.paletteErr", { err }), "error");
    } finally {
      if (els.btnExtractPalette) {
        els.btnExtractPalette.disabled = false;
        els.btnExtractPalette.textContent = t("tools.palette.btn");
      }
    }
  });

  els.btnCopyPaletteCss?.addEventListener("click", async () => {
    try {
      await navigator.clipboard.writeText(appState.lastPaletteCss || "");
      showToast(t("toast.paletteCopyCss"), "success");
    } catch {}
  });

  els.btnCopyPaletteTw?.addEventListener("click", async () => {
    try {
      await navigator.clipboard.writeText(appState.lastPaletteTw || "");
      showToast(t("toast.paletteCopyTw"), "success");
    } catch {}
  });

  // 3. Images -> PDF
  els.pdfQuality?.addEventListener("input", () => {
    if (els.pdfQualityVal) els.pdfQualityVal.textContent = `${els.pdfQuality.value}%`;
    updateSliderFill(els.pdfQuality);
  });

  els.btnImagesToPdf?.addEventListener("click", async () => {
    if (!invoke) return;
    try {
      const files = await chooseFiles(t("picker.pdfImagesTitle"));
      if (!files || files.length === 0) return;

      els.btnImagesToPdf.disabled = true;
      els.btnImagesToPdf.textContent = t("tools.pdf.working");
      const res = await invoke("images_to_pdf", {
        inputPaths: files,
        outputPath: null,
        pageMode: els.pdfPageMode?.value || "auto",
        quality: parseInt(els.pdfQuality?.value || "85", 10) || 85,
        title: t("picker.pdfSaveTitle"),
      });
      if (!res) return;
      appState.lastPdfPath = res.output_path;
      els.pdfResult?.classList.remove("hidden");
      if (els.pdfResultText) {
        els.pdfResultText.textContent = t("tools.pdf.done", {
          pages: res.page_count,
          size: formatBytes(res.file_size),
        });
      }
      showToast(t("toast.pdfDone", { pages: res.page_count, size: formatBytes(res.file_size) }), "success");
    } catch (err) {
      showToast(t("toast.pdfErr", { err }), "error");
    } finally {
      if (els.btnImagesToPdf) {
        els.btnImagesToPdf.disabled = false;
        els.btnImagesToPdf.textContent = t("tools.pdf.btn");
      }
    }
  });

  els.btnOpenPdf?.addEventListener("click", async () => {
    if (!invoke || !appState.lastPdfPath) return;
    try {
      await invoke("reveal_in_explorer", { path: appState.lastPdfPath });
    } catch (err) {
      showToast(t("toast.openDirErr", { err }), "error");
    }
  });

  // 4. Web Embed Base64 / CSS Data URI
  els.embedQuality?.addEventListener("input", () => {
    if (els.embedQualityVal) els.embedQualityVal.textContent = `${els.embedQuality.value}%`;
    updateSliderFill(els.embedQuality);
  });

  els.btnGenEmbed?.addEventListener("click", async () => {
    if (!invoke) return;
    try {
      const files = await chooseFiles(t("picker.embedTitle"));
      if (!files || files.length === 0) return;

      els.btnGenEmbed.disabled = true;
      els.btnGenEmbed.textContent = t("tools.embed.working");
      const rawMaxW = parseInt(els.embedMaxWidth?.value.trim() || "", 10);
      const res = await invoke("generate_web_embed", {
        inputPath: files[0],
        format: els.embedFormat?.value || "webp",
        quality: parseInt(els.embedQuality?.value || "82", 10) || 82,
        maxWidth: Number.isFinite(rawMaxW) && rawMaxW > 0 ? rawMaxW : null,
      });
      appState.lastEmbedResult = res;
      els.embedResult?.classList.remove("hidden");
      if (els.embedStatsText) {
        els.embedStatsText.textContent = t("tools.embed.stats", {
          fmt: res.format,
          w: res.width,
          h: res.height,
          raw: formatBytes(res.raw_bytes),
          b64: formatBytes(res.base64_bytes),
        });
      }
      if (els.embedPreviewCode) {
        const preview = res.data_uri.length > 260 ? `${res.data_uri.slice(0, 260)}...` : res.data_uri;
        els.embedPreviewCode.textContent = preview;
      }
      showToast(t("toast.embedDone", { size: formatBytes(res.base64_bytes) }), "success");
    } catch (err) {
      showToast(t("toast.embedErr", { err }), "error");
    } finally {
      if (els.btnGenEmbed) {
        els.btnGenEmbed.disabled = false;
        els.btnGenEmbed.textContent = t("tools.embed.btn");
      }
    }
  });

  els.btnCopyEmbedUri?.addEventListener("click", async () => {
    try {
      await navigator.clipboard.writeText(appState.lastEmbedResult?.data_uri || "");
      showToast(t("toast.embedCopied", { kind: "Data URI" }), "success");
    } catch {}
  });
  els.btnCopyEmbedCss?.addEventListener("click", async () => {
    try {
      await navigator.clipboard.writeText(appState.lastEmbedResult?.css_snippet || "");
      showToast(t("toast.embedCopied", { kind: "CSS" }), "success");
    } catch {}
  });
  els.btnCopyEmbedHtml?.addEventListener("click", async () => {
    try {
      await navigator.clipboard.writeText(appState.lastEmbedResult?.html_img_snippet || "");
      showToast(t("toast.embedCopied", { kind: "<img>" }), "success");
    } catch {}
  });

  // 5. Social Media Kit
  refreshSocialDirLabel();
  els.socialQuality?.addEventListener("input", () => {
    if (els.socialQualityVal) els.socialQualityVal.textContent = `${els.socialQuality.value}%`;
    updateSliderFill(els.socialQuality);
  });

  els.btnPickSocialDir?.addEventListener("click", async () => {
    if (!invoke) return;
    try {
      const folder = await invoke("pick_folder", { title: t("picker.socialDirTitle") });
      if (folder) {
        appState.socialOutputDir = folder;
        refreshSocialDirLabel();
      }
    } catch (err) {
      showToast(t("toast.pickDirErr", { err }), "error");
    }
  });

  els.btnClearSocialDir?.addEventListener("click", () => {
    appState.socialOutputDir = null;
    refreshSocialDirLabel();
  });

  els.btnGenSocial?.addEventListener("click", async () => {
    if (!invoke) return;
    try {
      const files = await chooseFiles(t("picker.socialTitle"));
      if (!files || files.length === 0) return;
      const srcPath = files[0];
      const srcName = srcPath.split(/[/\\]/).pop() || srcPath;
      const stem = srcName.replace(/\.[^.]+$/, "") || "social";
      const customDir = appState.socialOutputDir || null;
      const destPreview = customDir || `${parentDirOf(srcPath) || "."}/${stem}-social-kit`;

      const ok = await window.RustPixUI?.confirm({
        title: t("dlg.socialTitle"),
        message: t("dlg.socialMsg", { name: srcName, dest: destPreview }),
        tone: "info",
        confirmText: t("dlg.socialBtn"),
      });
      if (!ok) return;

      els.btnGenSocial.disabled = true;
      els.btnGenSocial.textContent = t("tools.social.working");
      const res = await invoke("generate_social_kit", {
        inputPath: srcPath,
        outputDir: customDir,
        format: els.socialFormat?.value || "webp",
        quality: parseInt(els.socialQuality?.value || "85", 10) || 85,
      });
      appState.lastSocialDir = res.output_dir;
      appState.lastSocialMetaSnippet = res.meta_tags_snippet || "";
      els.socialResult?.classList.remove("hidden");
      if (els.socialResultText) {
        els.socialResultText.textContent = t("tools.social.done", {
          count: res.items?.length || 0,
          size: formatBytes(res.total_size),
        });
      }
      if (els.socialKitList) {
        els.socialKitList.innerHTML = (res.items || [])
          .map(
            (it) =>
              `<div class="social-kit-row"><span><strong>${escapeHtml(it.label)}</strong> · ${it.width}×${it.height}</span><span class="tabular-nums text-xs-muted">${escapeHtml(formatBytes(it.size))}</span></div>`,
          )
          .join("");
      }
      showToast(t("toast.socialDone", { count: res.items?.length || 0 }), "success");
    } catch (err) {
      showToast(t("toast.socialErr", { err }), "error");
    } finally {
      if (els.btnGenSocial) {
        els.btnGenSocial.disabled = false;
        els.btnGenSocial.textContent = t("tools.social.btn");
      }
    }
  });

  els.btnCopySocialMeta?.addEventListener("click", async () => {
    try {
      await navigator.clipboard.writeText(appState.lastSocialMetaSnippet || "");
      showToast(t("toast.socialCopyMeta"), "success");
    } catch {}
  });

  els.btnOpenSocialDir?.addEventListener("click", async () => {
    if (!invoke || !appState.lastSocialDir) return;
    try {
      await invoke("reveal_in_explorer", { path: appState.lastSocialDir });
    } catch (err) {
      showToast(t("toast.openDirErr", { err }), "error");
    }
  });

  // 6. Collage & Contact Sheet
  const syncCollageLayoutUi = () => {
    const isGrid = (els.collageLayout?.value || "grid") === "grid";
    if (els.collageColumns) els.collageColumns.disabled = !isGrid;
  };
  syncCollageLayoutUi();
  els.collageLayout?.addEventListener("change", syncCollageLayoutUi);

  els.collageBgPicker?.addEventListener("input", () => {
    const hex = normalizeHexInput(els.collageBgPicker.value);
    if (els.collageBgColor) els.collageBgColor.value = hex;
  });
  els.collageBgColor?.addEventListener("change", () => {
    const hex = normalizeHexInput(els.collageBgColor.value);
    els.collageBgColor.value = hex;
    if (els.collageBgPicker) els.collageBgPicker.value = hex;
  });

  els.btnCreateCollage?.addEventListener("click", async () => {
    if (!invoke) return;
    try {
      const files = await chooseFiles(t("picker.collageImagesTitle"));
      if (!files || files.length === 0) return;

      els.btnCreateCollage.disabled = true;
      els.btnCreateCollage.textContent = t("tools.collage.working");
      const res = await invoke("create_image_collage", {
        inputPaths: files,
        outputPath: null,
        layout: els.collageLayout?.value || "grid",
        columns: parseInt(els.collageColumns?.value || "3", 10) || 3,
        gapPx: parseInt(els.collageGap?.value || "16", 10) || 0,
        bgColor: normalizeHexInput(els.collageBgColor?.value || "#FFFFFF"),
        cellSize: parseInt(els.collageCellSize?.value || "512", 10) || 512,
        format: els.collageFormat?.value || "png",
        quality: 88,
        title: t("picker.collageSaveTitle"),
      });
      if (!res) return;
      appState.lastCollagePath = res.output_path;
      els.collageResult?.classList.remove("hidden");
      if (els.collageResultText) {
        els.collageResultText.textContent = t("tools.collage.done", {
          count: res.image_count,
          cols: res.columns,
          rows: res.rows,
          w: res.width,
          h: res.height,
          size: formatBytes(res.file_size),
        });
      }
      showToast(t("toast.collageDone", { w: res.width, h: res.height }), "success");
    } catch (err) {
      showToast(t("toast.collageErr", { err }), "error");
    } finally {
      if (els.btnCreateCollage) {
        els.btnCreateCollage.disabled = false;
        els.btnCreateCollage.textContent = t("tools.collage.btn");
      }
    }
  });

  els.btnOpenCollage?.addEventListener("click", async () => {
    if (!invoke || !appState.lastCollagePath) return;
    try {
      await invoke("reveal_in_explorer", { path: appState.lastCollagePath });
    } catch (err) {
      showToast(t("toast.openDirErr", { err }), "error");
    }
  });

  // 7. AI Studio (On-Demand Pure-Rust ONNX)
  const syncAiBgModeUi = () => {
    const isSolid = els.aiBgMode?.value === "solid";
    els.aiBgColorWrap?.classList.toggle("hidden", !isSolid);
  };
  syncAiBgModeUi();
  els.aiBgMode?.addEventListener("change", syncAiBgModeUi);
  els.aiBgColorPicker?.addEventListener("input", () => {
    const hex = normalizeHexInput(els.aiBgColorPicker.value);
    if (els.aiBgColor) els.aiBgColor.value = hex;
  });
  els.aiBgColor?.addEventListener("change", () => {
    const hex = normalizeHexInput(els.aiBgColor.value);
    els.aiBgColor.value = hex;
    if (els.aiBgColorPicker) els.aiBgColorPicker.value = hex;
  });

  const handleDownloadModel = async (modelId, dlBtn, progressWrap, progressBar, progressLabel) => {
    if (!invoke) return;
    const spec =
      (appState.aiModelsStatus || []).find((m) => m.id === modelId) || AI_FALLBACK_SPECS[modelId];
    const ok = await window.RustPixUI?.confirm({
      title: t("dlg.aiDownloadTitle"),
      message: t("dlg.aiDownloadMsg", {
        name: spec?.name || modelId,
        mb: spec?.approx_mb || "5",
        license: spec?.license || "Open-Source",
      }),
      tone: "info",
      confirmText: t("dlg.aiDownloadBtn"),
    });
    if (!ok) return;

    if (dlBtn) {
      dlBtn.disabled = true;
      dlBtn.textContent = t("tools.ai.downloading");
    }
    progressWrap?.classList.remove("hidden");
    if (progressBar) progressBar.style.width = "0%";
    if (progressLabel) progressLabel.textContent = "0%";
    try {
      const updated = await invoke("download_ai_model", { modelId });
      await refreshAiModelsStatus();
      showToast(t("toast.aiModelDownloaded", { name: updated?.name || modelId }), "success");
    } catch (err) {
      showToast(t("toast.aiModelDownloadErr", { err }), "error");
    } finally {
      if (dlBtn) {
        dlBtn.disabled = false;
        dlBtn.textContent = t("tools.ai.downloadBtn");
      }
      progressWrap?.classList.add("hidden");
    }
  };

  const handleImportModel = async (modelId) => {
    if (!invoke) return;
    try {
      const status = await invoke("import_ai_model", {
        modelId,
        sourcePath: null,
        title: t("picker.aiOnnxTitle"),
      });
      if (!status) return;
      await refreshAiModelsStatus();
      showToast(t("toast.aiModelImported", { name: status.name }), "success");
    } catch (err) {
      showToast(t("toast.aiModelImportErr", { err }), "error");
    }
  };

  const handleDeleteModel = async (modelId) => {
    if (!invoke) return;
    const spec =
      (appState.aiModelsStatus || []).find((m) => m.id === modelId) || AI_FALLBACK_SPECS[modelId];
    const ok = await window.RustPixUI?.confirm({
      title: t("dlg.aiDeleteTitle"),
      message: t("dlg.aiDeleteMsg", {
        name: spec?.name || modelId,
        filename: spec?.filename || `${modelId}.onnx`,
      }),
      tone: "danger",
      confirmText: t("dlg.aiDeleteBtn"),
    });
    if (!ok) return;
    try {
      await invoke("delete_ai_model", { modelId });
      await refreshAiModelsStatus();
      showToast(t("toast.aiModelDeleted", { name: spec?.name || modelId }), "info");
    } catch (err) {
      showToast(t("toast.aiModelDeleteErr", { err }), "error");
    }
  };

  els.btnAiBgDownload?.addEventListener("click", () =>
    handleDownloadModel(
      "u2netp",
      els.btnAiBgDownload,
      els.aiBgProgressWrap,
      els.aiBgProgressBar,
      els.aiBgProgressLabel,
    ),
  );
  els.btnAiBgImport?.addEventListener("click", () => handleImportModel("u2netp"));
  els.btnAiBgDelete?.addEventListener("click", () => handleDeleteModel("u2netp"));

  els.btnAiUpDownload?.addEventListener("click", () =>
    handleDownloadModel(
      "realesrgan-x4v3",
      els.btnAiUpDownload,
      els.aiUpProgressWrap,
      els.aiUpProgressBar,
      els.aiUpProgressLabel,
    ),
  );
  els.btnAiUpImport?.addEventListener("click", () => handleImportModel("realesrgan-x4v3"));
  els.btnAiUpDelete?.addEventListener("click", () => handleDeleteModel("realesrgan-x4v3"));

  els.btnAiRemoveBg?.addEventListener("click", async () => {
    if (!invoke) return;
    try {
      const files = await chooseFiles(t("picker.aiBgInputTitle"));
      if (!files || files.length === 0) return;

      els.btnAiRemoveBg.disabled = true;
      els.btnAiRemoveBg.textContent = t("tools.aiBg.working");
      const res = await invoke("ai_remove_background", {
        inputPath: files[0],
        outputPath: null,
        bgMode: els.aiBgMode?.value || "transparent",
        bgColor: normalizeHexInput(els.aiBgColor?.value || "#FFFFFF"),
        format: els.aiBgFormat?.value || "png",
        quality: 92,
        title: t("picker.aiBgSaveTitle"),
      });
      if (!res) return;
      appState.lastAiBgPath = res.output_path;
      els.aiBgResult?.classList.remove("hidden");
      if (els.aiBgResultText) {
        els.aiBgResultText.textContent = t("tools.aiBg.done", {
          w: res.width,
          h: res.height,
          size: formatBytes(res.file_size),
          ms: res.elapsed_ms,
        });
      }
      showToast(t("toast.aiBgDone", { w: res.width, h: res.height }), "success");
    } catch (err) {
      showToast(t("toast.aiBgErr", { err }), "error");
    } finally {
      if (els.btnAiRemoveBg) {
        els.btnAiRemoveBg.textContent = t("tools.aiBg.btn");
      }
      renderAiModelsUi();
    }
  });

  els.btnOpenAiBg?.addEventListener("click", async () => {
    if (!invoke || !appState.lastAiBgPath) return;
    try {
      await invoke("reveal_in_explorer", { path: appState.lastAiBgPath });
    } catch (err) {
      showToast(t("toast.openDirErr", { err }), "error");
    }
  });

  els.btnAiUpscale?.addEventListener("click", async () => {
    if (!invoke) return;
    try {
      const files = await chooseFiles(t("picker.aiUpInputTitle"));
      if (!files || files.length === 0) return;

      els.btnAiUpscale.disabled = true;
      els.btnAiUpscale.textContent = t("tools.aiUp.working");
      els.aiUpProgressWrap?.classList.remove("hidden");
      if (els.aiUpProgressBar) els.aiUpProgressBar.style.width = "0%";
      if (els.aiUpProgressLabel) els.aiUpProgressLabel.textContent = "0%";

      const res = await invoke("ai_upscale_image", {
        inputPath: files[0],
        outputPath: null,
        scale: parseInt(els.aiUpScale?.value || "2", 10) === 4 ? 4 : 2,
        format: els.aiUpFormat?.value || "png",
        quality: 92,
        title: t("picker.aiUpSaveTitle"),
      });
      if (!res) return;
      appState.lastAiUpPath = res.output_path;
      els.aiUpResult?.classList.remove("hidden");
      if (els.aiUpResultText) {
        els.aiUpResultText.textContent = t("tools.aiUp.done", {
          w: res.width,
          h: res.height,
          size: formatBytes(res.file_size),
          ms: res.elapsed_ms,
        });
      }
      showToast(t("toast.aiUpDone", { w: res.width, h: res.height }), "success");
    } catch (err) {
      showToast(t("toast.aiUpErr", { err }), "error");
    } finally {
      if (els.btnAiUpscale) {
        els.btnAiUpscale.textContent = t("tools.aiUp.btn");
      }
      els.aiUpProgressWrap?.classList.add("hidden");
      renderAiModelsUi();
    }
  });

  els.btnOpenAiUp?.addEventListener("click", async () => {
    if (!invoke || !appState.lastAiUpPath) return;
    try {
      await invoke("reveal_in_explorer", { path: appState.lastAiUpPath });
    } catch (err) {
      showToast(t("toast.openDirErr", { err }), "error");
    }
  });

  if (listen) {
    listen("ai-model-download-progress", (event) => {
      const p = event?.payload;
      if (!p) return;
      const isBg = p.model_id === "u2netp";
      const wrap = isBg ? els.aiBgProgressWrap : els.aiUpProgressWrap;
      const bar = isBg ? els.aiBgProgressBar : els.aiUpProgressBar;
      const lbl = isBg ? els.aiBgProgressLabel : els.aiUpProgressLabel;
      wrap?.classList.remove("hidden");
      const pct = Number.isFinite(p.percent) ? p.percent : 0;
      if (bar) bar.style.width = `${pct}%`;
      if (lbl) {
        lbl.textContent = p.total_bytes
          ? `${pct}% (${formatBytes(p.downloaded_bytes)} / ${formatBytes(p.total_bytes)})`
          : formatBytes(p.downloaded_bytes);
      }
    }).catch(() => {});

    listen("ai-task-progress", (event) => {
      const p = event?.payload;
      if (!p || p.task !== "upscale") return;
      els.aiUpProgressWrap?.classList.remove("hidden");
      if (els.aiUpProgressBar) els.aiUpProgressBar.style.width = `${p.percent || 0}%`;
      if (els.aiUpProgressLabel) {
        els.aiUpProgressLabel.textContent = t("tools.aiUp.tileProgress", {
          cur: p.current || 0,
          total: p.total || 0,
          pct: p.percent || 0,
        });
      }
    }).catch(() => {});
  }

  refreshAiModelsStatus();
}
