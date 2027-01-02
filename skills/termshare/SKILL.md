---
name: termshare
description: Use when the user wants you to work in their SSH or local terminal sessions through termshare (shared live terminal MCP server). Covers connecting, joining a session by its join code, running commands, reading the screen, interactive programs, and the approval and read-only rules. Trigger on "termshare", "join code", "my ssh session", or when the user pastes a 6-character session code.
---

# termshare: working in the user's shared terminals

termshare is a Windows/desktop app that shares the user's live terminal sessions with you over MCP. The user sees everything you type in real time and can type in the same shell. Treat it as their shell, not a sandbox.

## Connect (once)

Add termshare as an HTTP MCP server. The user can copy the exact endpoint, header and CLI line from the app: **Settings → MCP connection** or the **Connect AI agent** button.

- Endpoint: `http://127.0.0.1:47821/mcp` (the port may differ if it was busy; the app shows it)
- Header: `Authorization: Bearer <token>`
- From another computer the user gives you an `https://…/mcp` address and a separate remote token (Settings → Agents). There, everything you run or type waits for the user to allow it, so expect calls to take a while.
- Claude Code: `claude mcp add --transport http termshare http://127.0.0.1:47821/mcp --header "Authorization: Bearer <token>"`
- Restart the chat after adding a server. If the tools are not visible, the server is not registered in this chat yet.
- No MCP support? Ask the user for "Copy instructions for any AI" and call the endpoint with HTTP POST JSON-RPC.

Never print, log or store the token.

## Attach to a session

Every tab has a random **join code** (for example `K7QX2M`) and a **Code** button that copies a message to paste to you.

1. When the user gives you a code, call `join_session` with `code`. It returns the numeric session id and shares that session with you.
2. Use that id (or the code itself) as `session` in every other tool.
3. With no code, call `list_sessions`. It lists only sessions the user shared.
4. **Use what is open.** Before you connect, look in `list_sessions` for a session already on that server (`ssh_args`, or `prompt` when ssh was started inside a local shell). `connect` also does this: it returns an open session on the same server when that is idle and no other agent used it in the last 2 minutes. Pass `new_session: true` only when you need two terminals at once. In a reused session, run `hostname; pwd` first. It keeps the mode the user gave it.
5. `connect` opens a new session when none is free (`ssh_args` like `user@host -p 22`, omit for a local shell). The user may have to approve it and type passwords themselves; never ask for or type passwords.
6. `list_hosts` shows the user's saved hosts. `connect(host = name)` opens a saved host. `save_host` saves an ssh host (`ssh_args`, optional `name` and `group`), or saves an open ssh session when you pass `session`.
7. A per-session endpoint `/mcp/session/<id>` needs no code or id: it is bound to one session.

## Tools

| Tool | Use |
|---|---|
| `join_session(code)` | Attach by join code |
| `list_sessions` | Shared sessions, `alive`, `read_only`, `ssh_args`, `idle`, `in_use_by_other_agent`, `prompt` |
| `list_hosts` | Saved hosts: `name`, `ssh_args`, `group`, `open` |
| `save_host(ssh_args, name, group, session)` | Save an ssh host, or save an open ssh session |
| `connect(host, ssh_args, new_session)` | Get a session on a saved host, ssh server or local shell; reuses an open one when free |
| `read_screen(session)` | Current screen as text. Do this first. |
| `run_command(session, command, timeout_secs)` | Run and wait; returns output and exit code |
| `send_input(session, text)` | Raw keys: `\r` Enter, `\u0003` Ctrl-C. For prompts, editors, REPLs |
| `read_output(session, since)` | Raw output since a cursor; returns the next cursor |
| `wait_for(session, pattern, timeout_secs)` | Wait for text in new output |
| `close_session(session)` | Close (asks the user to approve, except in Unrestricted) |

## How to behave

- Read the screen before acting. It is the same shell the user is typing in; never interrupt something they are running.
- One command at a time with `run_command`. Check the exit code. For long jobs raise `timeout_secs`, or run in the background and poll with `wait_for` / `read_screen`.
- Use `send_input` only for interactive programs (menus, `sudo` prompts, vim, REPLs). Send Ctrl-C (`\u0003`) to stop a stuck command.
- `run_command` assumes bash/zsh on Linux hosts and PowerShell for the local Windows shell. In other shells, use `send_input` and `read_screen`.
- You get commands typed live in front of the user. They may approve each one.

## Modes and limits set by the user

- **Auto (full access)**: the user gave you full access. `run_command` and `send_input` run directly with no approval prompt, even for dangerous commands. Still ask before anything destructive unless the user asked for it.
- **Unrestricted**: like Auto, and `close_session` and `connect` do not ask either. Nothing stands between you and the server, so be more careful, not less.
- **Type only: I press Enter**: your command is typed at the prompt and waits. `run_command` blocks until the user presses Enter (up to 3 minutes). Say what you typed and wait; do not retry.
- **Approval required** (Read-only or Type-only with approvals on): the call waits for the user to Allow or Deny. "Denied by user (or timed out)" means do not retry the same action; ask what they want instead.
- **Dangerous commands** (`rm -rf`, `dd`, `mkfs`, `shutdown`, force pushes, `curl | sh`, `sudo -i` and similar) need explicit approval outside Auto and Unrestricted. Avoid them unless the user asked for exactly that. `close_session` asks in every mode except Unrestricted.
- **AI read-only** on a session: you may only run read-only commands (`ls`, `cat`, `df`, `ps`, `git status`...). Typing is refused.
- **Pause AI**: every call is refused until the user resumes. Stop and wait.
- If the user is typing, your input waits for them to stop.

## Good practice for ssh work

- Start with `read_screen`, then `hostname; whoami; pwd` to confirm where you are.
- Prefer read-only inspection first (`df -h`, `systemctl status`, `journalctl -n 50`) before changing anything, and say what you will change before you change it.
- Do not install, delete, restart services, or edit configs unless asked. Report results with the exit code and relevant output.
- When finished, leave the session as you found it (cwd, no stray background jobs) and do not close sessions you did not open.
