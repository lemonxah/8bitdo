#!/bin/sh
set -eu
sudo rm -f /usr/bin/u2gui /usr/bin/u2ctl /usr/share/applications/u2gui.desktop /usr/share/icons/hicolor/scalable/apps/u2gui.svg /etc/udev/rules.d/70-8bitdo-u2.rules
sudo udevadm control --reload
command -v update-desktop-database >/dev/null && sudo update-desktop-database -q /usr/share/applications || true
echo "Removed u2gui and u2ctl"
