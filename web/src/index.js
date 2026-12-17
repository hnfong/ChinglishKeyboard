/**
 * Drop-in entry point attaching ChinglishKeyboard to all <textarea> and <input type="text"> elements.
 */
function isEligibleField(el) {
  if (!el || el.nodeType !== 1) return false;
  if (el.disabled || el.readOnly) return false;
  const tag = (el.tagName || "").toUpperCase();
  if (tag === "TEXTAREA") return true;
  if (tag === "INPUT") {
    const rawType = el.getAttribute ? el.getAttribute("type") : el.type;
    const norm = (rawType || el.type || "text").toLowerCase().trim();
    return norm === "text";
  }
  return false;
}

function insertTextAtCaret(el, text) {
  const start = typeof el.selectionStart === "number" ? el.selectionStart : el.value.length;
  const end = typeof el.selectionEnd === "number" ? el.selectionEnd : el.value.length;
  if (typeof el.setRangeText === "function") {
    el.setRangeText(text, start, end, "end");
  } else {
    el.value = el.value.slice(0, start) + text + el.value.slice(end);
  }
  if (typeof Event === "function") {
    el.dispatchEvent(new Event("input", { bubbles: true }));
  }
}

function resolveScriptUrls() {
  let base = "./";
  let wasmUrl = null;
  let dictUrl = null;
  let toneMode = null;

  if (typeof document !== "undefined" && document.currentScript) {
    const s = document.currentScript;
    if (s.src) {
      base = s.src.slice(0, s.src.lastIndexOf("/") + 1);
    }
    if (s.dataset) {
      if (s.dataset.wasm) wasmUrl = s.dataset.wasm;
      if (s.dataset.dict) dictUrl = s.dataset.dict;
      if (s.dataset.toneMode !== undefined) {
        const parsed = parseInt(s.dataset.toneMode, 10);
        if (!Number.isNaN(parsed)) toneMode = parsed;
      }
    }
  }

  return {
    wasmUrl: wasmUrl || `${base}chinglishkeyboard.wasm`,
    dictUrl: dictUrl || `${base}chinglish.ckdict`,
    toneMode,
  };
}

class ChinglishController {
  constructor() {
    this.bridge = new WasmBridge();
    this.attached = new WeakSet();
    this.listeners = [];
    this.activeEl = null;
    this.lastActiveEl = null;
    this.observer = null;
    this.state = {
      raw_input: "",
      page: 0,
      total_pages: 0,
      highlighted: 0,
      candidates: [],
      enabled: true,
      tone_mode: 2,
      enabled_sources: 7,
      full_width_punct: true,
    };

    this.ui = new CandidatePopupUI({
      onSelectCandidate: (idx) => this._commitSelection(idx),
      onToggleEnabled: () => this.setEnabled(!this.state.enabled),
      onToggleSource: (bit) => {
        const current = this.state.enabled_sources ?? 7;
        const next = current ^ bit;
        // Keep at least one source enabled.
        this.setSources(next === 0 ? bit : next);
      },
      onTogglePunct: () => this.setFullWidthPunct(!(this.state.full_width_punct !== false)),
      onToneModeChange: (mode) => {
        this.setToneMode(mode);
        if (this.lastActiveEl && typeof this.lastActiveEl.focus === "function") {
          this.lastActiveEl.focus();
        }
      },
      onPillBlur: (relatedTarget) => {
        if (!isEligibleField(relatedTarget) && !this.ui.containsTarget(relatedTarget)) {
          this.ui.renderStatusPill(this.state, false);
        }
      },
    });

    const urls = resolveScriptUrls();
    this.readyPromise = this.bridge
      .load(urls.wasmUrl, urls.dictUrl)
      .then((action) => {
        if (action && action.state) {
          this.state = action.state;
        }
        if (urls.toneMode !== null) {
          return this.setToneMode(urls.toneMode);
        }
        return this.state;
      })
      .catch((err) => {
        if (typeof console !== "undefined" && console.warn) {
          console.warn("[ChinglishKeyboard] Failed to load WASM/dictionary:", err);
        }
        return null;
      });
  }

  _commitSelection(idx) {
    if (!this.bridge.ready || !this.activeEl) return;
    const action = this.bridge.selectCandidate(idx);
    if (action && action.type === "commit") {
      insertTextAtCaret(this.activeEl, action.text);
      this.state = { ...this.state, raw_input: "", candidates: [] };
      this.ui.hidePopup();
    } else if (action && action.type === "update") {
      this.state = action.state;
      this.ui.renderComposition(this.state, getCaretRect(this.activeEl));
    }
  }

  setToneMode(mode) {
    if (!this.bridge.ready) return null;
    const action = this.bridge.setToneMode(mode);
    if (action && action.state) {
      this.state = action.state;
      this.ui.renderStatusPill(this.state, Boolean(this.activeEl));
      if (this.activeEl) {
        this.ui.renderComposition(this.state, getCaretRect(this.activeEl));
      }
    }
    return this.state;
  }

  setEnabled(enabled) {
    if (!this.bridge.ready) return null;
    const action = this.bridge.setEnabled(enabled);
    if (action && action.state) {
      this.state = action.state;
      this.ui.renderStatusPill(this.state, Boolean(this.activeEl));
      if (!enabled) {
        this.ui.hidePopup();
      }
    }
    return this.state;
  }

  setSources(mask) {
    if (!this.bridge.ready) return null;
    const action = this.bridge.setSources(mask);
    if (action && action.state) {
      this.state = action.state;
      this.ui.renderStatusPill(this.state, Boolean(this.activeEl));
      if (this.activeEl) {
        this.ui.renderComposition(this.state, getCaretRect(this.activeEl));
      }
    }
    return this.state;
  }

  setFullWidthPunct(enabled) {
    if (!this.bridge.ready) return null;
    const action = this.bridge.setFullWidthPunct(enabled);
    if (action && action.state) {
      this.state = action.state;
      this.ui.renderStatusPill(this.state, Boolean(this.activeEl));
    }
    return this.state;
  }

  attach(el) {
    if (!isEligibleField(el) || this.attached.has(el)) {
      return false;
    }
    this.attached.add(el);

    const onFocus = () => {
      this.activeEl = el;
      this.lastActiveEl = el;
      this.ui.renderStatusPill(this.state, true);
    };

    const onBlur = (e) => {
      if (this.activeEl === el) {
        this.activeEl = null;
      }
      if (this.bridge.ready) {
        const action = this.bridge.reset();
        if (action && action.state) this.state = action.state;
      }
      this.ui.hidePopup();
      if (!this.ui.containsTarget(e && e.relatedTarget)) {
        this.ui.renderStatusPill(this.state, false);
      }
    };

    const onKeyDown = (e) => {
      if (e.isComposing) return;
      if (!this.bridge.ready) return;

      // Ctrl+Space toggles IME on/off
      if (e.ctrlKey && !e.altKey && !e.metaKey && (e.code === "Space" || e.key === " ")) {
        e.preventDefault();
        this.setEnabled(!this.state.enabled);
        return;
      }

      if (!this.state.enabled) return;

      const action = this.bridge.handleKey(e.key, {
        shift: e.shiftKey,
        ctrl: e.ctrlKey,
        alt: e.altKey,
        meta: e.metaKey,
      });
      if (!action || action.type === "pass_through") {
        return;
      }

      e.preventDefault();
      if (action.type === "commit") {
        insertTextAtCaret(el, action.text);
        this.state = { ...this.state, raw_input: "", candidates: [] };
        this.ui.hidePopup();
      } else if (action.type === "commit_and_update") {
        insertTextAtCaret(el, action.text);
        this.state = action.state;
        this.ui.renderComposition(this.state, getCaretRect(el));
      } else if (action.type === "update") {
        this.state = action.state;
        this.ui.renderComposition(this.state, getCaretRect(el));
      }
    };

    el.addEventListener("focus", onFocus);
    el.addEventListener("blur", onBlur);
    el.addEventListener("keydown", onKeyDown);
    this.listeners.push({ el, onFocus, onBlur, onKeyDown });
    return true;
  }

  attachAll(root) {
    if (typeof document === "undefined") return;
    const scope = root || document;
    if (scope.querySelectorAll) {
      scope.querySelectorAll("textarea, input").forEach((el) => this.attach(el));
    }
    if (isEligibleField(scope)) {
      this.attach(scope);
    }
  }

  startObserver() {
    if (typeof MutationObserver === "undefined" || typeof document === "undefined") {
      return;
    }
    const target = document.documentElement || document.body;
    if (!target) return;
    this.observer = new MutationObserver((mutations) => {
      for (const m of mutations) {
        m.addedNodes.forEach((node) => this.attachAll(node));
      }
    });
    this.observer.observe(target, { childList: true, subtree: true });
  }

  destroy() {
    if (this.observer) {
      this.observer.disconnect();
      this.observer = null;
    }
    for (const item of this.listeners) {
      item.el.removeEventListener("focus", item.onFocus);
      item.el.removeEventListener("blur", item.onBlur);
      item.el.removeEventListener("keydown", item.onKeyDown);
    }
    this.listeners = [];
    this.ui.destroy();
  }
}

const controller = typeof document !== "undefined" ? new ChinglishController() : null;

if (controller) {
  if (document.readyState === "loading") {
    document.addEventListener("DOMContentLoaded", () => {
      controller.attachAll(document);
      controller.startObserver();
    });
  } else {
    controller.attachAll(document);
    controller.startObserver();
  }
}

global.ChinglishKeyboard = {
  isEligibleField,
  WasmBridge,
  CandidatePopupUI,
  getCaretRect,
  ready: () => (controller ? controller.readyPromise : Promise.resolve(null)),
  attach: (el) => (controller ? controller.attach(el) : false),
  attachAll: (root) => controller && controller.attachAll(root),
  setToneMode: (mode) => (controller ? controller.setToneMode(mode) : null),
  setEnabled: (enabled) => (controller ? controller.setEnabled(enabled) : null),
  setSources: (mask) => (controller ? controller.setSources(mask) : null),
  setFullWidthPunct: (enabled) => (controller ? controller.setFullWidthPunct(enabled) : null),
  getState: () => (controller ? controller.state : null),
  destroy: () => controller && controller.destroy(),
};
