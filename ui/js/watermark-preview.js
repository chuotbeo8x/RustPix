import { els, appState, t, updateSliderFill, invoke } from "./state.js";

let logoFetchSeq = 0;

export function setWmPosition(pos) {
  const cleanPos = [
    "top-left",
    "top-right",
    "bottom-left",
    "bottom-right",
    "center",
    "tile",
  ].includes(pos)
    ? pos
    : "bottom-right";
  appState.currentConfig.watermark.position = cleanPos;
  if (els.wmPosGrid) {
    els.wmPosGrid.querySelectorAll(".wm-pos-btn").forEach((btn) => {
      btn.classList.toggle("active", btn.dataset.pos === cleanPos);
    });
  }
  renderWatermarkPreview();
}

export function setWmBgMode(bgMode) {
  const clean = ["dark", "light", "checker"].includes(bgMode) ? bgMode : "dark";
  appState.wmBgMode = clean;
  if (els.wmPreviewStage) {
    els.wmPreviewStage.classList.remove("wm-bg-dark", "wm-bg-light", "wm-bg-checker");
    els.wmPreviewStage.classList.add(`wm-bg-${clean}`);
  }
  if (els.wmBgSwitcher) {
    els.wmBgSwitcher.querySelectorAll("[data-wm-bg]").forEach((btn) => {
      btn.classList.toggle("active", btn.dataset.wmBg === clean);
    });
  }
}

async function ensureLogoDataUri(imagePath) {
  if (!imagePath) return null;
  if (appState.wmLogoCache.has(imagePath)) {
    return appState.wmLogoCache.get(imagePath);
  }
  if (!invoke) return null;
  const seq = ++logoFetchSeq;
  try {
    const uri = await invoke("get_file_base64_data_uri", { path: imagePath });
    if (uri) {
      if (appState.wmLogoCache.size > 16) {
        const firstKey = appState.wmLogoCache.keys().next().value;
        appState.wmLogoCache.delete(firstKey);
      }
      appState.wmLogoCache.set(imagePath, uri);
      if (seq === logoFetchSeq && appState.currentConfig.watermark.image_path === imagePath) {
        renderWatermarkPreview();
      }
      return uri;
    }
  } catch {}
  return null;
}

export function renderWatermarkPreview() {
  const stage = els.wmPreviewStage;
  const stamp = els.wmPreviewStamp;
  if (!stage || !stamp) return;

  const mode = els.wmMode?.value || "text";
  const textVal = (els.wmText?.value || "").trim() || "© RustPix";
  const pos = appState.currentConfig.watermark.position || "bottom-right";
  const opacity = (Number(els.wmOpacity?.value || 45) / 100).toFixed(2);
  const scale = Number(els.wmScale?.value || 18);
  const margin = Math.min(28, Math.round(Number(els.wmMargin?.value || 24) * 0.25));

  const stageW = stage.clientWidth || 300;
  const logoPath = appState.currentConfig.watermark.image_path;
  const logoUri = mode === "image" && logoPath ? appState.wmLogoCache.get(logoPath) : null;
  if (mode === "image" && logoPath && !logoUri) {
    ensureLogoDataUri(logoPath);
  }

  stamp.style.opacity = opacity;
  stamp.style.top = "";
  stamp.style.right = "";
  stamp.style.bottom = "";
  stamp.style.left = "";
  stamp.style.transform = "";
  stamp.style.width = "";
  stamp.style.height = "";

  const isTile = pos === "tile";
  stamp.className = isTile ? "wm-preview-tile" : "wm-preview-stamp";

  if (logoUri) {
    stamp.classList.add("has-logo");
    const targetW = Math.max(18, Math.round((stageW * scale) / 100));
    if (isTile) {
      const tileW = Math.max(16, Math.round(targetW * 0.55));
      stamp.innerHTML = "";
      for (let i = 0; i < 6; i++) {
        const cell = document.createElement("span");
        cell.className = "wm-preview-tile-cell";
        const img = document.createElement("img");
        img.src = logoUri;
        img.alt = "Watermark logo";
        img.className = "wm-preview-logo";
        img.style.width = `${tileW}px`;
        img.style.maxHeight = "38px";
        cell.appendChild(img);
        stamp.appendChild(cell);
      }
      stamp.style.fontSize = "";
      return;
    }

    stamp.innerHTML = "";
    const img = document.createElement("img");
    img.src = logoUri;
    img.alt = "Watermark logo";
    img.className = "wm-preview-logo";
    stamp.style.width = `${targetW}px`;
    stamp.style.maxHeight = "85%";
    stamp.appendChild(img);
  } else {
    const label = mode === "image" ? "[LOGO]" : textVal;
    const fontPx = Math.max(9, Math.min(24, Math.round(scale * 0.72)));
    stamp.style.fontSize = `${fontPx}px`;
    if (isTile) {
      stamp.innerHTML = "";
      for (let i = 0; i < 6; i++) {
        const span = document.createElement("span");
        span.textContent = label;
        stamp.appendChild(span);
      }
      return;
    }
    stamp.textContent = label;
  }

  if (pos === "top-left") {
    stamp.style.top = `${margin}px`;
    stamp.style.left = `${margin}px`;
  } else if (pos === "top-right") {
    stamp.style.top = `${margin}px`;
    stamp.style.right = `${margin}px`;
  } else if (pos === "bottom-left") {
    stamp.style.bottom = `${margin}px`;
    stamp.style.left = `${margin}px`;
  } else if (pos === "center") {
    stamp.style.top = "50%";
    stamp.style.left = "50%";
    stamp.style.transform = "translate(-50%, -50%)";
  } else {
    stamp.style.bottom = `${margin}px`;
    stamp.style.right = `${margin}px`;
  }
}

export function updateWatermarkUi() {
  const enabled = Boolean(els.watermarkEnabled?.checked);
  if (els.watermarkPanel) {
    els.watermarkPanel.classList.remove("hidden");
    els.watermarkPanel.classList.toggle("wm-panel-inactive", !enabled);
  }
  const mode = els.wmMode?.value || "text";
  if (els.wmTextWrap) els.wmTextWrap.classList.toggle("hidden", mode !== "text");
  if (els.wmImageWrap) els.wmImageWrap.classList.toggle("hidden", mode !== "image");

  const imgPath = appState.currentConfig.watermark.image_path;
  if (els.wmImageLabel) {
    els.wmImageLabel.textContent = imgPath ? imgPath.split(/[/\\]/).pop() : t("tf.wm.noLogo");
    els.wmImageLabel.title = imgPath || "";
  }
  if (els.wmOpacityVal && els.wmOpacity) {
    els.wmOpacityVal.textContent = `${els.wmOpacity.value}%`;
  }
  if (els.wmScaleVal && els.wmScale) {
    els.wmScaleVal.textContent = `${els.wmScale.value}%`;
  }
  if (els.wmMarginVal && els.wmMargin) {
    els.wmMarginVal.textContent = `${els.wmMargin.value}px`;
  }

  setWmBgMode(appState.wmBgMode);
  renderWatermarkPreview();
}

export function bindWatermarkEvents({ scheduleSave, onConfigChanged, onPickLogo }) {
  els.watermarkEnabled?.addEventListener("change", () => {
    updateWatermarkUi();
    updateSliderFill(els.wmOpacity);
    updateSliderFill(els.wmScale);
    updateSliderFill(els.wmMargin);
    onConfigChanged?.();
  });

  els.wmMode?.addEventListener("change", () => {
    updateWatermarkUi();
    onConfigChanged?.();
  });

  els.wmText?.addEventListener("input", () => {
    renderWatermarkPreview();
    scheduleSave?.();
  });

  [els.wmOpacity, els.wmScale, els.wmMargin].forEach((slider) => {
    slider?.addEventListener("input", () => {
      updateSliderFill(slider);
      updateWatermarkUi();
      scheduleSave?.();
    });
    slider?.addEventListener("change", () => onConfigChanged?.());
  });

  els.wmPosGrid?.querySelectorAll(".wm-pos-btn").forEach((btn) => {
    btn.addEventListener("click", () => {
      setWmPosition(btn.dataset.pos || "bottom-right");
      onConfigChanged?.();
    });
  });

  els.wmBgSwitcher?.querySelectorAll("[data-wm-bg]").forEach((btn) => {
    btn.addEventListener("click", () => {
      setWmBgMode(btn.dataset.wmBg || "dark");
    });
  });

  els.btnPickWm?.addEventListener("click", () => onPickLogo?.());
}
