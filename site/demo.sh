#!/bin/sh
# Shows ditch-windows with made-up data, and leaves nothing behind:
#   curl -fsSL https://mithun-srinivasan.github.io/ditch-windows/demo.sh | sh
# It installs nothing, and does not read or change any of your files.
set -eu

# Everything is in a function, so a download that breaks off runs nothing.
main() {
    [ "$(uname -s)" = Linux ] || fail 'This demo is for Linux. There is another one for Windows.'
    case "$(uname -m)" in
        x86_64 | amd64) arch=x64 ;;
        aarch64 | arm64) arch=arm64 ;;
        *) fail "There is no download for $(uname -m) yet." ;;
    esac
    file="ditch-windows-linux-$arch.tar.gz"
    base=https://github.com/mithun-srinivasan/ditch-windows/releases/latest/download
    tmp=$(mktemp -d)
    trap 'rm -rf "$tmp"' EXIT
    trap 'exit 130' INT TERM

    echo 'Getting the demo ready. Nothing is installed.'
    curl -fsSL --proto '=https' -o "$tmp/$file" "$base/$file"
    curl -fsSL --proto '=https' -o "$tmp/SHA256SUMS" "$base/SHA256SUMS"
    (cd "$tmp" && grep " [ *]\{0,1\}$file\$" SHA256SUMS | sha256sum -c - >/dev/null) ||
        fail 'The download does not match its checksum. Nothing was started.'
    tar -xzf "$tmp/$file" -C "$tmp" ditch-windows

    export DITCH_WINDOWS_HOME="$tmp/state"
    # The script itself arrives through standard input, so ask the terminal.
    if [ -t 1 ] && (: </dev/tty) 2>/dev/null; then
        "$tmp/ditch-windows" demo --interactive </dev/tty
    else
        "$tmp/ditch-windows" demo --apply
    fi
    echo
    echo 'That was the demo. Everything it used has been deleted.'
    echo 'Get the real one: https://mithun-srinivasan.github.io/ditch-windows/'
}

fail() {
    echo "$1" >&2
    exit 1
}

main
