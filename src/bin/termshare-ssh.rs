//! Runs ssh for termshare on Windows and writes what ssh reports to a file.
//!
//! `termshare-ssh <log> <ssh> [args...]`
//!
//! The ssh that comes with Windows opens its own log (`-E`) so that nobody else can read
//! it while it runs. So ssh reports on its error output instead, and this program keeps
//! that in a file termshare can follow. The terminal stays with ssh: it asks there.
//! This must be a console program, or ssh gets no terminal.

#[cfg(windows)]
fn main() {
    use std::io::{Read, Write};
    use std::os::windows::io::AsRawHandle;
    use std::process::{Command, Stdio};
    use std::sync::mpsc;
    use std::time::Duration;
    use windows_sys::Win32::System::Console::{CTRL_BREAK_EVENT, CTRL_C_EVENT, SetConsoleCtrlHandler};
    use windows_sys::Win32::System::JobObjects::{
        AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
        JobObjectExtendedLimitInformation, SetInformationJobObject,
    };

    /// Ctrl+C is meant for ssh. Handling it, unlike ignoring it, is not passed on to ssh.
    unsafe extern "system" fn leave_to_ssh(event: u32) -> i32 {
        (event == CTRL_C_EVENT || event == CTRL_BREAK_EVENT) as i32
    }

    let mut args = std::env::args_os().skip(1);
    let (Some(log), Some(ssh)) = (args.next(), args.next()) else { std::process::exit(2) };
    let Ok(mut log) = std::fs::File::create(log) else { std::process::exit(255) };
    unsafe { SetConsoleCtrlHandler(Some(leave_to_ssh), 1) };

    let mut child = match Command::new(find(ssh)).args(args).stderr(Stdio::piped()).spawn() {
        Ok(c) => c,
        Err(e) => {
            let _ = writeln!(log, "ssh: could not start: {e}\r");
            std::process::exit(255);
        }
    };
    // termshare only knows this program. When it is ended, ssh must end with it.
    unsafe {
        let job = CreateJobObjectW(std::ptr::null(), std::ptr::null());
        let mut info: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = std::mem::zeroed();
        info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        SetInformationJobObject(job, JobObjectExtendedLimitInformation, (&raw const info).cast(), size_of_val(&info) as u32);
        AssignProcessToJobObject(job, child.as_raw_handle());
    }

    let mut errors = child.stderr.take().expect("piped above");
    let (done, copied) = mpsc::channel();
    std::thread::spawn(move || {
        let mut buf = [0u8; 4096];
        while let Ok(n @ 1..) = errors.read(&mut buf) {
            let _ = log.write_all(&buf[..n]);
        }
        let _ = done.send(());
    });
    let code = child.wait().ok().and_then(|s| s.code()).unwrap_or(255);
    // A program ssh started may keep the pipe open after ssh is gone.
    let _ = copied.recv_timeout(Duration::from_millis(500));
    std::process::exit(code);
}

/// Look a bare name up on PATH, as the terminal does. Rust would look in Windows' folders first.
#[cfg(windows)]
fn find(name: std::ffi::OsString) -> std::path::PathBuf {
    let plain = std::path::PathBuf::from(name);
    if plain.components().count() > 1 {
        return plain;
    }
    let path = std::env::var_os("PATH").unwrap_or_default();
    std::env::split_paths(&path).map(|dir| dir.join(&plain).with_extension("exe")).find(|f| f.is_file()).unwrap_or(plain)
}

/// Elsewhere ssh's log can be read while it runs, so nothing calls this.
#[cfg(not(windows))]
fn main() {
    std::process::exit(2);
}
