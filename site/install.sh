#!/bin/sh
# Installs ditch-windows for the current user:
#   curl -fsSL https://mithun-srinivasan.github.io/ditch-windows/install.sh | sh
# No root needed. To uninstall, delete ~/.local/bin/ditch-windows.
set -eu

# Everything is in a function, so a download that breaks off runs nothing.
main() {
    [ "$(uname -s)" = Linux ] || fail 'This is the installer for Linux.'
    case "$(uname -m)" in
        x86_64 | amd64) arch=x64 ;;
        aarch64 | arm64) arch=arm64 ;;
        *) fail "There is no download for $(uname -m) yet." ;;
    esac
    file="ditch-windows-linux-$arch.tar.gz"
    base=https://github.com/mithun-srinivasan/ditch-windows/releases/latest/download
    dir="$HOME/.local/bin"
    tmp=$(mktemp -d)
    trap 'rm -rf "$tmp"' EXIT

    echo "Downloading $file"
    curl -fsSL --proto '=https' -o "$tmp/$file" "$base/$file"
    curl -fsSL --proto '=https' -o "$tmp/SHA256SUMS" "$base/SHA256SUMS"
    (cd "$tmp" && grep " [ *]\{0,1\}$file\$" SHA256SUMS | sha256sum -c - >/dev/null) ||
        fail 'The download does not match its checksum. Nothing was installed.'
    tar -xzf "$tmp/$file" -C "$tmp" ditch-windows
    mkdir -p "$dir"
    install -m 755 "$tmp/ditch-windows" "$dir/ditch-windows"

    echo "Installed to $dir"
    case ":$PATH:" in
        *":$dir:"*) echo 'Run ditch-windows to start.' ;;
        *) echo "Run $dir/ditch-windows to start. After your next login, ditch-windows may be enough." ;;
    esac
}

fail() {
    echo "$1" >&2
    exit 1
}

main
