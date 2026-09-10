use std::sync::atomic::{AtomicU8, Ordering};

static LANG: AtomicU8 = AtomicU8::new(0); // 0=es, 1=en

#[tauri::command]
pub fn set_lang(lang: String) {
    LANG.store(if lang == "en" { 1 } else { 0 }, Ordering::Relaxed);
}

pub(crate) fn is_en() -> bool {
    LANG.load(Ordering::Relaxed) == 1
}

pub fn tr<'a>(es: &'a str, en: &'a str) -> &'a str {
    if is_en() { en } else { es }
}

pub fn tr_owned(es: &str, en: &str) -> String {
    if is_en() { en.to_string() } else { es.to_string() }
}
