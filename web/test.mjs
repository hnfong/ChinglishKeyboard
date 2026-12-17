import assert from "node:assert/strict";
import fs from "node:fs";
import path from "node:path";
import vm from "node:vm";
import { fileURLToPath } from "node:url";

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const bundlePath = path.join(__dirname, "dist", "chinglishkeyboard.js");
const bundleCode = fs.readFileSync(bundlePath, "utf-8");

// Load bundle inside a minimal mocked global sandbox (no document -> tests exported helpers & WasmBridge)
const sandbox = {
  globalThis: null,
  TextEncoder,
  TextDecoder,
  Uint8Array,
  WebAssembly,
  Promise,
  Error,
  JSON,
  Math,
  Number,
  parseInt,
};
sandbox.globalThis = sandbox;
vm.runInNewContext(bundleCode, sandbox);

const ck = sandbox.ChinglishKeyboard;
assert.ok(ck, "ChinglishKeyboard should be exported on globalThis");

// 1. Test isEligibleField matching rules (<textarea> and <input type="text"> only)
function fakeEl(tagName, typeAttr = null, extra = {}) {
  return {
    nodeType: 1,
    tagName,
    disabled: Boolean(extra.disabled),
    readOnly: Boolean(extra.readOnly),
    type: typeAttr || (tagName === "INPUT" ? "text" : ""),
    getAttribute: (name) => (name === "type" ? typeAttr : null),
  };
}

assert.equal(ck.isEligibleField(fakeEl("TEXTAREA")), true);
assert.equal(ck.isEligibleField(fakeEl("textarea")), true);
assert.equal(ck.isEligibleField(fakeEl("INPUT", "text")), true);
assert.equal(ck.isEligibleField(fakeEl("INPUT", "TEXT")), true);
assert.equal(ck.isEligibleField(fakeEl("INPUT", null)), true); // bare <input> defaults to text
assert.equal(ck.isEligibleField(fakeEl("INPUT", "password")), false);
assert.equal(ck.isEligibleField(fakeEl("INPUT", "checkbox")), false);
assert.equal(ck.isEligibleField(fakeEl("INPUT", "number")), false);
assert.equal(ck.isEligibleField(fakeEl("INPUT", "submit")), false);
assert.equal(ck.isEligibleField(fakeEl("DIV")), false);
assert.equal(ck.isEligibleField(fakeEl("TEXTAREA", null, { disabled: true })), false);
assert.equal(ck.isEligibleField(fakeEl("INPUT", "text", { readOnly: true })), false);

// 2. Test WasmBridge marshaling & all 3 tone modes with a mocked WASM export table
function createMockWasm() {
  const mem = new Uint8Array(65536);
  let heapTop = 64;
  let lastResultPtr = 0;
  let lastResultLen = 0;
  let toneMode = 2;
  let enabled = true;
  let sources = 7;
  let buf = "";

  const writeResult = (obj) => {
    const encoded = new TextEncoder().encode(JSON.stringify(obj));
    const ptr = heapTop;
    heapTop += encoded.length + 1;
    mem.set(encoded, ptr);
    lastResultPtr = ptr;
    lastResultLen = encoded.length;
  };

  const readUtf8 = (ptr, len) => new TextDecoder().decode(mem.subarray(ptr, ptr + len));

  return {
    memory: { buffer: mem.buffer },
    ck_alloc(len) {
      const p = heapTop;
      heapTop += len + 8;
      return p;
    },
    ck_dealloc() {},
    ck_init(ptr, len) {
      assert.ok(len > 0);
      assert.equal(mem[ptr], 0x43); // 'C' from CKDT
      writeResult({
        type: "update",
        state: {
          raw_input: "",
          page: 0,
          total_pages: 0,
          highlighted: 0,
          enabled,
          tone_mode: toneMode,
          enabled_sources: sources,
          candidates: [],
        },
      });
      return 0;
    },
    ck_handle_key(ptr, len) {
      const key = readUtf8(ptr, len);
      buf += key.toLowerCase();
      writeResult({
        type: "update",
        state: {
          raw_input: buf,
          page: 0,
          total_pages: 1,
          highlighted: 0,
          enabled,
          tone_mode: toneMode,
          enabled_sources: sources,
          candidates: [{ output_id: 1, text: "你", sources: 4, matched_key: "nei5", hint: "nei5", score: 100, exact: true }],
        },
      });
      return 0;
    },
    ck_select_candidate() {
      buf = "";
      writeResult({ type: "commit", text: "你" });
      return 0;
    },
    ck_query(ptr, len) {
      const q = readUtf8(ptr, len);
      writeResult([{ output_id: 2, text: q === "bicycle" ? "單車" : "明", sources: 1, matched_key: q, hint: q, score: 100, exact: true }]);
      return 0;
    },
    ck_set_tone_mode(mode) {
      toneMode = mode;
      writeResult({
        type: "update",
        state: { raw_input: buf, page: 0, total_pages: 0, highlighted: 0, enabled, tone_mode: toneMode, enabled_sources: sources, candidates: [] },
      });
      return 0;
    },
    ck_set_enabled(en) {
      enabled = Boolean(en);
      writeResult({
        type: "update",
        state: { raw_input: buf, page: 0, total_pages: 0, highlighted: 0, enabled, tone_mode: toneMode, enabled_sources: sources, candidates: [] },
      });
      return 0;
    },
    ck_set_sources(mask) {
      sources = mask;
      writeResult({
        type: "update",
        state: { raw_input: buf, page: 0, total_pages: 0, highlighted: 0, enabled, tone_mode: toneMode, enabled_sources: sources, full_width_punct: true, candidates: [] },
      });
      return 0;
    },
    ck_set_full_width_punct(en) {
      writeResult({
        type: "update",
        state: { raw_input: buf, page: 0, total_pages: 0, highlighted: 0, enabled, tone_mode: toneMode, enabled_sources: sources, full_width_punct: Boolean(en), candidates: [] },
      });
      return 0;
    },
    ck_get_state() {
      writeResult({
        type: "update",
        state: { raw_input: buf, page: 0, total_pages: 0, highlighted: 0, enabled, tone_mode: toneMode, enabled_sources: sources, candidates: [] },
      });
      return 0;
    },
    ck_reset() {
      buf = "";
      writeResult({
        type: "update",
        state: { raw_input: "", page: 0, total_pages: 0, highlighted: 0, enabled, tone_mode: toneMode, enabled_sources: sources, candidates: [] },
      });
      return 0;
    },
    ck_result_ptr: () => lastResultPtr,
    ck_result_len: () => lastResultLen,
  };
}

const bridge = new ck.WasmBridge();
const initState = await bridge.loadFromBytes(
  createMockWasm(),
  new Uint8Array([0x43, 0x4b, 0x44, 0x54])
);
assert.equal(initState.state.tone_mode, 2);

const qRes = bridge.query("bicycle", 5);
assert.equal(qRes[0].text, "單車");

const keyRes = bridge.handleKey("n");
assert.equal(keyRes.state.raw_input, "n");
assert.equal(keyRes.state.candidates[0].text, "你");

const commitRes = bridge.selectCandidate(0);
assert.equal(commitRes.type, "commit");
assert.equal(commitRes.text, "你");

for (const mode of [0, 1, 2]) {
  const res = bridge.setToneMode(mode);
  assert.equal(res.state.tone_mode, mode);
}

// 3. Real compiled WASM + real chinglish.ckdict end-to-end verification
const realWasmPath = path.join(__dirname, "dist", "chinglishkeyboard.wasm");
const realDictPath = path.join(__dirname, "dist", "chinglish.ckdict");
if (fs.existsSync(realWasmPath) && fs.existsSync(realDictPath)) {
  const wasmBytes = fs.readFileSync(realWasmPath);
  const dictBytes = fs.readFileSync(realDictPath);

  const realBridge = new ck.WasmBridge();
  const realInit = await realBridge.loadFromBytes(wasmBytes, dictBytes);
  assert.equal(realInit.state.tone_mode, 2);

  assert.equal(realBridge.query("bicycle", 5)[0].text, "單車");
  assert.equal(realBridge.query("bicycles", 5)[0].text, "單車");
  assert.equal(realBridge.query("bicy", 5)[0].text, "單車");
  assert.equal(realBridge.query("briefcases", 5)[0].text, "公事包");
  assert.ok(realBridge.query("sceneries", 10).some((c) => c.text === "風景" || c.text === "美景"));
  assert.equal(realBridge.query("AB", 5)[0].text, "明");
  assert.equal(realBridge.query("ab", 5)[0].text, "明");
  assert.equal(realBridge.query("nei5", 5)[0].text, "你");
  assert.equal(realBridge.query("neit", 5)[0].text, "你");
  assert.equal(realBridge.query("daan1ce1", 5)[0].text, "單車");
  assert.equal(realBridge.query("daanqceq", 5)[0].text, "單車");
  assert.equal(realBridge.query("daance", 5)[0].text, "單車");
  assert.equal(realBridge.query("zxab", 5)[0].text, "，");
  assert.equal(realBridge.query("ZXAB", 5)[0].text, "，");
  assert.equal(realBridge.query("zxad", 5)[0].text, "。");
  assert.equal(realBridge.query("zxcd", 5)[0].text, "「");
  assert.equal(realBridge.query("zxce", 5)[0].text, "」");

  const dcRes = realBridge.query("dc", 12).map((c) => c.text);
  assert.equal(dcRes[0], "朳");
  const idxDak = dcRes.indexOf("得出");
  const idxDong = dcRes.indexOf("當初");
  const idxDaan = dcRes.indexOf("單車");
  assert.ok(idxDak > 0 && idxDong > idxDak && idxDaan > idxDong);

  const meRes = realBridge.query("me", 10).map((c) => c.text);
  assert.equal(meRes[0], "汞");
  assert.equal(meRes[1], "我");
  assert.equal(meRes[2], "咩");

  const ozfRes = realBridge.query("ozf", 5);
  assert.equal(ozfRes[0].text, "你");
  assert.equal(ozfRes[0].hint, "onf");
  const zzzfRes = realBridge.query("zzzf", 15);
  assert.ok(zzzfRes.some((c) => c.text === "係" && c.hint === "ohvf"));

  // Mode 2 (default): QWERTY + strict 1-9 candidate selection
  for (const ch of ["n", "e", "i"]) {
    realBridge.handleKey(ch);
  }
  assert.deepEqual(realBridge.handleKey("1"), { type: "commit", text: "你" });
  for (const ch of ["n", "e", "i", "t"]) {
    realBridge.handleKey(ch);
  }
  assert.equal(realBridge.getState().state.candidates[0].text, "你");
  realBridge.reset();

  // Mode 1: QWERTY + context-aware 1-6
  realBridge.setToneMode(1);
  for (const ch of ["n", "e", "i", "5"]) {
    const act = realBridge.handleKey(ch);
    assert.equal(act.type, "update");
  }
  let st = realBridge.getState().state;
  assert.equal(st.raw_input, "nei5");
  assert.equal(st.candidates[0].text, "你");
  assert.deepEqual(realBridge.selectCandidate(0), { type: "commit", text: "你" });

  // Mode 0: Disabled QWERTY + context-aware 1-6
  realBridge.setToneMode(0);
  for (const ch of ["n", "e", "i", "t"]) {
    realBridge.handleKey(ch);
  }
  const mode0Neit = realBridge.getState().state.candidates;
  assert.ok(!mode0Neit.some((c) => c.text === "你"));
  realBridge.handleKey("Backspace");
  realBridge.handleKey("5");
  st = realBridge.getState().state;
  assert.equal(st.raw_input, "nei5");
  assert.equal(st.candidates[0].text, "你");
  realBridge.reset();

  // Direct full-width Chinese punctuation & auto-commit + toggle
  assert.deepEqual(realBridge.handleKey(","), { type: "commit", text: "，" });
  assert.deepEqual(realBridge.handleKey("."), { type: "commit", text: "。" });
  assert.deepEqual(realBridge.handleKey("["), { type: "commit", text: "【" });
  assert.deepEqual(realBridge.handleKey("]"), { type: "commit", text: "】" });
  assert.deepEqual(realBridge.handleKey("\\"), { type: "commit", text: "、" });

  for (const ch of "me") {
    realBridge.handleKey(ch);
  }
  assert.deepEqual(realBridge.handleKey("Enter"), { type: "commit", text: "me" });

  for (const ch of "me") {
    realBridge.handleKey(ch);
  }
  realBridge.handleKey("ArrowDown");
  assert.deepEqual(realBridge.handleKey("Enter"), { type: "commit", text: "我" });

  for (const ch of "bicycle") {
    realBridge.handleKey(ch);
  }
  assert.deepEqual(realBridge.handleKey("."), { type: "commit", text: "單車。" });

  // Space behavior: unambiguous Cangjie commits; ambiguous Cangjie & non-Cangjie stay open
  for (const ch of "ab") {
    realBridge.handleKey(ch);
  }
  assert.deepEqual(realBridge.handleKey(" "), { type: "commit", text: "明" });

  for (const ch of "zxab") {
    realBridge.handleKey(ch);
  }
  assert.deepEqual(realBridge.handleKey(" "), { type: "commit", text: "，" });

  realBridge.handleKey("a");
  assert.equal(realBridge.handleKey(" ").type, "update");
  assert.deepEqual(realBridge.handleKey(" "), { type: "commit", text: "日" });

  realBridge.handleKey("a");
  assert.equal(realBridge.handleKey(" ").type, "update");
  const commitAndUpdate = realBridge.handleKey("b");
  assert.equal(commitAndUpdate.type, "commit_and_update");
  assert.equal(commitAndUpdate.text, "日");
  assert.equal(commitAndUpdate.state.raw_input, "b");
  realBridge.reset();

  for (const ch of "bicycle") {
    realBridge.handleKey(ch);
  }
  assert.equal(realBridge.handleKey(" ").type, "update");
  assert.deepEqual(realBridge.handleKey(" "), { type: "commit", text: "單車" });

  realBridge.setToneMode(2);
  for (const ch of "neit") {
    realBridge.handleKey(ch);
  }
  assert.deepEqual(realBridge.handleKey("?"), { type: "commit", text: "你？" });

  const punctOff = realBridge.setFullWidthPunct(false);
  assert.equal(punctOff.state.full_width_punct, false);
  assert.deepEqual(realBridge.handleKey(","), { type: "pass_through" });
  realBridge.setFullWidthPunct(true);

  console.log(
    `web/test.mjs: real WASM (${wasmBytes.length} bytes) + real .ckdict (${dictBytes.length} bytes) E2E passed`
  );
} else {
  console.log("web/test.mjs: real WASM/dict not found, skipped real E2E section");
}

console.log("web/test.mjs: all assertions passed");
