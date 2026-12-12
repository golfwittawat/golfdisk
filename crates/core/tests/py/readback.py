"""Independent reader used by the export tests (T-Q4).

Usage: python readback.py <csv|xml|html|txt|xlsx> <file>
Prints one line per row, cells separated by TAB, each cell as "<type>:<value>" with
backslash, tab, CR and LF escaped. Meta lines start with "@".
Only standard library + openpyxl; nothing here shares code with GolfDisk.
"""
import sys


def esc(s):
    return s.replace("\\", "\\\\").replace("\t", "\\t").replace("\r", "\\r").replace("\n", "\\n")


def out(cells):
    print("\t".join(cells))


def meta(k, v):
    print("@" + k + "\t" + esc(str(v)))


def s(v):
    return "s:" + esc(v)


def width(ch):
    import unicodedata

    if unicodedata.combining(ch) or unicodedata.category(ch) in ("Mn", "Me", "Cf"):
        return 0
    return 2 if unicodedata.east_asian_width(ch) in ("W", "F") else 1


def read_csv(path):
    raw = open(path, "rb").read()
    meta("BOM", raw[:3] == b"\xef\xbb\xbf")
    meta("CRLF", b"\r\n" in raw)
    import csv, io

    text = raw.decode("utf-8-sig")
    for row in csv.reader(io.StringIO(text, newline="")):
        out([s(c) for c in row])


def read_xml(path):
    import xml.etree.ElementTree as ET

    root = ET.parse(path).getroot()
    meta("ROOT", root.tag)
    meta("TITLE", root.get("title"))
    first = True
    for row in root.findall("row"):
        fields = row.findall("field")
        if first:
            meta("FIELDS", "|".join(f.get("name") for f in fields))
            first = False
        out([s(f.text or "") for f in fields])


def read_html(path):
    from html.parser import HTMLParser

    raw = open(path, "rb").read().decode("utf-8")
    meta("DOCTYPE", raw.lstrip().lower().startswith("<!doctype html"))
    meta("CHARSET", 'charset="utf-8"' in raw.lower())
    meta("EXTERNAL", ("http://" in raw) or ("https://" in raw) or ("<script" in raw.lower()) or ("<link" in raw.lower()) or ("src=" in raw.lower()))

    class P(HTMLParser):
        def __init__(self):
            super().__init__(convert_charrefs=True)
            self.rows, self.cur, self.cell, self.title, self.in_title = [], None, None, "", False

        def handle_starttag(self, tag, attrs):
            if tag == "tr":
                self.cur = []
            elif tag in ("td", "th"):
                self.cell = ""
            elif tag == "title":
                self.in_title = True

        def handle_endtag(self, tag):
            if tag in ("td", "th"):
                self.cur.append((tag, self.cell))
                self.cell = None
            elif tag == "tr":
                self.rows.append(self.cur)
                self.cur = None
            elif tag == "title":
                self.in_title = False

        def handle_data(self, d):
            if self.cell is not None:
                self.cell += d
            elif self.in_title:
                self.title += d

    p = P()
    p.feed(raw)
    meta("TITLE", p.title)
    for r in p.rows:
        out([("h:" if t == "th" else "s:") + esc(v) for t, v in r])


def read_txt(path):
    raw = open(path, "rb").read()
    meta("BOM", raw[:3] == b"\xef\xbb\xbf")
    lines = raw.decode("utf-8-sig").replace("\r\n", "\n").split("\n")
    if lines and lines[-1] == "":
        lines.pop()
    meta("TITLE", lines[0])
    meta("UNDERLINE", lines[1])
    header, sep, rows = lines[2], lines[3], lines[4:]
    widths = [len(seg) for seg in sep.split("  ")]
    meta("WIDTHS", ",".join(map(str, widths)))

    def split(line):
        cells, i = [], 0
        for w in widths:
            acc, buf = 0, ""
            while i < len(line) and acc < w:
                ch = line[i]
                cw = width(ch)
                if acc + cw > w:
                    break
                buf += ch
                acc += cw
                i += 1
            # consume zero-width marks that follow the last char of the cell
            while i < len(line) and width(line[i]) == 0:
                buf += line[i]
                i += 1
            cells.append(buf)
            i += 2  # two-space gutter
        return cells

    out([("h:" + esc(c.strip())) for c in split(header)])
    for r in rows:
        out([("s:" + esc(c.strip())) for c in split(r)])
        # total width never exceeds the separator width
        meta("ROWWIDTH_OK", sum(width(c) for c in r) <= sum(widths) + 2 * (len(widths) - 1))


def read_xlsx(path):
    import datetime
    import openpyxl

    wb = openpyxl.load_workbook(path)
    ws = wb.active
    meta("SHEET", ws.title)
    meta("FREEZE", ws.freeze_panes)
    meta("FILTER", ws.auto_filter.ref)
    meta("BOLDHEAD", all(c.font.bold for c in ws[1]))
    for row in ws.iter_rows():
        cells = []
        for c in row:
            v = c.value
            if v is None:
                cells.append("e:")
            elif isinstance(v, datetime.datetime):
                cells.append("d:" + v.strftime("%Y-%m-%d %H:%M:%S"))
            elif isinstance(v, bool):
                cells.append("b:" + str(v))
            elif isinstance(v, (int, float)):
                cells.append("n:" + repr(v))
            else:
                cells.append(("s:" if c.data_type != "f" else "f:") + esc(str(v)))
        out(cells)
    # numeric format of first data row
    if ws.max_row >= 2:
        meta("NUMFMT", "|".join(c.number_format for c in ws[2]))


def local_times(args):
    import datetime

    for a in args:
        t = int(a)
        print("" if t == 0 else datetime.datetime.fromtimestamp(t).strftime("%Y-%m-%d %H:%M:%S"))


if __name__ == "__main__":
    sys.stdout.reconfigure(encoding="utf-8", newline="\n")
    mode = sys.argv[1]
    if mode == "times":
        local_times(sys.argv[2:])
    else:
        {"csv": read_csv, "xml": read_xml, "html": read_html, "txt": read_txt, "xlsx": read_xlsx}[mode](sys.argv[2])
