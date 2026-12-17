//! WASM C-ABI bridge over `chinglish-core` with zero external crate dependencies.

use std::sync::Mutex;

use chinglish_core::{
    json, Dictionary, Engine, EngineConfig, ImeSession, KeyAction, KeyEvent, ToneInputMode,
    SOURCE_ALL,
};

struct OwnedDict(*mut Dictionary<'static>);
unsafe impl Send for OwnedDict {}
impl Drop for OwnedDict {
    fn drop(&mut self) {
        if !self.0.is_null() {
            // Safety: allocated with Box::into_raw in ck_init; dropped after `session`.
            unsafe {
                drop(Box::from_raw(self.0));
            }
        }
    }
}

struct OwnedBacking(*mut [u8]);
unsafe impl Send for OwnedBacking {}
impl Drop for OwnedBacking {
    fn drop(&mut self) {
        if !self.0.is_null() {
            // Safety: allocated with Box::into_raw in ck_init; dropped after `OwnedDict`.
            unsafe {
                drop(Box::from_raw(self.0));
            }
        }
    }
}

struct Runtime {
    // Drop order is strict: session -> dict -> backing bytes.
    session: ImeSession<'static>,
    _dict: OwnedDict,
    _backing: OwnedBacking,
}

static RUNTIME: Mutex<Option<Runtime>> = Mutex::new(None);
static LAST_RESULT: Mutex<Vec<u8>> = Mutex::new(Vec::new());

fn set_result(s: String) {
    if let Ok(mut guard) = LAST_RESULT.lock() {
        *guard = s.into_bytes();
    }
}

fn read_utf8<'a>(ptr: *const u8, len: usize) -> Option<&'a str> {
    if ptr.is_null() {
        return None;
    }
    // Safety: caller guarantees `ptr..ptr+len` is valid for reading during this call.
    let bytes = unsafe { std::slice::from_raw_parts(ptr, len) };
    std::str::from_utf8(bytes).ok()
}

/// Allocates `len` zero-initialized bytes in WASM linear memory for host-to-guest writes.
#[no_mangle]
pub extern "C" fn ck_alloc(len: usize) -> *mut u8 {
    if len == 0 {
        return std::ptr::null_mut();
    }
    let boxed: Box<[u8]> = vec![0u8; len].into_boxed_slice();
    Box::into_raw(boxed) as *mut u8
}

/// Frees a buffer previously allocated by [`ck_alloc`].
#[no_mangle]
pub extern "C" fn ck_dealloc(ptr: *mut u8, len: usize) {
    if ptr.is_null() || len == 0 {
        return;
    }
    let slice_ptr = std::ptr::slice_from_raw_parts_mut(ptr, len);
    // Safety: `ptr` and `len` originate from `ck_alloc`.
    unsafe {
        drop(Box::from_raw(slice_ptr));
    }
}

/// Initializes (or replaces) the active dictionary and IME session from `.ckdict` bytes.
/// Returns `0` on success, negative error code on failure.
#[no_mangle]
pub extern "C" fn ck_init(dict_ptr: *const u8, dict_len: usize) -> i32 {
    if dict_ptr.is_null() || dict_len == 0 {
        return -1;
    }
    // Safety: caller guarantees `dict_ptr..dict_ptr+dict_len` is valid for reading.
    let bytes = unsafe { std::slice::from_raw_parts(dict_ptr, dict_len) }.to_vec();
    if Dictionary::from_bytes(&bytes).is_err() {
        return -2;
    }

    let raw_slice: *mut [u8] = Box::into_raw(bytes.into_boxed_slice());
    // Safety: `raw_slice` lives inside `OwnedBacking`, dropped last in `Runtime`.
    let static_slice: &'static [u8] = unsafe { &*raw_slice };
    let dict = match Dictionary::from_bytes(static_slice) {
        Ok(d) => d,
        Err(_) => {
            unsafe { drop(Box::from_raw(raw_slice)) };
            return -2;
        }
    };

    let raw_dict: *mut Dictionary<'static> = Box::into_raw(Box::new(dict));
    // Safety: `raw_dict` lives inside `OwnedDict`, dropped after `session`.
    let static_dict: &'static Dictionary<'static> = unsafe { &*raw_dict };
    let mut engine = Engine::new(static_dict, EngineConfig::default());
    engine.precompute_short_cache();
    let session = ImeSession::new(engine);
    let state_json = json::encode_key_action(&KeyAction::UpdateComposition(session.state()));

    let mut guard = match RUNTIME.lock() {
        Ok(g) => g,
        Err(_) => return -3,
    };
    *guard = Some(Runtime {
        session,
        _dict: OwnedDict(raw_dict),
        _backing: OwnedBacking(raw_slice),
    });
    set_result(state_json);
    0
}

#[no_mangle]
pub extern "C" fn ck_handle_key(
    key_ptr: *const u8,
    key_len: usize,
    shift: u32,
    ctrl: u32,
    alt: u32,
    meta: u32,
) -> i32 {
    let Some(key) = read_utf8(key_ptr, key_len) else {
        return -2;
    };
    let mut guard = match RUNTIME.lock() {
        Ok(g) => g,
        Err(_) => return -3,
    };
    let Some(rt) = guard.as_mut() else {
        return -1;
    };
    let action = rt.session.handle_key(KeyEvent {
        key: key.to_string(),
        shift: shift != 0,
        ctrl: ctrl != 0,
        alt: alt != 0,
        meta: meta != 0,
    });
    set_result(json::encode_key_action(&action));
    0
}

#[no_mangle]
pub extern "C" fn ck_select_candidate(page_idx: u32) -> i32 {
    let mut guard = match RUNTIME.lock() {
        Ok(g) => g,
        Err(_) => return -3,
    };
    let Some(rt) = guard.as_mut() else {
        return -1;
    };
    let action = rt.session.select_candidate(page_idx as usize);
    set_result(json::encode_key_action(&action));
    0
}

#[no_mangle]
pub extern "C" fn ck_query(prefix_ptr: *const u8, prefix_len: usize, limit: u32) -> i32 {
    let Some(prefix) = read_utf8(prefix_ptr, prefix_len) else {
        return -2;
    };
    let guard = match RUNTIME.lock() {
        Ok(g) => g,
        Err(_) => return -3,
    };
    let Some(rt) = guard.as_ref() else {
        return -1;
    };
    let mut cands = rt.session.engine().query(prefix);
    if limit > 0 {
        cands.truncate(limit as usize);
    }
    set_result(json::encode_candidates_array(&cands));
    0
}

#[no_mangle]
pub extern "C" fn ck_set_tone_mode(mode: u32) -> i32 {
    let Some(tone_mode) = u8::try_from(mode).ok().and_then(ToneInputMode::from_u8) else {
        return -2;
    };
    let mut guard = match RUNTIME.lock() {
        Ok(g) => g,
        Err(_) => return -3,
    };
    let Some(rt) = guard.as_mut() else {
        return -1;
    };
    rt.session.set_tone_mode(tone_mode);
    let state_json = json::encode_key_action(&KeyAction::UpdateComposition(rt.session.state()));
    set_result(state_json);
    0
}

#[no_mangle]
pub extern "C" fn ck_set_enabled(enabled: u32) -> i32 {
    let mut guard = match RUNTIME.lock() {
        Ok(g) => g,
        Err(_) => return -3,
    };
    let Some(rt) = guard.as_mut() else {
        return -1;
    };
    rt.session.set_enabled(enabled != 0);
    let state_json = json::encode_key_action(&KeyAction::UpdateComposition(rt.session.state()));
    set_result(state_json);
    0
}

#[no_mangle]
pub extern "C" fn ck_set_sources(mask: u32) -> i32 {
    let mut guard = match RUNTIME.lock() {
        Ok(g) => g,
        Err(_) => return -3,
    };
    let Some(rt) = guard.as_mut() else {
        return -1;
    };
    let clamped = (mask as u8) & SOURCE_ALL;
    rt.session.set_sources(clamped);
    let state_json = json::encode_key_action(&KeyAction::UpdateComposition(rt.session.state()));
    set_result(state_json);
    0
}

#[no_mangle]
pub extern "C" fn ck_set_full_width_punct(enabled: u32) -> i32 {
    let mut guard = match RUNTIME.lock() {
        Ok(g) => g,
        Err(_) => return -3,
    };
    let Some(rt) = guard.as_mut() else {
        return -1;
    };
    rt.session.set_full_width_punct(enabled != 0);
    let state_json = json::encode_key_action(&KeyAction::UpdateComposition(rt.session.state()));
    set_result(state_json);
    0
}

#[no_mangle]
pub extern "C" fn ck_get_state() -> i32 {
    let guard = match RUNTIME.lock() {
        Ok(g) => g,
        Err(_) => return -3,
    };
    let Some(rt) = guard.as_ref() else {
        return -1;
    };
    let state_json = json::encode_key_action(&KeyAction::UpdateComposition(rt.session.state()));
    set_result(state_json);
    0
}

#[no_mangle]
pub extern "C" fn ck_reset() -> i32 {
    let mut guard = match RUNTIME.lock() {
        Ok(g) => g,
        Err(_) => return -3,
    };
    let Some(rt) = guard.as_mut() else {
        return -1;
    };
    rt.session.reset();
    let state_json = json::encode_key_action(&KeyAction::UpdateComposition(rt.session.state()));
    set_result(state_json);
    0
}

#[no_mangle]
pub extern "C" fn ck_result_ptr() -> *const u8 {
    match LAST_RESULT.lock() {
        Ok(guard) => guard.as_ptr(),
        Err(_) => std::ptr::null(),
    }
}

#[no_mangle]
pub extern "C" fn ck_result_len() -> usize {
    match LAST_RESULT.lock() {
        Ok(guard) => guard.len(),
        Err(_) => 0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;
    use std::sync::Mutex;

    // Serialize tests touching the global WASM runtime singleton.
    static TEST_LOCK: Mutex<()> = Mutex::new(());

    fn sample_ckdict_bytes() -> Vec<u8> {
        let p = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .unwrap()
            .parent()
            .unwrap()
            .join("data")
            .join("compiled")
            .join("sample.ckdict");
        std::fs::read(p).expect("sample.ckdict should exist")
    }

    fn read_last_json() -> String {
        let ptr = ck_result_ptr();
        let len = ck_result_len();
        let slice = unsafe { std::slice::from_raw_parts(ptr, len) };
        std::str::from_utf8(slice).unwrap().to_string()
    }

    #[test]
    fn test_wasm_abi_lifecycle_and_all_modes() {
        let _lock = TEST_LOCK.lock().unwrap();
        let bytes = sample_ckdict_bytes();
        let buf = ck_alloc(bytes.len());
        assert!(!buf.is_null());
        unsafe {
            std::ptr::copy_nonoverlapping(bytes.as_ptr(), buf, bytes.len());
        }
        assert_eq!(ck_init(buf, bytes.len()), 0);
        ck_dealloc(buf, bytes.len());
        assert!(read_last_json().contains("\"tone_mode\":2"));

        // Direct query
        let q = b"bicycle";
        assert_eq!(ck_query(q.as_ptr(), q.len(), 5), 0);
        assert!(read_last_json().contains("單車"));

        // Key events: AB -> 明
        for k in ["A", "B"] {
            assert_eq!(ck_handle_key(k.as_ptr(), k.len(), 0, 0, 0, 0), 0);
        }
        assert!(read_last_json().contains("明"));
        assert_eq!(ck_select_candidate(0), 0);
        assert_eq!(read_last_json(), "{\"type\":\"commit\",\"text\":\"明\"}");

        // Default mode is Mode 2: qwerty + strict digit select
        for k in ["n", "e", "i"] {
            assert_eq!(ck_handle_key(k.as_ptr(), k.len(), 0, 0, 0, 0), 0);
        }
        assert_eq!(ck_handle_key(b"1".as_ptr(), 1, 0, 0, 0, 0), 0);
        assert_eq!(read_last_json(), "{\"type\":\"commit\",\"text\":\"你\"}");

        // Mode 2 still supports qwerty tones
        for k in ["n", "e", "i", "t"] {
            assert_eq!(ck_handle_key(k.as_ptr(), k.len(), 0, 0, 0, 0), 0);
        }
        assert!(read_last_json().contains("你"));
        assert_eq!(ck_reset(), 0);

        // Mode 1: qwerty + context-aware 1-6
        assert_eq!(ck_set_tone_mode(1), 0);
        for k in ["n", "e", "i", "5"] {
            assert_eq!(ck_handle_key(k.as_ptr(), k.len(), 0, 0, 0, 0), 0);
        }
        assert!(read_last_json().contains("\"raw_input\":\"nei5\""));
        assert!(read_last_json().contains("你"));
        assert_eq!(ck_reset(), 0);

        // Mode 0: disabled qwerty
        assert_eq!(ck_set_tone_mode(0), 0);
        for k in ["n", "e", "i", "5"] {
            assert_eq!(ck_handle_key(k.as_ptr(), k.len(), 0, 0, 0, 0), 0);
        }
        assert!(read_last_json().contains("\"raw_input\":\"nei5\""));
        assert!(read_last_json().contains("你"));
        assert_eq!(ck_reset(), 0);

        // Direct full-width punctuation and toggle
        assert_eq!(ck_handle_key(b",".as_ptr(), 1, 0, 0, 0, 0), 0);
        assert_eq!(read_last_json(), "{\"type\":\"commit\",\"text\":\"，\"}");
        assert_eq!(ck_set_full_width_punct(0), 0);
        assert!(read_last_json().contains("\"full_width_punct\":false"));
        assert_eq!(ck_handle_key(b",".as_ptr(), 1, 0, 0, 0, 0), 0);
        assert_eq!(read_last_json(), "{\"type\":\"pass_through\"}");
    }
}
