#!/usr/bin/env python3
"""Generate fixtures/synthetic/fontmap/: one page per code-to-glyph route a
font program can take, each drawn with a synthetic face built here
(docs/LEGAL.md §5). Every face holds two glyphs besides .notdef: LOW, a box
in the bottom half of the em (0-300), and HIGH, a box in the top half
(500-800), so a test can tell which glyph painted by where the ink is.

- afii-names.pdf: nonsymbolic TrueType, /Differences [200 /afii10017
  /afii10018] over WinAnsi; the (3,1) cmap maps U+0410 -> LOW and U+0411 ->
  HIGH and there is no post glyph-name table, so the names reach the glyphs
  only through the Adobe Glyph List (ISO 32000-1 9.6.6.4). Shows code 200.
- ligature-names.pdf: the same over /ffi /ffl, U+FB03 -> LOW and U+FB04 ->
  HIGH: ligature names outside the standard Latin set. Shows code 200.
- otf-cid-charset.pdf: Type0 / Identity-H over CIDFontType0 whose
  /FontFile3 /OpenType wraps a CID-keyed CFF; its charset gives LOW CID 300
  and HIGH CID 7000, and the cmap has no subtables, so only the charset maps
  a CID to a glyph (ISO 32000-1 9.7.4.2). Shows CID 300.
- cff-arith.pdf: Type1 over /FontFile3 /Type1C whose glyph A is LOW drawn
  with every coordinate computed by the Type 2 arithmetic, storage and
  conditional operators (Adobe TN5177 4.4-4.6). Shows "A".
- symbolic-3-1-cmap.pdf: symbolic TrueType, /Encoding /Identity-H (not a
  simple-font encoding), whose only cmap subtable is (3,1) keyed by the raw
  codes 0x18 (LOW) and 0x19 (HIGH): no (3,0) or (1,0) for 9.6.6.4's
  symbolic route. Shows code 0x18.

Run: python tools/gen-font-mapping-fixtures.py (needs fontTools)
"""

import io
from pathlib import Path

from fontTools.cffLib import CFFFontSet, FDArrayIndex, FDSelect, FontDict
from fontTools.fontBuilder import FontBuilder
from fontTools.misc.psCharStrings import T2CharString
from fontTools.pens.ttGlyphPen import TTGlyphPen
from fontTools.ttLib.tables.DefaultTable import DefaultTable

OUT = Path(__file__).resolve().parent.parent / "fixtures/synthetic/fontmap"
LOW, HIGH = (0, 300), (500, 800)
FLAGS = {"afii": 32, "cid": 4, "arith": 32}


class NoBBoxes:
    """compile() options: keep the FontBBox as written."""

    recalcBBoxes = False


def stream(extra: bytes, data: bytes) -> bytes:
    return b"<< %s/Length %d >>\nstream\n" % (extra, len(data)) + data + b"\nendstream"


def assemble(bodies: list[bytes]) -> bytes:
    out = b"%PDF-1.7\n%\xe2\xe3\xcf\xd3\n"
    at = []
    for i, body in enumerate(bodies):
        at.append(len(out))
        out += b"%d 0 obj\n" % (i + 1) + body + b"\nendobj\n"
    xref, n = len(out), len(bodies) + 1
    out += b"xref\n0 %d\n0000000000 65535 f \n" % n
    out += b"".join(b"%010d 00000 n \n" % o for o in at)
    out += b"trailer\n<< /Size %d /Root 1 0 R >>\nstartxref\n%d\n%%%%EOF\n" % (n, xref)
    return out


def descriptor(flags: int, file_key: bytes) -> bytes:
    return (b"<< /Type /FontDescriptor /FontName /Synth /Flags %d "
            b"/FontBBox [0 0 1000 800] /ItalicAngle 0 /Ascent 800 /Descent 0 "
            b"/CapHeight 700 /StemV 80 /%s 7 0 R >>" % (flags, file_key))


def document(show: bytes, font: bytes, desc: bytes, program: bytes, extra: list[bytes]) -> bytes:
    """Page 200 x 100 pt; the font at 80 pt with its origin at (20, 10)."""
    return assemble([
        b"<< /Type /Catalog /Pages 2 0 R >>",
        b"<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
        b"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 200 100] /Contents 4 0 R "
        b"/Resources << /Font << /F1 5 0 R >> >> >>",
        stream(b"", b"BT /F1 80 Tf 20 10 Td " + show + b" Tj ET"),
        font,
        desc,
        program,
        *extra,
    ])


def saved(fb: FontBuilder) -> bytes:
    fb.font["head"].created = fb.font["head"].modified = 0
    buf = io.BytesIO()
    fb.font.save(buf)
    return buf.getvalue()


def ttf_box(band) -> object:
    pen = TTGlyphPen(None)
    pen.moveTo((100, band[0]))
    pen.lineTo((100, band[1]))
    pen.lineTo((800, band[1]))
    pen.lineTo((800, band[0]))
    pen.closePath()
    return pen.glyph()


def ttf_face(low: int, high: int, only_3_1: bool = False) -> bytes:
    """LOW at `low` and HIGH at `high` in the Unicode cmap; no post names."""
    order = [".notdef", "g1", "g2"]
    fb = FontBuilder(1000, isTTF=True)
    fb.setupGlyphOrder(order)
    fb.setupCharacterMap({low: "g1", high: "g2"})
    if only_3_1:
        fb.font["cmap"].tables = [t for t in fb.font["cmap"].tables if (t.platformID, t.platEncID) == (3, 1)]
    fb.setupGlyf({".notdef": TTGlyphPen(None).glyph(), "g1": ttf_box(LOW), "g2": ttf_box(HIGH)})
    fb.setupHorizontalMetrics({n: (1000, 0) for n in order})
    fb.setupHorizontalHeader(ascent=800, descent=0)
    fb.setupNameTable({"familyName": "Synth", "styleName": "Regular"})
    fb.setupOS2(fsType=0)
    fb.setupPost(keepGlyphNames=False)
    face = saved(fb)
    assert "post" in fb.font and fb.font["post"].formatType == 3.0
    return face


def named_ttf(low: int, high: int, names: bytes) -> bytes:
    face = ttf_face(low, high)
    font = (b"<< /Type /Font /Subtype /TrueType /BaseFont /Synth /FirstChar 200 "
            b"/LastChar 201 /Widths [1000 1000] /FontDescriptor 6 0 R /Encoding "
            b"<< /Type /Encoding /BaseEncoding /WinAnsiEncoding "
            b"/Differences [200 " + names + b"] >> >>")
    return document(b"<C8>", font, descriptor(FLAGS["afii"], b"FontFile2"),
                    stream(b"/Length1 %d " % len(face), face), [])


def symbolic_unicode_cmap() -> bytes:
    """Symbolic TrueType whose only cmap is (3,1), keyed by the raw codes."""
    face = ttf_face(0x18, 0x19, only_3_1=True)
    font = (b"<< /Type /Font /Subtype /TrueType /BaseFont /Synth /FirstChar 24 "
            b"/LastChar 25 /Widths [1000 1000] /FontDescriptor 6 0 R /Encoding /Identity-H >>")
    return document(b"<18>", font, descriptor(FLAGS["cid"], b"FontFile2"),
                    stream(b"/Length1 %d " % len(face), face), [])


def afii() -> bytes:
    return named_ttf(0x0410, 0x0411, b"/afii10017 /afii10018")


def ligatures() -> bytes:
    return named_ttf(0xFB03, 0xFB04, b"/ffi /ffl")


def box_cs(band, private=None, gsubrs=None) -> T2CharString:
    prog = [1000, 100, band[0], "rmoveto", 0, band[1] - band[0], 700, 0, 0,
            band[0] - band[1], "rlineto", "endchar"]
    return T2CharString(program=prog, private=private, globalSubrs=gsubrs)


def otf_cid() -> bytes:
    order = [".notdef", "g1", "g2"]
    fb = FontBuilder(1000, isTTF=False)
    fb.setupGlyphOrder(order)
    fb.setupCharacterMap({})
    fb.setupCFF("SynthCid", {"FullName": "Synth Cid"}, {n: T2CharString() for n in order}, {})
    cff = fb.font["CFF "].cff
    top = cff.topDictIndex[0]
    for name, cs in ((".notdef", T2CharString(program=[1000, "endchar"])),
                     ("g1", box_cs(LOW)), ("g2", box_cs(HIGH))):
        cs.private, cs.globalSubrs = top.Private, cff.GlobalSubrs
        top.CharStrings[name] = cs
    plain = io.BytesIO()
    cff.compile(plain, NoBBoxes())
    cff = CFFFontSet()
    cff.decompile(io.BytesIO(plain.getvalue()), None)
    top = cff[cff.fontNames[0]]
    names = [".notdef", "cid00300", "cid07000"]
    top.CharStrings.charStrings = {n: i for i, n in enumerate(names)}
    top.charset = names
    top.ROS = ("Adobe", "Identity", 0)
    top.CIDCount = 7001
    fd = FontDict()
    fd.Private = top.Private
    fd.FontMatrix = [0.001, 0, 0, 0.001, 0, 0]
    top.FDArray = FDArrayIndex()
    top.FDArray.append(fd)
    top.FDSelect = FDSelect()
    top.FDSelect.format = 3
    top.FDSelect.gidArray = [0] * len(names)
    del top.Private
    out = io.BytesIO()
    cff.compile(out, NoBBoxes())
    fb.setupHorizontalMetrics({n: (1000, 0) for n in order})
    fb.setupHorizontalHeader(ascent=800, descent=0)
    fb.setupNameTable({"familyName": "Synth Cid", "styleName": "Regular"})
    fb.setupOS2(fsType=0)
    fb.setupPost()
    raw = DefaultTable("CFF ")
    raw.data = out.getvalue()
    fb.font["CFF "] = raw
    fb.font["cmap"].tables = []
    fb.font.recalcBBoxes = False
    face = saved(fb)
    assert face[:4] == b"OTTO"
    font = (b"<< /Type /Font /Subtype /Type0 /BaseFont /Synth /Encoding /Identity-H "
            b"/DescendantFonts [8 0 R] >>")
    cid = (b"<< /Type /Font /Subtype /CIDFontType0 /BaseFont /Synth /CIDSystemInfo "
           b"<< /Registry (Adobe) /Ordering (Identity) /Supplement 0 >> "
           b"/FontDescriptor 6 0 R /DW 1000 >>")
    return document(b"<012C>", font, descriptor(FLAGS["cid"], b"FontFile3"),
                    stream(b"/Subtype /OpenType ", face), [cid])


# LOW's box, every coordinate computed (Adobe TN5177 4.4-4.6); the
# comment after each line is what it leaves on the argument stack.
ARITH = [
    1000, 150, 50, "sub", 7, 7, "sub", "rmoveto",           # width 1000; 100 0
    5, 5, "sub", 600, 2, "div", 350, 2, "mul",              # 0 300 700
    -4, "abs", -4, "add", -300, 0, "exch", "rlineto",       # 0 -300
    1, 2, 3, 0, "index", "drop", "drop", "drop", "drop",    # (empty)
    5, 6, 2, 3, "ifelse", "drop",                           # (empty)
    4, "dup", "sub", "drop",                                # (empty)
    3, 3, "eq", 1, "and", 0, "or", "not", "drop",           # (empty)
    4, "sqrt", 2, "sub", "drop",                            # (empty)
    70, "neg", 10, "mul", 9, 0, "put", 0, "get", 9, "sub",  # -700 0
    2, 1, "roll", 2, -1, "roll", "rlineto",                 # -700 0
    "endchar",
]


def arith() -> bytes:
    order = [".notdef", "A"]
    fb = FontBuilder(1000, isTTF=False)
    fb.setupGlyphOrder(order)
    fb.setupCharacterMap({0x41: "A"})
    fb.setupCFF("SynthArith", {"FullName": "Synth Arith"}, {n: T2CharString() for n in order}, {})
    cff = fb.font["CFF "].cff
    top = cff.topDictIndex[0]
    top.CharStrings[".notdef"] = T2CharString(program=[1000, "endchar"], private=top.Private,
                                             globalSubrs=cff.GlobalSubrs)
    top.CharStrings["A"] = T2CharString(program=ARITH, private=top.Private,
                                        globalSubrs=cff.GlobalSubrs)

    out = io.BytesIO()
    cff.compile(out, NoBBoxes())
    program = out.getvalue()
    font = (b"<< /Type /Font /Subtype /Type1 /BaseFont /SynthArith /FirstChar 65 "
            b"/LastChar 65 /Widths [1000] /FontDescriptor 6 0 R "
            b"/Encoding /WinAnsiEncoding >>")
    return document(b"(A)", font, descriptor(FLAGS["arith"], b"FontFile3"),
                    stream(b"/Subtype /Type1C ", program), [])


def main() -> None:
    OUT.mkdir(parents=True, exist_ok=True)
    for name, build in (("afii-names", afii), ("ligature-names", ligatures),
                        ("otf-cid-charset", otf_cid), ("cff-arith", arith),
                        ("symbolic-3-1-cmap", symbolic_unicode_cmap)):
        (OUT / f"{name}.pdf").write_bytes(build())
        print("wrote", name)


if __name__ == "__main__":
    main()
