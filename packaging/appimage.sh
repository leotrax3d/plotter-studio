#!/bin/sh
# Builds an AppImage: packaging/appimage.sh PROGRAM OUTPUT
# Tool and runtime are pinned; a changed download stops the build.
set -eu
program=$(realpath "$1")
output=$(realpath -m "$2")
root=$(realpath "$(dirname "$0")/..")
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

fetch() {
    curl -fsSL --retry 3 -o "$work/$1" "$2"
    echo "$3  $work/$1" | sha256sum -c --quiet
}
fetch appimagetool \
    https://github.com/AppImage/appimagetool/releases/download/1.9.1/appimagetool-x86_64.AppImage \
    ed4ce84f0d9caff66f50bcca6ff6f35aae54ce8135408b3fa33abfc3cb384eb0
fetch runtime \
    https://github.com/AppImage/type2-runtime/releases/download/20251108/runtime-x86_64 \
    2fca8b443c92510f1483a883f60061ad09b46b978b2631c807cd873a47ec260d
chmod +x "$work/appimagetool"

app="$work/AppDir"
install -Dm755 "$program" "$app/usr/bin/plotter-studio"
install -Dm644 "$root/packaging/linux/plotter-studio.desktop" "$app/plotter-studio.desktop"
install -Dm644 "$root/crates/app/assets/icon.svg" "$app/plotter-studio.svg"
install -Dm644 "$root/LICENSE" "$app/usr/share/doc/plotter-studio/LICENSE"
for file in "$root"/crates/core/models/LIZENZ-*; do
    install -Dm644 "$file" "$app/usr/share/doc/plotter-studio/$(basename "$file")"
done
ln -s usr/bin/plotter-studio "$app/AppRun"
ln -s plotter-studio.svg "$app/.DirIcon"

mkdir -p "$(dirname "$output")"
# Works without FUSE, which build machines lack.
ARCH=x86_64 "$work/appimagetool" --appimage-extract-and-run --no-appstream \
    --runtime-file "$work/runtime" "$app" "$output"
