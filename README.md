# termshare

Native desktop terminal (Rust + egui) where a human and AI agents share the same
SSH/shell sessions, like tmux. The app hosts an MCP server on 127.0.0.1, so any
MCP-compatible agent can run commands in your live session while you watch and type in
the same shell.

Windows first (system `ssh.exe` through ConPTY via `portable-pty`); the code is portable to macOS/Linux.

## Install
Download `termshare-setup-<version>.exe` from the Releases page and run it. It installs per-user into
`%LOCALAPPDATA%\Programs\termshare` and never asks for admin rights. It adds a Start Menu entry (optional desktop
shortcut) and an uninstaller. A portable `.zip` is also published.
The installer is not code-signed yet, so Windows SmartScreen may warn on first run.
If an older all-users copy is in `C:\Program Files\termshare`, remove it once in Windows Settings → Apps (this one
time needs admin). The per-user installer uses a separate entry, so both copies can sit side by side.

## What's new in 0.6.6

- **The default terminal theme now matches the app.** The Harbor theme now uses the same warm dark background and text
  colours as the dark interface, so the terminal no longer shows as a blue block inside the app. The terminal font
  preview in Settings also uses the selected terminal theme colours.
- When you switch the interface colour between Light and Dark, the matching terminal theme follows (Paper Light for
  Light, Harbor for Dark). A custom terminal theme, such as Material Dark or High Contrast, stays as you chose it.

## What's new in 0.6.5

- **Removed the duplicate logo.** The Windows title bar already shows the termshare icon and name. The app header no
  longer shows the logo and name a second time. The sidebar toggle buttons now start at the left edge.

## What's new in 0.6.4

- **Fixed the quick-connect field alignment.** In the sidebar and on the start screen, the `ssh` prefix, the hint
  (`user@host` or `user@host -p 22`), and the text you type now share one font, one size, and one baseline. The field
  height also matches the Connect button.

## What's new in 0.6.3

- **Manual installs work while termshare is in the tray.** Before Setup asks running apps to close, it writes a short-lived
  marker file (`%TEMP%\termshare-setup-active`). The app sees it and exits instead of hiding to the tray, so Setup can
  replace the files without a 30-second wait or a failed install.
- The in-app updater now also starts the installer with `/FORCECLOSEAPPLICATIONS` as a fallback in case a running copy
  does not exit on its own.

## What's new in 0.6.2

- Removed the duplicate **Session AI control** block from the Agents tab. The AI mode control (Private, Read-only, Type-only,
  Auto) is now only in the session toolbar, not in the right panel.

## What's new in 0.6.1

- **Icons now use the SVG icon library from the mock.** Every UI icon is drawn from the SVG path data of the icon sprite in
  `mock/ui-mock.html` (Iconoir) instead of hand-painted approximations. A small SVG path renderer in `src/icons.rs` paints
  the paths with the same 1.5 stroke, round caps and round joins as the mock. Icons that the mock did not show come from
  the same Iconoir set (pause, play, folder, spark, activity, lock, eye, plug, nav-arrow-up).

## What's new in 0.6.0

- **In-app updates:** open **Settings → About & diagnostics** and termshare checks GitHub for the latest release. It shows
  "You have the latest version." or the new version with a **Download update** button. After the download, click
  **Install and restart**: termshare downloads the per-user installer, starts it silently, closes and opens again as the
  new version. No browser and no admin prompt. Open sessions close when the app restarts.
- The updater accepts only `https://github.com/nooblk-98/termshare/releases/download/...` links from a published (not
  draft or pre-release) release, and uses `curl.exe` that ships with Windows 10 and 11.
- The repository is public, so checks and downloads need no account or token. If it ever becomes private again, paste a
  fine-grained token for `nooblk-98/termshare` with **Contents: Read-only** into **Settings → About & diagnostics →
  Updates → GitHub token** and click **Save token**. The token is saved as `%APPDATA%\termshare\github_token` and is
  never shown in diagnostics. `TERMSHARE_GITHUB_TOKEN` overrides the saved token (dev option).
- The installer accepts `/RELAUNCH=1` to open termshare again after a silent install (used by the in-app updater).

## What's new in 0.5.2

- New look: warmer neutral grays and one teal accent replace the default blue and cool gray. The logo and app icon are a
  simple teal mark with `>_`.
- Simpler empty state: one host field with a Connect button, two quiet links (**Open local shell**, **Connect an agent**)
  and plain-text recent hosts. The three cards are gone.
- Fewer boxes: settings groups, the right panel, activity entries, sidebar sessions and recent lists use flat sections
  and thin lines. Tabs in the right panel and the session strip are plain text with an underline.
- Fewer badges: status markers are plain text with a dot, and the recent hosts row has no dots.
- Calmer text: one font size scale (11, 12, 14, 16, 24), less bold text, and "…" on every action that opens a dialog.
  Removed filler copy ("PowerShell on this PC.", "You approve each command.", the About tagline) and the
  "Changes save automatically" note in Settings (changes always save at once).
- Sharper corners: one radius scale (4 for small marks, 6 for controls, 8 for cards).
- Settings: a wider font size slider and plain-text links for **Back to terminal** and **Commands**.
- The side panels no longer draw extra border lines next to the window edge.
- The installer is per-user only and never asks for admin rights. It installs to `%LOCALAPPDATA%\Programs\termshare`.
  Remove an older all-users copy from `C:\Program Files\termshare` once in Windows Settings → Apps (this needs admin once).

## What's new in 0.5.1
- The empty state now matches the mock: a full-width **Start a session** screen with the logo, a short subtitle and three
  cards: **Connect to a host** (with `ssh` field and Connect button), **Open a local shell** and **Connect an AI agent**.
- Recent host chips and the **Tip: press Ctrl Shift P for the command palette** line sit below the cards. The Recent row
  shows only when there are recent hosts.
- The hosts sidebar, right panel and session tab strip are hidden while no session is open.

## What's new in 0.5.0
- Cleaner main window: no You / AI gutter column in the terminal, no status footer and no `MCP :47821` chip. Terminal text
  starts at the left edge and gets the full width.
- The right panel has one tab strip for all views (Overview / Agents / Approvals / Activity) and a simple **Connect AI agent**
  button instead of the old AI access card.
- Approval buttons show the Enter / Esc hints and stay on one line, even in a narrow panel.
- Fewer repeated status items and badges: no mode or pending badges on session tabs, no approval checkbox or mode
  description in the toolbar, no pending count badges on the Approvals tab or the collapsed rail, and no exit-code tags in
  Recent activity. A waiting approval shows as an amber dot on its tab.
- Terminal themes cut to four: Harbor (default), Material Dark, Paper Light and High Contrast.
- Short descriptions moved out of the main window; Settings keeps the full explanations.
- Icons for the Settings sections and Light / Dark match the new line-icon set (palette, monitor, video camera, link, info,
  sun, moon, back arrow, check circle).

## What's new in 0.4.1
- Settings: the content now scrolls back to the top when you open the page or pick another category.
- Settings → About & diagnostics: the info table is left-aligned.
- Theme names now match the default: Harbor is marked as the default, Material Dark no longer is.

## What's new in 0.4.0
- New full-page **Settings** screen with a category sidebar, on/off switches, terminal theme preview cards, and a keyboard
  shortcut reference. Click the gear or run **Settings** in the command palette; **Esc** or **Back to terminal** returns.
- Safer MCP server: the token is compared in constant time, the Origin check accepts only exact loopback hosts, and
  `tools/call` requires a valid `Mcp-Session-Id` (so per-agent Pause and Disconnect cannot be bypassed).
- `close_session` always asks for approval.
- Better dangerous-command check: chained commands are split and checked part by part, more flag variants are caught
  (`rm --recursive --force /`, `rm -rf "$HOME"`, `sudo -i`, `chmod -R 000 /`, ...), and display-only commands such as
  `echo "rm -rf /"` no longer trigger a false alarm.
- Settings and token files are written atomically. Read/write errors go to `error.log` instead of being dropped.
- Activity is capped at 5000 entries, `read_output` returns at most 64 KiB per call, quoted ssh arguments work, and the
  real bound MCP port is saved to `%APPDATA%\termshare\port`.
- Footer shows the MCP server state. **Settings → About & diagnostics → Copy diagnostics** copies a bug-report summary
  without the token.
- CI runs on Windows and Linux, and Clippy warnings now fail the build.
- The token file gets owner-only permissions on Unix.

## Using it
- **Layout.** Collapsible **Hosts** sidebar on the left (quick connect, saved hosts with search and groups, import from `~/.ssh/config`),
  the terminal in the middle, and a **resizable** right panel remembered across restarts with tabs **Overview | Agents | Approvals | Activity**.
  The right panel can be collapsed to a slim rail. Pending approvals appear in the terminal where the command would run,
  and at the top of Overview and Approvals. Saved hosts keep an optional `group` and `last_used` field
  (`#[serde(default)]`), so older `settings.json` files still load.
  When the window is narrower than 1000px the hosts sidebar auto-collapses (re-open it from the top bar or rail; your saved
  preference is not overwritten), and the right panel width is capped to `window_width - 220 - 260` so a narrow window keeps
  usable terminal columns.
- **Hosts sidebar.** Host rows show a green dot when a matching session is open and grey otherwise. Right-click a host for
  **Open in new session**, **Rename…**, **Group…**, or **Forget**; click it to open a new session. Saved hosts can be added and
  imported from `~/.ssh/config`.
- **Command palette (`Ctrl+Shift+P`).** Lists commands: new local shell, quick connect, open saved host, switch session,
  share/stop sharing the current session, pause/resume AI, open the connect wizard, settings, toggle sidebars, rename/split/copy join code.
  Typing `ssh user@host` (or a host-like destination such as `user@host`) offers **Connect** directly. The shortcut is consumed by
  the app and never typed into the terminal; plain `Ctrl`+letter shortcuts still belong to the remote shell.
- **Session toolbar** shows the session name, host, uptime, terminal size, join code and the AI mode control.
- **Empty state** (no session open) offers quick connect, recent hosts and **Connect AI agent**.
- Type `user@host` (extra ssh args allowed) and press **Connect**, or open a **Local shell**. Passwords are typed by you.
- Sessions you open yourself start **Private**. Each session has one AI mode control in its toolbar:
  **Private** (agents cannot see it), **Read-only** (agents can look; only read-only commands such as `ls`, `df`, `cat` are allowed),
  **Type-only** (agents type commands without Enter; you press Enter), **Auto** (agents may run commands; approvals still apply).
  Sessions an agent opens itself are shared automatically.
- **Connect AI agent** (Overview or Agents tab) opens a setup wizard with tabs for **Claude Code**, **Codex**, **OpenCode** and **Other**
  (generic JSON config plus "Copy instructions for any AI"). Choose **All shared sessions** or **Only session N**
  for a session-bound endpoint (`/mcp/session/N`) that cannot open connections or see other sessions.
  The token is masked on screen and the real value is copied to the clipboard. **Test connection** shows when an agent
  has actually reached the MCP endpoint, and **Regenerate token** rotates the token file and refuses connected agents
  until they use the new token. Setup snippets were verified against Claude Code 2.1.339, Codex CLI 0.174.0
  and OpenCode 2.4.6 (v2 uses `mcp.servers` in `opencode.json`).
- **Connected agents** lists live MCP clients (name, first/last activity, call count, sessions touched). Pause/Resume
  refuses that agent's tool calls without touching others; **Disconnect** revokes its `Mcp-Session-Id` (the server answers
  404 until the agent re-initializes).
  Per-agent **Pause/Resume** and **Disconnect** rely on the `Mcp-Session-Id` header that MCP clients send after `initialize`.
  A request with no or an unknown session id is treated as an unregistered agent and is NOT affected by per-agent controls;
  **global Pause AI and Regenerate token are the hard stops** (the Agents panel tooltips also say this).
- **Approvals** show the agent, target session, command and a plain-language risk label (Read-only / Normal / Dangerous
  with the reason). Click an approval card's header to focus it: **Enter** = Allow once, **Esc** = Deny (keys are never
  taken from the terminal otherwise). The two buttons show the Enter and Esc hints and never wrap. Pending cards appear in
  the terminal where the command would run, and at the top of the Overview and Approvals tabs.
  The Windows toast keeps the risk headline for dangerous commands (for example `DANGEROUS (...): rm -rf …`).
- While an agent command runs, its tab shows `<agent> running: <command> 00:12` with a **Stop** button (sends Ctrl-C
  and logs it). Shared sessions get a coloured border in each agent's colour, plus an "AI is typing…" indicator.
- **Activity** can be filtered by agent, session and status; long entries collapse; export JSONL or a Markdown runbook
  (timeline of who ran what and the exit status).
- **Select text** with the mouse; copy with Ctrl+C (when text is selected, otherwise Ctrl-C goes to the shell) or Ctrl+Shift+C.
  Selection and copy semantics are unchanged; pasting from the clipboard is available from the terminal right-click menu or Ctrl+V.
- **Scrollback search (`Ctrl+Shift+F`).** Opens a search bar with match count, highlighted matches (current match outlined),
  and previous/next navigation (Enter / Shift+Enter or the arrow buttons). Esc closes it. The shortcut is consumed so it never
  reaches the terminal; plain `Ctrl`+letter keys (for example plain Ctrl+F) still go to the shell.
- **Terminal right-click menu:** Copy (selected text), Paste, Search…, and Clear scrollback (keeps the visible screen).
- **Links and paste safety:** Ctrl+click a `http://` or `https://` URL in the terminal to open it in the default browser
  (logged as "opened link …" in Activity). Pasting text that contains newlines asks for confirmation with a preview;
  single-line paste is immediate.
- **Settings page.** Click the gear (or run **Settings** in the command palette) to open a full-window settings page with
  a category sidebar: **Appearance**, **AI & approvals**, **MCP & agents**, **App & sessions**, **Recordings**, and
  **About & diagnostics**. Changes save at once. **Back to terminal** or **Esc** returns to the terminal.
- **Updates** are in **Settings → About & diagnostics**: check GitHub, download the per-user installer and install it
  with **Install and restart**. No browser and no admin prompt.
- **Appearance:** interface Light (default) / Dark switch saved as `ui_theme`; four terminal colour theme cards with a
  live preview — Harbor (default), Material Dark, Paper Light and High Contrast —
  persist as `theme`; font choice (Red Hat Mono default, Cascadia Mono, Consolas, JetBrains Mono, DejaVu Sans Mono, or
  System monospace) persists as `font_family` and falls back through its candidate list to the system monospace font if
  the selected font is not installed; font size slider with a live sample line.
- **MCP state** is in **Settings → MCP & agents** and **About & diagnostics**; the main window has no status footer and no
  MCP chip.

## MCP tools
`list_sessions`, `join_session`, `connect`, `run_command`, `send_input`, `read_screen`, `read_output`, `wait_for`, `close_session`

Endpoints (HTTP, bearer token in `Authorization`):
- `http://127.0.0.1:47821/mcp` – all shared sessions
- `http://127.0.0.1:47821/mcp/session/<id>` – bound to one session

`tools/call` needs the `Mcp-Session-Id` header that `initialize` returns. A missing or unknown id gets HTTP 404,
so per-agent Pause and Disconnect cannot be bypassed. `close_session` always asks for approval.

The token lives in `%APPDATA%\termshare\token` (owner-only permissions on Unix).
Settings → **MCP & agents** shows the live server state, the endpoint, the masked token and the buttons **Connect an
agent…** and **Copy endpoint**.
The port in use is written to `%APPDATA%\termshare\port`. If the default port is busy, the server tries the next 20
ports and shows the real URL in Settings → MCP connection.

Pasted ssh arguments keep quoted spaces together (`ssh_args` like `"my host" -p 22`).

## Agent skill

`skills/termshare/SKILL.md` teaches an AI how to use termshare: connecting, joining a session by its join code, the tools, and the approval modes. Copy the `termshare` folder into `~/.claude/skills/` (Claude Code) or give the file to any agent.

## Safety
- Listens on 127.0.0.1 only; bearer token required; browser-origin requests rejected.
- "Require my approval" (on by default): every AI command/input/connect waits for Allow/Deny in the UI. Closing a session
always asks, even when approvals are off. The `--no-approval` launch flag turns approvals off for development; Settings →
AI & approvals shows a note and the Activity panel logs a warning at startup.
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

- CI runs on Windows and Linux (build, test, Clippy with warnings as errors).
- Settings and the token file are written to a temp file first and then renamed, so a crash cannot corrupt them.
  Write errors go to `%APPDATA%\termshare\error.log`. **Settings → About & diagnostics → Copy diagnostics** copies a bug-report summary
  (version, OS, MCP URL, port, approval state, file paths); it never copies the token.

Dev options: `--no-approval` launch flag; `TERMSHARE_SHELL` / `TERMSHARE_SHELL_ARGS` choose the "Local shell" program
(e.g. Git Bash or `wsl.exe`; `run_command` needs a POSIX shell); `TERMSHARE_PORT` changes the MCP port.

## Installer, CI and releases
- `installer/termshare.iss` is an Inno Setup script: `iscc /DAppVersion=1.2.3 installer\termshare.iss`.
- `.github/workflows/ci.yml` builds and tests on every push/PR.
- `.github/workflows/release.yml` runs on tags `v*` (the tag must match the version in `Cargo.toml`): it builds the release exe,
  the installer and a portable zip, writes SHA256 checksums and publishes a GitHub Release.

      git tag v0.5.1 && git push origin v0.5.1

## Known limits
`run_command` assumes a POSIX shell on the remote and leaves a visible marker line in the terminal.
