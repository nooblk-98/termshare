# termshare

Native desktop terminal (Rust + egui) where a human and AI agents share the same
SSH/shell sessions, like tmux. The app hosts an MCP server on 127.0.0.1 so an AI can
run commands in your live session while you watch and type in the same shell.

## Status
MVP scaffold. Windows first (uses the system `ssh.exe` through ConPTY via `portable-pty`),
code is portable to macOS/Linux.

## Build
Requires the Rust toolchain plus a linker (Visual Studio Build Tools "Desktop development with C++" on Windows).

    cargo run --release

Without Visual Studio Build Tools, use the GNU toolchain instead (MinGW via
`winget install BrechtSanders.WinLibs.POSIX.UCRT`, then
`rustup toolchain install stable-x86_64-pc-windows-gnu` and `rustup override set stable-x86_64-pc-windows-gnu`).
Build from PowerShell/cmd (Git Bash's `link` shadows the MSVC linker).

Dev options: `--no-approval` launch flag; `TERMSHARE_SHELL` / `TERMSHARE_SHELL_ARGS` choose the "Local shell" program
(e.g. Git Bash or wsl.exe, needed for `run_command`, which expects a POSIX shell); `TERMSHARE_PORT` changes the MCP port.

## Connect an AI (Claude Code)
The app shows the endpoint and a bearer token (stored in `%APPDATA%\termshare\token`).
Use the "Copy Claude Code setup command" button, or:

    claude mcp add --transport http termshare http://127.0.0.1:47821/mcp --header "Authorization: Bearer <token>"

## MCP tools
list_sessions, connect, run_command, send_input, read_screen, read_output, wait_for, close_session

## Safety
- Listens on 127.0.0.1 only; bearer token required; browser Origin requests rejected.
- "Require approval" (on by default): every AI command/input/connect waits for Allow/Deny in the UI.
- Passwords are typed by you in the terminal; the AI never receives stored credentials.
- Human keystrokes are not logged; only AI actions appear in the activity panel.

## Known limits
`run_command` assumes a POSIX shell on the remote. Select with the mouse; copy with Ctrl+C (when text is selected, otherwise it sends Ctrl-C to the shell) or Ctrl+Shift+C. Scrollback via mouse wheel.
