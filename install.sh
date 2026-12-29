#!/usr/bin/env bash
# Install or update vmcode on this desktop and on the VM.
set -euo pipefail
cd "$(dirname "$0")"

cargo install --path . --root ~/.local --locked --force
mkdir -p ~/.local/share/bash-completion/completions ~/.config/systemd/user
~/.local/bin/vmcode --completion > ~/.local/share/bash-completion/completions/vmcode

config=~/.config/vmcode/config.toml
if [ ! -e "$config" ]; then
    mkdir -p "${config%/*}"
    cp config.example.toml "$config"
    echo "Set your SSH host in $config and run this script again."
    exit 1
fi

# Built on the VM, whose libc may be older than the one here.
host=$(sed -n 's/^host *= *"\(.*\)".*/\1/p' "$config")
tar -c Cargo.toml Cargo.lock config.example.toml src | ssh "$host" '
    set -e
    mkdir -p ~/.cache/vmcode/build
    cd ~/.cache/vmcode/build
    rm -rf src
    tar -x
    PATH=$HOME/.cargo/bin:$PATH cargo install --path . --root ~/.local --locked --force'

cp vmcode.service ~/.config/systemd/user/
systemctl --user daemon-reload
systemctl --user enable vmcode.service
systemctl --user restart vmcode.service
