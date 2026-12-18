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
- Sessions you open yourself start **Private**. Each session has one AI mode control in its toolbar and in the sidebar:
  **Private** (agents cannot see it), **Read-only** (agents can look; only read-only commands such as `ls`, `df`, `cat` are allowed),
  **Type-only** (agents type commands without Enter; you press Enter), **Auto** (agents may run commands; approvals still apply).
  Sessions an agent opens itself are shared automatically.
- **Connect AI agent** (sidebar) opens a setup wizard with tabs for **Claude Code**, **Codex**, **OpenCode** and **Other**
  (generic JSON config plus "Copy instructions for any AI"). Choose **All shared sessions** or **Only session N**
  for a session-bound endpoint (`/mcp/session/N`) that cannot open connections or see other sessions.
  The token is masked on screen and the real value is copied to the clipboard. **Test connection** shows when an agent
  has actually reached the MCP endpoint, and **Regenerate token** rotates the token file and refuses connected agents
  until they use the new token. Setup snippets were verified against Claude Code 2.1.339, Codex CLI 0.174.0
  and OpenCode 2.4.6 (v2 uses `mcp.servers` in `opencode.json`).
- **Connected agents** lists live MCP clients (name, first/last activity, call count, sessions touched). Pause/Resume
  refuses that agent's tool calls without touching others; **Disconnect** revokes its `Mcp-Session-Id` (the server answers
  404 until the agent re-initializes).
- **Approvals** show the agent, target session, command and a plain-language risk label (Read-only / Normal / Dangerous
  with the reason). Click an approval card's header to focus it: **Enter** = Allow once, **Esc** = Deny (keys are never
  taken from the terminal otherwise). Pending counts appear on the sidebar header and the session tab.
- While an agent command runs, its tab shows `<agent> running: <command> 00:12` with a **Stop** button (sends Ctrl-C
  and logs it). Shared sessions get a coloured border and gutter marks in each agent's colour, plus an "AI is typing…" indicator.
- **Activity** can be filtered by agent, session and status; long entries collapse; export JSONL or a Markdown runbook
  (timeline of who ran what and the exit status).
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
- AI only reaches sessions whose mode is Read-only, Type-only or Auto. Credentials are never exposed to the AI; the
  Activity panel logs AI actions and your control changes, your own terminal keystrokes are never logged.
- The MCP token is stored in `%APPDATA%\termshare\token`; use **Regenerate token** or per-agent **Disconnect** to revoke access.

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
