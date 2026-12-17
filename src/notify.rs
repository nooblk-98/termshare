//! Desktop toast when an AI approval is waiting and the window isn't focused.

#[cfg(windows)]
pub fn approval_needed(agent: &str, what: &str) {
    let body: String = what.lines().last().unwrap_or(what).chars().take(120).collect();
    let title = format!("{agent} is waiting for approval");
    std::thread::spawn(move || {
        let _ = tauri_winrt_notification::Toast::new(tauri_winrt_notification::Toast::POWERSHELL_APP_ID)
            .title(&title)
            .text1(&body)
            .text2("Open termshare to allow or deny")
            .show();
    });
}

#[cfg(not(windows))]
pub fn approval_needed(_agent: &str, _what: &str) {}
