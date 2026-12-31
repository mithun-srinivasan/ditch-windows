"""Builds a .deb package for Debian, Ubuntu, Linux Mint and the like.

    python3 packaging/deb.py PROGRAM VERSION amd64|arm64 OUTPUT_FOLDER

The program is linked statically, so it needs no libraries. Only the standard
library is used here, so the package can be built on any system.
"""

import hashlib
import io
import lzma
import sys
import tarfile
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent


def archive(files):
    """A .tar.xz with every folder, owned by root, and the same every time."""
    raw = io.BytesIO()
    with tarfile.open(fileobj=raw, mode="w", format=tarfile.GNU_FORMAT) as tar:
        folders = {str(p) for name, _, _ in files for p in Path(name).parents}
        for folder in sorted(Path(f).as_posix() for f in folders):
            info = tarfile.TarInfo("./" if folder == "." else f"./{folder}/")
            info.type, info.mode = tarfile.DIRTYPE, 0o755
            info.uname = info.gname = "root"
            tar.addfile(info)
        for name, data, mode in files:
            info = tarfile.TarInfo(f"./{name}")
            info.size, info.mode = len(data), mode
            info.uname = info.gname = "root"
            tar.addfile(info, io.BytesIO(data))
    return lzma.compress(raw.getvalue())


def member(name, data):
    """One file of the outer `ar` archive."""
    header = f"{name:<16}{0:<12}{0:<6}{0:<6}{'100644':<8}{len(data):<10}`\n"
    return header.encode() + data + (b"\n" if len(data) % 2 else b"")


def main():
    """Collects the files, describes the package, and writes it."""
    program, version, arch, out = sys.argv[1:]
    license_text = (ROOT / "LICENSE").read_bytes().replace(b"\r\n", b"\n")
    desktop = (ROOT / "packaging/ditch-windows.desktop").read_bytes()
    files = [
        ("usr/bin/ditch-windows", Path(program).read_bytes(), 0o755),
        ("usr/share/applications/ditch-windows.desktop", desktop.replace(b"\r\n", b"\n"), 0o644),
        ("usr/share/doc/ditch-windows/copyright", license_text, 0o644),
        (
            "usr/share/icons/hicolor/scalable/apps/ditch-windows.svg",
            (ROOT / "site/icon.svg").read_bytes(),
            0o644,
        ),
    ]
    size = sum(len(data) for _, data, _ in files) // 1024 + 1
    control = f"""Package: ditch-windows
Version: {version}
Architecture: {arch}
Maintainer: Mithun Srinivasan <mithun-srinivasan@users.noreply.github.com>
Installed-Size: {size}
Depends: ca-certificates, curl, bzip2
Recommends: flatpak, network-manager
Section: utils
Priority: optional
Homepage: https://mithun-srinivasan.github.io/ditch-windows/
Description: leave Windows for Linux and keep your stuff
 Restores apps, Wi-Fi networks, fonts, theme and files on Linux from an
 encrypted backup that was made on Windows with the same program.
"""
    sums = "".join(f"{hashlib.md5(data).hexdigest()}  {name}\n" for name, data, _ in files)
    package = b"!<arch>\n"
    package += member("debian-binary", b"2.0\n")
    package += member(
        "control.tar.xz",
        archive([("control", control.encode(), 0o644), ("md5sums", sums.encode(), 0o644)]),
    )
    package += member("data.tar.xz", archive(files))
    target = Path(out) / f"ditch-windows_{version}_{arch}.deb"
    target.write_bytes(package)
    print(target)


main()
