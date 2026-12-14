#!/bin/sh
set -eu
src=$(cd "$(dirname "$0")" && pwd)
bin=/usr/bin
share=/usr/share
rule=/etc/udev/rules.d/70-8bitdo-u2.rules
echo "Installing u2gui and u2ctl system-wide (needs sudo)"
sudo install -Dm 755 "$src/u2gui" "$bin/u2gui"
sudo install -Dm 755 "$src/u2ctl" "$bin/u2ctl"
sudo install -Dm 644 "$src/u2gui.svg" "$share/icons/hicolor/scalable/apps/u2gui.svg"
sed "s|@BIN@|$bin|g" "$src/u2gui.desktop" | sudo install -Dm 644 /dev/stdin "$share/applications/u2gui.desktop"
if ! cmp -s "$src/70-8bitdo-u2.rules" "$rule"; then
    sudo install -Dm 644 "$src/70-8bitdo-u2.rules" "$rule"
    sudo udevadm control --reload
    sudo udevadm trigger --action=add --subsystem-match=hidraw
fi
command -v update-desktop-database >/dev/null && sudo update-desktop-database -q "$share/applications" || true
command -v gtk-update-icon-cache >/dev/null && sudo gtk-update-icon-cache -q "$share/icons/hicolor" 2>/dev/null || true
data="${XDG_DATA_HOME:-$HOME/.local/share}"
for old in "$HOME/.local/bin/u2gui" "$HOME/.local/bin/u2ctl" "$data/applications/u2gui.desktop" "$data/icons/hicolor/scalable/apps/u2gui.svg"; do
    if [ -e "$old" ]; then
        rm -f "$old"
        echo "Removed the old per-user copy $old"
    fi
done
echo "Installed u2gui and u2ctl in $bin"
