use std::sync::OnceLock;

/// True if the system language is German. The popup's Slint strings use the
/// bundled translations in `lang/`, which Slint selects from the same locale.
pub fn german() -> bool {
    static GERMAN: OnceLock<bool> = OnceLock::new();
    *GERMAN.get_or_init(|| sys_locale::get_locale().is_some_and(|l| l.starts_with("de")))
}

/// Picks the English or German text.
pub fn tr(en: &'static str, de: &'static str) -> &'static str {
    if german() { de } else { en }
}
