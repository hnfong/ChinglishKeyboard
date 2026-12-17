/**
 * Shadow DOM floating candidate popup & compact status pill (zero host CSS leakage).
 */
class CandidatePopupUI {
  constructor(callbacks) {
    this.callbacks = callbacks || {};
    this.host = null;
    this.shadow = null;
    this.popupEl = null;
    this.pillEl = null;
    this._mounted = false;
  }

  mount() {
    if (this._mounted || typeof document === "undefined" || !document.body) {
      return;
    }
    this.host = document.createElement("div");
    this.host.setAttribute("data-chinglish-ime-ui", "true");
    this.host.style.position = "fixed";
    this.host.style.zIndex = "2147483647";
    this.host.style.top = "0";
    this.host.style.left = "0";
    this.host.style.width = "0";
    this.host.style.height = "0";

    this.shadow = this.host.attachShadow({ mode: "open" });
    this.shadow.innerHTML = `
      <style>
        :host { all: initial; font-family: -apple-system, BlinkMacSystemFont, "PingFang HK", "Noto Sans TC", "Segoe UI", sans-serif; }
        .ck-popup {
          position: fixed;
          min-width: 260px;
          max-width: 420px;
          background: #ffffff;
          color: #18181b;
          border: 1px solid #d4d4d8;
          border-radius: 10px;
          box-shadow: 0 10px 28px rgba(0, 0, 0, 0.16);
          padding: 6px;
          font-size: 14px;
          line-height: 1.35;
          display: none;
          user-select: none;
        }
        .ck-header {
          display: flex;
          align-items: center;
          justify-content: space-between;
          gap: 8px;
          padding: 4px 6px 6px;
          border-bottom: 1px solid #e4e4e7;
          margin-bottom: 4px;
        }
        .ck-preedit {
          font-family: ui-monospace, SFMono-Regular, Menlo, monospace;
          font-weight: 600;
          color: #2563eb;
          font-size: 14px;
          overflow: hidden;
          text-overflow: ellipsis;
          white-space: nowrap;
        }
        .ck-page {
          font-size: 11px;
          color: #71717a;
          white-space: nowrap;
        }
        .ck-list {
          list-style: none;
          margin: 0;
          padding: 0;
        }
        .ck-item {
          display: flex;
          align-items: center;
          justify-content: space-between;
          gap: 8px;
          padding: 5px 8px;
          border-radius: 6px;
          cursor: pointer;
        }
        .ck-item:hover {
          background: #f4f4f5;
        }
        .ck-item.active {
          background: #eff6ff;
          outline: 1px solid #bfdbfe;
        }
        .ck-left {
          display: flex;
          align-items: baseline;
          gap: 6px;
          min-width: 0;
        }
        .ck-num {
          font-size: 12px;
          color: #71717a;
          width: 14px;
          flex-shrink: 0;
        }
        .ck-text {
          font-size: 16px;
          font-weight: 500;
          color: #09090b;
        }
        .ck-right {
          display: flex;
          align-items: center;
          gap: 4px;
          flex-shrink: 0;
        }
        .ck-hint {
          font-size: 11px;
          color: #71717a;
          font-family: ui-monospace, SFMono-Regular, Menlo, monospace;
        }
        .ck-badge {
          font-size: 10px;
          font-weight: 600;
          padding: 1px 4px;
          border-radius: 4px;
          background: #f4f4f5;
          color: #3f3f46;
        }
        .ck-badge.en { background: #dbeafe; color: #1d4ed8; }
        .ck-badge.cj { background: #fef3c7; color: #b45309; }
        .ck-badge.yue { background: #dcfce7; color: #15803d; }
        .ck-empty {
          padding: 8px;
          font-size: 12px;
          color: #71717a;
          text-align: center;
        }
        .ck-footer {
          display: flex;
          align-items: center;
          justify-content: space-between;
          gap: 6px;
          padding: 6px 4px 2px;
          margin-top: 4px;
          border-top: 1px solid #e4e4e7;
          font-size: 11px;
          color: #71717a;
        }
        .ck-pill {
          position: fixed;
          right: 16px;
          bottom: 16px;
          display: none;
          align-items: center;
          gap: 6px;
          background: rgba(24, 24, 27, 0.92);
          color: #fafafa;
          padding: 6px 10px;
          border-radius: 999px;
          font-size: 12px;
          box-shadow: 0 6px 20px rgba(0, 0, 0, 0.22);
        }
        .ck-btn {
          border: none;
          background: #27272a;
          color: #fafafa;
          border-radius: 999px;
          padding: 3px 8px;
          font-size: 11px;
          font-weight: 600;
          cursor: pointer;
        }
        .ck-btn.on {
          background: #2563eb;
          color: #ffffff;
        }
        .ck-select {
          background: #27272a;
          color: #fafafa;
          border: 1px solid #3f3f46;
          border-radius: 6px;
          font-size: 11px;
          padding: 2px 4px;
          cursor: pointer;
        }
      </style>
      <div class="ck-popup" role="listbox" aria-label="Chinglish candidates"></div>
      <div class="ck-pill"></div>
    `;

    this.popupEl = this.shadow.querySelector(".ck-popup");
    this.pillEl = this.shadow.querySelector(".ck-pill");

    this.popupEl.addEventListener("mousedown", (e) => e.preventDefault());
    this.pillEl.addEventListener("mousedown", (e) => {
      if (e.target.tagName !== "SELECT") {
        e.preventDefault();
      }
    });
    this.pillEl.addEventListener("focusout", (e) => {
      this.callbacks.onPillBlur && this.callbacks.onPillBlur(e.relatedTarget);
    });

    document.body.appendChild(this.host);
    this._mounted = true;
  }

  _escapeHtml(str) {
    return String(str)
      .replace(/&/g, "&amp;")
      .replace(/</g, "&lt;")
      .replace(/>/g, "&gt;")
      .replace(/"/g, "&quot;");
  }

  _sourceBadges(mask) {
    const tags = [];
    if (mask & 1) tags.push('<span class="ck-badge en">EN</span>');
    if (mask & 2) tags.push('<span class="ck-badge cj">倉</span>');
    if (mask & 4) tags.push('<span class="ck-badge yue">粵</span>');
    return tags.join("");
  }

  renderStatusPill(state, visible) {
    this.mount();
    if (!this.pillEl) return;
    if (!visible || !state) {
      this.pillEl.style.display = "none";
      return;
    }
    const sources = state.enabled_sources ?? 7;
    const toneMode = state.tone_mode ?? 2;
    const fullPunct = state.full_width_punct !== false;
    this.pillEl.innerHTML = `
      <button type="button" class="ck-btn ${state.enabled ? "on" : ""}" data-act="toggle-enabled" title="Ctrl+Space">
        ${state.enabled ? "中 Chinglish" : "EN Direct"}
      </button>
      <button type="button" class="ck-btn ${sources & 1 ? "on" : ""}" data-act="src-1">EN</button>
      <button type="button" class="ck-btn ${sources & 2 ? "on" : ""}" data-act="src-2">倉</button>
      <button type="button" class="ck-btn ${sources & 4 ? "on" : ""}" data-act="src-4">粵</button>
      <button type="button" class="ck-btn ${fullPunct ? "on" : ""}" data-act="toggle-punct" title="Full-width Chinese punctuation">
        ${fullPunct ? "，。" : ",."}
      </button>
      <select class="ck-select" data-act="tone-mode" aria-label="Cantonese tone input mode">
        <option value="2" ${toneMode === 2 ? "selected" : ""}>Tone: QWERTY only (1-9 Select)</option>
        <option value="1" ${toneMode === 1 ? "selected" : ""}>Tone: QWERTY + 1-6 (Context)</option>
        <option value="0" ${toneMode === 0 ? "selected" : ""}>Tone: 1-6 only (No QWERTY)</option>
      </select>
    `;
    this.pillEl.style.display = "flex";

    this.pillEl.querySelector('[data-act="toggle-enabled"]').onclick = () => {
      this.callbacks.onToggleEnabled && this.callbacks.onToggleEnabled();
    };
    for (const bit of [1, 2, 4]) {
      this.pillEl.querySelector(`[data-act="src-${bit}"]`).onclick = () => {
        this.callbacks.onToggleSource && this.callbacks.onToggleSource(bit);
      };
    }
    this.pillEl.querySelector('[data-act="toggle-punct"]').onclick = () => {
      this.callbacks.onTogglePunct && this.callbacks.onTogglePunct();
    };
    this.pillEl.querySelector('[data-act="tone-mode"]').onchange = (e) => {
      const mode = parseInt(e.target.value, 10);
      this.callbacks.onToneModeChange && this.callbacks.onToneModeChange(mode);
    };
  }

  renderComposition(state, caretRect) {
    this.mount();
    if (!this.popupEl) return;
    if (!state || !state.enabled || !state.raw_input) {
      this.hidePopup();
      return;
    }

    const pageInfo =
      state.total_pages > 0 ? `${state.page + 1}/${state.total_pages}` : "0/0";
    let listHtml = "";
    if (!state.candidates || state.candidates.length === 0) {
      listHtml = `<div class="ck-empty">No matches — press Enter for "${this._escapeHtml(state.raw_input)}"</div>`;
    } else {
      listHtml = '<ul class="ck-list">';
      state.candidates.forEach((cand, idx) => {
        const active = idx === state.highlighted ? "active" : "";
        listHtml += `
          <li class="ck-item ${active}" data-idx="${idx}">
            <span class="ck-left">
              <span class="ck-num">${idx + 1}.</span>
              <span class="ck-text">${this._escapeHtml(cand.text)}</span>
            </span>
            <span class="ck-right">
              <span class="ck-hint">${this._escapeHtml(cand.hint)}</span>
              ${this._sourceBadges(cand.sources)}
            </span>
          </li>
        `;
      });
      listHtml += "</ul>";
    }

    this.popupEl.innerHTML = `
      <div class="ck-header">
        <span class="ck-preedit">${this._escapeHtml(state.raw_input)}</span>
        <span class="ck-page">${pageInfo}</span>
      </div>
      ${listHtml}
      <div class="ck-footer">
        <span>1–9 / ↑↓+Enter: select · Space: 倉頡 · Enter: raw · Esc: clear</span>
        <span>↑↓ / - =</span>
      </div>
    `;

    this.popupEl.style.display = "block";

    this.popupEl.querySelectorAll(".ck-item").forEach((item) => {
      item.addEventListener("click", () => {
        const idx = parseInt(item.getAttribute("data-idx"), 10);
        this.callbacks.onSelectCandidate && this.callbacks.onSelectCandidate(idx);
      });
    });

    if (caretRect) {
      const vw = window.innerWidth || 1024;
      const vh = window.innerHeight || 768;
      const popRect = this.popupEl.getBoundingClientRect();
      let left = caretRect.left;
      let top = caretRect.bottom + 6;
      if (left + popRect.width > vw - 8) {
        left = Math.max(8, vw - popRect.width - 8);
      }
      if (top + popRect.height > vh - 8 && caretRect.top - popRect.height - 6 > 8) {
        top = caretRect.top - popRect.height - 6;
      }
      this.popupEl.style.left = `${Math.round(left)}px`;
      this.popupEl.style.top = `${Math.round(top)}px`;
    }
  }

  containsTarget(target) {
    return Boolean(
      this.host && target && (target === this.host || (this.host.contains && this.host.contains(target)))
    );
  }

  hidePopup() {
    if (this.popupEl) {
      this.popupEl.style.display = "none";
    }
  }

  destroy() {
    if (this.host && this.host.parentNode) {
      this.host.parentNode.removeChild(this.host);
    }
    this.host = null;
    this.shadow = null;
    this.popupEl = null;
    this.pillEl = null;
    this._mounted = false;
  }
}
