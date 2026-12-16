import {
  els,
  appState,
  DEFAULT_PRESETS,
  t,
  getPresetDisplayName,
  escapeHtml,
  showToast,
  invoke,
} from "./state.js";

export function populateAutomationPresetSelects() {
  const presets = appState.currentConfig.presets || DEFAULT_PRESETS;
  const targets = [
    [els.watchPresetSelect, appState.currentConfig.watch_folder?.preset_id || ""],
    [els.apiPresetSelect, appState.currentConfig.http_api?.default_preset_id || ""],
  ];

  for (const [selectEl, desiredVal] of targets) {
    if (!selectEl) continue;
    selectEl.innerHTML = "";
    const wsOpt = document.createElement("option");
    wsOpt.value = "";
    wsOpt.textContent = t("auto.profile.workspace");
    selectEl.appendChild(wsOpt);

    for (const preset of presets) {
      const opt = document.createElement("option");
      opt.value = preset.id;
      opt.textContent = getPresetDisplayName(preset);
      selectEl.appendChild(opt);
    }

    const exists = presets.some((p) => p.id === desiredVal);
    selectEl.value = exists ? desiredVal : "";
    window.RustPixUI?.syncSelect?.(selectEl);
  }
}

export function renderWatchOutputDirLabel() {
  const customDir = appState.currentConfig.watch_folder?.output_dir || null;
  if (els.watchOutputDirPath) {
    els.watchOutputDirPath.textContent = customDir || t("auto.watch.outDefault");
    els.watchOutputDirPath.title = customDir || "";
  }
  if (els.btnClearWatchOut) {
    els.btnClearWatchOut.classList.toggle("hidden", !customDir);
  }
}

function resolvePresetOverlay(opts, presetId) {
  let effective = { ...opts };
  if (presetId) {
    const preset = (opts.presets || DEFAULT_PRESETS).find((p) => p.id === presetId);
    if (preset?.settings) {
      effective = {
        ...effective,
        ...preset.settings,
        watermark: { ...effective.watermark, ...(preset.settings.watermark || {}) },
      };
      if (preset.settings.output_mode) {
        effective.output_mode = preset.settings.output_mode;
        effective.overwrite_original = preset.settings.output_mode === "overwrite";
      } else if (preset.settings.overwrite_original) {
        effective.output_mode = "overwrite";
      } else if (effective.output_mode === "overwrite") {
        effective.output_mode = "dedicated";
      }
    }
  }
  return effective;
}

function resolveEffectiveWatchOptions(opts) {
  const effective = resolvePresetOverlay(opts, opts.watch_folder?.preset_id);
  if (opts.watch_folder?.output_dir) {
    effective.output_dir = opts.watch_folder.output_dir;
    effective.output_mode = "dedicated";
    effective.overwrite_original = false;
  }
  return effective;
}

function resolveEffectiveApiOptions(opts) {
  return resolvePresetOverlay(opts, opts.http_api?.default_preset_id);
}

export function updateApiSnippets(host = "127.0.0.1", port = 3845) {
  const safeHost = host || "127.0.0.1";
  const safePort = port || 3845;
  const base = `http://${safeHost}:${safePort}`;
  if (els.apiUrlDisplay) els.apiUrlDisplay.textContent = `${base}/optimize`;

  const tok = appState.currentConfig.http_api?.api_token || "";
  const tokenPlaceholder = appState.apiTokenVisible && tok ? tok : "<TOKEN>";

  if (els.apiCurlBinary) {
    els.apiCurlBinary.textContent = `curl -X POST "${base}/optimize?format=webp&quality=80" -H "Authorization: Bearer ${tokenPlaceholder}" --data-binary "@photo.jpg" -o out.webp`;
  }
  if (els.apiCurlPaths) {
    els.apiCurlPaths.textContent = `curl -X POST "${base}/optimize-paths" -H "Authorization: Bearer ${tokenPlaceholder}" -H "Content-Type: application/json" -d "{\\"paths\\":[\\"D:/images\\"]}"`;
  }
}

export function renderApiTokenUi() {
  const token = appState.currentConfig.http_api?.api_token || "";
  if (els.apiTokenDisplay) {
    if (!token) {
      els.apiTokenDisplay.textContent = t("auto.api.tokenEmpty");
      els.apiTokenDisplay.title = "";
    } else if (appState.apiTokenVisible) {
      els.apiTokenDisplay.textContent = token;
      els.apiTokenDisplay.title = token;
    } else {
      const head = token.slice(0, 6);
      const tail = token.slice(-4);
      els.apiTokenDisplay.textContent = `${head}••••••••••••••••${tail}`;
      els.apiTokenDisplay.title = "";
    }
  }
  if (els.btnToggleApiToken) {
    els.btnToggleApiToken.textContent = appState.apiTokenVisible
      ? t("auto.api.hide")
      : t("auto.api.show");
    els.btnToggleApiToken.disabled = !token;
  }
  if (els.btnCopyApiToken) {
    els.btnCopyApiToken.disabled = !token;
  }
  if (els.apiAllowPaths) {
    els.apiAllowPaths.checked = Boolean(appState.currentConfig.http_api?.allow_paths_endpoint);
  }
  updateApiSnippets(
    appState.currentConfig.http_api?.host || "127.0.0.1",
    appState.currentConfig.http_api?.port ?? 3845,
  );
}

export function renderWatchStatus(st, onSyncDots) {
  if (!st) return;
  if (els.watchEnabled) els.watchEnabled.checked = Boolean(st.active);
  if (st.folder_path && els.watchFolderPath) {
    appState.currentConfig.watch_folder.folder_path = st.folder_path;
    els.watchFolderPath.textContent = st.folder_path;
    els.watchFolderPath.title = st.folder_path;
  }
  if ("preset_id" in st && appState.currentConfig.watch_folder) {
    appState.currentConfig.watch_folder.preset_id = st.preset_id || null;
  }
  if ("output_dir" in st && appState.currentConfig.watch_folder) {
    appState.currentConfig.watch_folder.output_dir = st.output_dir || null;
    renderWatchOutputDirLabel();
  }
  populateAutomationPresetSelects();
  appState.watchRunning = Boolean(st.active);

  if (st.error) {
    if (els.headerWatchDot) els.headerWatchDot.className = "dot dot-err";
    if (els.headerWatchText) els.headerWatchText.textContent = t("auto.watch.pillErr");
    if (els.pillWatchNav) els.pillWatchNav.title = t("auto.watch.pillErr");
    if (els.watchStatusBadge) {
      els.watchStatusBadge.innerHTML = `<span class="text-danger text-primary-strong">${escapeHtml(st.error)}</span>`;
    }
    onSyncDots?.();
    return;
  }

  if (st.active) {
    const folderName = (st.folder_path || "").split(/[/\\]/).pop() || "Folder";
    const pillText = t("auto.watch.pillActive", { name: folderName, count: st.processed_count });
    if (els.headerWatchDot) els.headerWatchDot.className = "dot dot-ok";
    if (els.headerWatchText) els.headerWatchText.textContent = pillText;
    if (els.pillWatchNav) els.pillWatchNav.title = pillText;
    if (els.watchStatusBadge) {
      els.watchStatusBadge.innerHTML = `<span class="text-success-strong">${escapeHtml(t("auto.watch.activeHtml"))}</span> &bull; ${escapeHtml(t("auto.watch.activeCount", { count: st.processed_count }))}`;
    }
  } else {
    if (els.headerWatchDot) els.headerWatchDot.className = "dot dot-idle";
    if (els.headerWatchText) els.headerWatchText.textContent = t("auto.watch.pillOff");
    if (els.pillWatchNav) els.pillWatchNav.title = t("auto.watch.pillOff");
    if (els.watchStatusBadge) {
      els.watchStatusBadge.textContent =
        st.processed_count > 0
          ? t("auto.watch.paused", { count: st.processed_count })
          : t("auto.watch.waiting");
    }
  }
  onSyncDots?.();
}

export function renderApiStatus(st, onSyncDots) {
  if (!st) return;
  if (els.apiEnabled) els.apiEnabled.checked = Boolean(st.active);
  if (st.port && els.apiPort) els.apiPort.value = String(st.port);
  if (typeof st.allow_paths_endpoint === "boolean" && els.apiAllowPaths) {
    appState.currentConfig.http_api.allow_paths_endpoint = st.allow_paths_endpoint;
    els.apiAllowPaths.checked = st.allow_paths_endpoint;
  }
  if ("default_preset_id" in st && appState.currentConfig.http_api) {
    appState.currentConfig.http_api.default_preset_id = st.default_preset_id || null;
  }
  populateAutomationPresetSelects();
  updateApiSnippets(st.host || "127.0.0.1", st.port || 3845);
  appState.apiRunning = Boolean(st.active);

  if (st.error) {
    if (els.headerApiDot) els.headerApiDot.className = "dot dot-err";
    if (els.headerApiText) els.headerApiText.textContent = t("auto.api.pillErr");
    if (els.pillApiNav) els.pillApiNav.title = t("auto.api.pillErr");
    if (els.apiStatusBadge) {
      els.apiStatusBadge.innerHTML = `<span class="text-danger text-primary-strong">${escapeHtml(st.error)}</span>`;
    }
    onSyncDots?.();
    return;
  }

  if (st.active) {
    const pillText = t("auto.api.pillActive", { port: st.port, count: st.request_count });
    if (els.headerApiDot) els.headerApiDot.className = "dot dot-info";
    if (els.headerApiText) els.headerApiText.textContent = pillText;
    if (els.pillApiNav) els.pillApiNav.title = pillText;
    if (els.apiStatusBadge) {
      els.apiStatusBadge.innerHTML = `<span class="text-info fw-700">${escapeHtml(t("auto.api.runningHtml"))}</span> &bull; ${st.request_count} request`;
    }
  } else {
    if (els.headerApiDot) els.headerApiDot.className = "dot dot-idle";
    if (els.headerApiText) els.headerApiText.textContent = t("auto.api.pillOff");
    if (els.pillApiNav) els.pillApiNav.title = t("auto.api.pillOff");
    if (els.apiStatusBadge) els.apiStatusBadge.textContent = t("auto.api.off");
  }
  onSyncDots?.();
}

export async function refreshWatchStatus(onSyncDots) {
  if (!invoke) return;
  try {
    const st = await invoke("get_watch_status");
    renderWatchStatus(st, onSyncDots);
  } catch {}
}

export async function refreshApiStatus(onSyncDots) {
  if (!invoke) return;
  try {
    const st = await invoke("get_api_status");
    renderApiStatus(st, onSyncDots);
  } catch {}
}

export function bindAutomationEvents({
  readOptionsFromUi,
  scheduleSaveConfig,
  describeOutputDestination,
  formatPresetSummary,
  setActiveView,
  onSyncDots,
  onBindingsChanged,
}) {
  els.pillWatchNav?.addEventListener("click", () => setActiveView?.("automation"));
  els.pillApiNav?.addEventListener("click", () => setActiveView?.("automation"));

  async function syncWatchFolder(watchOverride = null) {
    if (!invoke) return;
    const opts = readOptionsFromUi();
    const watch = watchOverride || opts.watch_folder;
    opts.watch_folder = watch;
    appState.currentConfig = opts;
    try {
      const status = await invoke("configure_watch_folder", { watch, options: opts });
      renderWatchStatus(status, onSyncDots);
      if (status.active) showToast(t("toast.watchEnabled"), "success");
    } catch (err) {
      if (els.watchEnabled) els.watchEnabled.checked = false;
      appState.currentConfig.watch_folder.enabled = false;
      renderWatchStatus(
        {
          active: false,
          folder_path: watch.folder_path,
          recursive: watch.recursive,
          preset_id: watch.preset_id || null,
          output_dir: watch.output_dir || null,
          processed_count: 0,
          error: String(err),
        },
        onSyncDots,
      );
      showToast(`Watch Folder: ${err}`, "error");
    }
  }

  async function syncHttpApi() {
    if (!invoke) return;
    const opts = readOptionsFromUi();
    appState.currentConfig = opts;
    try {
      const status = await invoke("configure_http_api", { api: opts.http_api, options: opts });
      if (!appState.currentConfig.http_api.api_token) {
        try {
          const resp = await invoke("get_config");
          if (resp?.config?.http_api?.api_token) {
            appState.currentConfig.http_api.api_token = resp.config.http_api.api_token;
            renderApiTokenUi();
          }
        } catch {}
      }
      renderApiStatus(status, onSyncDots);
      if (status.active) {
        showToast(t("toast.apiListening", { url: status.url }), "success");
      }
    } catch (err) {
      if (els.apiEnabled) els.apiEnabled.checked = false;
      appState.currentConfig.http_api.enabled = false;
      renderApiStatus(
        {
          active: false,
          host: opts.http_api.host,
          port: opts.http_api.port,
          url: `http://${opts.http_api.host}:${opts.http_api.port}`,
          request_count: 0,
          allow_paths_endpoint: opts.http_api.allow_paths_endpoint,
          default_preset_id: opts.http_api.default_preset_id || null,
          error: String(err),
        },
        onSyncDots,
      );
      showToast(`HTTP API: ${err}`, "error");
    }
  }

  els.btnPickWatch?.addEventListener("click", async () => {
    if (!invoke) return;
    try {
      const folder = await invoke("pick_folder", { title: t("picker.watchDirTitle") });
      if (!folder) return;
      appState.currentConfig.watch_folder.folder_path = folder;
      if (els.watchFolderPath) {
        els.watchFolderPath.textContent = folder;
        els.watchFolderPath.title = folder;
      }
      if (els.watchEnabled?.checked) {
        await syncWatchFolder();
      } else {
        scheduleSaveConfig?.(false);
        showToast(t("toast.watchPicked"), "info");
      }
    } catch (err) {
      showToast(t("toast.pickDirErr", { err }), "error");
    }
  });

  els.watchPresetSelect?.addEventListener("change", () => {
    appState.currentConfig.watch_folder.preset_id = els.watchPresetSelect.value || null;
    onBindingsChanged?.();
    if (els.watchEnabled?.checked) {
      syncWatchFolder();
    } else {
      scheduleSaveConfig?.(false);
    }
  });

  els.btnPickWatchOut?.addEventListener("click", async () => {
    if (!invoke) return;
    try {
      const folder = await invoke("pick_folder", { title: t("picker.watchOutDirTitle") });
      if (!folder) return;
      appState.currentConfig.watch_folder.output_dir = folder;
      renderWatchOutputDirLabel();
      if (els.watchEnabled?.checked) {
        await syncWatchFolder();
      } else {
        scheduleSaveConfig?.(false);
      }
    } catch (err) {
      showToast(t("toast.pickDirErr", { err }), "error");
    }
  });

  els.btnClearWatchOut?.addEventListener("click", async () => {
    appState.currentConfig.watch_folder.output_dir = null;
    renderWatchOutputDirLabel();
    if (els.watchEnabled?.checked) {
      await syncWatchFolder();
    } else {
      scheduleSaveConfig?.(false);
    }
  });

  els.watchEnabled?.addEventListener("change", async () => {
    const enabled = Boolean(els.watchEnabled.checked);
    if (!enabled) {
      await syncWatchFolder();
      return;
    }
    const opts = readOptionsFromUi();
    if (!opts.watch_folder?.folder_path) {
      els.watchEnabled.checked = false;
      showToast(t("toast.watchNeedFolder"), "error");
      return;
    }
    const effectiveOpts = resolveEffectiveWatchOptions(opts);
    const ok = await window.RustPixUI?.confirm({
      title: t("dlg.watchTitle"),
      message: t("dlg.watchMsg", {
        folder: opts.watch_folder.folder_path,
        summary: formatPresetSummary(effectiveOpts),
        dest: describeOutputDestination(effectiveOpts),
      }),
      tone: effectiveOpts.overwrite_original ? "danger" : "info",
      confirmText: t("dlg.watchBtn"),
    });
    if (!ok) {
      els.watchEnabled.checked = false;
      return;
    }
    await syncWatchFolder();
  });

  els.watchRecursive?.addEventListener("change", () => {
    if (els.watchEnabled?.checked) syncWatchFolder();
    else scheduleSaveConfig?.(false);
  });

  els.apiPresetSelect?.addEventListener("change", () => {
    appState.currentConfig.http_api.default_preset_id = els.apiPresetSelect.value || null;
    onBindingsChanged?.();
    if (els.apiEnabled?.checked) {
      syncHttpApi();
    } else {
      scheduleSaveConfig?.(false);
    }
  });

  els.apiEnabled?.addEventListener("change", async () => {
    const enabled = Boolean(els.apiEnabled.checked);
    if (!enabled) {
      await syncHttpApi();
      return;
    }
    const opts = readOptionsFromUi();
    const effectiveOpts = resolveEffectiveApiOptions(opts);
    const port = opts.http_api?.port || 3845;
    const host = opts.http_api?.host || "127.0.0.1";
    const ok = await window.RustPixUI?.confirm({
      title: t("dlg.apiTitle"),
      message: t("dlg.apiMsg", {
        url: `http://${host}:${port}`,
        dest: describeOutputDestination(effectiveOpts),
      }),
      tone: effectiveOpts.overwrite_original ? "danger" : "info",
      confirmText: t("dlg.apiBtn"),
    });
    if (!ok) {
      els.apiEnabled.checked = false;
      return;
    }
    await syncHttpApi();
  });

  els.apiPort?.addEventListener("change", () => {
    const port = Math.min(65535, Math.max(1024, parseInt(els.apiPort.value, 10) || 3845));
    updateApiSnippets(appState.currentConfig.http_api?.host || "127.0.0.1", port);
    if (els.apiEnabled?.checked) syncHttpApi();
    else scheduleSaveConfig?.(false);
  });

  els.apiAllowPaths?.addEventListener("change", () => {
    appState.currentConfig.http_api.allow_paths_endpoint = Boolean(els.apiAllowPaths.checked);
    if (els.apiEnabled?.checked) syncHttpApi();
    else scheduleSaveConfig?.(false);
  });

  els.btnToggleApiToken?.addEventListener("click", () => {
    appState.apiTokenVisible = !appState.apiTokenVisible;
    renderApiTokenUi();
  });

  els.btnCopyApiToken?.addEventListener("click", async () => {
    const token = appState.currentConfig.http_api?.api_token;
    if (!token) return;
    try {
      await navigator.clipboard.writeText(token);
      showToast(t("toast.apiCopyToken"), "success");
    } catch {}
  });

  els.btnRegenApiToken?.addEventListener("click", async () => {
    if (!invoke) return;
    const ok = await window.RustPixUI?.confirm({
      title: t("dlg.regenTokenTitle"),
      message: t("dlg.regenTokenMsg"),
      tone: "warning",
      confirmText: t("dlg.regenTokenBtn"),
    });
    if (!ok) return;
    try {
      const nextToken = await invoke("regenerate_api_token");
      appState.currentConfig.http_api.api_token = nextToken || "";
      appState.apiTokenVisible = true;
      renderApiTokenUi();
      showToast(t("toast.apiRegenToken"), "success");
    } catch (err) {
      showToast(t("toast.apiRegenTokenErr", { err }), "error");
    }
  });

  els.btnCopyApiUrl?.addEventListener("click", async () => {
    try {
      await navigator.clipboard.writeText(els.apiUrlDisplay?.textContent || "");
      showToast(t("toast.apiCopyUrl"), "success");
    } catch {}
  });

  els.btnCopyCurlBinary?.addEventListener("click", async () => {
    try {
      await navigator.clipboard.writeText(els.apiCurlBinary?.textContent || "");
      showToast(t("toast.copyCurl"), "success");
    } catch {}
  });

  els.btnCopyCurlPaths?.addEventListener("click", async () => {
    try {
      await navigator.clipboard.writeText(els.apiCurlPaths?.textContent || "");
      showToast(t("toast.copyCurl"), "success");
    } catch {}
  });

  els.btnTestApi?.addEventListener("click", async () => {
    const port = Math.min(65535, Math.max(1024, parseInt(els.apiPort?.value, 10) || 3845));
    const host = appState.currentConfig.http_api?.host || "127.0.0.1";
    const url = `http://${host}:${port}/health`;
    try {
      const resp = await fetch(url);
      if (!resp.ok) throw new Error(`HTTP ${resp.status}`);
      const data = await resp.json();
      showToast(t("toast.apiHealthy", { app: data.app, ver: data.version }), "success");
    } catch (err) {
      showToast(t("toast.apiConnectErr", { url, err }), "error");
    }
  });

  return { syncWatchFolder, syncHttpApi };
}
