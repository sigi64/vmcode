# vmcode

[![CI](https://github.com/sigi64/vmcode/actions/workflows/ci.yml/badge.svg)](https://github.com/sigi64/vmcode/actions/workflows/ci.yml)

Fuzzy-find a git worktree on a remote machine and open it in VS Code
(Remote SSH), or open a file on the local desktop from a shell on that machine.

![Menu of the worktrees on the remote machine](docs/menu.png)

Needs Linux on both sides: `ssh`, `fzf`, `code` with the Remote SSH extension
and a systemd user session on the desktop, `git`, `bash` and `cargo` on the
remote machine. SSH has to log in without a password prompt.

```bash
vmcode                        # menu of everything, last used first
vmcode webshop                # menu of the project's worktrees
vmcode webshop checkout       # a single match opens directly
vmcode -t webshop             # tree: which branch is stacked on which
```

![Tree of stacked branches](docs/tree.png)

In the tree a branch sits below the branch it is based on. `●` marks branches
with a worktree, `+3` counts the commits on top of the parent. The tree follows
commit ancestry: when a parent is rebased or amended, its children stay at the
old place until they are rebased too.

## Install

```bash
./install.sh    # creates the configuration; set your SSH host in it
./install.sh    # installs or updates the desktop, the VM and the service
```

The configuration is `~/.config/vmcode/config.toml`, created on the first run
from [config.example.toml](config.example.toml).

## From the VM

```bash
vmcode                  # current folder
vmcode src/main.rs:42   # file, optionally with line and column
```

The user service `vmcode.service` on the desktop keeps one SSH connection to
the VM and runs `vmcode --relay` at its other end. The relay listens on a socket
in `~/.cache/vmcode/desktops` on the VM; no network port is opened anywhere. The
VM sends only a path. The desktop fills in the host and the VS Code command, so
the VM can open its own files and folders and nothing else.

### Several desktops

When more desktops are connected, the file opens on the one where you work. The
VM asks each of them for the time since the last key press or mouse move and
whether the screen is locked, and takes the unlocked one with the latest input.
A desktop that is off or asleep does not answer and is left out. This needs
GNOME; an unlocked desktop without it comes after those with a known idle time.

In a terminal, `vmcode` shows a menu when the choice is not clear: two desktops
were used within the last 30 seconds, or none within 5 minutes. Agents and
scripts are never asked.

```bash
vmcode --ask plan.md          # on the VM: pick the desktop from a menu
vmcode --on laptop plan.md    # on the VM: a part of the name is enough
vmcode --desktops             # on the VM: who is connected, the chosen one first
./install.sh other-desktop    # also installs or updates desktops over SSH
```

### Problems

```bash
systemctl --user status vmcode
journalctl --user -u vmcode -f
```

## Coding agents

`install.sh` also installs a [skill](skills/vmcode/SKILL.md) for agents on the
VM, such as Claude Code and Codex, into `~/.agents/skills`. They open the
documents they write for you, and any file you ask for.

VS Code shows Markdown files as text. To see them rendered, add this to its
settings:

```json
"workbench.editorAssociations": { "*.md": "vscode.markdown.preview.editor" }
```

## Contributing

Pull requests are welcome, see [CONTRIBUTING.md](CONTRIBUTING.md).

## License

[MIT](LICENSE)
