//! Runs ssh for termshare on Windows and writes what ssh reports to a file.
//!
//! `termshare-ssh <log> <ssh> [args...]`
//!
//! The ssh that comes with Windows opens its own log (`-E`) so that nobody else can read
//! it while it runs. So ssh reports on its error output instead, and this program keeps
//! that in a file termshare can follow. The messages meant for the user go to the terminal
//! from here, so that the console knows about them. The terminal stays with ssh: it asks there.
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
    let all = std::env::args().any(|a| a.starts_with("-v"));
    std::thread::spawn(move || {
        let mut buf = [0u8; 4096];
        let mut screen = messages::Screen::new(all);
        while let Ok(n @ 1..) = errors.read(&mut buf) {
            let text = screen.take(&buf[..n]);
            if !text.is_empty() {
                let start = if at_line_start() { "" } else { "\r\n" };
                eprint!("{start}{text}");
            }
            // After the screen: termshare must not answer a question above a message.
            let _ = log.write_all(&buf[..n]);
        }
        let _ = done.send(());
    });
    let code = child.wait().ok().and_then(|s| s.code()).unwrap_or(255);
    // A program ssh started may keep the pipe open after ssh is gone.
    let _ = copied.recv_timeout(Duration::from_millis(500));
    std::process::exit(code);
}

#[cfg(windows)]
fn at_line_start() -> bool {
    use windows_sys::Win32::System::Console::{CONSOLE_SCREEN_BUFFER_INFO, GetConsoleScreenBufferInfo, GetStdHandle, STD_ERROR_HANDLE};
    // SAFETY: the handle is our own, and the structure is filled in by the call.
    unsafe {
        let mut info: CONSOLE_SCREEN_BUFFER_INFO = std::mem::zeroed();
        GetConsoleScreenBufferInfo(GetStdHandle(STD_ERROR_HANDLE), &mut info) == 0 || info.dwCursorPosition.X == 0
    }
}

/// Which of ssh's lines the user is meant to see. The same as termshare's reading of the log.
#[cfg(any(windows, test))]
mod messages {
    pub struct Screen {
        /// The user asked for -v.
        all: bool,
        partial: Vec<u8>,
        /// The server said goodbye: what follows may be its own text.
        over: bool,
    }

    impl Screen {
        pub fn new(all: bool) -> Screen {
            Screen { all, partial: vec![], over: false }
        }

        /// Take what ssh wrote and give back the text for the terminal.
        pub fn take(&mut self, data: &[u8]) -> String {
            self.partial.extend_from_slice(data);
            let Some(end) = self.partial.iter().rposition(|b| *b == b'\n') else { return String::new() };
            let whole: Vec<u8> = self.partial.drain(..=end).collect();
            let mut out = String::new();
            for line in String::from_utf8_lossy(&whole).lines() {
                let line = line.trim_end();
                let hidden = ["debug", "Transferred: ", "Bytes per second: ", "Pseudo-terminal ", "Authenticated to "].iter().any(|x| line.starts_with(x));
                if self.all || !hidden && !self.over {
                    // A server's text must not move the cursor or change the terminal.
                    out.extend(line.chars().filter(|c| !c.is_control() || *c == '\t'));
                    out.push_str("\r\n");
                }
                self.over |= line.starts_with("Received disconnect from ");
            }
            out
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn only_what_is_meant_for_the_user_is_shown() {
            let mut s = Screen::new(false);
            assert_eq!(s.take(b"debug1: x\r\nWarning: Permanently"), "");
            assert_eq!(s.take(b" added\r\nAuthenticated to web.\r\n\x1b[2Jbanner\r\n"), "Warning: Permanently added\r\n[2Jbanner\r\n");
            assert_eq!(s.take(b"Received disconnect from 1.2.3.4\r\nlater\r\n"), "Received disconnect from 1.2.3.4\r\n");
        }
    }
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
