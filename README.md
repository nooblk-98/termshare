<p align="center">
  <img src="assets/icon.png" width="96" height="96" alt="termshare logo">
</p>

<h1 align="center">termshare</h1>

<p align="center">A desktop terminal where you and AI agents share the same SSH and local shell sessions.</p>

<p align="center">
  <a href="https://github.com/nooblk-98/termshare/actions/workflows/ci.yml"><img src="https://github.com/nooblk-98/termshare/actions/workflows/ci.yml/badge.svg" alt="CI status"></a>
  <a href="https://github.com/nooblk-98/termshare/releases/latest"><img src="https://img.shields.io/github/v/release/nooblk-98/termshare" alt="Latest release"></a>
</p>

---

termshare is a native Windows desktop app (Rust and egui) built around one idea: you should see everything an AI agent does in your terminal, live, and stay in control of it. Open an SSH session or a local shell. Share it with Claude Code, Codex, OpenCode or any other MCP client. Both you and the agent type in the same live shell, like a shared tmux session, and every agent action is visible on screen and in the Activity log.

## Screenshots

![termshare in the dark theme: Claude Code asks for approval before it runs a command](assets/screenshots/approval-dark.png)

*Dark theme: an AI agent is connected to the shared session and waits for your OK before a command runs.*

![termshare in the default light theme: hosts sidebar, local PowerShell session and the right panel](assets/screenshots/main-light.png)

*Default light theme: hosts sidebar, local PowerShell session and the Overview panel.*

- **One shared terminal.** You and the agent use the same shell, the same screen and the same scrollback.
- **You choose the access level.** Each session has its own AI mode (Private, Read-only, Type-only, Auto). Read-only and Type-only keep approvals in the loop; Auto gives the AI full access and runs any command without asking.
- **Local only.** The built-in MCP server listens on `127.0.0.1` and requires a bearer token.
- **Full terminal comfort.** Tabs, saved hosts, scrollback search, clickable links, four terminal themes, session recordings and a built-in updater.

## Install

Download `termshare-setup-<version>.exe` from [Releases](https://github.com/nooblk-98/termshare/releases/latest) and run it. A portable `termshare-<version>-windows-x64-portable.zip` is also published, together with `SHA256SUMS.txt`.

> [!NOTE]
> termshare installs for the current user only into `%LOCALAPPDATA%\Programs\termshare`. It never asks for admin rights. Setup adds a Start Menu entry, an optional desktop shortcut and an uninstaller.

> [!WARNING]
> The installer is not code-signed yet, so Windows SmartScreen can show a warning on first run.

If an older all-users copy exists in `C:\Program Files\termshare`, remove it once from Windows Settings → Apps (that one-time step needs admin). The per-user installer has its own entry, so both copies can sit side by side.

## Quick start

1. Start termshare and click **Open local shell**, or type `user@host` in the quick-connect field and click **Connect** (extra ssh arguments such as `-p 2222` are allowed). You type passwords yourself.
2. Click **Connect AI agent…** in the right panel or on the start screen. This opens **Settings → MCP & agents**. Pick your agent (**Claude Code**, **Codex**, **OpenCode** or **Other**) and copy the setup snippet into your agent's config.
3. Let the agent join a session with its six-character **join code** (shown on each tab and in the session toolbar), or share a whole server endpoint.

## Features

### Session workspace

- **Hosts sidebar.** Quick connect, saved hosts with search and groups, and **Import ~/.ssh/config**. Each open ssh session in **Open now** has a bookmark button: click it to save the host to **Saved hosts**, and click it again to remove the host. Click a group header to fold or open the group; folded groups stay folded. Drag a host onto another host in its group to change the order. Use the **⋯** button on a saved host (or right-click it) to open it in a new session, **Edit…** its name, ssh arguments and group, **Rename…** it, move it to a group, or **Delete** it. Click **New group** to create an empty group. Use the **⋯** button on a group header to rename or delete the group; deleting a group moves its hosts to Ungrouped.
- **Layout.** Collapsible hosts sidebar on the left, the terminal in the middle, and a resizable right panel with tabs **Overview**, **Agents**, **Approvals** and **Activity**. Panel width, collapse state, window size and window position are remembered. In narrow windows the sidebar auto-collapses and the right panel shrinks so the terminal keeps usable columns.
- **Session tabs.** Open sessions sit in a tab strip that scrolls sideways when there are many tabs and keeps the active tab in view. Double-click a tab, or use the **⋯** session menu, to rename the session. The tab dot shows an agent at work: amber while an approval waits, and the agent colour while it runs or types.
- **Session toolbar.** Host (shown only when it differs from the session name), uptime, terminal size, join code with copy button, and the **⋯** session actions menu. While an agent command runs, the tab shows the command, elapsed time and a **Stop** button (sends Ctrl-C).
- **Sessions you open start Private.** Change the mode at the top of the right panel (Overview / Agents / Approvals / Activity), or with the mode icons in the right rail when the panel is collapsed:
  - **Private** — agents cannot see the session.
  - **Read-only** — agents can look and run clearly read-only commands (`ls`, `df`, `cat`, ...).
  - **Type-only** — agents type commands; you press Enter.
  - **Auto** — full access: agents run any command (including dangerous ones) and type input without asking. Closing a session always asks.
- **Saved sessions.** Optionally restore open sessions on start, auto-reconnect dropped ssh sessions (up to 3 tries), keep termshare in the tray when you close the window, and show a Windows notification (plus a taskbar flash) when an approval waits while the window is not focused.

### Work with AI agents

- **Connect an AI agent (in Settings).** The setup lives in **Settings → MCP & agents**, not in a popup. Choose the scope (**All shared sessions** or **Only session N** for an endpoint bound to one session), then pick a tab for Claude Code, Codex, OpenCode or Other (generic JSON plus **Copy instructions for any AI**). The token is masked on screen and copied from the button. **Test connection** confirms that an agent reached the server, and **Regenerate token** rotates the token.
- **Connected agents.** See each live MCP client, its first and last activity, call count and the sessions it touched. **Pause** refuses that agent's tool calls; **Resume** lifts the pause; **Disconnect** revokes its `Mcp-Session-Id` until it re-initializes.
- **Approvals.** Pending commands appear inline in the terminal where they would run, and at the top of **Overview** and **Approvals**. Each card shows the agent, session, command and a risk label (Read-only, Normal or Dangerous with the reason). Click a card header to give it keyboard focus, then press **Enter** to allow once or **Esc** to deny. A count badge on the **Approvals** tab and on the **Approvals** icon in the collapsed rail shows how many requests wait. When approvals are not on screen (panel collapsed, another tab, or Settings), a popup at the top of the window shows the waiting agent, with **Review** to open **Approvals** and **Dismiss** to hide it until a new request comes. Approvals wait for Allow or Deny when **Require my approval** is on; you can optionally skip approval for clearly read-only commands. Sessions in **Auto** mode skip approvals: commands and input run directly.
- **Hard stops.** Outside Auto mode, **dangerous commands** (`rm -rf`, `dd`, `shutdown`, `curl | sh`, `sudo -i`, force pushes and similar) always ask for approval, even when approvals are off. Closing a session always asks, in every mode. Global **Pause AI** and **Regenerate token** stop every agent, including Auto sessions.
- **Shared session markers.** Shared sessions show an "AI is typing…" hint, and every action appears in the **Activity** tab (filterable by agent, session and status, exportable as JSONL or a Markdown runbook).

### Terminal

- **Scrollback search (`Ctrl+Shift+F`).** Match count, highlighted matches with the current match outlined, and next/previous navigation with Enter and Shift+Enter. Esc closes the search.
- **Clipboard and links.** Select text with the mouse and copy it with `Ctrl+C` (with no selection, `Ctrl+C` goes to the shell) or `Ctrl+Shift+C`. Paste with `Ctrl+V` or the right-click menu. Pasting multi-line text asks for confirmation with a preview. `Ctrl+click` a URL to open it in your browser.
- **Right-click menu.** Copy, Paste, Search… and Clear scrollback (keeps the visible screen).
- **Recordings.** Optionally record session output as asciicast (`.cast`) files and replay them in the built-in viewer with pause, seek and 1× to 8× speed. Only output is recorded, never your keystrokes.
- **Appearance.** Light (default) or Dark interface; four terminal themes with live previews — **Harbor**, **Material Dark**, **Paper Light (default)**, **High Contrast**. A fresh install matches the default Light interface with Paper Light. Switching the interface colour also picks the matching terminal theme (Harbor for Dark, Paper Light for Light); other choices stay as you set them. Terminal fonts: Red Hat Mono (bundled, default), Cascadia Mono, Consolas, JetBrains Mono, DejaVu Sans Mono or system monospace, with a font size slider.

### Settings

Click the gear to open Settings. The full-window settings page has seven sections: **Appearance**, **AI & approvals**, **MCP & agents**, **App & sessions**, **Recordings**, **Credits & version** and **About & diagnostics**. Changes save at once. **Back to terminal** or **Esc** returns.

**Credits & version** shows the installed version and platform, the developer credit, links to the GitHub profile, source code and releases, and the main open-source projects termshare is built with.

**About & diagnostics** shows file locations, **Copy diagnostics** (a bug-report summary that never includes the token), keyboard shortcuts and **Updates**. termshare checks GitHub on start; when a newer version is out, a quiet banner offers **Install update**, with **Later** to hide it for that version. Updates download and install the per-user installer in the background — no browser, no admin prompt and no restart: your open sessions keep running. The new version starts the next time you open termshare. The repository is public, so updates need no account or token.

### Keyboard shortcuts

| Shortcut | Action |
| --- | --- |
| `Ctrl+Shift+F` | Search the terminal scrollback |
| `Ctrl+Shift+T` | Open a new local shell |
| `Ctrl+Shift+D` | Toggle split view |
| `Ctrl+Tab` / `Ctrl+Shift+Tab` | Switch to the next or previous session |
| `Ctrl+C` | Copy selected text, or send Ctrl-C to the shell |
| `Ctrl+Shift+C` | Copy selected text |
| `Ctrl+V` | Paste into the terminal |
| `Ctrl+click` | Open an `http` or `https` link in your browser |
| Right-click | Terminal menu: copy, paste, search, clear |

Shortcuts listed here are handled by termshare and never typed into the terminal. Other `Ctrl`+letter keys go to the shell.

## MCP reference

termshare hosts a local HTTP MCP server for AI agents.

- **All shared sessions:** `http://127.0.0.1:47821/mcp`
- **One session:** `http://127.0.0.1:47821/mcp/session/<id>` (bound to that session; no `connect` or `join_session` tools)
- **Auth:** `Authorization: Bearer <token>` on every request
- **Default port:** `47821`. If it is busy, the server tries the next 20 ports. The live endpoint is shown in **Settings → MCP & agents** and saved to `%APPDATA%\termshare\port`.

| Tool | Purpose |
| --- | --- |
| `list_sessions` | List shared sessions (id, name, alive, read-only, ssh args) |
| `join_session` | Attach to a session by its join code |
| `list_hosts` | List saved hosts (name, ssh args, group, open) |
| `save_host` | Save an SSH host to Saved hosts, or update an existing host; pass `session` to save an open SSH session |
| `connect` | Open a new SSH session from a saved host (`host`) or ssh args, or a local shell |
| `run_command` | Run a command and wait; returns output and exit code |
| `send_input` | Send raw keys (`\r` Enter, `\u0003` Ctrl-C) for interactive programs |
| `read_screen` | Current visible screen as text |
| `read_output` | Raw output since a byte cursor; returns the next cursor |
| `wait_for` | Wait until text appears in new output |
| `close_session` | Close a session (always asks for approval) |

`tools/call` requires the `Mcp-Session-Id` header returned by `initialize`. A missing or unknown session id gets HTTP 404. Requests without a registered session id are not affected by per-agent Pause or Disconnect; global **Pause AI** and **Regenerate token** are the hard stops.

`skills/termshare/SKILL.md` teaches an AI agent how to use termshare, including join codes, tools and approval rules. Copy the `termshare` folder into `~/.claude/skills/` for Claude Code, or pass the file to any agent.

## Safety and privacy

- **Local only.** The MCP server binds to `127.0.0.1`. It requires a bearer token (compared in constant time) and accepts only exact loopback hosts and browser origins.
- **Human in the loop.** By default every AI command, input and connection waits for Allow or Deny, and dangerous commands and closing a session always ask. **Auto** mode is the exception: the AI runs commands and input directly. Closing a session still asks, and **Pause AI** stops every agent.
- **Passwords stay yours.** termshare never gives credentials to the AI. You type SSH passwords in the terminal.
- **Visible actions.** Agent actions and your control changes are logged in **Activity**; your own terminal keystrokes are never logged or recorded.
- **Revoke access.** Use **Pause**, **Disconnect**, **Regenerate token** or **Pause AI** at any time. The token masks itself in the UI and is never included in diagnostics.
- **Files.** Everything lives in `%APPDATA%\termshare`: `settings.json`, `token` (owner-only permissions on Unix), `port`, `error.log` and `recordings\`. Settings and token writes are atomic; write errors go to `error.log`.

## Build from source

You need Rust and a linker. On Windows, install Visual Studio Build Tools with the C++ workload and run:

```powershell
cargo run --release
```

Without Visual Studio Build Tools, use the GNU toolchain instead. Install MinGW (`winget install BrechtSanders.WinLibs.POSIX.UCRT`), then:

```powershell
rustup toolchain install stable-x86_64-pc-windows-gnu
rustup override set stable-x86_64-pc-windows-gnu
```

Build from PowerShell or cmd, not Git Bash (Git Bash's `link` shadows the MSVC linker). The code is portable to macOS and Linux; Windows is the primary target.

Checks and packaging:

```powershell
cargo test --locked
cargo clippy --locked --all-targets -- -D warnings
iscc /DAppVersion=1.2.3 installer\termshare.iss
```

- `.github/workflows/ci.yml` builds, tests and runs Clippy (warnings as errors) on Windows and Linux for every push and pull request.
- `.github/workflows/release.yml` runs on `v*` tags. The tag must match the version in `Cargo.toml`. It builds the release exe, the installer and the portable zip, writes SHA-256 checksums and publishes a GitHub Release.

Dev options:

| Option | Effect |
| --- | --- |
| `--no-approval` | Turn approvals off for this run (a warning is logged; not for normal use) |
| `TERMSHARE_PORT` | Use a different MCP port |
| `TERMSHARE_SHELL`, `TERMSHARE_SHELL_ARGS` | Choose the local shell program, e.g. Git Bash or `wsl.exe` |
| `TERMSHARE_DATA` | Use a separate folder for settings, token, logs and recordings |

## Known limits

- `run_command` assumes a POSIX shell (bash or sh) on the remote host and leaves a visible marker line in the terminal. For the local Windows PowerShell shell or other shells, use `send_input` and `read_screen`.
- SSH sessions use the system `ssh.exe` through ConPTY; interactive password prompts and host-key prompts appear in the terminal for you to answer.
- Installers and builds are provided for Windows x64 only.
- In-app updates install in the background and keep open sessions running. The new version starts the next time you open termshare.
