//! Native C-ABI FFI boundary for macOS (`IMKInputController`) and iOS (`UIInputViewController`).

use std::ffi::CString;
use std::os::raw::c_char;

use chinglish_core::{
    json, Dictionary, Engine, EngineConfig, ImeSession, KeyEvent, ShortPrefixCache, ToneInputMode,
    SOURCE_ALL,
};

struct OwnedBytes(*mut [u8]);
impl Drop for OwnedBytes {
    fn drop(&mut self) {
        if !self.0.is_null() {
            // Safety: allocated via Box::into_raw in ck_engine_from_owned_bytes.
            unsafe {
                drop(Box::from_raw(self.0));
            }
        }
    }
}

/// Opaque engine handle wrapping a zero-copy [`Dictionary`], precomputed 1-2 char cache, and optional owned bytes.
pub struct CkEngine {
    // Field order matters: `dict` borrows `_owned` (if Some) and drops first.
    dict: Dictionary<'static>,
    short_cache: ShortPrefixCache,
    _owned: Option<OwnedBytes>,
}

/// Opaque stateful IME session handle borrowing a [`CkEngine`].
pub struct CkSession {
    session: ImeSession<'static>,
}

fn to_c_string(s: String) -> *mut c_char {
    match CString::new(s) {
        Ok(cs) => cs.into_raw(),
        Err(_) => std::ptr::null_mut(),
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

/// Creates a [`CkEngine`] borrowing caller-owned bytes (e.g., mmap / `Data.mappedIfSafe`).
///
/// # Safety
/// `ptr[0..len]` must remain valid and immutable until after [`ck_engine_free`] is called.
#[no_mangle]
pub unsafe extern "C" fn ck_engine_from_borrowed_bytes(ptr: *const u8, len: usize) -> *mut CkEngine {
    if ptr.is_null() || len == 0 {
        return std::ptr::null_mut();
    }
    let slice: &'static [u8] = unsafe { std::slice::from_raw_parts(ptr, len) };
    let Ok(dict) = Dictionary::from_bytes(slice) else {
        return std::ptr::null_mut();
    };
    let short_cache = {
        let mut e = Engine::new(&dict, EngineConfig::default());
        e.precompute_short_cache()
    };
    Box::into_raw(Box::new(CkEngine {
        dict,
        short_cache,
        _owned: None,
    }))
}

/// Creates a [`CkEngine`] by copying and owning the `.ckdict` byte buffer.
///
/// # Safety
/// `ptr[0..len]` must be valid for reading during this call.
#[no_mangle]
pub unsafe extern "C" fn ck_engine_from_owned_bytes(ptr: *const u8, len: usize) -> *mut CkEngine {
    if ptr.is_null() || len == 0 {
        return std::ptr::null_mut();
    }
    let bytes = unsafe { std::slice::from_raw_parts(ptr, len) }.to_vec();
    if Dictionary::from_bytes(&bytes).is_err() {
        return std::ptr::null_mut();
    }
    let raw_slice: *mut [u8] = Box::into_raw(bytes.into_boxed_slice());
    let slice: &'static [u8] = unsafe { &*raw_slice };
    let Ok(dict) = Dictionary::from_bytes(slice) else {
        unsafe { drop(Box::from_raw(raw_slice)) };
        return std::ptr::null_mut();
    };
    let short_cache = {
        let mut e = Engine::new(&dict, EngineConfig::default());
        e.precompute_short_cache()
    };
    Box::into_raw(Box::new(CkEngine {
        dict,
        short_cache,
        _owned: Some(OwnedBytes(raw_slice)),
    }))
}

/// Frees a [`CkEngine`]. All [`CkSession`] instances created from it must be freed first.
///
/// # Safety
/// `engine` must be null or a pointer returned by `ck_engine_from_*`.
#[no_mangle]
pub unsafe extern "C" fn ck_engine_free(engine: *mut CkEngine) {
    if !engine.is_null() {
        unsafe {
            drop(Box::from_raw(engine));
        }
    }
}

/// Performs a stateless prefix lookup and returns a newly allocated JSON array string.
///
/// # Safety
/// `engine` must be valid; `prefix_ptr[0..prefix_len]` must be valid UTF-8 bytes.
#[no_mangle]
pub unsafe extern "C" fn ck_engine_query_json(
    engine: *const CkEngine,
    prefix_ptr: *const u8,
    prefix_len: usize,
    limit: u32,
) -> *mut c_char {
    if engine.is_null() {
        return std::ptr::null_mut();
    }
    let Some(prefix) = read_utf8(prefix_ptr, prefix_len) else {
        return std::ptr::null_mut();
    };
    let eng_ref = unsafe { &*engine };
    let mut lookup = Engine::new(&eng_ref.dict, EngineConfig::default());
    lookup.set_short_cache(eng_ref.short_cache.clone());
    let mut cands = lookup.query(prefix);
    if limit > 0 {
        cands.truncate(limit as usize);
    }
    to_c_string(json::encode_candidates_array(&cands))
}

/// Creates a [`CkSession`] borrowing `engine`.
///
/// # Safety
/// `engine` must outlive the returned [`CkSession`].
#[no_mangle]
pub unsafe extern "C" fn ck_session_new(engine: *const CkEngine) -> *mut CkSession {
    if engine.is_null() {
        return std::ptr::null_mut();
    }
    let eng_ref: &'static CkEngine = unsafe { &*engine };
    let mut engine_instance = Engine::new(&eng_ref.dict, EngineConfig::default());
    engine_instance.set_short_cache(eng_ref.short_cache.clone());
    let session = ImeSession::new(engine_instance);
    Box::into_raw(Box::new(CkSession { session }))
}

/// Frees a [`CkSession`].
///
/// # Safety
/// `session` must be null or a pointer returned by [`ck_session_new`].
#[no_mangle]
pub unsafe extern "C" fn ck_session_free(session: *mut CkSession) {
    if !session.is_null() {
        unsafe {
            drop(Box::from_raw(session));
        }
    }
}

/// Processes a key event and returns a JSON `KeyAction` string.
///
/// # Safety
/// `session` must be valid; `key_ptr[0..key_len]` must be valid UTF-8 bytes.
#[no_mangle]
pub unsafe extern "C" fn ck_session_handle_key_json(
    session: *mut CkSession,
    key_ptr: *const u8,
    key_len: usize,
    shift: bool,
    ctrl: bool,
    alt: bool,
    meta: bool,
) -> *mut c_char {
    if session.is_null() {
        return std::ptr::null_mut();
    }
    let Some(key) = read_utf8(key_ptr, key_len) else {
        return std::ptr::null_mut();
    };
    let s = unsafe { &mut *session };
    let action = s.session.handle_key(KeyEvent {
        key: key.to_string(),
        shift,
        ctrl,
        alt,
        meta,
    });
    to_c_string(json::encode_key_action(&action))
}

/// Selects a candidate on the current page and returns a JSON `KeyAction` string.
///
/// # Safety
/// `session` must be valid.
#[no_mangle]
pub unsafe extern "C" fn ck_session_select_candidate_json(
    session: *mut CkSession,
    page_idx: usize,
) -> *mut c_char {
    if session.is_null() {
        return std::ptr::null_mut();
    }
    let s = unsafe { &mut *session };
    let action = s.session.select_candidate(page_idx);
    to_c_string(json::encode_key_action(&action))
}

/// Returns the current `CompositionState` serialized as JSON.
///
/// # Safety
/// `session` must be valid.
#[no_mangle]
pub unsafe extern "C" fn ck_session_state_json(session: *const CkSession) -> *mut c_char {
    if session.is_null() {
        return std::ptr::null_mut();
    }
    let s = unsafe { &*session };
    let mut out = String::new();
    json::encode_state(&mut out, &s.session.state());
    to_c_string(out)
}

#[no_mangle]
pub unsafe extern "C" fn ck_session_set_tone_mode(session: *mut CkSession, mode: u8) -> bool {
    if session.is_null() {
        return false;
    }
    let Some(tm) = ToneInputMode::from_u8(mode) else {
        return false;
    };
    unsafe { &mut *session }.session.set_tone_mode(tm);
    true
}

#[no_mangle]
pub unsafe extern "C" fn ck_session_set_enabled(session: *mut CkSession, enabled: bool) {
    if !session.is_null() {
        unsafe { &mut *session }.session.set_enabled(enabled);
    }
}

#[no_mangle]
pub unsafe extern "C" fn ck_session_set_sources(session: *mut CkSession, mask: u8) {
    if !session.is_null() {
        unsafe { &mut *session }
            .session
            .set_sources(mask & SOURCE_ALL);
    }
}

#[no_mangle]
pub unsafe extern "C" fn ck_session_set_full_width_punct(session: *mut CkSession, enabled: bool) {
    if !session.is_null() {
        unsafe { &mut *session }
            .session
            .set_full_width_punct(enabled);
    }
}

#[no_mangle]
pub unsafe extern "C" fn ck_session_reset(session: *mut CkSession) {
    if !session.is_null() {
        unsafe { &mut *session }.session.reset();
    }
}

/// Frees a C string previously returned by `ck_*_json`.
///
/// # Safety
/// `s` must be null or a pointer returned by one of `chinglish-ffi`'s JSON functions.
#[no_mangle]
pub unsafe extern "C" fn ck_string_free(s: *mut c_char) {
    if !s.is_null() {
        unsafe {
            drop(CString::from_raw(s));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::ffi::CStr;
    use std::path::PathBuf;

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

    #[test]
    fn test_ffi_borrowed_mmap_and_session() {
        let bytes = sample_ckdict_bytes();
        unsafe {
            let engine = ck_engine_from_borrowed_bytes(bytes.as_ptr(), bytes.len());
            assert!(!engine.is_null());

            let q = b"bicycle";
            let json_ptr = ck_engine_query_json(engine, q.as_ptr(), q.len(), 5);
            assert!(!json_ptr.is_null());
            let json_str = CStr::from_ptr(json_ptr).to_str().unwrap().to_string();
            ck_string_free(json_ptr);
            assert!(json_str.contains("單車"));

            let session = ck_session_new(engine);
            assert!(!session.is_null());

            for k in [b"n", b"e", b"i", b"t"] {
                let act_ptr =
                    ck_session_handle_key_json(session, k.as_ptr(), k.len(), false, false, false, false);
                let act_str = CStr::from_ptr(act_ptr).to_str().unwrap().to_string();
                ck_string_free(act_ptr);
                if k == b"t" {
                    assert!(act_str.contains("你"));
                }
            }

            let commit_ptr = ck_session_select_candidate_json(session, 0);
            let commit_str = CStr::from_ptr(commit_ptr).to_str().unwrap().to_string();
            ck_string_free(commit_ptr);
            assert_eq!(commit_str, "{\"type\":\"commit\",\"text\":\"你\"}");

            ck_session_free(session);
            ck_engine_free(engine);
        }
    }

    #[test]
    fn test_ffi_owned_bytes() {
        let bytes = sample_ckdict_bytes();
        unsafe {
            let engine = ck_engine_from_owned_bytes(bytes.as_ptr(), bytes.len());
            drop(bytes); // Drop original buffer to prove ownership.
            assert!(!engine.is_null());
            let q = b"AB";
            let json_ptr = ck_engine_query_json(engine, q.as_ptr(), q.len(), 5);
            let json_str = CStr::from_ptr(json_ptr).to_str().unwrap().to_string();
            ck_string_free(json_ptr);
            assert!(json_str.contains("明"));
            ck_engine_free(engine);
        }
    }
}
