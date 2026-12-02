//! Initialize the macOS locale before starting UI or PTY worker threads.
use objc2::rc::autoreleasepool;
use objc2_foundation::NSLocale;

fn system_lang() -> Option<String> {
    autoreleasepool(|_| {
        let locale = NSLocale::currentLocale();
        let region = locale.regionCode()?;
        let lang = format!("{}_{}.UTF-8", locale.languageCode(), region);
        (!lang.contains('\0')).then_some(lang)
    })
}

/// Called only at the start of main, before other threads can read the environment.
pub fn init() {
    if std::env::var_os("LANG").is_none_or(|value| value.is_empty()) {
        let lang = system_lang().unwrap_or_else(|| "en_US.UTF-8".into());
        // Environment mutation happens before GPUI or PTY worker threads start.
        unsafe { std::env::set_var("LANG", lang) };
    }

    // The empty string selects the environment's locale.
    // A valid explicit locale (including C) is left untouched.
    if !unsafe { libc::setlocale(libc::LC_ALL, c"".as_ptr()) }.is_null() {
        return;
    }

    // Keep the fallback in the environment as well, so new PTYs inherit it.
    if !unsafe { libc::setlocale(libc::LC_ALL, c"en_US.UTF-8".as_ptr()) }.is_null() {
        unsafe { std::env::set_var("LANG", "en_US.UTF-8") };
    } else {
        eprintln!("Oltty: failed to initialize locale, including the en_US.UTF-8 fallback");
    }
}
