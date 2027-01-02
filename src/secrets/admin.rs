//! "Use a Windows administrator": termshare starts itself elevated, which makes Windows ask,
//! and that copy does nothing but report back that it was elevated.

use super::vault::random;

/// The only thing the elevated copy is told, followed by a number used once.
const ARGUMENT: &str = "--prove-admin";

// Only Windows has an administrator prompt; elsewhere only the tests use these.
#[cfg_attr(not(windows), allow(dead_code))]
pub trait Elevator {
    /// Start the elevated copy with `nonce` and return its exit code. Errors are words for the user.
    fn run(&self, nonce: u32) -> Result<u32, String>;
}

/// The exit code with which the copy says "I ran elevated".
pub fn answer(nonce: u32) -> u32 {
    nonce ^ 0x5453_4841
}

#[cfg_attr(not(windows), allow(dead_code))]
pub fn prove(elevator: &dyn Elevator) -> Result<(), String> {
    // With the top bit set, the answer can never be the exit code of a plain success or failure.
    let nonce = u32::from_le_bytes(random().map_err(|e| e.to_string())?) | 1 << 31;
    if elevator.run(nonce)? == answer(nonce) { Ok(()) } else { Err("Windows did not confirm an administrator".into()) }
}

/// For `main`, before anything else: when this is the elevated copy, the code to exit with.
pub fn elevated_copy(args: &[String]) -> Option<u32> {
    if args.get(1).map(String::as_str) != Some(ARGUMENT) {
        return None;
    }
    let nonce = args.get(2).filter(|_| args.len() == 3).and_then(|n| n.parse().ok());
    Some(match nonce {
        Some(nonce) if is_elevated() => answer(nonce),
        _ => 1,
    })
}

#[cfg(not(windows))]
fn is_elevated() -> bool {
    false
}

#[cfg(windows)]
fn is_elevated() -> bool {
    use windows::Win32::Foundation::{CloseHandle, HANDLE};
    use windows::Win32::Security::{GetTokenInformation, TOKEN_ELEVATION, TOKEN_QUERY, TokenElevation};
    use windows::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};
    let (mut token, mut info, mut size) = (HANDLE::default(), TOKEN_ELEVATION::default(), 0);
    let length = size_of::<TOKEN_ELEVATION>() as u32;
    // SAFETY: `info` has the size that is passed, and the token is closed once.
    unsafe {
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token).is_err() {
            return false;
        }
        let read = GetTokenInformation(token, TokenElevation, Some((&raw mut info).cast()), length, &mut size);
        let _ = CloseHandle(token);
        read.is_ok() && info.TokenIsElevated != 0
    }
}

/// The real thing: Windows shows its administrator prompt.
#[cfg(windows)]
pub struct Uac;

#[cfg(windows)]
impl Elevator for Uac {
    fn run(&self, nonce: u32) -> Result<u32, String> {
        // A thread of its own, set up the way the shell wants it.
        std::thread::spawn(move || run_as_administrator(nonce)).join().map_err(|_| "Windows did not confirm an administrator")?
    }
}

#[cfg(windows)]
fn run_as_administrator(nonce: u32) -> Result<u32, String> {
    use std::os::windows::ffi::OsStrExt;
    use windows::Win32::Foundation::{CloseHandle, WAIT_OBJECT_0};
    use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx, CoUninitialize};
    use windows::Win32::System::Threading::{GetExitCodeProcess, INFINITE, WaitForSingleObject};
    use windows::Win32::UI::Shell::{SEE_MASK_NOASYNC, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW, ShellExecuteExW};
    use windows::Win32::UI::WindowsAndMessaging::SW_HIDE;
    use windows::core::{PCWSTR, w};

    const NO: &str = "Windows did not confirm an administrator";
    let exe: Vec<u16> = std::env::current_exe().map_err(|_| NO)?.as_os_str().encode_wide().chain([0]).collect();
    let arguments: Vec<u16> = format!("{ARGUMENT} {nonce}").encode_utf16().chain([0]).collect();
    let mut start = SHELLEXECUTEINFOW {
        cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC,
        lpVerb: w!("runas"),
        lpFile: PCWSTR(exe.as_ptr()),
        lpParameters: PCWSTR(arguments.as_ptr()),
        nShow: SW_HIDE.0,
        ..Default::default()
    };
    // SAFETY: the strings end with a zero and outlive the call. The process handle is ours
    // to wait on and to close.
    unsafe {
        let com = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let mut code = 0;
        let done = ShellExecuteExW(&mut start).is_ok() && !start.hProcess.is_invalid() && {
            let ended = WaitForSingleObject(start.hProcess, INFINITE) == WAIT_OBJECT_0 && GetExitCodeProcess(start.hProcess, &mut code).is_ok();
            let _ = CloseHandle(start.hProcess);
            ended
        };
        if com.is_ok() {
            CoUninitialize();
        }
        if done { Ok(code) } else { Err(NO.into()) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_elevated_copy_does_nothing_without_a_plain_number() {
        let args = |list: &[&str]| list.iter().map(|a| a.to_string()).collect::<Vec<_>>();
        assert_eq!(elevated_copy(&args(&["termshare"])), None);
        assert_eq!(elevated_copy(&args(&["termshare", "--no-approval"])), None);
        for bad in [&["x", ARGUMENT][..], &["x", ARGUMENT, "C:\\a.exe"], &["x", ARGUMENT, "5", "more"], &["x", ARGUMENT, "-1"]] {
            assert_eq!(elevated_copy(&args(bad)), Some(1), "{bad:?}");
        }
        // The tests do not run elevated, unless someone runs them that way.
        let code = elevated_copy(&args(&["x", ARGUMENT, "2147483649"])).unwrap();
        assert_eq!(code, if is_elevated() { answer(2147483649) } else { 1 });
    }
}
