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

![An SSH session with the hosts sidebar and the agent access panel](assets/screenshots/terminal.png)

*Saved hosts on the left, your server in the middle, what agents may do on the right.*

![The new tab, with a box for a host or ssh command, recent hosts and local shells](assets/screenshots/home.png)

*New tab: type a host or an ssh command, or pick a recent host or a shell on this PC.*

![The Production profile with a list of command rules](assets/screenshots/rules.png)

*Profiles: decide command by command what agents may run, what asks first and what is refused.*

![The activity log with filters for decision, host and agent](assets/screenshots/activity.png)

*Activity: what happened, on which host and by which agent, ready to export as a runbook.*

![Appearance settings with app themes, terminal themes, text and layout](assets/screenshots/theme-customize.png)

*Appearance: app and terminal themes, fonts, layout and agent color.*

## Why termshare

- **One shared terminal.** You and the agent see the same screen. Type whenever you like.
- **You decide how much the AI can do.** Choose an access level per session, from "agent can't see it" to "full access".
- **Approve before it runs.** Commands wait for your Allow or Deny, and dangerous ones (like `rm -rf`) always ask.
- **Private by design.** Everything stays on your PC unless you turn on remote access. Your SSH passwords are never shown to the AI.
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

1. **Open a session.** In a new tab, pick a saved host or a shell on this PC (PowerShell, PowerShell 7, Git Bash or a WSL distribution), or type `user@host` or a whole `ssh` command. The `+` button (`Ctrl+Shift+N`) does the same from anywhere.
2. **Connect your AI agent.** Open **Settings → Agents**, pick your agent, copy the setup snippet into its settings and use **Test connection** to confirm it works.
3. **Share a session.** Open the agent panel on the right, choose what agents can do and for how long, and share. Give your agent the six-character **join code** ("join session K7QX2M") and it can start working.

> [!TIP]
> Copy the `skills/termshare` folder into `~/.claude/skills/` and Claude Code learns how to use termshare on its own.

## Choose how much the AI can do

Each session has its own mode. New sessions start **Private**.

| Mode | What the agent can do |
| --- | --- |
| **Private** | Nothing. It can't see the session. |
| **Read-only** | Look around and run harmless commands such as `ls` or `cat`. |
| **Hand-off** | Type commands for you. You press Enter. |
| **Auto** | Full access. Runs commands without asking. Closing the session still asks. |
| **Unrestricted** | Never asks for anything, including closing the session. |

Outside Auto and Unrestricted, you approve each command in a card showing who asked, what it does and how risky it is. Allow or deny it on the card, or with `Ctrl+Shift+Y` and `Ctrl+Shift+X`.

Closing a session asks in every mode except Unrestricted. While an Unrestricted session is open, agents can also open new sessions without asking, and those start Unrestricted. Use it only where a mistake is acceptable. **Pause agents** stops all agents at once.

## Remote access

An agent on another computer can work in your sessions through an HTTPS address that leads to your PC. Open **Settings → Agents**, turn on **Remote access** (the first time it installs `cloudflared`), and run the copied `claude mcp add` command on the other computer.

| Kind of tunnel | Address | What you need |
| --- | --- | --- |
| **Quick tunnel** | New every time you turn it on | Nothing |
| **My own domain** | Stays the same | A Cloudflare account and a domain on Cloudflare. Type the address, click **Set up with Cloudflare** and allow it in your browser: TermShare makes the tunnel and the DNS record. Or make the tunnel in the dashboard, add a public host name with the service `http://127.0.0.1:47822`, and paste its token |

A hosted address from TermShare is coming soon.

Anyone with the address and the remote token can ask to run things on your PC, so:

- It is off until you turn it on, and off again when TermShare restarts, unless you switch on **Connect when TermShare starts**.
- **Share sessions while it is on** can share your sessions under a profile you choose. They turn private again when remote access ends.
- It has a port and a token of its own.
- Every command, keystroke, new connection and closed session waits for your approval, in every mode, including **Auto** and **Unrestricted**.
- You can switch on **Run without asking** (off by default). Remote agents then follow the same rules as agents on this PC, in every profile. Anyone who gets the address and token gets those rights, as whoever you are signed in as.
- A remote agent can read the screen and output of sessions you shared, and list your saved hosts, without asking.

## What you can do

- **Saved servers.** Keep hosts in folders and import them from `~/.ssh/config`.
- **Paste to add.** Paste an address, an `ssh` command, a piece of SSH config or a connection email into **New host** and the fields fill in.
- **Sign in your way.** A password, an SSH key (a saved one or a key file, with its passphrase), the SSH agent, or what the folder says. Secrets go to Windows Credential Manager or the TermShare vault.
- **Agent panel.** For each session, see who has access, what they ran and what came of it, and pause or end it.
- **Tabs.** Run several sessions at once. A coloured dot shows when an agent is working or waiting for you.
- **Activity log.** See everything the agent did, filter it, and export it as a Markdown runbook.
- **One terminal per server.** When an agent connects to a server that already has an open, idle session, it continues there instead of opening another tab.
- **Control agents.** Pause, resume or disconnect any connected agent, or replace the access token.
- **Search and copy.** Search scrollback with `Ctrl+Shift+F`, `Ctrl+click` links to open them, confirm before pasting multi-line text.
- **Recordings.** Optionally record session output and replay it later. Your keystrokes are never recorded.
- **Themes.** Four app themes, terminal themes you can set per host or import, and several fonts.
- **Your own profiles.** Write command rules for a kind of server, and try a command to see what they decide.
- **Notifications and tray.** Get a Windows notification when an approval is waiting, and keep termshare running in the tray.
- **Automatic updates.** New versions install in the background without closing your sessions.

### Keyboard shortcuts

| Shortcut | Action |
| --- | --- |
| `Ctrl+Shift+N` | New connection |
| `Ctrl+Shift+T` | New local shell |
| `Ctrl+Shift+P` | Find a host or command |
| `Ctrl+Shift+E` | Show or hide the agent panel |
| `Ctrl+Tab` / `Ctrl+Shift+Tab` | Next / previous session |
| `Ctrl+Shift+F` | Search the terminal |
| `Ctrl+Shift+D` | Toggle split view |
| `Ctrl+C` | Copy selection, or interrupt the running command |
| `Ctrl+V` | Paste |

## Safety and privacy

- The agent connection needs a secret token and only works on your own computer, unless you turn on [Remote access](#remote-access).
- Your SSH passwords and key passphrases are never given to the AI.
- A typed address or `ssh` command that could run a program or weaken security (such as `ProxyCommand`) is not run. Save it as a host if you need it.
- Every agent action is logged in **Activity**. Your own keystrokes are not.
- Revoke access any time with **Pause**, **Disconnect**, **Replace token** or **Pause agents**.
- Settings, token and recordings are stored in `%APPDATA%\termshare`.

## Good to know

- Agents running commands for you work best on Linux servers (bash or sh). For PowerShell and other shells they type and read the screen instead, which still works.
- SSH uses the `ssh.exe` that comes with Windows, so password and host-key prompts appear in the terminal for you to answer. TermShare starts it through `termshare-ssh.exe`, which sits next to `termshare.exe`.

## Troubleshooting

If something goes wrong, open **Settings → About** and click **Copy diagnostics**. It creates a summary you can paste into a bug report. It never includes your token.

## Build from source

You need Rust and Node.js. The interface is built first, then packed into the program:

```
cd ui
npm ci --ignore-scripts
npm run build
cd ..
cargo build   # also builds termshare-ssh, which `cargo run` alone does not
cargo run
```

Before a release, run `npm run check` and `npm test` in `ui`, and `cargo test`. Then build the program and, with [Inno Setup 6](https://jrsoftware.org/isinfo.php), the installer:

```
cargo build --release
iscc /DAppVersion=0.7.0 installer\termshare.iss
```

On Windows on ARM, add `/DArm64` to the second command. The installer is then `installer\Output\termshare-setup-<version>-arm64.exe`.
