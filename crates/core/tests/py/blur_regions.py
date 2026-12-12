"""Blur rectangles of a picture (used to hide real drive labels / serials / share names in guide pictures).

Usage: python blur_regions.py <png> x0,y0,x1,y1 [x0,y0,x1,y1 ...]
The file is rewritten in place. Coordinates are for the 1280x800 window pictures.
"""
import sys

from PIL import Image, ImageFilter


def main():
    path = sys.argv[1]
    img = Image.open(path).convert("RGB")
    for box in sys.argv[2:]:
        x0, y0, x1, y1 = [int(v) for v in box.split(",")]
        region = img.crop((x0, y0, x1, y1)).filter(ImageFilter.GaussianBlur(9))
        img.paste(region, (x0, y0))
    img.save(path)


if __name__ == "__main__":
    main()
