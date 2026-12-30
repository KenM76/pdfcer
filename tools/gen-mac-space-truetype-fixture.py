#!/usr/bin/env python3
"""Fixture: a nonsymbolic TrueType whose only cmap is `(1,0)`, showing a space.

Mac OS Roman names `space` at two codes, 32 and 202 (ISO 32000-1 Annex D).
The font's `(1,0)` table (format 6) has the glyph at 32 and glyph 0 at 202; `.notdef` is an inked box and
`post` carries no names. A reader that looks `space` up at 202 and stops there
paints the box.

Output: fixtures/synthetic/text/truetype-mac-space-twice.pdf
"""

from __future__ import annotations

import io
import pathlib

OUT = (
    pathlib.Path(__file__).resolve().parent.parent
    / "fixtures"
    / "synthetic"
    / "text"
    / "truetype-mac-space-twice.pdf"
)


def build_font() -> bytes:
    from fontTools.fontBuilder import FontBuilder
    from fontTools.pens.ttGlyphPen import TTGlyphPen
    from fontTools.ttLib import TTFont
    from fontTools.ttLib.tables._c_m_a_p import CmapSubtable

    order = [".notdef", "space"]
    fb = FontBuilder(1000, isTTF=True)
    fb.setupGlyphOrder(order)
    pen = TTGlyphPen(None)
    for x, y in [(100, 0), (700, 0), (700, 700), (100, 700)]:
        (pen.moveTo if (x, y) == (100, 0) else pen.lineTo)((x, y))
    pen.closePath()
    fb.setupGlyf({".notdef": pen.glyph(), "space": TTGlyphPen(None).glyph()})
    fb.setupHorizontalMetrics({".notdef": (1000, 100), "space": (500, 0)})
    fb.setupHorizontalHeader(ascent=800, descent=-200)
    fb.setupNameTable({"familyName": "pdfcerMacSpace", "styleName": "Regular"})
    fb.setupCharacterMap({0x20: "space"})
    fb.setupOS2(sTypoAscender=800, sTypoDescender=-200)
    fb.setupPost()
    font = fb.font
    mac = CmapSubtable.newSubtable(6)
    mac.platformID, mac.platEncID, mac.language = 1, 0, 0
    # Format 6 is a dense run: every code from 32 to 222 has an entry, and
    # the ones between are glyph 0.
    mac.cmap = {32: "space", 222: "space"}
    font["cmap"].tables = [mac]
    font["post"].formatType = 3.0
    buf = io.BytesIO()
    font.save(buf)

    back = TTFont(io.BytesIO(buf.getvalue()))
    tables = back["cmap"].tables
    assert [(t.platformID, t.platEncID, t.format) for t in tables] == [(1, 0, 6)]
    gid = {code: back.getGlyphID(name) for code, name in tables[0].cmap.items()}
    assert gid[32] == 1 and gid.get(202, 0) == 0
    assert back["glyf"][back.getGlyphName(0)].numberOfContours == 1
    return buf.getvalue()


def stream(body: bytes, extra: str = "") -> bytes:
    return f"<< /Length {len(body)}{extra} >>\nstream\n".encode() + body + b"\nendstream"


def build_pdf() -> bytes:
    ttf = build_font()
    objects = [
        b"<< /Type /Catalog /Pages 2 0 R >>",
        b"<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
        b"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 100 100] "
        b"/Resources << /Font << /F1 5 0 R >> >> /Contents 4 0 R >>",
        stream(b"BT /F1 100 Tf 0 10 Td ( ) Tj ET\n"),
        b"<< /Type /Font /Subtype /TrueType /BaseFont /AAAAAA+pdfcerMacSpace "
        b"/FirstChar 32 /LastChar 32 /Widths [500] /Encoding /MacRomanEncoding "
        b"/FontDescriptor 6 0 R >>",
        b"<< /Type /FontDescriptor /FontName /AAAAAA+pdfcerMacSpace /Flags 32 "
        b"/FontBBox [0 -200 1000 800] /ItalicAngle 0 /Ascent 800 /Descent -200 "
        b"/CapHeight 700 /StemV 80 /FontFile2 7 0 R >>",
        stream(ttf, f" /Length1 {len(ttf)}"),
    ]
    out = bytearray(b"%PDF-1.7\n%\xe2\xe3\xcf\xd3\n")
    offsets = []
    for num, body in enumerate(objects, 1):
        offsets.append(len(out))
        out += f"{num} 0 obj\n".encode() + body + b"\nendobj\n"
    xref_at = len(out)
    out += f"xref\n0 {len(objects) + 1}\n0000000000 65535 f \n".encode()
    for off in offsets:
        out += f"{off:010d} 00000 n \n".encode()
    out += (
        f"trailer\n<< /Size {len(objects) + 1} /Root 1 0 R >>\n"
        f"startxref\n{xref_at}\n%%EOF\n"
    ).encode()
    return bytes(out)


def main() -> int:
    OUT.write_bytes(build_pdf())
    print(f"wrote {OUT}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
