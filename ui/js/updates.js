import { t, formatBytes, invoke, isWorkingOnFiles, listen, showToast } from "./state.js";

const $ = (id) => document.getElementById(id);

/**
 * idle | checking | latest | available | downloading | verifying | waiting | restarting | error
 */
let phase = "idle";
let release = null;
let percent = 0;
let error = null;
/** Bumped by Cancel, so a late answer from the cancelled download is ignored. */
let runToken = 0;

const RETRY_DOWNLOAD = new Set(["offline", "bad_file", "failed", "busy"]);

function errorText(code) {
  switch (code) {
    case "offline":
      return t("set.upd.errOffline");
    case "not_published":
      return t("set.upd.errNotPublished");
    case "bad_file":
      return t("set.upd.errBadFile");
    case "not_writable":
      return t("set.upd.errNotWritable");
    case "move_app":
      return t("set.upd.errMoveApp");
    case "unsupported":
      return t("set.upd.errUnsupported");
    default:
      return t("set.upd.errFailed");
  }
}

function statusText(blocked) {
  switch (phase) {
    case "checking":
      return t("set.upd.checking");
    case "latest":
      return t("set.upd.latest", { ver: release.current });
    case "available": {
      const text = t("set.upd.available", { ver: release.latest, size: formatBytes(release.size) });
      return blocked ? `${text} ${t("set.upd.waitBusy")}` : text;
    }
    case "downloading":
      return t("set.upd.downloading", { ver: release.latest, pct: percent });
    case "verifying":
      return t("set.upd.verifying");
    case "waiting":
      return t("set.upd.waitBusy");
    case "restarting":
      return t("set.upd.restarting");
    case "error":
      return errorText(error);
    default:
      return t("set.upd.descIdle");
  }
}

function setText(el, text) {
  // Rewriting the same text would make screen readers repeat it.
  if (el.textContent !== text) el.textContent = text;
}

export function refreshUpdateUi() {
  const canRetry = phase === "error" && Boolean(release?.available) && RETRY_DOWNLOAD.has(error);
  const blocked = (phase === "available" || canRetry) && isWorkingOnFiles();
  const loading = phase === "downloading" || phase === "verifying";
  const cancellable = loading || phase === "waiting";
  const showPage = phase === "available" || phase === "error";

  setText($("update-status-text"), statusText(blocked));
  $("btn-check-update").disabled = phase === "checking" || phase === "restarting" || cancellable;
  $("update-progress-wrap").classList.toggle("hidden", !loading);
  $("update-progress-bar").style.width = `${percent}%`;
  $("update-progress-track").setAttribute("aria-valuenow", String(percent));

  const start = $("btn-update-start");
  start.classList.toggle("hidden", phase !== "available" && !canRetry);
  start.disabled = blocked;
  setText(start, canRetry ? t("set.upd.retry") : t("set.upd.start"));
  $("btn-update-cancel").classList.toggle("hidden", !cancellable);
  const page = $("btn-update-page");
  page.classList.toggle("hidden", !showPage);
  setText(page, phase === "available" ? t("set.upd.notes") : t("set.upd.page"));
  $("update-panel").classList.toggle("hidden", !cancellable && !showPage);
}

function setPhase(next) {
  phase = next;
  refreshUpdateUi();
}

function fail(err) {
  console.error("update failed:", err?.detail || err);
  error = err?.code || "failed";
  setPhase("error");
}

async function check() {
  release = null;
  setPhase("checking");
  try {
    release = await invoke("check_for_update");
    setPhase(release.available ? "available" : "latest");
  } catch (err) {
    fail(err);
  }
}

async function waitForFiles(token) {
  while (token === runToken && isWorkingOnFiles()) {
    if (phase !== "waiting") setPhase("waiting");
    await new Promise((resolve) => setTimeout(resolve, 300));
  }
}

async function update() {
  const token = ++runToken;
  percent = 0;
  setPhase("downloading");
  try {
    await invoke("download_update");
    if (token !== runToken) return;
    await waitForFiles(token);
    if (token !== runToken) return;
    setPhase("restarting");
    await invoke("install_update");
  } catch (err) {
    if (token === runToken) fail(err);
  }
}

function cancel() {
  runToken += 1;
  invoke("cancel_update").catch(() => {});
  setPhase("available");
}

export async function bindUpdateEvents() {
  refreshUpdateUi();
  if (!invoke) return;
  $("btn-check-update").addEventListener("click", check);
  $("btn-update-start").addEventListener("click", update);
  $("btn-update-cancel").addEventListener("click", cancel);
  $("btn-update-page").addEventListener("click", () => {
    const version = phase === "available" ? release.latest : null;
    invoke("open_release_page", { version }).catch((err) => showToast(`${err}`, "error"));
  });
  // The Update button unlocks by itself when image work ends.
  setInterval(() => {
    if (phase === "available" || phase === "error") refreshUpdateUi();
  }, 1000);
  listen?.("update-progress", ({ payload }) => {
    if (phase !== "downloading") return;
    percent = Math.floor((payload.downloaded * 100) / payload.total);
    setPhase(payload.downloaded >= payload.total ? "verifying" : "downloading");
  }).catch(() => {});

  try {
    const version = await invoke("finish_update");
    if (version) showToast(t("set.upd.done", { ver: version }), "success");
  } catch (err) {
    console.error("finish_update failed:", err);
  }
}
