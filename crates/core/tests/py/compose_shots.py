"""T-Q5 helper: put the GolfDisk window picture next to the mockup picture, with captions.

Usage: python compose_shots.py <app.png> <mockup.png> <out.png> <caption>
Pillow only. The picture sizes are reported so a size mismatch is visible, not hidden.
"""
import sys

from PIL import Image, ImageDraw


def main():
    app_p, mock_p, out_p, caption = sys.argv[1:5]
    a = Image.open(app_p).convert("RGB")
    m = Image.open(mock_p).convert("RGB")
    h = max(a.height, m.height)
    bar = 28
    canvas = Image.new("RGB", (a.width + m.width + 12, h + bar), (120, 120, 120))
    canvas.paste(a, (0, bar))
    canvas.paste(m, (a.width + 12, bar))
    d = ImageDraw.Draw(canvas)
    d.text((6, 8), "GolfDisk  %dx%d  |  %s" % (a.width, a.height, caption), fill=(255, 255, 255))
    d.text((a.width + 18, 8), "mockup (flat)  %dx%d" % (m.width, m.height), fill=(255, 255, 255))
    canvas.save(out_p)
    print("%s %dx%d vs %dx%d" % (out_p, a.width, a.height, m.width, m.height))


if __name__ == "__main__":
    main()
