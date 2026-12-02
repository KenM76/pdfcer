"""Writes fixtures/synthetic/peak-memory/: progressive four-component JPEGs
for pdfcer-image-codec's peak-memory test (jpeg-encoder's progressive CMYK
is refused by zune-jpeg, so these come from Pillow). Pixels are a ramp this
project chose. Developer-machine only; needs Pillow (verified 12.1.0).

    python tools/gen-peak-memory-fixtures.py
"""

from pathlib import Path

from PIL import Image

OUT = Path(__file__).resolve().parent.parent / "fixtures" / "synthetic" / "peak-memory"
W, H = 1200, 1000


def ramp() -> Image.Image:
    img = Image.new("CMYK", (W, H))
    px = img.load()
    for y in range(H):
        for x in range(W):
            px[x, y] = (x * 255 // W, y * 255 // H, 128, (x + y) * 255 // (W + H))
    return img


def main() -> None:
    OUT.mkdir(parents=True, exist_ok=True)
    img = ramp()
    for name, subsampling in (("444", 0), ("420", 2)):
        path = OUT / f"cmyk-progressive-{name}.jpg"
        img.save(path, "JPEG", quality=50, progressive=True, subsampling=subsampling)
        print(path.name, path.stat().st_size)


if __name__ == "__main__":
    main()
