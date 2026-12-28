"""Generate a synthetic "everyday documents" benchmark corpus for render timing.

Usage: python tools/render-bench/make_corpus.py OUT_DIR

Nothing is downloaded: text is generated, images are drawn with PIL, fonts are
the Bitstream Vera / Type 1 samples bundled with reportlab, plus the local
system fonts Chrome picks for print-to-PDF. The output is a local benchmark
input and is never committed (LEGAL.md section 5).
"""

import io
import os
import random
import subprocess
import sys

from PIL import Image, ImageDraw, ImageFilter
from reportlab.lib.pagesizes import letter, A4
from reportlab.lib.styles import getSampleStyleSheet, ParagraphStyle
from reportlab.lib.units import inch
from reportlab.pdfbase import pdfmetrics
from reportlab.pdfbase.ttfonts import TTFont
from reportlab.platypus import (Image as RLImage, Paragraph, SimpleDocTemplate,
                                Spacer, Table, TableStyle)
import reportlab

WORDS = ("the of and to in is for on that with as by this from at are be or "
         "an it which data system page document report section figure table "
         "results value analysis method design process control quality "
         "material surface pressure temperature engineering standard review "
         "approved revision drawing assembly tolerance measurement").split()

CHROME = r"C:\Program Files\Google\Chrome\Application\chrome.exe"


def sentence(rng, n=None):
    n = n or rng.randint(8, 22)
    w = [rng.choice(WORDS) for _ in range(n)]
    w[0] = w[0].capitalize()
    return " ".join(w) + "."


def paragraph(rng):
    return " ".join(sentence(rng) for _ in range(rng.randint(3, 7)))


def photo(rng, w, h, path, fmt):
    img = Image.new("RGB", (w, h))
    d = ImageDraw.Draw(img)
    for y in range(h):
        c = (int(80 + 120 * y / h), int(140 - 60 * y / h), int(200 - 100 * y / h))
        d.line([(0, y), (w, y)], fill=c)
    for _ in range(40):
        x, y, r = rng.randint(0, w), rng.randint(0, h), rng.randint(10, w // 6)
        d.ellipse([x - r, y - r, x + r, y + r],
                  fill=(rng.randint(0, 255), rng.randint(0, 255), rng.randint(0, 255)))
    img = img.filter(ImageFilter.GaussianBlur(2))
    noise = Image.effect_noise((w, h), 24).convert("RGB")
    img = Image.blend(img, noise, 0.12)
    if fmt == "JPEG":
        img.save(path, "JPEG", quality=85)
    else:
        img.save(path, "PNG")


def reportlab_doc(out, rng, imgdir, fontset, name, pages=24):
    styles = getSampleStyleSheet()
    body = ParagraphStyle("b", parent=styles["BodyText"], fontName=fontset[0],
                          fontSize=10, leading=13)
    head = ParagraphStyle("h", parent=styles["Heading2"], fontName=fontset[1])
    story = []
    for p in range(pages):
        story.append(Paragraph(f"Section {p + 1}: " + sentence(rng, 5), head))
        for _ in range(4):
            story.append(Paragraph(paragraph(rng), body))
        if p % 3 == 1:
            story.append(RLImage(os.path.join(imgdir, f"img{p % 4}.jpg"),
                                 width=4 * inch, height=3 * inch))
        if p % 4 == 2:
            data = [[f"{rng.choice(WORDS)}" for _ in range(5)] for _ in range(12)]
            t = Table(data)
            t.setStyle(TableStyle([("GRID", (0, 0), (-1, -1), 0.5, (0, 0, 0)),
                                   ("FONTNAME", (0, 0), (-1, -1), fontset[0]),
                                   ("BACKGROUND", (0, 0), (-1, 0), (0.8, 0.85, 0.95))]))
            story.append(t)
        story.append(Paragraph(paragraph(rng), body))
    SimpleDocTemplate(os.path.join(out, name), pagesize=letter).build(story)


def html_doc(rng, imgdir, pages=24, cff=None):
    face = ""
    family = "Calibri, Arial, sans-serif"
    if cff:
        face = f"@font-face {{ font-family: 'cffface'; src: url('file:///{cff}'); }}"
        family = "'cffface', serif"
    parts = [f"<html><head><style>{face} body {{ font-family: {family}; font-size: 11pt; }}"
             " h2 { font-family: Cambria, Georgia, serif; color: #234; }"
             " table { border-collapse: collapse; } td { border: 1px solid #888; padding: 3px; }"
             " .side { background: #eef3fa; padding: 6px; border-radius: 6px; }"
             "</style></head><body>"]
    for p in range(pages):
        parts.append(f"<h2>Chapter {p + 1}. {sentence(rng, 4)}</h2>")
        for _ in range(4):
            parts.append(f"<p>{paragraph(rng)} <b>{sentence(rng, 5)}</b> <i>{sentence(rng, 6)}</i></p>")
        if p % 3 == 0:
            parts.append(f"<img src='file:///{imgdir}/img{p % 4}.jpg' width='420'>")
        if p % 4 == 1:
            parts.append(f"<img src='file:///{imgdir}/img{p % 4}.png' width='300'>")
        if p % 2 == 0:
            rows = "".join("<tr>" + "".join(f"<td>{rng.randint(0, 9999)}</td>" for _ in range(6)) + "</tr>"
                           for _ in range(8))
            parts.append(f"<table>{rows}</table>")
        parts.append(f"<div class='side'>{paragraph(rng)}</div>")
    parts.append("</body></html>")
    return "".join(parts)


def chrome_print(html, html_path, pdf_path):
    with open(html_path, "w", encoding="utf-8") as f:
        f.write(html)
    subprocess.run([CHROME, "--headless", "--disable-gpu", "--no-pdf-header-footer",
                    "--allow-file-access-from-files", f"--print-to-pdf={pdf_path}",
                    "file:///" + html_path.replace("\\", "/")],
                   check=True, capture_output=True, timeout=120)


def main():
    out = os.path.abspath(sys.argv[1])
    os.makedirs(out, exist_ok=True)
    imgdir = os.path.join(out, "_img")
    os.makedirs(imgdir, exist_ok=True)
    rng = random.Random(966)
    for i in range(4):
        photo(rng, 900 + 100 * i, 650 + 50 * i, os.path.join(imgdir, f"img{i}.jpg"), "JPEG")
        photo(rng, 500, 380, os.path.join(imgdir, f"img{i}.png"), "PNG")

    fdir = os.path.join(os.path.dirname(reportlab.__file__), "fonts")
    pdfmetrics.registerFont(TTFont("Vera", os.path.join(fdir, "Vera.ttf")))
    pdfmetrics.registerFont(TTFont("VeraBd", os.path.join(fdir, "VeraBd.ttf")))
    reportlab_doc(out, rng, imgdir, ("Vera", "VeraBd"), "rl_truetype.pdf")
    reportlab_doc(out, rng, imgdir, ("Helvetica", "Helvetica-Bold"), "rl_base14.pdf")
    face = pdfmetrics.EmbeddedType1Face(os.path.join(fdir, "DarkGardenMK.afm"),
                                        os.path.join(fdir, "DarkGardenMK.pfb"))
    pdfmetrics.registerTypeFace(face)
    pdfmetrics.registerFont(pdfmetrics.Font("DarkGardenMK", "DarkGardenMK", "WinAnsiEncoding"))
    reportlab_doc(out, rng, imgdir, ("DarkGardenMK", "Times-Bold"), "rl_type1.pdf")

    tmp = os.path.join(out, "_html")
    os.makedirs(tmp, exist_ok=True)
    chrome_print(html_doc(rng, imgdir.replace("\\", "/")), os.path.join(tmp, "a.html"),
                 os.path.join(out, "chrome_article.pdf"))
    cff = sys.argv[2] if len(sys.argv) > 2 else None
    if cff:
        chrome_print(html_doc(rng, imgdir.replace("\\", "/"), cff=cff.replace("\\", "/")),
                     os.path.join(tmp, "b.html"), os.path.join(out, "chrome_cff.pdf"))


if __name__ == "__main__":
    main()
