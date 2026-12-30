#!/bin/sh
# Installiert Plotter-Studio für den aktuellen Benutzer nach ~/.local.
set -eu
cd "$(dirname "$0")"
data="${XDG_DATA_HOME:-$HOME/.local/share}"
install -Dm755 plotter-studio "$HOME/.local/bin/plotter-studio"
install -Dm644 plotter-studio.svg "$data/icons/hicolor/scalable/apps/plotter-studio.svg"
mkdir -p "$data/applications"
sed "s|^Exec=.*|Exec=\"$HOME/.local/bin/plotter-studio\"|" plotter-studio.desktop \
    > "$data/applications/plotter-studio.desktop"
echo "Installiert: $HOME/.local/bin/plotter-studio"
