#!/usr/bin/env bash
# Install or update vmcode on this desktop, on the VM and on other desktops.
#
#   ./install.sh [SSH_HOST_OF_ANOTHER_DESKTOP]...
set -euo pipefail
cd "$(dirname "$0")"

config=~/.config/vmcode/config.toml
build='.cache/vmcode/build'

install_desktop() {
    cargo install --path . --root ~/.local --locked --force
    mkdir -p ~/.local/share/bash-completion/completions ~/.config/systemd/user
    ~/.local/bin/vmcode --completion > ~/.local/share/bash-completion/completions/vmcode
    cp vmcode.service ~/.config/systemd/user/
    systemctl --user daemon-reload
    systemctl --user enable vmcode.service
    systemctl --user restart vmcode.service
}

# Copy the sources to another machine; its libc may differ, so it builds them.
copy_to() {
    tar -c --exclude=./target --exclude=./.git . |
        ssh "$1" "rm -rf ~/$build/src ~/$build/skills && mkdir -p ~/$build && tar -x -C ~/$build"
}

if [ "${1-}" = --this-desktop ]; then
    install_desktop
    exit
fi

if [ ! -e "$config" ]; then
    mkdir -p "${config%/*}"
    cp config.example.toml "$config"
    echo "Set your SSH host in $config and run this script again."
    exit 1
fi

# The VM comes first: the desktops need its new relay.
vm=$(sed -n 's/^host *= *"\(.*\)".*/\1/p' "$config")
copy_to "$vm"
ssh "$vm" "cd ~/$build"' || exit
    PATH=$HOME/.cargo/bin:$PATH cargo install --path . --root ~/.local --locked --force || exit

    # The skill for coding agents; Claude Code has a skill folder of its own.
    mkdir -p ~/.agents/skills/vmcode
    cp skills/vmcode/SKILL.md ~/.agents/skills/vmcode/
    if [ -d ~/.claude ] && [ ! -e ~/.claude/skills/vmcode ]; then
        mkdir -p ~/.claude/skills
        ln -s ~/.agents/skills/vmcode ~/.claude/skills/vmcode
    fi'

install_desktop

for desktop in "$@"; do
    copy_to "$desktop"
    # Keep a configuration that is already there.
    ssh "$desktop" 'mkdir -p ~/.config/vmcode && cd ~/.config/vmcode &&
        if [ -e config.toml ]; then cat > /dev/null; else cat > config.toml; fi' < "$config"
    ssh "$desktop" "PATH=\$HOME/.cargo/bin:\$PATH ~/$build/install.sh --this-desktop"
done
