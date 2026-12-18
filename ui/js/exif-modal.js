import { els, t, formatBytes, escapeHtml, invoke, showToast, syncOverlayStateToBackend } from "./state.js";

let releaseExifTrap = null;
let exifLoadSeq = 0;
let currentExifPath = null;
let currentExifTarget = null;

function isLosslessStripFormat(fmtOrPath) {
  const s = String(fmtOrPath || "").toLowerCase();
  return /\.(jpe?g|png|webp)$/.test(s) || /^(jpeg|jpg|png|webp)$/.test(s);
}

export function closeExifModal() {
  if (releaseExifTrap) {
    const rel = releaseExifTrap;
    releaseExifTrap = null;
    rel();
  }
  currentExifPath = null;
  currentExifTarget = null;
  els.exifModal?.classList.add("hidden");
  syncOverlayStateToBackend();
}

export async function openExifModal(target) {
  const inputPath = typeof target === "string" ? target : target?.input_path;
  if (!invoke || !inputPath || !els.exifModal) return;
  currentExifPath = inputPath;
  currentExifTarget = target;
  const fileName =
    (typeof target === "object" && target?.file_name) ||
    inputPath.split(/[/\\]/).pop() ||
    inputPath;
  const seq = ++exifLoadSeq;

  if (releaseExifTrap) {
    const rel = releaseExifTrap;
    releaseExifTrap = null;
    rel();
  }

  els.exifModal.classList.remove("hidden");
  syncOverlayStateToBackend();
  els.exifStripBtn?.classList.add("hidden");
  if (els.exifTitle) els.exifTitle.textContent = t("exif.titleFile", { name: fileName });
  els.exifGpsAlert?.classList.add("hidden");
  if (els.exifSummaryGrid) {
    els.exifSummaryGrid.innerHTML = `<div class="shortcut-item"><span>${escapeHtml(t("exif.loading"))}</span></div>`;
  }
  if (els.exifTagsBody) els.exifTagsBody.innerHTML = "";

  const dialogBox = els.exifModal.querySelector(".modal-dialog") || els.exifModal;
  releaseExifTrap = window.RustPixUI?.trapFocus?.(dialogBox, closeExifModal) || null;

  try {
    const info = await invoke("inspect_image_metadata", { path: inputPath });
    if (seq !== exifLoadSeq || els.exifModal.classList.contains("hidden")) return;

    els.exifGpsAlert?.classList.toggle("hidden", !info.has_gps);
    if (els.exifStripBtn) {
      els.exifStripBtn.disabled = false;
      els.exifStripBtn.textContent = t("exif.stripBtn");
      els.exifStripBtn.classList.toggle(
        "hidden",
        !isLosslessStripFormat(info.format) && !isLosslessStripFormat(inputPath),
      );
    }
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
    if (els.exifSummaryGrid) {
      els.exifSummaryGrid.innerHTML = summaryItems
        .map(
          ([k, v]) =>
            `<div class="shortcut-item"><span class="text-xs-muted">${escapeHtml(k)}</span><strong>${escapeHtml(v)}</strong></div>`,
        )
        .join("");
    }

    if (els.exifTagsBody) {
      if (info.tags && info.tags.length > 0) {
        els.exifTagsBody.innerHTML = info.tags
          .map(
            (tag) =>
              `<tr><td class="text-primary-strong">${escapeHtml(tag.tag)}</td><td>${escapeHtml(tag.value)}</td></tr>`,
          )
          .join("");
      } else {
        els.exifTagsBody.innerHTML = `<tr><td colspan="2" class="empty-cell">${escapeHtml(t("exif.none"))}</td></tr>`;
      }
    }
  } catch (err) {
    if (seq !== exifLoadSeq) return;
    if (els.exifSummaryGrid) {
      els.exifSummaryGrid.innerHTML = `<div class="shortcut-item"><span class="text-danger">${escapeHtml(String(err))}</span></div>`;
    }
  }
}

export function bindExifModalEvents() {
  els.exifClose?.addEventListener("click", closeExifModal);
  els.exifModal?.addEventListener("click", (e) => {
    if (e.target === els.exifModal) closeExifModal();
  });

  els.exifStripBtn?.addEventListener("click", async () => {
    if (!invoke || !currentExifPath) return;
    const targetPath = currentExifPath;
    const ok = await window.RustPixUI?.confirm({
      title: t("dlg.stripExifTitle"),
      message: t("dlg.stripExifMsg", { path: targetPath }),
      tone: "warning",
      confirmText: t("dlg.stripExifBtn"),
    });
    if (!ok) return;

    els.exifStripBtn.disabled = true;
    els.exifStripBtn.textContent = t("exif.stripping");
    try {
      const res = await invoke("strip_metadata_lossless", {
        inputPath: targetPath,
        outputPath: null,
        overwrite: true,
      });
      if (res.removed_chunks && res.removed_chunks.length > 0) {
        showToast(
          t("toast.stripDone", {
            chunks: res.removed_chunks.join(", "),
            saved: formatBytes(res.saved_bytes),
          }),
          "success",
        );
      } else {
        showToast(t("toast.stripNone", { out: res.output_path }), "info");
      }
      await openExifModal(currentExifTarget || targetPath);
    } catch (err) {
      showToast(t("toast.stripErr", { err }), "error");
    } finally {
      if (els.exifStripBtn) {
        els.exifStripBtn.disabled = false;
        els.exifStripBtn.textContent = t("exif.stripBtn");
      }
    }
  });
}
