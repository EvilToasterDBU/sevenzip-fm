fn is_ru(locale: &str) -> bool {
    locale
        .split(['_', '-', '.', '@'])
        .next()
        .is_some_and(|s| s.eq_ignore_ascii_case("ru"))
}

pub fn russian() -> bool {
    static RU: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *RU.get_or_init(|| {
        gtk::glib::language_names()
            .first()
            .is_some_and(|lang| is_ru(lang))
    })
}

macro_rules! tr {
    ($ru:literal,$en:literal) => {
        if crate::locale::russian() { $ru } else { $en }
    };
}
macro_rules! localized {
    ($ru:literal,$en:literal $(,$arg:expr)* $(,)?) => {if crate::locale::russian(){format!($ru,$($arg),*)}else{format!($en,$($arg),*)}};
}
#[test]
fn language_selection() {
    for s in ["ru", "ru_RU.UTF-8", "ru-KZ", "RU_RU"] {
        assert!(is_ru(s))
    }
    for s in ["en_US", "uk_UA", "C", "de_DE", ""] {
        assert!(!is_ru(s))
    }
}
