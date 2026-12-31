"""Drives the full-screen interface through a real Windows terminal (ConPTY).

Runs on CI only: it starts the real program.
"""

import os
import shutil
import sys
import tempfile
import threading
import time

import pyte
import winpty

EXE = os.path.abspath(sys.argv[1])


def session(args, steps, env):
    """Each step waits for some text, then types keys, or prints with None."""
    proc = winpty.PtyProcess.spawn([EXE, *args], dimensions=(30, 100), env={**os.environ, **env})
    screen = pyte.Screen(100, 30)
    stream = pyte.Stream(screen)

    def read():
        """Feeds the program's output to the virtual screen until it ends."""
        while True:
            try:
                stream.feed(proc.read(65536))
            except Exception:
                return

    threading.Thread(target=read, daemon=True).start()

    def text():
        """What is on the screen now."""
        return "\n".join(line.rstrip() for line in list(screen.display))

    for want, keys in steps:
        start = time.time()
        while want not in text():
            if time.time() - start > 60:
                proc.terminate(force=True)
                sys.exit(f"timed out waiting for {want!r}. Screen:\n{text()}")
            time.sleep(0.1)
        time.sleep(0.3)
        if keys is None:
            print(f"--- {want}\n" + "\n".join(x for x in text().split("\n") if x.strip()))
            continue
        for key in keys:
            proc.write(key)
            time.sleep(0.05)
    start = time.time()
    while proc.isalive():
        if time.time() - start > 20:
            proc.terminate(force=True)
            sys.exit("the program did not exit after q")
        time.sleep(0.1)


def demo():
    """Backs up, restores and verifies in the demo, using only the keyboard."""
    session(
        ["demo", "-i"],
        [
            ("No backups yet", "b"),
            ("What should be saved", "\r"),
            ("Backed up", None),
            ("Backed up", "\r"),
            ("Last backup", "r"),
            ("Choose a backup", "\r"),
            ("Preview:", None),
            ("Preview:", "\r"),
            ("Restore to this PC", "y"),
            ("Restore finished", None),
            ("Restore finished", "\r"),
            ("Last backup", "v"),
            ("healthy", "q"),
        ],
        {},
    )


def first_run():
    """Sets up a new location and passphrase, then opens it again."""
    base = tempfile.mkdtemp()
    repo = os.path.join(base, "repo")
    env = {"DITCH_WINDOWS_HOME": os.path.join(base, "state"), "RESTIC_PASSWORD": ""}
    session(
        [],
        [
            ("Where should your backups go", "\x15" + repo),
            ("repo", "\r"),
            ("same drive as Windows", "\r"),
            ("Enter your backup passphrase", "secret one\r"),
            ("Create a passphrase", "secret one\r"),
            ("Type it once more", "secret one\r"),
            ("No backups yet", "s"),
            ("Existing files", "j\r"),
            ("keep existing, skip", "q"),
        ],
        env,
    )
    session(
        [],
        [
            ("Enter your backup passphrase", "wrong\r"),
            ("does not open", "secret one\r"),
            ("No backups yet", "q"),
        ],
        env,
    )
    with open(os.path.join(base, "state", "config.yaml"), encoding="utf-8") as f:
        assert "conflict_mode: skip" in f.read()
    shutil.rmtree(base, ignore_errors=True)


demo()
first_run()
print("terminal interface: ok")
