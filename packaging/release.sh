#!/bin/bash
# Run this once CI has published a release:
#   packaging/release.sh 1.2.3
# It builds the Debian packages from the released programs, adds them to the
# release, and updates the files for Arch and Scoop. Commit those afterwards.
# Needs gh (signed in), python3 and sha256sum.
set -euo pipefail
version=${1:?usage: packaging/release.sh VERSION}
cd "$(dirname "$0")/.."
python=$(command -v python3 || command -v python)
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

gh release download "v$version" -D "$work"
(cd "$work" && sha256sum -c SHA256SUMS)

"$python" - "$work" "$version" <<'P'
import hashlib
import re
import subprocess
import sys
import tarfile
from pathlib import Path

work, version = Path(sys.argv[1]), sys.argv[2]
sums = {}
for line in (work / "SHA256SUMS").read_text().splitlines():
    value, name = line.split()
    sums[name.lstrip("*")] = value

# Debian: the static Linux programs in a package.
for ours, theirs in (("x64", "amd64"), ("arm64", "arm64")):
    with tarfile.open(work / f"ditch-windows-linux-{ours}.tar.gz") as archive:
        (work / ours).write_bytes(archive.extractfile("ditch-windows").read())
    subprocess.run(
        [sys.executable, "packaging/deb.py", work / ours, version, theirs, work], check=True
    )

# Arch: the version and three checksums. The icon comes from the release's tag.
subprocess.run(["git", "fetch", "--quiet", "--tags"], check=True)
icon = subprocess.run(
    ["git", "show", f"v{version}:site/icon.svg"], capture_output=True, check=True
).stdout
path = Path("packaging/arch/PKGBUILD")
text = path.read_text(encoding="utf-8")
for name, value in (
    ("pkgver", version),
    ("pkgrel", "1"),
    ("sha256sums", f"('{hashlib.sha256(icon).hexdigest()}')"),
    ("sha256sums_x86_64", f"('{sums['ditch-windows-linux-x64.tar.gz']}')"),
    ("sha256sums_aarch64", f"('{sums['ditch-windows-linux-arm64.tar.gz']}')"),
):
    text, found = re.subn(rf"(?m)^{name}=.*$", f"{name}={value}", text)
    assert found == 1, name
path.write_bytes(text.encode())

# Scoop: the version, two addresses and their checksums.
path = Path("packaging/scoop/ditch-windows.json")
text = path.read_text(encoding="utf-8")
old = re.search(r'"version": "(.+?)"', text)[1]
text = text.replace(f'"version": "{old}"', f'"version": "{version}"')
text = text.replace(f"/v{old}/", f"/v{version}/")
values = iter([sums["ditch-windows-x64.zip"], sums["ditch-windows-arm64.zip"]])
text = re.sub(r'(?<="hash": ")[0-9a-f]{64}', lambda _: next(values), text)
path.write_bytes(text.encode())
P

# The checksums go last, so that they always describe what is there.
(cd "$work" && sha256sum ditch-windows*.zip ditch-windows*.tar.gz ditch-windows_*.deb |
    sed 's/ \*/  /' > SHA256SUMS)
gh release upload "v$version" "$work"/*.deb --clobber
gh release upload "v$version" "$work/SHA256SUMS" --clobber
git --no-pager diff --stat -- packaging
echo 'Done. Commit packaging/ now.'
