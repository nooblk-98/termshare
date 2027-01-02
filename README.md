<p align="center">
  <img src="assets/icon.png" width="96" height="96" alt="termshare logo">
</p>

<h1 align="center">termshare</h1>

<p align="center">Work in your terminal side by side with an AI agent, and stay in control of everything it does.</p>

<p align="center">
  <a href="https://github.com/nooblk-98/termshare/actions/workflows/ci.yml"><img src="https://github.com/nooblk-98/termshare/actions/workflows/ci.yml/badge.svg" alt="CI status"></a>
  <a href="https://github.com/nooblk-98/termshare/releases/latest"><img src="https://img.shields.io/github/v/release/nooblk-98/termshare" alt="Latest release"></a>
</p>

---

termshare is a Windows app for SSH and local terminals. Open a session, hand it to an AI agent such as Claude Code, Codex or OpenCode, and both of you work in the same live shell. You see every command the agent types as it happens, and nothing risky runs without your OK.

## Screenshots

![Light theme: hosts sidebar, a local PowerShell session and the Overview panel](assets/screenshots/main-light.png)

*Light theme: saved hosts on the left, your terminal in the middle, agent controls on the right.*

![Dark theme: an AI agent asks for approval before running a command](assets/screenshots/approval-dark.png)

*Dark theme: the agent waits for your OK before a command runs.*

## Why termshare

- **One shared terminal.** You and the agent see the same screen. Type whenever you like.
- **You decide how much the AI can do.** Choose an access level per session, from "agent can't see it" to "full access".
- **Approve before it runs.** Commands wait for your Allow or Deny, and dangerous ones (like `rm -rf`) always ask.
- **Private by design.** Everything stays on your PC. Your SSH passwords are never shown to the AI.
- **A full terminal app.** Tabs, saved servers, search, session recordings and automatic updates.

## Install

1. Download `termshare-setup-<version>.exe` from the [latest release](https://github.com/nooblk-98/termshare/releases/latest) and run it.
2. Open termshare from the Start Menu.

Prefer no installer? Download the portable `.zip` from the same page.

> [!NOTE]
> termshare installs for your user only and never asks for admin rights.

> [!WARNING]
> The installer is not code-signed yet, so Windows SmartScreen may show a warning the first time. Choose **More info**, then **Run anyway**.

termshare currently supports Windows 64-bit.

## Get started

1. **Open a session.** Click **Open local shell**, or type `user@host` in the quick-connect box and click **Connect**. Enter SSH passwords yourself in the terminal. The start screen remembers your last SSH arguments in the box and shows your last three hosts as one-click buttons.
2. **Connect your AI agent.** Click **Connect AI agent…**, pick your agent (Claude Code, Codex, OpenCode or other) and copy the setup snippet into its settings. Use **Test connection** to confirm it works.
3. **Share a session.** Every tab has a six-character **join code**. Give it to your agent ("join session K7QX2M") and it can start working.

> [!TIP]
> Copy the `skills/termshare` folder into `~/.claude/skills/` and Claude Code learns how to use termshare on its own.

## Choose how much the AI can do

Each session has its own mode. New sessions start **Private**.

| Mode | What the agent can do |
| --- | --- |
| **Private** | Nothing. It can't see the session. |
| **Read-only** | Look around and run harmless commands such as `ls` or `cat`. |
| **Type-only** | Type commands for you. You press Enter. |
| **Auto** | Full access. Runs commands without asking. Closing the session still asks. |
| **Unrestricted** | Never asks for anything, including closing the session. |

Outside Auto and Unrestricted, you approve each command in a card showing who asked, what it does and how risky it is. Press **Enter** to allow or **Esc** to deny.

Closing a session asks in every mode except Unrestricted. While an Unrestricted session is open, agents can also open new sessions without asking, and those start Unrestricted. Use it only where a mistake is acceptable. **Pause AI** stops all agents at once.

## What you can do

- **Saved servers.** Keep hosts in groups, import them from `~/.ssh/config`, reorder by dragging.
- **Tabs.** Run several sessions at once. A coloured dot shows when an agent is working or waiting for you.
- **Activity log.** See everything the agent did, filter it, and export it as a Markdown runbook.
- **One terminal per server.** When an agent connects to a server that already has an open, idle session, it continues there instead of opening another tab.
- **Control agents.** Pause, resume or disconnect any connected agent, or regenerate the access token.
- **Search and copy.** Search scrollback with `Ctrl+Shift+F`, `Ctrl+click` links to open them, confirm before pasting multi-line text.
- **Recordings.** Optionally record session output and replay it later. Your keystrokes are never recorded.
- **Themes.** Light or dark interface, four terminal themes and several fonts.
- **Notifications and tray.** Get a Windows notification when an approval is waiting, and keep termshare running in the tray.
- **Automatic updates.** New versions install in the background without closing your sessions.

### Keyboard shortcuts

| Shortcut | Action |
| --- | --- |
| `Ctrl+Shift+T` | New local shell |
| `Ctrl+Tab` / `Ctrl+Shift+Tab` | Next / previous session |
| `Ctrl+Shift+F` | Search the terminal |
| `Ctrl+Shift+D` | Toggle split view |
| `Ctrl+C` | Copy selection, or interrupt the running command |
| `Ctrl+V` | Paste |

## Safety and privacy

- The agent connection only works on your own computer and needs a secret token.
- Your SSH passwords are typed by you and never given to the AI.
- Every agent action is logged in **Activity**. Your own keystrokes are not.
- Revoke access any time with **Pause**, **Disconnect**, **Regenerate token** or **Pause AI**.
- Settings, token and recordings are stored in `%APPDATA%\termshare`.

## Good to know

- Agents running commands for you work best on Linux servers (bash or sh). For PowerShell and other shells they type and read the screen instead, which still works.
- SSH uses the `ssh.exe` that comes with Windows, so password and host-key prompts appear in the terminal for you to answer.

## Troubleshooting

If something goes wrong, open **Settings → About & diagnostics** and click **Copy diagnostics**. It creates a summary you can paste into a bug report. It never includes your token.

## Build from source

You need Rust and Node.js. The interface is built first, then packed into the program:

```
cd ui
npm ci --ignore-scripts
npm run build
cd ..
cargo run
```
