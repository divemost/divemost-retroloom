#!/bin/sh
# Installs Retroloom for the current user: no root needed.
#   ./install.sh              install or update
#   ./install.sh --uninstall  remove it again (settings, backups and logs stay)
set -eu

here=$(cd "$(dirname "$0")" && pwd)
data=${XDG_DATA_HOME:-$HOME/.local/share}
bin=$HOME/.local/bin
app=$data/retroloom
desktop=$data/applications/retroloom.desktop
icons=$data/icons/hicolor

if [ "${1:-}" = "--uninstall" ]; then
    rm -f "$bin/retroloom" "$desktop" "$icons/256x256/apps/retroloom.png" "$icons/scalable/apps/retroloom.svg"
    # Retroloom keeps its settings in this folder too, so remove only what was
    # installed here. The folder goes only if nothing else is left in it.
    rm -f "$app/retroloom" "$app/LICENSE" "$app/PLAYBACK-LICENSES.txt"
    rm -rf "$app/fonts"
    rmdir "$app" 2>/dev/null || true
    echo "Retroloom removed. Your settings, libraries, backups and logs were not touched."
    exit 0
fi

mkdir -p "$bin" "$app" "$data/applications" "$icons/256x256/apps" "$icons/scalable/apps"
cp "$here/retroloom" "$app/retroloom"
chmod 755 "$app/retroloom"
cp "$here/LICENSE" "$here/PLAYBACK-LICENSES.txt" "$app/"
cp -R "$here/fonts" "$app/"
ln -sf "$app/retroloom" "$bin/retroloom"
cp "$here/retroloom.png" "$icons/256x256/apps/retroloom.png"
cp "$here/retroloom.svg" "$icons/scalable/apps/retroloom.svg"
# The menu entry needs the full path: ~/.local/bin isn't always on PATH.
sed "s|^Exec=retroloom$|Exec=$app/retroloom|" "$here/retroloom.desktop" >"$desktop"
if command -v update-desktop-database >/dev/null 2>&1; then
    update-desktop-database "$data/applications" || true
fi
echo "Retroloom installed. Start it from your applications menu or run: $bin/retroloom"
