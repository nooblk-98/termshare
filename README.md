# termshare

Native desktop terminal (Rust + egui) where a human and AI agents share the same
SSH/shell sessions, like tmux. The app hosts an MCP server on 127.0.0.1, so any
MCP-compatible agent can run commands in your live session while you watch and type in
the same shell.

Windows first (system `ssh.exe` through ConPTY via `portable-pty`); the code is portable to macOS/Linux.

## Install
Download `termshare-setup-<version>.exe` from the Releases page and run it. It installs per-user (no admin needed),
adds a Start Menu entry (optional desktop shortcut) and an uninstaller. A portable `.zip` is also published.
The installer is not code-signed yet, so Windows SmartScreen may warn on first run.

## Using it
- Type `user@host` (extra ssh args allowed) and press **Connect**, or open a **Local shell**. Passwords are typed by you.
- Sessions you open yourself are **private**. Click **Share with AI** on a tab to let agents see and control that session,
  even while you are working in it. **Stop sharing** revokes it. Sessions an agent opens itself are shared automatically.
- **Connect AI agent** (sidebar) shows the endpoint, token and copy-paste config (JSON or CLI) for any MCP client.
  Choose scope **Only session N** to get a session-bound endpoint (`/mcp/session/N`): the agent joins that one session
  mid-way, tools default to it, and it cannot open new connections or see other sessions.
- Select text with the mouse; copy with Ctrl+C (when text is selected, otherwise Ctrl-C goes to the shell) or Ctrl+Shift+C.

## MCP tools
`list_sessions`, `connect`, `run_command`, `send_input`, `read_screen`, `read_output`, `wait_for`, `close_session`

Endpoints (HTTP, bearer token in `Authorization`):
- `http://127.0.0.1:47821/mcp` – all shared sessions
- `http://127.0.0.1:47821/mcp/session/<id>` – bound to one session

The token lives in `%APPDATA%\termshare\token`.

## Agent skill

`skills/termshare/SKILL.md` teaches an AI how to use termshare: connecting, joining a session by its join code, the tools, and the approval modes. Copy the `termshare` folder into `~/.claude/skills/` (Claude Code) or give the file to any agent.

## Safety
- Listens on 127.0.0.1 only; bearer token required; browser-origin requests rejected.
- "Require my approval" (on by default): every AI command/input/connect waits for Allow/Deny in the UI.
- AI only reaches sessions you shared. Credentials are never exposed to the AI; the AI activity panel logs AI actions only,
  your own keystrokes are never logged.

## Build from source
Requires Rust plus a linker (Visual Studio Build Tools with the C++ workload on Windows):

    cargo run --release

Without Visual Studio Build Tools, use the GNU toolchain instead (MinGW via
`winget install BrechtSanders.WinLibs.POSIX.UCRT`, then
`rustup toolchain install stable-x86_64-pc-windows-gnu` and `rustup override set stable-x86_64-pc-windows-gnu`).
Build from PowerShell/cmd (Git Bash's `link` shadows the MSVC linker).

Dev options: `--no-approval` launch flag; `TERMSHARE_SHELL` / `TERMSHARE_SHELL_ARGS` choose the "Local shell" program
(e.g. Git Bash or `wsl.exe`; `run_command` needs a POSIX shell); `TERMSHARE_PORT` changes the MCP port.

## Installer, CI and releases
- `installer/termshare.iss` is an Inno Setup script: `iscc /DAppVersion=1.2.3 installer\termshare.iss`.
- `.github/workflows/ci.yml` builds and tests on every push/PR.
- `.github/workflows/release.yml` runs on tags `v*` (the tag must match the version in `Cargo.toml`): it builds the release exe,
  the installer and a portable zip, writes SHA256 checksums and publishes a GitHub Release.

      git tag v0.1.0 && git push origin v0.1.0

## Known limits
`run_command` assumes a POSIX shell on the remote and leaves a visible marker line in the terminal.
