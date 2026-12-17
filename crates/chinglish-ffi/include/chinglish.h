#ifndef CHINGLISH_FFI_H
#define CHINGLISH_FFI_H

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

typedef struct CkEngine CkEngine;
typedef struct CkSession CkSession;

/* Tone input modes matching chinglish_core::ToneInputMode */
#define CK_TONE_DISABLED 0
#define CK_TONE_QWERTY_AND_CONTEXT_DIGITS 1
#define CK_TONE_QWERTY_STRICT_DIGIT_SELECT 2

/* Source bitmask constants */
#define CK_SOURCE_ENGLISH 1
#define CK_SOURCE_CANGJIE 2
#define CK_SOURCE_CANTONESE 4
#define CK_SOURCE_ALL 7

/**
 * Creates an engine borrowing an immutable `.ckdict` byte buffer (e.g. mmap / Swift Data.mappedIfSafe).
 * SAFETY: The caller MUST keep `ptr[0..len]` valid and immutable for the lifetime of `CkEngine*`
 * and all `CkSession*` created from it. Returns NULL on invalid input.
 */
CkEngine *ck_engine_from_borrowed_bytes(const uint8_t *ptr, size_t len);

/**
 * Creates an engine that copies and owns the `.ckdict` byte buffer.
 * Returns NULL on invalid input.
 */
CkEngine *ck_engine_from_owned_bytes(const uint8_t *ptr, size_t len);

/**
 * Frees a `CkEngine*`. All `CkSession*` derived from it MUST be freed first.
 */
void ck_engine_free(CkEngine *engine);

/**
 * Performs a stateless prefix lookup and returns a newly allocated JSON string.
 * Free the returned string with `ck_string_free`.
 */
char *ck_engine_query_json(const CkEngine *engine, const uint8_t *prefix_ptr, size_t prefix_len, uint32_t limit);

/**
 * Creates a new IME session borrowing `engine`.
 * Caller MUST free the session before freeing `engine`.
 */
CkSession *ck_session_new(const CkEngine *engine);

/**
 * Frees a `CkSession*`.
 */
void ck_session_free(CkSession *session);

/**
 * Processes a key event and returns a newly allocated JSON KeyAction string.
 * Free the returned string with `ck_string_free`.
 */
char *ck_session_handle_key_json(
    CkSession *session,
    const uint8_t *key_ptr,
    size_t key_len,
    bool shift,
    bool ctrl,
    bool alt,
    bool meta
);

/**
 * Selects a candidate on the current page (0-indexed) and returns a JSON KeyAction string.
 * Free the returned string with `ck_string_free`.
 */
char *ck_session_select_candidate_json(CkSession *session, size_t page_idx);

/**
 * Returns the current CompositionState as a JSON string. Free with `ck_string_free`.
 */
char *ck_session_state_json(const CkSession *session);

bool ck_session_set_tone_mode(CkSession *session, uint8_t mode);
void ck_session_set_enabled(CkSession *session, bool enabled);
void ck_session_set_sources(CkSession *session, uint8_t mask);
void ck_session_set_full_width_punct(CkSession *session, bool enabled);
void ck_session_reset(CkSession *session);

/**
 * Frees any string returned by `ck_*_json` functions.
 */
void ck_string_free(char *s);

#ifdef __cplusplus
}
#endif

#endif /* CHINGLISH_FFI_H */
