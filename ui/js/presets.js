import {
  els,
  appState,
  DEFAULT_PRESETS,
  t,
  getPresetDisplayName,
  getPresetDisplayDesc,
  escapeHtml,
  showToast,
  invoke,
  syncOverlayStateToBackend,
} from "./state.js";

let releasePresetTrap = null;

export function summarizePresetSettings(s = {}) {
  const tags = [];
  const fmtMap = {
    original: t("opt.fmtShort.original"),
    auto: t("opt.fmtShort.auto"),
    jpeg: "JPEG",
    png: "PNG",
    webp: "WebP",
    avif: "AVIF",
  };
  tags.push(fmtMap[s.output_format] || s.output_format || "original");
  if (s.target_size_kb) tags.push(`≤${s.target_size_kb}KB`);
  else tags.push(s.dssim_enabled ? `DSSIM ${s.dssim_target}` : `Q${s.quality ?? 80}`);
  if (s.max_width || s.max_height) tags.push(`Max ${s.max_width || "∞"}×${s.max_height || "∞"}`);
  if (s.crop_aspect) tags.push(`Crop ${s.crop_aspect}`);
  if (s.auto_trim) tags.push("Trim");
  if (s.srcset_enabled && Array.isArray(s.srcset_widths)) {
    tags.push(`srcset ×${s.srcset_widths.length}`);
  }
  if (s.watermark?.enabled) tags.push("Watermark");
  if (s.preserve_copyright) tags.push("Copyright");
  return tags;
}

export function populateInspectorPresetSelect() {
  const selectEl = els.insPresetSelect;
  if (!selectEl) return;
  const presets = appState.currentConfig.presets || DEFAULT_PRESETS;
  const activeId = appState.currentConfig.active_preset_id || "";

  selectEl.innerHTML = "";
  const customOpt = document.createElement("option");
  customOpt.value = "";
  customOpt.textContent = t("pre.customOption");
  selectEl.appendChild(customOpt);

  for (const preset of presets) {
    const opt = document.createElement("option");
    opt.value = preset.id;
    opt.textContent = `Preset: ${getPresetDisplayName(preset)}`;
    selectEl.appendChild(opt);
  }

  const exists = presets.some((p) => p.id === activeId);
  selectEl.value = exists ? activeId : "";
  window.RustPixUI?.syncSelect?.(selectEl);
}

export function closePresetModal() {
  if (releasePresetTrap) {
    const rel = releasePresetTrap;
    releasePresetTrap = null;
    rel();
  }
  els.presetModal?.classList.add("hidden");
  syncOverlayStateToBackend();
}

export function openPresetModal(refreshFn) {
  if (!els.presetModal) return;
  refreshFn?.();
  if (releasePresetTrap) {
    const rel = releasePresetTrap;
    releasePresetTrap = null;
    rel();
  }
  els.presetModal.classList.remove("hidden");
  syncOverlayStateToBackend();
  const dialogBox = els.presetModal.querySelector(".modal-dialog") || els.presetModal;
  releasePresetTrap = window.RustPixUI?.trapFocus?.(dialogBox, closePresetModal) || null;
}

export function renderPresetList({ onApply, onDuplicate, onDelete }) {
  if (!els.presetList) return;
  const list = appState.currentConfig.presets || DEFAULT_PRESETS;
  els.presetList.innerHTML = "";

  for (const preset of list) {
    const isActive = appState.currentConfig.active_preset_id === preset.id;
    const isWatchPinned = appState.currentConfig.watch_folder?.preset_id === preset.id;
    const isApiPinned = appState.currentConfig.http_api?.default_preset_id === preset.id;
    const card = document.createElement("div");
    card.className = `preset-card ${isActive ? "active" : ""}`;

    const tagsHtml = summarizePresetSettings(preset.settings || {})
      .map((tag) => `<span class="badge badge-neutral tabular-nums">${escapeHtml(tag)}</span>`)
      .join("");

    const originBadge = preset.builtin
      ? `<span class="badge badge-info">${escapeHtml(t("pre.defaultBadge"))}</span>`
      : `<span class="badge badge-violet">${escapeHtml(t("pre.customBadge"))}</span>`;

    const watchBadge = isWatchPinned
      ? `<span class="badge badge-success">${escapeHtml(t("pre.watchBadge"))}</span>`
      : "";
    const apiBadge = isApiPinned
      ? `<span class="badge badge-cyan">${escapeHtml(t("pre.apiBadge"))}</span>`
      : "";

    const delBtnHtml = preset.builtin
      ? ""
      : `<button type="button" class="btn btn-sm btn-danger-soft btn-del-preset">${escapeHtml(t("pre.del"))}</button>`;

    card.innerHTML = `
      <div>
        <div class="row-between">
          <strong class="title-sm">${escapeHtml(getPresetDisplayName(preset))}</strong>
          <div class="inline-group gap-1 flex-wrap justify-end">
            ${isActive ? `<span class="badge badge-success">${escapeHtml(t("pre.inUse"))}</span>` : ""}
            ${watchBadge}${apiBadge}${originBadge}
          </div>
        </div>
        <p class="card-desc mt-1">${escapeHtml(getPresetDisplayDesc(preset))}</p>
        <div class="meta-pills mt-2">${tagsHtml}</div>
      </div>
      <div class="inline-group gap-2 flex-wrap preset-card-footer">
        <button type="button" class="btn btn-sm btn-dup-preset">${escapeHtml(t("pre.dup"))}</button>
        ${delBtnHtml}
        <button type="button" class="btn btn-sm btn-primary btn-apply-preset">${escapeHtml(t("pre.apply"))}</button>
      </div>
    `;

    card.querySelector(".btn-apply-preset")?.addEventListener("click", () => onApply?.(preset, true));
    card.querySelector(".btn-dup-preset")?.addEventListener("click", () => onDuplicate?.(preset));
    card.querySelector(".btn-del-preset")?.addEventListener("click", () => onDelete?.(preset.id));

    els.presetList.appendChild(card);
  }
}

export function bindPresetEvents({
  readOptionsFromUi,
  applyConfigToUi,
  scheduleSaveConfig,
  setActiveView,
  onPresetsChanged,
}) {
  const applyPreset = (preset, jumpToOptimize = false) => {
    const s = preset.settings || {};
    const base = readOptionsFromUi();
    const next = {
      ...base,
      ...s,
      watermark: { ...appState.currentConfig.watermark, ...(s.watermark || {}) },
      active_preset_id: preset.id,
    };
    if (s.output_mode) {
      next.output_mode = s.output_mode;
      next.overwrite_original = s.output_mode === "overwrite";
    } else if (next.overwrite_original) {
      next.output_mode = "overwrite";
    } else if (next.output_mode === "overwrite") {
      next.output_mode = "dedicated";
    }
    applyConfigToUi(next);
    scheduleSaveConfig(false);
    if (jumpToOptimize) {
      closePresetModal();
      setActiveView("optimize");
    }
    showToast(t("toast.presetApplied", { name: getPresetDisplayName(preset) }), "success");
  };

  const refreshPresetsUi = () => {
    populateInspectorPresetSelect();
    renderPresetList({
      onApply: (preset, jump) => applyPreset(preset, jump),
      onDuplicate: duplicatePreset,
      onDelete: deleteCustomPreset,
    });
  };

  els.insPresetSelect?.addEventListener("change", () => {
    const id = els.insPresetSelect.value;
    if (!id) {
      appState.currentConfig.active_preset_id = null;
      refreshPresetsUi();
      scheduleSaveConfig(false);
      return;
    }
    const preset = (appState.currentConfig.presets || DEFAULT_PRESETS).find((p) => p.id === id);
    if (preset) applyPreset(preset, false);
  });

  els.btnManagePresets?.addEventListener("click", () => openPresetModal(refreshPresetsUi));
  els.presetModalClose?.addEventListener("click", closePresetModal);
  els.presetModal?.addEventListener("click", (e) => {
    if (e.target === els.presetModal) closePresetModal();
  });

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
    appState.currentConfig.presets = [...(appState.currentConfig.presets || DEFAULT_PRESETS), copy];
    refreshPresetsUi();
    onPresetsChanged?.({});
    scheduleSaveConfig(false);
    showToast(t("toast.presetDuplicated", { name: displayName }), "success");
  }

  async function deleteCustomPreset(id) {
    const preset = (appState.currentConfig.presets || []).find((p) => p.id === id);
    const usedByWatch = appState.currentConfig.watch_folder?.preset_id === id;
    const usedByApi = appState.currentConfig.http_api?.default_preset_id === id;
    const displayName = preset ? getPresetDisplayName(preset) : id;
    const message =
      usedByWatch || usedByApi
        ? t("dlg.delPresetInUseMsg", { name: displayName })
        : t("dlg.delPresetMsg", { name: displayName });

    const ok = await window.RustPixUI?.confirm({
      title: t("dlg.delPresetTitle"),
      message,
      tone: "danger",
      confirmText: t("dlg.delPresetBtn"),
    });
    if (!ok) return;

    appState.currentConfig.presets = (appState.currentConfig.presets || []).filter(
      (p) => p.builtin || p.id !== id,
    );
    if (appState.currentConfig.active_preset_id === id) {
      appState.currentConfig.active_preset_id = null;
    }
    if (usedByWatch && appState.currentConfig.watch_folder) {
      appState.currentConfig.watch_folder.preset_id = null;
    }
    if (usedByApi && appState.currentConfig.http_api) {
      appState.currentConfig.http_api.default_preset_id = null;
    }
    refreshPresetsUi();
    onPresetsChanged?.({ deletedId: id, clearedWatch: usedByWatch, clearedApi: usedByApi });
    scheduleSaveConfig(false);
    showToast(t("toast.presetDeleted"), "info");
  }

  els.btnSavePreset?.addEventListener("click", () => {
    const name = els.newPresetName?.value.trim();
    if (!name) {
      showToast(t("toast.presetNeedName"), "error");
      return;
    }
    const desc = els.newPresetDesc?.value.trim() || t("pre.savedDescFallback");
    const opts = readOptionsFromUi();
    const id = `custom-${Date.now()}`;
    const savedMode = opts.output_mode === "overwrite" ? "dedicated" : opts.output_mode || "dedicated";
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
        rotate_deg: opts.rotate_deg || 0,
        flip_horizontal: Boolean(opts.flip_horizontal),
        flip_vertical: Boolean(opts.flip_vertical),
        target_size_kb: opts.target_size_kb,
        jpeg_bg_color: opts.jpeg_bg_color,
        rename_pattern: opts.rename_pattern,
        preserve_folder_structure: opts.preserve_folder_structure,
        output_mode: savedMode,
        overwrite_original: false,
        png_preset: opts.png_preset,
        normalize_srgb: opts.normalize_srgb,
        preserve_copyright: opts.preserve_copyright,
        dssim_enabled: opts.dssim_enabled,
        dssim_target: opts.dssim_target,
        srcset_enabled: opts.srcset_enabled,
        srcset_widths: opts.srcset_widths,
        watermark: structuredClone(opts.watermark),
      },
    };
    appState.currentConfig.presets = [
      ...(appState.currentConfig.presets || DEFAULT_PRESETS),
      newItem,
    ];
    appState.currentConfig.active_preset_id = id;
    if (els.newPresetName) els.newPresetName.value = "";
    if (els.newPresetDesc) els.newPresetDesc.value = "";
    refreshPresetsUi();
    onPresetsChanged?.({});
    scheduleSaveConfig(false);
    showToast(t("toast.presetSaved", { name }), "success");
  });

  els.btnExportPresets?.addEventListener("click", async () => {
    const customOnly = (appState.currentConfig.presets || []).filter((p) => !p.builtin);
    const payload = JSON.stringify(
      customOnly.length > 0 ? customOnly : appState.currentConfig.presets || DEFAULT_PRESETS,
      null,
      2,
    );
    if (invoke) {
      try {
        const savedPath = await invoke("save_text_file", {
          defaultName: "rustpix-presets.json",
          content: payload,
          title: t("picker.savePresetsTitle"),
        });
        if (savedPath) showToast(t("toast.presetsExported"), "success");
      } catch (err) {
        showToast(t("toast.presetsExportErr", { err }), "error");
      }
      return;
    }
    const blob = new Blob([payload], { type: "application/json" });
    const url = URL.createObjectURL(blob);
    const a = document.createElement("a");
    a.href = url;
    a.download = "rustpix-presets.json";
    a.click();
    URL.revokeObjectURL(url);
    showToast(t("toast.presetsExported"), "success");
  });

  els.btnImportPresets?.addEventListener("click", () => els.importPresetsFile?.click());
  els.importPresetsFile?.addEventListener("change", async (e) => {
    const file = e.target.files?.[0];
    if (!file) return;
    try {
      const text = await file.text();
      const parsed = JSON.parse(text);
      if (!Array.isArray(parsed)) throw new Error(t("toast.presetsInvalidJson"));
      let added = 0;
      const existingIds = new Set((appState.currentConfig.presets || []).map((p) => p.id));
      const next = [...(appState.currentConfig.presets || DEFAULT_PRESETS)];
      for (const item of parsed) {
        if (!item || !item.name || !item.settings) continue;
        const id =
          item.id && !existingIds.has(item.id) ? String(item.id) : `custom-${Date.now()}-${added}`;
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
      appState.currentConfig.presets = next;
      refreshPresetsUi();
      onPresetsChanged?.({});
      scheduleSaveConfig(false);
      showToast(t("toast.presetsImported", { count: added }), "success");
    } catch (err) {
      showToast(t("toast.presetsImportErr", { err }), "error");
    } finally {
      e.target.value = "";
    }
  });

  return { refreshPresetsUi, applyPreset, closePresetModal };
}
