#!/bin/bash
# Restores with the real tools of a Linux desktop and checks what they did.
# This INSTALLS SOFTWARE and changes the system, so it only runs on CI, where
# tests/linux.rs starts it. Arguments: program, backup folder, new home folder.
set -euo pipefail
[ -n "${CI:-}" ] || { echo 'This script changes the PC it runs on. It is for CI only.' >&2; exit 1; }
exe=$1 repo=$2 home=$3
check() { if eval "$2"; then echo "ok: $1"; else echo "FAILED: $1" >&2; exit 1; fi; }

sudo apt-get update -qq
sudo DEBIAN_FRONTEND=noninteractive apt-get install -y -qq \
    network-manager flatpak dbus gsettings-desktop-schemas libglib2.0-bin dconf-gsettings-backend fontconfig >/dev/null
sudo systemctl start NetworkManager

# A person at the desktop may add networks; a CI job has to use sudo for it.
mkdir -p "$home/bin"
printf '#!/bin/sh\nexec sudo /usr/bin/nmcli "$@"\n' > "$home/bin/nmcli"
chmod +x "$home/bin/nmcli"
export HOME=$home PATH="$home/bin:$PATH" XDG_CURRENT_DESKTOP=GNOME DITCH_WINDOWS_HOME="$home/state"
unset XDG_DATA_HOME XDG_CONFIG_HOME

cat > "$home/session.sh" <<'S'
set -eu
"$1" restore --apply --yes --repo "$2"
gsettings get org.gnome.desktop.interface color-scheme > "$HOME/scheme"
gsettings get org.gnome.desktop.background picture-uri > "$HOME/picture"
S
dbus-run-session -- bash "$home/session.sh" "$exe" "$repo"

check 'dark mode is on' "grep -q prefer-dark '$home/scheme'"
check 'the wallpaper is set' "grep -q restored/wallpaper.jpg '$home/picture'"
check 'the network is known' "sudo nmcli -g 802-11-wireless.ssid connection show id Home | grep -qx Home"
check 'its password is saved' "sudo nmcli -s -g 802-11-wireless-security.psk connection show id Home | grep -qx 'secret pass'"
check 'the app is installed' "flatpak list --user --app --columns=application | grep -qx org.telegram.desktop"
check 'the font is found' "fc-list | grep -q '$home/.local/share/fonts/Demo.ttf'"

echo 'Restoring again must not add anything twice'
"$exe" restore --apply --yes --only wifi --repo "$repo" | tee "$home/again"
check 'known networks are left alone' "grep -q '0 networks added, 1 already there' '$home/again'"
sudo nmcli connection delete id Home >/dev/null
echo 'linux desktop: ok'
