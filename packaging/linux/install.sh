#!/bin/sh
# Installs Plotter-Studio for the current user into ~/.local.
set -eu
cd "$(dirname "$0")"
data="${XDG_DATA_HOME:-$HOME/.local/share}"
install -Dm755 plotter-studio "$HOME/.local/bin/plotter-studio"
install -Dm644 plotter-studio.svg "$data/icons/hicolor/scalable/apps/plotter-studio.svg"
mkdir -p "$data/applications"
sed "s|^Exec=.*|Exec=\"$HOME/.local/bin/plotter-studio\"|" plotter-studio.desktop \
    > "$data/applications/plotter-studio.desktop"
echo "Installed: $HOME/.local/bin/plotter-studio"
