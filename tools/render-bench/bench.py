"""Time pdf-arena-adapter the way PDF Arena does (pasar / abrir / ampliar).

Usage: python tools/render-bench/bench.py ADAPTER.exe CORPUS_DIR [REPEATS]

pasar   one process, pages 1..24 at 992 px; per-page in-process time.
abrir   a fresh process per run: open + one page at 992 px (seeded random page);
        reports the in-process open+page time and the whole-process wall clock.
ampliar a fresh process per run: one page at 3968 px.
Prints median and p90 in ms per mode, over every document in CORPUS_DIR.
"""

import glob
import json
import os
import random
import statistics
import subprocess
import sys
import tempfile
import time


def run(adapter, pdf, side, pages, prefix):
    t = time.perf_counter()
    p = subprocess.run([adapter, pdf, str(side), prefix, *map(str, pages)],
                       capture_output=True, text=True, timeout=600)
    wall = time.perf_counter() - t
    ev = [json.loads(l) for l in p.stdout.splitlines() if l.startswith("{")]
    return ev, wall


def pct(xs, q):
    xs = sorted(xs)
    return xs[min(len(xs) - 1, int(round(q * (len(xs) - 1))))] * 1000


def main():
    adapter, corpus = sys.argv[1], sys.argv[2]
    reps = int(sys.argv[3]) if len(sys.argv) > 3 else 3
    pdfs = sorted(glob.glob(os.path.join(corpus, "*.pdf")))
    tmp = tempfile.mkdtemp(prefix="p967bench")
    prefix = os.path.join(tmp, "o")
    rng = random.Random(1)
    pasar, abrir_in, abrir_wall, ampl_in, ampl_wall = [], [], [], [], []
    for pdf in pdfs:
        ev, _ = run(adapter, pdf, 992, [1], prefix)
        n = next(e["paginas"] for e in ev if e.get("paso") == "abrir")
        for _ in range(reps):
            ev, _ = run(adapter, pdf, 992, range(1, min(n, 24) + 1), prefix)
            pasar += [e["s"] for e in ev if e.get("paso") == "pagina" and "s" in e]
        for _ in range(reps * 3):
            pg = rng.randint(1, n)
            ev, wall = run(adapter, pdf, 992, [pg], prefix)
            o = next(e["s"] for e in ev if e.get("paso") == "abrir")
            s = next(e["s"] for e in ev if e.get("paso") == "pagina")
            abrir_in.append(o + s)
            abrir_wall.append(wall)
            ev, wall = run(adapter, pdf, 3968, [pg], prefix)
            s = next((e["s"] for e in ev if e.get("paso") == "pagina" and "s" in e), None)
            if s is not None:
                ampl_in.append(s)
                ampl_wall.append(wall)
    for name, xs in [("pasar/page", pasar), ("abrir in-proc", abrir_in),
                     ("abrir wall", abrir_wall), ("ampliar page", ampl_in),
                     ("ampliar wall", ampl_wall)]:
        print(f"{name:14s} n={len(xs):4d} median={pct(xs, .5):7.1f} ms  p90={pct(xs, .9):7.1f} ms")


if __name__ == "__main__":
    main()
