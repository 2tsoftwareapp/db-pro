//! Internationalization (`UiLanguage`) integration backed by `rust-i18n`.

use serde::{Deserialize, Serialize};

/// Supported UI languages across `crates/gpui-app/locales/*.yml`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub(crate) enum UiLanguage {
    #[default]
    English,
    Vietnamese,
    Chinese,
    Japanese,
    Korean,
}

impl UiLanguage {
    pub(crate) const ALL: &'static [UiLanguage] = &[
        UiLanguage::English,
        UiLanguage::Vietnamese,
        UiLanguage::Chinese,
        UiLanguage::Japanese,
        UiLanguage::Korean,
    ];

    pub(crate) fn code(self) -> &'static str {
        match self {
            UiLanguage::English => "en",
            UiLanguage::Vietnamese => "vi",
            UiLanguage::Chinese => "zh",
            UiLanguage::Japanese => "ja",
            UiLanguage::Korean => "ko",
        }
    }

    pub(crate) fn label(self) -> &'static str {
        match self {
            UiLanguage::English => "English",
            UiLanguage::Vietnamese => "Tiếng Việt",
            UiLanguage::Chinese => "中文",
            UiLanguage::Japanese => "日本語",
            UiLanguage::Korean => "한국어",
        }
    }

    pub(crate) fn from_code(code: &str) -> Self {
        let normalized = code.trim().to_ascii_lowercase();
        match normalized.as_str() {
            "vi" | "vi-vn" | "vietnamese" => UiLanguage::Vietnamese,
            "zh" | "zh-cn" | "zh-hans" | "chinese" => UiLanguage::Chinese,
            "ja" | "ja-jp" | "japanese" => UiLanguage::Japanese,
            "ko" | "ko-kr" | "korean" => UiLanguage::Korean,
            _ => UiLanguage::English,
        }
    }

    /// Applies the active global locale in `rust-i18n`.
    pub(crate) fn apply(self) {
        rust_i18n::set_locale(self.code());
    }
}

pub(crate) fn tr(key: &str) -> String {
    rust_i18n::t!(key).to_string()
}

pub(crate) fn apply_language_code(code: &str) -> UiLanguage {
    let language = UiLanguage::from_code(code);
    language.apply();
    language
}

#[cfg(test)]
#[path = "tests/i18n_tests.rs"]
mod tests;
