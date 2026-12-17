//! Core types for ChinglishKeyboard.

/// Bitmask for English -> Chinese source.
pub const SOURCE_ENGLISH: u8 = 1 << 0;
/// Bitmask for Cangjie -> Chinese source.
pub const SOURCE_CANGJIE: u8 = 1 << 1;
/// Bitmask for Cantonese Jyutping -> Chinese source.
pub const SOURCE_CANTONESE: u8 = 1 << 2;
/// Bitmask enabling all three input sources simultaneously.
pub const SOURCE_ALL: u8 = SOURCE_ENGLISH | SOURCE_CANGJIE | SOURCE_CANTONESE;

/// Identifies one of the three dictionary indices.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum SourceKind {
    English = 0,
    Cangjie = 1,
    Cantonese = 2,
}

impl SourceKind {
    pub const ALL: [SourceKind; 3] = [
        SourceKind::English,
        SourceKind::Cangjie,
        SourceKind::Cantonese,
    ];

    /// Bitmask corresponding to this source.
    #[inline]
    pub const fn bit(self) -> u8 {
        1 << (self as u8)
    }

    /// Short display tag for UI badges.
    #[inline]
    pub const fn tag(self) -> &'static str {
        match self {
            SourceKind::English => "EN",
            SourceKind::Cangjie => "倉",
            SourceKind::Cantonese => "粵",
        }
    }
}

/// Controls how Cantonese tones (1-6) and candidate selection digits (1-9) interact.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum ToneInputMode {
    /// Disable `qwerty` tone mapping; `1`-`6` are context-aware (tone if matching Cantonese, else select).
    Disabled = 0,
    /// Enable `qwerty` -> `1`-`6` AND keep `1`-`6` context-aware (DEFAULT).
    QwertyAndContextDigits = 1,
    /// Enable `qwerty` -> `1`-`6` and leave numbers `1`-`9` strictly for candidate selection.
    QwertyStrictDigitSelect = 2,
}

impl ToneInputMode {
    pub fn from_u8(v: u8) -> Option<Self> {
        match v {
            0 => Some(Self::Disabled),
            1 => Some(Self::QwertyAndContextDigits),
            2 => Some(Self::QwertyStrictDigitSelect),
            _ => None,
        }
    }
}

impl Default for ToneInputMode {
    fn default() -> Self {
        Self::QwertyStrictDigitSelect
    }
}

/// Configuration for the lookup engine and IME session.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EngineConfig {
    pub enabled_sources: u8,
    pub source_weights: [u32; 3],
    pub tone_mode: ToneInputMode,
    pub full_width_punct: bool,
    pub page_size: usize,
    pub max_candidates: usize,
}

impl Default for EngineConfig {
    fn default() -> Self {
        Self {
            enabled_sources: SOURCE_ALL,
            source_weights: [100, 100, 100],
            tone_mode: ToneInputMode::QwertyStrictDigitSelect,
            full_width_punct: true,
            page_size: 9,
            max_candidates: 45,
        }
    }
}

/// A single ranked candidate returned by the engine.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Candidate {
    pub output_id: u32,
    pub text: String,
    pub sources: u8,
    pub matched_key: String,
    pub hint: String,
    pub score: u64,
    pub exact: bool,
}

/// Platform-agnostic keyboard event passed to [`crate::ImeSession::handle_key`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeyEvent {
    pub key: String,
    pub shift: bool,
    pub ctrl: bool,
    pub alt: bool,
    pub meta: bool,
}

impl KeyEvent {
    pub fn simple(key: impl Into<String>) -> Self {
        Self {
            key: key.into(),
            shift: false,
            ctrl: false,
            alt: false,
            meta: false,
        }
    }

    pub fn with_shift(key: impl Into<String>) -> Self {
        Self {
            key: key.into(),
            shift: true,
            ctrl: false,
            alt: false,
            meta: false,
        }
    }
}

/// Current state of an active IME session.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CompositionState {
    pub raw_input: String,
    pub page: usize,
    pub total_pages: usize,
    pub highlighted: usize,
    pub candidates: Vec<Candidate>,
    pub enabled: bool,
    pub tone_mode: ToneInputMode,
    pub enabled_sources: u8,
    pub full_width_punct: bool,
}

/// Result of handling a single key event.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum KeyAction {
    /// Let the host input element process the key normally.
    PassThrough,
    /// Update the composition/candidate popup with the new state.
    UpdateComposition(CompositionState),
    /// Commit the specified string into the host input element and clear composition.
    Commit(String),
    /// Commit `text` and immediately begin/update composition with `state`
    /// (e.g. typing a new letter after Space opened a candidate popup).
    CommitAndUpdate {
        text: String,
        state: CompositionState,
    },
}
