/**
 * WASM C-ABI bridge over `chinglishkeyboard.wasm`.
 */
class WasmBridge {
  constructor() {
    this.instance = null;
    this.exports = null;
    this.memory = null;
    this.ready = false;
    this.encoder = new TextEncoder();
    this.decoder = new TextDecoder("utf-8");
  }

  async load(wasmUrl, dictUrl) {
    const [wasmBytes, dictBuf] = await Promise.all([
      this._fetchWasm(wasmUrl),
      this._fetchArrayBuffer(dictUrl),
    ]);
    return this.loadFromBytes(wasmBytes, new Uint8Array(dictBuf));
  }

  async loadFromBytes(wasmBytesOrModule, dictBytes) {
    let instance;
    if (wasmBytesOrModule && typeof wasmBytesOrModule.ck_init === "function") {
      // Allows direct injection of a mocked export object in tests.
      instance = { exports: wasmBytesOrModule };
    } else {
      const instantiated = await WebAssembly.instantiate(wasmBytesOrModule, {});
      instance = instantiated.instance || instantiated;
    }

    this.instance = instance;
    this.exports = instance.exports;
    this.memory = this.exports.memory;

    const len = dictBytes.length;
    const ptr = this.exports.ck_alloc(len);
    if (!ptr) {
      throw new Error("ck_alloc failed for dictionary");
    }
    try {
      new Uint8Array(this.memory.buffer, ptr, len).set(dictBytes);
      const rc = this.exports.ck_init(ptr, len);
      if (rc !== 0) {
        throw new Error(`ck_init failed with code ${rc}`);
      }
    } finally {
      this.exports.ck_dealloc(ptr, len);
    }

    this.ready = true;
    return this._readResultJson();
  }

  async _fetchArrayBuffer(url) {
    const res = await fetch(url);
    if (!res.ok) {
      throw new Error(`Failed to fetch ${url}: ${res.status} ${res.statusText}`);
    }
    return res.arrayBuffer();
  }

  async _fetchWasm(url) {
    const res = await fetch(url);
    if (!res.ok) {
      throw new Error(`Failed to fetch ${url}: ${res.status} ${res.statusText}`);
    }
    return res.arrayBuffer();
  }

  _withUtf8Arg(str, fn) {
    if (!this.ready) {
      return null;
    }
    const encoded = this.encoder.encode(str || "");
    const allocLen = Math.max(1, encoded.length);
    const ptr = this.exports.ck_alloc(allocLen);
    if (!ptr) {
      throw new Error("ck_alloc failed for string arg");
    }
    try {
      if (encoded.length > 0) {
        new Uint8Array(this.memory.buffer, ptr, encoded.length).set(encoded);
      }
      const rc = fn(ptr, encoded.length);
      if (rc !== 0) {
        throw new Error(`WASM call failed with code ${rc}`);
      }
      return this._readResultJson();
    } finally {
      this.exports.ck_dealloc(ptr, allocLen);
    }
  }

  _readResultJson() {
    const ptr = this.exports.ck_result_ptr();
    const len = this.exports.ck_result_len();
    if (!ptr || !len) {
      return null;
    }
    const view = new Uint8Array(this.memory.buffer, ptr, len);
    const text = this.decoder.decode(view);
    return JSON.parse(text);
  }

  handleKey(key, mods = {}) {
    return this._withUtf8Arg(key, (ptr, len) =>
      this.exports.ck_handle_key(
        ptr,
        len,
        mods.shift ? 1 : 0,
        mods.ctrl ? 1 : 0,
        mods.alt ? 1 : 0,
        mods.meta ? 1 : 0
      )
    );
  }

  selectCandidate(pageIdx) {
    if (!this.ready) return null;
    const rc = this.exports.ck_select_candidate(pageIdx >>> 0);
    if (rc !== 0) throw new Error(`ck_select_candidate failed: ${rc}`);
    return this._readResultJson();
  }

  query(prefix, limit = 9) {
    return this._withUtf8Arg(prefix, (ptr, len) =>
      this.exports.ck_query(ptr, len, limit >>> 0)
    );
  }

  setToneMode(mode) {
    if (!this.ready) return null;
    const rc = this.exports.ck_set_tone_mode(mode >>> 0);
    if (rc !== 0) throw new Error(`ck_set_tone_mode failed: ${rc}`);
    return this._readResultJson();
  }

  setEnabled(enabled) {
    if (!this.ready) return null;
    const rc = this.exports.ck_set_enabled(enabled ? 1 : 0);
    if (rc !== 0) throw new Error(`ck_set_enabled failed: ${rc}`);
    return this._readResultJson();
  }

  setSources(mask) {
    if (!this.ready) return null;
    const rc = this.exports.ck_set_sources(mask >>> 0);
    if (rc !== 0) throw new Error(`ck_set_sources failed: ${rc}`);
    return this._readResultJson();
  }

  setFullWidthPunct(enabled) {
    if (!this.ready) return null;
    const rc = this.exports.ck_set_full_width_punct(enabled ? 1 : 0);
    if (rc !== 0) throw new Error(`ck_set_full_width_punct failed: ${rc}`);
    return this._readResultJson();
  }

  getState() {
    if (!this.ready) return null;
    const rc = this.exports.ck_get_state();
    if (rc !== 0) throw new Error(`ck_get_state failed: ${rc}`);
    return this._readResultJson();
  }

  reset() {
    if (!this.ready) return null;
    const rc = this.exports.ck_reset();
    if (rc !== 0) throw new Error(`ck_reset failed: ${rc}`);
    return this._readResultJson();
  }
}
