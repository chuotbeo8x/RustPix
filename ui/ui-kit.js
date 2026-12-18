(() => {
  const selectRegistry = new Map();
  let openMenuState = null;
  let dialogResolver = null;
  let toastContainerEl = null;

  const CHEVRON_SVG = `<svg class="rp-select-chevron" width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2"><path stroke-linecap="round" stroke-linejoin="round" d="M6 9l6 6 6-6"/></svg>`;
  const CHECK_SVG = `<svg class="rp-select-check" width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.5"><path stroke-linecap="round" stroke-linejoin="round" d="M5 13l4 4L19 7"/></svg>`;

  const DIALOG_ICONS = {
    info: `<svg width="22" height="22" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><circle cx="12" cy="12" r="9"/><path stroke-linecap="round" d="M12 16v-4m0-4h.01"/></svg>`,
    success: `<svg width="22" height="22" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2"><circle cx="12" cy="12" r="9"/><path stroke-linecap="round" stroke-linejoin="round" d="M8.5 12.5l2.5 2.5 4.5-5"/></svg>`,
    warning: `<svg width="22" height="22" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><path stroke-linecap="round" stroke-linejoin="round" d="M12 9v4m0 4h.01M10.29 3.86L1.82 18a2 2 0 001.71 3h16.94a2 2 0 001.71-3L13.71 3.86a2 2 0 00-3.42 0z"/></svg>`,
    danger: `<svg width="22" height="22" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><circle cx="12" cy="12" r="9"/><path stroke-linecap="round" d="M15 9l-6 6m0-6l6 6"/></svg>`,
  };

  function getToastContainer() {
    if (toastContainerEl && document.body.contains(toastContainerEl)) {
      return toastContainerEl;
    }
    toastContainerEl = document.getElementById("toast-container");
    if (!toastContainerEl) {
      toastContainerEl = document.createElement("div");
      toastContainerEl.id = "toast-container";
      toastContainerEl.className = "toast-container";
      document.body.appendChild(toastContainerEl);
    }
    return toastContainerEl;
  }

  function toast(message, kind = "info", durationMs = 3400) {
    const container = getToastContainer();
    const item = document.createElement("div");
    const safeKind = ["success", "error", "warning", "info"].includes(kind) ? kind : "info";
    const iconKey = safeKind === "error" ? "danger" : safeKind;
    item.className = `rp-toast rp-toast-${safeKind}`;
    item.setAttribute("role", "status");

    const iconWrap = document.createElement("span");
    iconWrap.className = "rp-toast-icon";
    iconWrap.innerHTML = DIALOG_ICONS[iconKey] || DIALOG_ICONS.info;

    const msgEl = document.createElement("span");
    msgEl.className = "rp-toast-msg";
    msgEl.textContent = String(message ?? "");

    const closeBtn = document.createElement("button");
    closeBtn.type = "button";
    closeBtn.className = "rp-toast-close";
    closeBtn.setAttribute(
      "aria-label",
      window.RustPixI18n?.t("dlg.toastCloseAria") || "Đóng thông báo",
    );
    closeBtn.textContent = "×";

    const bar = document.createElement("span");
    bar.className = "rp-toast-bar";
    bar.style.animationDuration = `${Math.max(1200, durationMs)}ms`;

    item.append(iconWrap, msgEl, closeBtn, bar);
    container.appendChild(item);

    let closed = false;
    const dismiss = () => {
      if (closed) return;
      closed = true;
      item.classList.add("closing");
      setTimeout(() => item.remove(), 180);
    };

    const timer = setTimeout(dismiss, Math.max(1200, durationMs));
    closeBtn.addEventListener("click", () => {
      clearTimeout(timer);
      dismiss();
    });
  }

  let selectMenuCounter = 0;
  let dialogTrapRelease = null;

  function isElementFocusable(el) {
    if (!el || el.disabled || el.getAttribute("aria-hidden") === "true") return false;
    if (el.closest(".hidden")) return false;
    return el.offsetWidth > 0 || el.offsetHeight > 0 || el.getClientRects().length > 0;
  }

  function trapFocus(container, onClose) {
    if (!container) return () => {};
    const prevFocused = document.activeElement instanceof HTMLElement ? document.activeElement : null;

    const getFocusables = () =>
      Array.from(
        container.querySelectorAll(
          'a[href], button:not(:disabled), input:not(:disabled):not([type="hidden"]), select:not(:disabled), textarea:not(:disabled), [tabindex]:not([tabindex="-1"])',
        ),
      ).filter(isElementFocusable);

    const onKeyDown = (e) => {
      if (e.key === "Escape") {
        if (typeof onClose === "function") {
          e.preventDefault();
          e.stopPropagation();
          onClose();
        }
        return;
      }
      if (e.key !== "Tab") return;

      const items = getFocusables();
      if (items.length === 0) {
        e.preventDefault();
        return;
      }
      const first = items[0];
      const last = items[items.length - 1];
      const active = document.activeElement;

      if (!container.contains(active)) {
        e.preventDefault();
        (e.shiftKey ? last : first).focus();
      } else if (e.shiftKey && active === first) {
        e.preventDefault();
        last.focus();
      } else if (!e.shiftKey && active === last) {
        e.preventDefault();
        first.focus();
      }
    };

    document.addEventListener("keydown", onKeyDown, true);
    requestAnimationFrame(() => {
      if (!container.contains(document.activeElement)) {
        const items = getFocusables();
        if (items[0]) items[0].focus();
      }
    });

    let released = false;
    return () => {
      if (released) return;
      released = true;
      document.removeEventListener("keydown", onKeyDown, true);
      if (prevFocused && prevFocused.isConnected) {
        try {
          prevFocused.focus();
        } catch {}
      }
    };
  }

  // --- Custom Select Dropdown ---
  function closeOpenSelect() {
    if (!openMenuState) return;
    const { wrap, trigger, menu, typeTimer } = openMenuState;
    if (typeTimer) clearTimeout(typeTimer);
    wrap.classList.remove("open");
    trigger.setAttribute("aria-expanded", "false");
    trigger.removeAttribute("aria-controls");
    trigger.removeAttribute("aria-activedescendant");
    menu.classList.remove("open");
    setTimeout(() => {
      if (menu.parentElement) menu.remove();
    }, 120);
    openMenuState = null;
  }

  function syncSelect(selectEl) {
    const state = selectRegistry.get(selectEl);
    if (!state) return;
    const { labelEl, trigger } = state;
    const opt = selectEl.options[selectEl.selectedIndex] || selectEl.options[0];
    labelEl.textContent = opt ? opt.textContent : "";
    trigger.disabled = Boolean(selectEl.disabled);
    trigger.title = opt ? opt.textContent : "";
    const ariaLabel = selectEl.getAttribute("aria-label");
    if (ariaLabel && !trigger.hasAttribute("aria-labelledby")) {
      trigger.setAttribute("aria-label", ariaLabel);
    }
  }

  function syncAllSelects() {
    selectRegistry.forEach((_, selectEl) => syncSelect(selectEl));
  }

  function positionSelectMenu(trigger, menu) {
    const rect = trigger.getBoundingClientRect();
    const vw = window.innerWidth;
    const vh = window.innerHeight;
    const maxW = Math.max(160, Math.min(360, vw - 16));
    const menuWidth = Math.min(Math.max(rect.width, 180), maxW);
    menu.style.minWidth = `${menuWidth}px`;
    menu.style.maxWidth = `${maxW}px`;

    const menuHeight = Math.min(menu.scrollHeight || 260, 280);
    const spaceBelow = vh - rect.bottom - 10;
    const spaceAbove = rect.top - 10;
    const openUp = spaceBelow < Math.min(menuHeight, 180) && spaceAbove > spaceBelow;

    let left = rect.left;
    if (left + menuWidth > vw - 8) {
      left = Math.max(8, vw - menuWidth - 8);
    }

    menu.style.left = `${left}px`;
    if (openUp) {
      menu.style.top = "auto";
      menu.style.bottom = `${vh - rect.top + 6}px`;
      menu.classList.add("open-up");
    } else {
      menu.style.bottom = "auto";
      menu.style.top = `${rect.bottom + 6}px`;
      menu.classList.remove("open-up");
    }
  }

  function openSelectMenu(selectEl) {
    const state = selectRegistry.get(selectEl);
    if (!state || selectEl.disabled) return;

    if (openMenuState && openMenuState.selectEl === selectEl) {
      closeOpenSelect();
      return;
    }
    closeOpenSelect();

    const { wrap, trigger } = state;
    const menuId = selectEl.id ? `${selectEl.id}-listbox` : `rp-listbox-${++selectMenuCounter}`;
    const menu = document.createElement("div");
    menu.id = menuId;
    menu.className = "rp-select-menu custom-scrollbar";
    menu.setAttribute("role", "listbox");
    const labelledBy = trigger.getAttribute("aria-labelledby");
    if (labelledBy) menu.setAttribute("aria-labelledby", labelledBy);

    const options = Array.from(selectEl.options);
    let highlightedIdx = Math.max(0, selectEl.selectedIndex);

    const optEls = options.map((opt, idx) => {
      const btn = document.createElement("button");
      btn.type = "button";
      btn.id = `${menuId}-opt-${idx}`;
      btn.className = "rp-select-option";
      btn.setAttribute("role", "option");
      const isSelected = idx === selectEl.selectedIndex;
      btn.setAttribute("aria-selected", String(isSelected));
      if (isSelected) btn.classList.add("selected");
      if (opt.disabled) btn.disabled = true;

      const textSpan = document.createElement("span");
      textSpan.className = "truncate";
      textSpan.textContent = opt.textContent;

      btn.appendChild(textSpan);
      if (isSelected) {
        const chk = document.createElement("span");
        chk.innerHTML = CHECK_SVG;
        btn.appendChild(chk);
      }

      btn.addEventListener("mouseenter", () => {
        highlightedIdx = idx;
        updateHighlight();
      });

      btn.addEventListener("click", (e) => {
        e.stopPropagation();
        if (opt.disabled) return;
        selectEl.value = opt.value;
        syncSelect(selectEl);
        closeOpenSelect();
        selectEl.dispatchEvent(new Event("change", { bubbles: true }));
        trigger.focus();
      });

      menu.appendChild(btn);
      return btn;
    });

    function updateHighlight() {
      optEls.forEach((el, i) => el.classList.toggle("highlighted", i === highlightedIdx));
      const activeOpt = optEls[highlightedIdx];
      if (activeOpt) {
        trigger.setAttribute("aria-activedescendant", activeOpt.id);
      } else {
        trigger.removeAttribute("aria-activedescendant");
      }
    }

    document.body.appendChild(menu);
    positionSelectMenu(trigger, menu);
    updateHighlight();

    wrap.classList.add("open");
    trigger.setAttribute("aria-expanded", "true");
    trigger.setAttribute("aria-controls", menuId);
    requestAnimationFrame(() => {
      menu.classList.add("open");
      const selEl = optEls[selectEl.selectedIndex];
      if (selEl) selEl.scrollIntoView({ block: "nearest" });
    });

    const menuState = {
      selectEl,
      wrap,
      trigger,
      menu,
      typeBuffer: "",
      typeTimer: null,
      move(delta) {
        if (optEls.length === 0) return;
        highlightedIdx = (highlightedIdx + delta + optEls.length) % optEls.length;
        updateHighlight();
        optEls[highlightedIdx]?.scrollIntoView({ block: "nearest" });
      },
      moveEdge(end) {
        if (optEls.length === 0) return;
        highlightedIdx = end ? optEls.length - 1 : 0;
        updateHighlight();
        optEls[highlightedIdx]?.scrollIntoView({ block: "nearest" });
      },
      typeAhead(ch) {
        if (optEls.length === 0) return;
        if (menuState.typeTimer) clearTimeout(menuState.typeTimer);
        menuState.typeBuffer += ch.toLowerCase();
        menuState.typeTimer = setTimeout(() => {
          menuState.typeBuffer = "";
          menuState.typeTimer = null;
        }, 650);
        const start = (highlightedIdx + 1) % options.length;
        let match = -1;
        for (let step = 0; step < options.length; step++) {
          const i = (start + step) % options.length;
          if (!options[i].disabled && options[i].textContent.trim().toLowerCase().startsWith(menuState.typeBuffer)) {
            match = i;
            break;
          }
        }
        if (match === -1 && menuState.typeBuffer.length > 1) {
          const single = ch.toLowerCase();
          for (let step = 0; step < options.length; step++) {
            const i = (start + step) % options.length;
            if (!options[i].disabled && options[i].textContent.trim().toLowerCase().startsWith(single)) {
              match = i;
              menuState.typeBuffer = single;
              break;
            }
          }
        }
        if (match !== -1) {
          highlightedIdx = match;
          updateHighlight();
          optEls[highlightedIdx]?.scrollIntoView({ block: "nearest" });
        }
      },
      commit() {
        const target = optEls[highlightedIdx];
        if (target && !target.disabled) target.click();
      },
    };
    openMenuState = menuState;
  }

  function enhanceSelect(selectEl) {
    if (!selectEl || selectRegistry.has(selectEl)) return;

    const wrap = document.createElement("div");
    wrap.className = "rp-select";
    if (selectEl.classList.contains("input-sm") || selectEl.dataset.size === "sm") {
      wrap.classList.add("rp-select-sm");
    }
    if (selectEl.style.width) {
      wrap.style.width = selectEl.style.width;
    }

    selectEl.classList.add("rp-native-hidden");
    selectEl.tabIndex = -1;
    selectEl.setAttribute("aria-hidden", "true");
    selectEl.parentNode.insertBefore(wrap, selectEl);
    wrap.appendChild(selectEl);

    const trigger = document.createElement("button");
    trigger.type = "button";
    trigger.className = "rp-select-trigger";
    trigger.setAttribute("aria-haspopup", "listbox");
    trigger.setAttribute("aria-expanded", "false");

    if (selectEl.id) {
      const assocLabel = document.querySelector(`label[for="${CSS.escape(selectEl.id)}"]`);
      if (assocLabel) {
        if (!assocLabel.id) assocLabel.id = `rp-label-${++selectMenuCounter}`;
        trigger.setAttribute("aria-labelledby", assocLabel.id);
        if (!assocLabel.dataset.rpSelectLabelBound) {
          assocLabel.dataset.rpSelectLabelBound = "1";
          assocLabel.addEventListener("click", (e) => {
            e.preventDefault();
            if (!selectEl.disabled) {
              trigger.focus();
              openSelectMenu(selectEl);
            }
          });
        }
      } else if (selectEl.getAttribute("aria-label")) {
        trigger.setAttribute("aria-label", selectEl.getAttribute("aria-label"));
      }
    } else if (selectEl.getAttribute("aria-label")) {
      trigger.setAttribute("aria-label", selectEl.getAttribute("aria-label"));
    }

    const labelEl = document.createElement("span");
    labelEl.className = "rp-select-label truncate";

    const chevronWrap = document.createElement("span");
    chevronWrap.className = "rp-select-arrow";
    chevronWrap.innerHTML = CHEVRON_SVG;

    trigger.append(labelEl, chevronWrap);
    wrap.appendChild(trigger);

    trigger.addEventListener("click", (e) => {
      e.stopPropagation();
      openSelectMenu(selectEl);
    });

    trigger.addEventListener("keydown", (e) => {
      if (e.key === "Tab") {
        if (openMenuState) closeOpenSelect();
        return;
      }
      if (e.key === "ArrowDown") {
        e.preventDefault();
        if (!openMenuState || openMenuState.selectEl !== selectEl) openSelectMenu(selectEl);
        else openMenuState.move(1);
      } else if (e.key === "ArrowUp") {
        e.preventDefault();
        if (!openMenuState || openMenuState.selectEl !== selectEl) openSelectMenu(selectEl);
        else openMenuState.move(-1);
      } else if (e.key === "Home" && openMenuState?.selectEl === selectEl) {
        e.preventDefault();
        openMenuState.moveEdge(false);
      } else if (e.key === "End" && openMenuState?.selectEl === selectEl) {
        e.preventDefault();
        openMenuState.moveEdge(true);
      } else if (e.key === "Enter" || e.key === " ") {
        e.preventDefault();
        if (openMenuState?.selectEl === selectEl) openMenuState.commit();
        else openSelectMenu(selectEl);
      } else if (e.key === "Escape" && openMenuState) {
        e.preventDefault();
        closeOpenSelect();
      } else if (
        openMenuState?.selectEl === selectEl &&
        e.key.length === 1 &&
        !e.ctrlKey &&
        !e.metaKey &&
        !e.altKey
      ) {
        e.preventDefault();
        openMenuState.typeAhead(e.key);
      }
    });

    selectEl.addEventListener("change", () => syncSelect(selectEl));

    selectRegistry.set(selectEl, { wrap, trigger, labelEl });
    syncSelect(selectEl);
  }

  function enhanceSelects(root = document) {
    root.querySelectorAll("select.rp-native-select").forEach(enhanceSelect);
  }

  // --- Custom Dialog (Alert & Confirm) ---
  function ensureDialogDom() {
    let overlay = document.getElementById("rp-dialog-overlay");
    if (overlay) return overlay;

    overlay = document.createElement("div");
    overlay.id = "rp-dialog-overlay";
    overlay.className = "modal-overlay hidden";
    overlay.setAttribute("role", "dialog");
    overlay.setAttribute("aria-modal", "true");
    overlay.setAttribute("aria-labelledby", "rp-dialog-title");
    overlay.innerHTML = `
      <div class="rp-dialog">
        <div class="rp-dialog-body">
          <div id="rp-dialog-icon" class="rp-dialog-icon"></div>
          <div class="rp-dialog-flex-body">
            <h3 id="rp-dialog-title" class="rp-dialog-title"></h3>
            <p id="rp-dialog-msg" class="rp-dialog-msg"></p>
          </div>
        </div>
        <div class="rp-dialog-footer">
          <button id="rp-dialog-cancel" type="button" class="btn">Hủy</button>
          <button id="rp-dialog-ok" type="button" class="btn btn-primary">Xác nhận</button>
        </div>
      </div>
    `;
    document.body.appendChild(overlay);

    overlay.addEventListener("click", (e) => {
      if (e.target === overlay) resolveDialog(false);
    });
    document.getElementById("rp-dialog-cancel").addEventListener("click", () => resolveDialog(false));
    document.getElementById("rp-dialog-ok").addEventListener("click", () => resolveDialog(true));

    return overlay;
  }

  function resolveDialog(result) {
    if (dialogTrapRelease) {
      const rel = dialogTrapRelease;
      dialogTrapRelease = null;
      rel();
    }
    const overlay = document.getElementById("rp-dialog-overlay");
    if (overlay) overlay.classList.add("hidden");
    if (dialogResolver) {
      const fn = dialogResolver;
      dialogResolver = null;
      fn(Boolean(result));
    }
  }

  function showDialog({
    title = window.RustPixI18n?.t("dlg.defaultTitle") || "Thông báo",
    message = "",
    tone = "info",
    confirmText = window.RustPixI18n?.t("dlg.ok") || "Đồng ý",
    cancelText = window.RustPixI18n?.t("dlg.cancel") || "Hủy",
    showCancel = true,
  } = {}) {
    if (dialogResolver) resolveDialog(false);
    const overlay = ensureDialogDom();
    const iconEl = document.getElementById("rp-dialog-icon");
    const titleEl = document.getElementById("rp-dialog-title");
    const msgEl = document.getElementById("rp-dialog-msg");
    const cancelBtn = document.getElementById("rp-dialog-cancel");
    const okBtn = document.getElementById("rp-dialog-ok");

    const safeTone = ["info", "success", "warning", "danger"].includes(tone) ? tone : "info";
    iconEl.className = `rp-dialog-icon tone-${safeTone}`;
    iconEl.innerHTML = DIALOG_ICONS[safeTone] || DIALOG_ICONS.info;

    titleEl.textContent = title;
    msgEl.textContent = message;

    cancelBtn.textContent = cancelText;
    cancelBtn.classList.toggle("hidden", !showCancel);

    okBtn.textContent = confirmText;
    okBtn.className =
      safeTone === "danger"
        ? "btn btn-danger"
        : safeTone === "warning"
          ? "btn btn-warning-solid"
          : "btn btn-primary";

    overlay.classList.remove("hidden");
    dialogTrapRelease = trapFocus(overlay.querySelector(".rp-dialog"), () => resolveDialog(false));
    requestAnimationFrame(() => okBtn.focus());

    return new Promise((resolve) => {
      dialogResolver = resolve;
    });
  }

  function confirm(opts) {
    const cfg = typeof opts === "string" ? { message: opts } : opts || {};
    return showDialog({
      title: cfg.title || window.RustPixI18n?.t("dlg.confirmTitle") || "Xác nhận thao tác",
      message: cfg.message || "",
      tone: cfg.tone || "warning",
      confirmText: cfg.confirmText || window.RustPixI18n?.t("dlg.confirm") || "Xác nhận",
      cancelText: cfg.cancelText || window.RustPixI18n?.t("dlg.cancel") || "Hủy",
      showCancel: true,
    });
  }

  function alert(opts) {
    const cfg = typeof opts === "string" ? { message: opts } : opts || {};
    return showDialog({
      title: cfg.title || window.RustPixI18n?.t("dlg.defaultTitle") || "Thông báo",
      message: cfg.message || "",
      tone: cfg.tone || "info",
      confirmText: cfg.confirmText || window.RustPixI18n?.t("dlg.understood") || "Đã hiểu",
      showCancel: false,
    });
  }

  function isDialogOpen() {
    return Boolean(dialogResolver);
  }

  // Global listeners for select menus & dialogs
  document.addEventListener("click", (e) => {
    if (
      openMenuState &&
      !openMenuState.menu.contains(e.target) &&
      !openMenuState.trigger.contains(e.target)
    ) {
      closeOpenSelect();
    }
  });

  window.addEventListener("resize", () => {
    if (openMenuState) positionSelectMenu(openMenuState.trigger, openMenuState.menu);
  });

  window.addEventListener(
    "scroll",
    (e) => {
      if (openMenuState && !openMenuState.menu.contains(e.target)) {
        closeOpenSelect();
      }
    },
    true,
  );

  window.addEventListener("keydown", (e) => {
    if (dialogResolver) {
      if (e.key === "Escape") {
        e.preventDefault();
        e.stopImmediatePropagation();
        resolveDialog(false);
      } else if (e.key === "Enter" && document.activeElement?.id !== "rp-dialog-cancel") {
        e.preventDefault();
        e.stopImmediatePropagation();
        resolveDialog(true);
      }
      return;
    }

    if (openMenuState && e.key === "Escape") {
      e.preventDefault();
      e.stopImmediatePropagation();
      const trig = openMenuState.trigger;
      closeOpenSelect();
      trig.focus();
    }
  });

  window.RustPixUI = {
    enhanceSelects,
    syncSelect,
    syncAllSelects,
    closeOpenSelect,
    trapFocus,
    confirm,
    alert,
    toast,
    isDialogOpen,
  };
})();
