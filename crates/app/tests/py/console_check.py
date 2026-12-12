"""T-Q4 helper: run GolfDisk.exe in a REAL console (no pipe) and read what appeared on screen.

GolfDisk.exe is a Windows-subsystem program: with no redirection its text only shows up if it
attaches to the parent console. This script opens a new console, runs the exe there with
inherited (unredirected) standard handles, then reads the console screen buffer.

Usage: python console_check.py <exe> <out.txt> <arg> [<arg> ...]    (one run; args are the exe's)
Writes the screen text to <out.txt>.
"""
import ctypes
import subprocess
import sys

CREATE_NEW_CONSOLE = 0x10


class COORD(ctypes.Structure):
    _fields_ = [("X", ctypes.c_short), ("Y", ctypes.c_short)]


def inner(exe, out, args):
    k = ctypes.windll.kernel32
    subprocess.run([exe] + args)  # no stdout/stderr redirection on purpose
    h = k.GetStdHandle(-11)
    rows = 40
    width = 160
    buf = ctypes.create_unicode_buffer(width)
    n = ctypes.c_ulong()
    lines = []
    for y in range(rows):
        k.ReadConsoleOutputCharacterW(h, buf, width, COORD(0, y), ctypes.byref(n))
        lines.append(buf.value[:width].rstrip())
    open(out, "w", encoding="utf-8").write("\n".join(lines))


if __name__ == "__main__":
    if sys.argv[1] == "inner":
        inner(sys.argv[2], sys.argv[3], sys.argv[4:])
    else:
        p = subprocess.Popen([sys.executable, __file__, "inner"] + sys.argv[1:], creationflags=CREATE_NEW_CONSOLE)
        p.wait()
