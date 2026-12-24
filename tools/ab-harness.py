#!/usr/bin/env python3
"""ab-harness.py -- run the same `pdfcer` subcommands through two binaries and compare.

WHAT IT IS FOR
  A refactor that must not change behaviour (the EditSession facade passes) is
  proven by running a broad set of CLI invocations over the fixture corpus with
  the binary built BEFORE the change (A) and the binary built AFTER it (B), then
  comparing everything observable: exit code, stdout, stderr and the sha256 of
  every file the command wrote.

USAGE
  # two prebuilt binaries
  tools/ab-harness.py --a path/to/pdfcer-before --b path/to/pdfcer-after

  # build A from a git revision (a throwaway worktree + cargo build), B = prebuilt
  tools/ab-harness.py --a-rev b43f30d7 --b-rev HEAD --target-dir D:/tmp/ab-target

  # prove the harness itself: one binary against itself
  tools/ab-harness.py --a target/debug/pdfcer --b target/debug/pdfcer

  Options:
    --a PATH | --a-rev REV    binary A, or a git revision to build it from
    --b PATH | --b-rev REV    binary B, likewise
    --target-dir DIR          CARGO_TARGET_DIR for --a-rev/--b-rev builds
    --fixtures GLOB           fixture glob under the repo root
                              (default fixtures/synthetic/**/*.pdf, ALL of them)
    --limit N                 use every ceil(total/N)-th fixture, so N spread over
                              the corpus (default 0 = all)
    --cases NAME[,NAME...]    run only these cases (default all); --list-cases lists
    --jobs N                  parallel invocations (default 4)
    --normalize-volatile      see below
    --keep DIR                keep every work directory under DIR (default: delete)
    --report FILE             write a JSON report of every comparison
    --verbose                 print one line per case/fixture

  Exit status: 0 every compared invocation identical; 1 a difference, or an
  unstable case without --normalize-volatile; 2 a usage or build error.

WHAT IS COMPARED
  Per (case, fixture): the exit code, stdout, stderr, and for every file in the
  invocation's work directory except the input copy, its relative name and
  sha256. Paths are normalised in the text: the work directory becomes <WORK>,
  the fixture directory <FIX>, the repo root <ROOT>, and backslashes in them
  become slashes. The binary's own name (and its path) is rewritten to
  `pdfcer` only where it stands as a whole token, so a fixture or case name that
  merely contains the binary's stem is left alone. A case is a sequence of
  steps; `{in}` is the fixture, `{prev}` the previous step's output (the fixture
  for step 1), `{out}` this step's output file, `{outdir}` this step's output
  directory, `{fix}` the fixtures/synthetic root (certificates, helper PDFs).
  A case with `only=(...)` runs just on fixtures under those prefixes of
  fixtures/synthetic/ (a form edit on a form fixture, a vector-node edit on a
  vector fixture); every other case runs on every fixture.

RUN-TO-RUN VARIANCE, AND WHEN /ID AND DATES ARE NORMALISED
  A PDF written by pdfcer can carry a fresh /ID or a timestamp on every run, so
  two correct binaries can differ byte for byte. The harness never assumes
  that. For every (case, fixture) it runs A, then B, then A again (interleaved,
  so a clock-driven field that ticks between runs shows up as A != A rather than
  hiding behind B). The two A runs decide stability:
    * identical both times           -> compared raw. Nothing is normalised.
    * different, no flag             -> reported UNSTABLE and the run FAILS (exit 1);
                                        a comparison of a moving target proves nothing.
    * different, --normalize-volatile-> the A-vs-A difference must vanish once
                                        the trailer /ID hex strings, /CreationDate,
                                        /ModDate, xmp:CreateDate/ModifyDate/
                                        MetadataDate and xmpMM instance/document ids
                                        are blanked (same length, so offsets hold).
                                        If it does, the case is compared with that
                                        normalisation (and listed as "normalised").
                                        If it does not, the variance is unexplained
                                        and the run FAILS.
  Cases marked nondeterministic in CASES (random salts: encryption) are compared on exit code and stdout/stderr only; their output files are skipped and the report says so.

  to-pdfa stamps the wall clock in exactly four places and nothing else varies
  between two runs: the Info /CreationDate and /ModDate, the XMP
  xmp:CreateDate and xmp:ModifyDate elements, and the trailer /ID pair. The
  blanker covers all four, so to-pdfa's output file IS compared.

THE CASE TABLE
  CASES below is the set of subcommands exercised: read-only reports, page
  operations, metadata and bookmarks, annotations, forms, text edit, page
  objects and vector nodes, attachments, optimize, standards conversion,
  redaction, signing, encryption and ce dimensions, in both save modes, with
  `--verify-undo` on the edits (which makes the CLI undo the edit and compare it
  to the input: an undo trace as part of stdout). Multi-step cases chain
  commands through `{prev}`.

  The CLI has no redo verb and no redo verification flag, so there is no redo
  trace to take: each CLI invocation is one session, and `--verify-undo` is the
  only history round trip it exposes. Chained cases exercise a second session
  over the first one's saved output instead. Add a case by appending to CASES.
"""

from __future__ import annotations

import argparse
import concurrent.futures as cf
import hashlib
import json
import math
import os
import re
import shlex
import shutil
import subprocess
import sys
import tempfile
from dataclasses import dataclass, field
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
TIMEOUT_S = 180
FIX_ROOT = ROOT / "fixtures" / "synthetic"


@dataclass(frozen=True)
class Case:
    name: str
    steps: tuple[tuple[str, ...], ...]
    nondeterministic: bool = False
    only: tuple[str, ...] = ()  # fixture path prefixes under fixtures/synthetic/; empty = every fixture


def case(name: str, *steps: str, nondeterministic: bool = False, only: tuple[str, ...] = ()) -> Case:
    """Each step is one shell-like string (shlex rules)."""
    return Case(name, tuple(tuple(shlex.split(s)) for s in steps), nondeterministic, only)


FORMS = ("forms/", "annot/")
FORM_FILES = ("forms/",)
VECTOR = ("vector/",)
TEXT = ("textedit/", "text/", "addtext/", "textblocks/")
PFX = "--cert {fix}/signing/rsa2048-modern.pfx --password pdfcer --signing-time D:20260101000000Z"
DIM = "dimension-add --page 1 --kind linear --points '100,100 300,100' --output {out} {in}"

CASES: tuple[Case, ...] = (
    # --- read-only reports, every fixture --------------------------------------
    case("inspect", "inspect {in}"),
    case("inspect-json", "inspect --json {in}"),
    case("inspect-text-blocks", "inspect --text-blocks {in}"),
    case("inspect-forms", "inspect --forms {in}"),
    case("list-info", "list-info {in}"),
    case("list-info-json", "list-info --json {in}"),
    case("list-fonts", "list-fonts --reasons {in}"),
    case("list-outline", "list-outline --flat {in}"),
    case("list-layers", "list-layers --tree {in}"),
    case("list-attachments", "list-attachments {in}"),
    case("page-labels", "page-labels {in}"),
    case("list-redactions", "list-redactions {in}"),
    case("list-signatures", "list-signatures {in}"),
    case("verify-signatures", "verify-signatures {in}"),
    case("list-metadata", "list-metadata --json {in}"),
    case("list-hand-signatures", "list-hand-signatures {in}"),
    case("3d-list", "3d-list {in}"),
    case("scan-offpage", "scan-offpage {in}"),
    case("list-annotations", "list-annotations {in}"),
    case("list-links", "list-links {in}"),
    case("list-fields", "list-fields {in}"),
    case("list-fields-widgets", "list-fields --widgets --rich-text {in}"),
    case("list-objects", "list-objects {in}"),
    case("list-objects-unreferenced", "list-objects --show-unreferenced {in}"),
    case("list-scripts", "list-scripts {in}"),
    case("password-values", "password-values {in}"),
    case("extract-text", "extract-text {in}"),
    case("find-text", "find-text --needle e {in}"),
    case("text-locate", "text-locate --page 1 --find e {in}"),
    case("object-list", "object-list --page 1 {in}"),
    case("dimension-list", "dimension-list --style {in}"),
    case("xfa-layout", "xfa-layout {in}"),
    case("xfa-materialize", "xfa-materialize --output {out} {in}"),
    case("xfa-fill", "xfa-fill --set 0.1=1 --output {out} {in}"),
    # --- page operations, both save paths, with the CLI's own undo check -------
    case("rotate-incremental", "rotate --degrees 90 --verify-undo --output {out} {in}"),
    case("rotate-full", "rotate --degrees 180 --mode full --verify-undo --output {out} {in}"),
    case("rotate-page", "rotate-page --page 1 --degrees 90 --verify-undo --output {out} {in}"),
    case("rotate-page-relative", "rotate-page --page 1 --degrees 90 --relative --mode full --output {out} {in}"),
    case("delete-pages", "delete-pages --pages 1 --verify-undo --output {out} {in}"),
    case("delete-pages-full", "delete-pages --pages 1 --mode full --output {out} {in}"),
    case("reorder-pages", "reorder-pages --order 1 --verify-undo --output {out} {in}"),
    case("extract-pages", "extract-pages --pages 1 --output {out} {in}"),
    case("extract-pages-range", "extract-pages --pages 1-2 --output {out} {in}"),
    case("scale-pages", "scale-pages --size A4 --verify-undo --output {out} {in}"),
    case("set-page-size-a4", "set-page-size --pages 1 --size A4 --verify-undo --output {out} {in}"),
    case("set-page-size-wh", "set-page-size --pages 1 --width 400 --height 500 --output {out} {in}"),
    case("set-crop-box-reset", "set-crop-box --reset --verify-undo --output {out} {in}"),
    case("set-crop-box-rect", "set-crop-box --box crop --rect 10,10,200,200 --verify-undo --output {out} {in}"),
    case("set-crop-box-trim", "set-crop-box --remove-white-margins --margin 4 --output {out} {in}"),
    case("insert-pages", "insert-pages --source {fix}/hello.pdf --output {out} {in}"),
    case("merge-self", "merge --output {out} {in} {in}"),
    case("merge-three", "merge --output {out} {in} {fix}/hello.pdf {fix}/minimal.pdf"),
    case("split-every-1", "split --every 1 --out-dir {outdir} {in}"),
    case("impose-2up", "impose --n-up 2 --output {out} {in}"),
    case("impose-booklet", "impose --booklet --output {out} {in}"),
    case("two-page-ops", "rotate --degrees 90 --output {out} {in}", "delete-pages --pages 1 --verify-undo --output {out} {prev}", only=("pageops/",)),
    case("page-ops-chain", "reorder-pages --order 2,1,3,4 --output {out} {in}", "rotate-page --page 1 --degrees 270 --verify-undo --output {out} {prev}", only=("pageops/",)),
    # --- metadata, bookmarks, labels -----------------------------------------
    case("set-info", "set-info --title AB --author harness --verify-undo --output {out} {in}"),
    case("set-info-full", "set-info --title AB --mode full --output {out} {in}"),
    case("set-info-key", "set-info --set Custom=Value --subject S --keywords k --output {out} {in}"),
    case("set-info-remove", "set-info --remove Author --remove Title --verify-undo --output {out} {in}"),
    case("add-bookmark", "add-bookmark --title AB --page 1 --verify-undo --output {out} {in}"),
    case("bookmark-rename", "add-bookmark --title AB --page 1 --output {out} {in}", "rename-bookmark --n 1 --title CD --output {out} {prev}"),
    case("bookmark-delete", "add-bookmark --title AB --page 1 --output {out} {in}", "delete-bookmark --n 1 --output {out} {prev}"),
    case("bookmark-move", "add-bookmark --title A --page 1 --output {out} {in}", "add-bookmark --title B --page 1 --output {out} {prev}", "move-bookmark --n 2 --before 1 --output {out} {prev}"),
    case("add-named-dest", "add-named-dest --name harness --page 1 --verify-undo --output {out} {in}"),
    case("set-page-labels", "set-page-labels --pages 1 --style roman-lower --verify-undo --output {out} {in}"),
    case("set-page-labels-prefix", "set-page-labels --pages 1 --style decimal --prefix A- --start 5 --mode full --output {out} {in}"),
    case("clear-page-labels", "clear-page-labels --output {out} {in}"),
    case("remove-metadata", "remove-metadata --all --apply --output {out} {in}"),
    case("remove-metadata-dry", "remove-metadata --all {in}"),
    # --- annotations ----------------------------------------------------------
    case("annotate-square", "annotate --type square --page 1 --rect 72,72,200,160 --verify-undo --output {out} {in}"),
    case("annotate-highlight", "annotate --type highlight --page 1 --rect 72,90,300,110 --output {out} {in}"),
    case("annotate-ink", "annotate --type ink --page 1 --strokes '72,72 90,120' --output {out} {in}"),
    case("annotate-full", "annotate --type square --page 1 --rect 72,72,200,160 --mode full --output {out} {in}"),
    case("annot-note", "annotate --type square --page 1 --rect 72,72,200,160 --output {out} {in}", "set-markup-note --page 1 --index 0 --note hi --note-author AB --output {out} {prev}"),
    case("annot-style", "annotate --type square --page 1 --rect 72,72,200,160 --output {out} {in}", "set-markup-style --page 1 --index 0 --color FF0000 --width 2 --opacity 0.5 --verify-undo --output {out} {prev}"),
    case("annot-opacity", "annotate --type square --page 1 --rect 72,72,200,160 --output {out} {in}", "set-annot-opacity --page 1 --index 0 --opacity 0.4 --output {out} {prev}"),
    case("annot-move", "annotate --type square --page 1 --rect 72,72,200,160 --output {out} {in}", "move-annotation --page 1 --index 0 --dx 10 --dy 5 --output {out} {prev}"),
    case("annot-delete", "annotate --type square --page 1 --rect 72,72,200,160 --output {out} {in}", "delete-annotation --page 1 --index 0 --verify-undo --output {out} {prev}"),
    case("annot-flags", "annotate --type square --page 1 --rect 72,72,200,160 --output {out} {in}", "set-annotation-flags --page 1 --index 0 --print --output {out} {prev}"),
    case("add-link", "add-link --page 1 --rect 72,72,200,100 --uri https://example.invalid/ --output {out} {in}"),
    # --- forms ----------------------------------------------------------------
    case("add-text-field", "add-text-field --name AB1 --tooltip t --page 1 --rect 72,72,200,96 --value x --verify-undo --output {out} {in}", only=FORMS),
    case("add-text-field-full", "add-text-field --name AB1 --tooltip t --page 1 --rect 72,72,200,96 --multiline --required --mode full --output {out} {in}", only=FORMS),
    case("add-check-box", "add-check-box --name AB2 --tooltip t --page 1 --rect 72,110,90,128 --checked --verify-undo --output {out} {in}", only=FORMS),
    case("add-radio-button", "add-radio-button --name AB3 --tooltip t --page 1 --rect 72,140,90,158 --export-value a --selected --verify-undo --output {out} {in}", only=FORMS),
    case("add-push-button", "add-push-button --name AB4 --tooltip t --page 1 --rect 72,170,160,194 --caption Go --verify-undo --output {out} {in}", only=FORMS),
    case("add-choice-field", "add-choice-field --name AB5 --tooltip t --page 1 --rect 72,200,200,220 --option a=A --option b=B --combo --verify-undo --output {out} {in}", only=FORMS),
    case("fill-field", "fill-field --set FullName=ab --verify-undo --output {out} {in}", only=FORM_FILES),
    case("reset-form", "reset-form --apply --verify-undo --output {out} {in}", only=FORM_FILES),
    case("recompute", "recompute --apply --output {out} {in}", only=FORMS),
    case("regenerate-appearances", "regenerate-appearances --output {out} {in}", only=FORM_FILES),
    case("flatten", "flatten --output {out} {in}", only=FORM_FILES),
    case("flatten-full", "flatten --full-rewrite --output {out} {in}", only=FORM_FILES),
    case("export-data", "export-data --format xfdf --output {out} {in}", only=FORM_FILES),
    case("form-roundtrip-data", "export-data --format xfdf --output {out} {in}", "import-data --data {prev} --output {out} {in}", only=FORM_FILES),
    case("form-add-then-edit", "add-text-field --name AB1 --tooltip t --page 1 --rect 72,72,200,96 --output {out} {in}", "edit-field --name AB1 --required true --tooltip tip --output {out} {prev}", only=FORMS),
    case("form-add-then-rename", "add-text-field --name AB1 --tooltip t --page 1 --rect 72,72,200,96 --output {out} {in}", "rename-field --name AB1 --to AB9 --verify-undo --output {out} {prev}", only=FORMS),
    case("form-add-then-delete", "add-text-field --name AB1 --tooltip t --page 1 --rect 72,72,200,96 --output {out} {in}", "delete-field --name AB1 --verify-undo --output {out} {prev}", only=FORMS),
    case("form-add-then-move", "add-text-field --name AB1 --tooltip t --page 1 --rect 72,72,200,96 --output {out} {in}", "move-widget --name AB1 --index 0 --dx 10 --dy 10 --output {out} {prev}", only=FORMS),
    case("form-add-then-script", "add-text-field --name AB1 --tooltip t --page 1 --rect 72,72,200,96 --output {out} {in}", "set-field-script --name AB1 --format-number 2,0,0,0,x,false --output {out} {prev}", only=FORMS),
    case("form-add-then-button", "add-push-button --name AB4 --tooltip t --page 1 --rect 72,170,160,194 --output {out} {in}", "set-button-action --name AB4 --reset --output {out} {prev}", only=FORMS),
    case("form-add-then-copy", "add-text-field --name AB1 --tooltip t --page 1 --rect 72,72,200,96 --output {out} {in}", "copy-field --name AB1 --output {out} {prev}", only=FORMS),
    # --- text edit ------------------------------------------------------------
    case("edit-text", "edit-text --page 1 --find e --replace E --output {out} {in}", only=TEXT),
    case("edit-text-full", "edit-text --page 1 --find a --replace b --output {out} {in}", only=TEXT),
    case("format-text-underline", "format-text --page 1 --find e --underline --output {out} {in}", only=TEXT),
    case("format-text-size", "format-text --page 1 --find e --set-size 14 --set-color rgb:1,0,0 --output {out} {in}", only=TEXT),
    case("format-text-spacing", "format-text --page 1 --find e --char-spacing 1pt --h-scale 110 --output {out} {in}", only=TEXT),
    case("add-text", "add-text --page 1 --at 72,700 --text harness --font Helvetica --size 12 --output {out} {in}", only=TEXT),
    case("add-text-box", "add-text --page 1 --box 72,600,200,80 --text 'one two three four five' --align left --output {out} {in}", only=TEXT),
    case("edit-block-text", "edit-block-text --page 1 --block 0 --text harness --output {out} {in}", only=("textblocks/",)),
    case("reflow", "reflow --page 1 --block 0 --width 200 --output {out} {in}", only=("textblocks/",)),
    case("text-run-delete", "text-run-delete --page 1 --object 0 --run 0 --verify-undo --output {out} {in}", only=TEXT),
    case("text-run-move", "text-run-move --page 1 --object 0 --run 0 --dx 5 --dy 5 --output {out} {in}", only=TEXT),
    case("text-object-split", "text-object-split --page 1 --object 0 --granularity line --output {out} {in}", only=TEXT),
    case("place-text", "place-text --output {out} {fix}/../../LICENSE", only=("hello.pdf",)),
    # --- page objects and vector nodes ---------------------------------------
    case("object-move", "object-move --page 1 --object 0 --dx 10 --dy 10 --verify-undo --output {out} {in}", only=VECTOR),
    case("object-move-each", "object-move-each --page 1 --move 0,5,5 --output {out} {in}", only=VECTOR),
    case("object-transform", "object-transform --page 1 --objects 0 --scale 1.5 --rotate 10 --verify-undo --output {out} {in}", only=VECTOR),
    case("object-transform-preview", "object-transform --page 1 --objects 0 --scale 2 --preview {in}", only=VECTOR),
    case("object-delete", "object-delete --page 1 --object 0 --verify-undo --output {out} {in}", only=VECTOR),
    case("object-delete-rect", "object-delete --page 1 --rect 0,0,300,300 --select enclosed --output {out} {in}", only=VECTOR),
    case("object-copy-paste", "object-copy --page 1 --objects 0 --clip {out} {in}", "object-paste --page 1 --clip {prev} --translate 20,20 --output {out} {in}", only=VECTOR),
    case("object-paste-preview", "object-copy --page 1 --objects 0 --clip {out} {in}", "object-paste --page 1 --clip {prev} --preview {in}", only=VECTOR),
    case("node-move", "node-move --page 1 --object 0 --node 0 --x 100 --y 100 --verify-undo --output {out} {in}", only=VECTOR),
    case("nodes-move", "nodes-move --page 1 --object 0 --move 0,100,100 --move 1,150,150 --output {out} {in}", only=VECTOR),
    case("node-delete", "node-delete --page 1 --object 0 --node 1 --output {out} {in}", only=VECTOR),
    case("node-insert", "node-insert --page 1 --object 0 --node 0 --at 0.5 --output {out} {in}", only=VECTOR),
    case("node-convert", "node-convert --page 1 --object 0 --node 1 --kind smooth --output {out} {in}", only=VECTOR),
    case("segment-convert", "segment-convert --page 1 --object 0 --node 0 --to curve --output {out} {in}", only=VECTOR),
    case("path-open", "path-open --page 1 --object 0 --node 0 --output {out} {in}", only=VECTOR),
    case("subpath-move", "subpath-move --page 1 --object 0 --subpath 0 --dx 5 --dy 5 --output {out} {in}", only=VECTOR),
    case("subpath-delete", "subpath-delete --page 1 --object 0 --subpath 0 --output {out} {in}", only=VECTOR),
    case("handle-move", "handle-move --page 1 --object 0 --node 1 --side incoming --x 90 --y 90 --output {out} {in}", only=VECTOR),
    case("group-objects", "group-objects --page 1 --objects 0,1 --output {out} {in}", only=VECTOR),
    case("group-then-ungroup", "group-objects --page 1 --objects 0,1 --output {out} {in}", "ungroup-form --page 1 --object 0 --output {out} {prev}", only=VECTOR),
    case("restack-objects", "restack-objects --page 1 --objects 0 --to front --output {out} {in}", only=VECTOR),
    case("set-object-paint", "set-object-paint --page 1 --objects 0 --fill rgb:1,0,0 --stroke gray:0 --output {out} {in}", only=VECTOR),
    case("set-object-stroke", "set-object-stroke-style --page 1 --objects 0 --width 3 --dash 4,2 --output {out} {in}", only=VECTOR),
    # --- attachments ----------------------------------------------------------
    case("attach-file", "attach-file --file {fix}/hello.pdf --name harness.pdf --desc d --modified D:20260101000000Z --apply --output {out} {in}"),
    case("attach-file-dry", "attach-file --file {fix}/hello.pdf --name harness.pdf {in}"),
    case("attach-then-detach", "attach-file --file {fix}/hello.pdf --name harness.pdf --modified D:20260101000000Z --apply --output {out} {in}", "detach-file --name harness.pdf --apply --output {out} {prev}"),
    case("attach-then-extract", "attach-file --file {fix}/hello.pdf --name harness.pdf --modified D:20260101000000Z --apply --output {out} {in}", "extract-attachment --name harness.pdf --output {out} {prev}", only=("attachments/",)),
    case("attach-detach-full", "attach-file --file {fix}/hello.pdf --name harness.pdf --modified D:20260101000000Z --apply --mode full --output {out} {in}", "detach-file --name harness.pdf --apply --mode full --output {out} {prev}"),
    case("attach-then-extract-cut", "attach-file --file {fix}/hello.pdf --name harness.pdf --modified D:20260101000000Z --apply --output {out} {in}", "extract-attachment --name harness.pdf --output {outdir}/x.bin --cut {out} {prev}", only=("hello.pdf", "attachments/")),
    # --- optimize, unembed, standards conversion -----------------------------
    case("optimize-default", "optimize --output {out} {in}"),
    case("optimize-linearize", "optimize --linearize --output {out} {in}"),
    case("optimize-streams", "optimize --streams recompress-9 --output {out} {in}"),
    case("optimize-structure", "optimize --compression structure --output {out} {in}"),
    case("optimize-keep", "optimize --keep-structure --keep-unreferenced --keep-duplicates --no-object-streams --output {out} {in}"),
    case("unembed-font", "unembed-font --all-removable --apply --output {out} {in}"),
    case("to-pdfa-2b", "to-pdfa --level 2b --output {out} {in}"),
    case("to-pdfa-1b", "to-pdfa --level 1b --output {out} {in}"),
    # --- redaction ------------------------------------------------------------
    case("redact-mark-apply", "redact-mark --rect 0,0,300,300 --page 1 --output {out} {in}", "redact-apply --acknowledge-residuals --acknowledge-unverified --output {out} {prev}"),
    case("redact-search", "redact-mark --search e --ignore-case --output {out} {in}"),
    case("redact-pattern", "redact-mark --pattern '[0-9]+' --page 1 --fill 000000 --overlay-text X --output {out} {in}"),
    case("redact-outside", "redact-mark --outside --rect 50,50,300,300 --page 1 --output {out} {in}"),
    case("redact-search-apply-list", "redact-mark --search e --output {out} {in}", "list-redactions {prev}", "redact-apply --acknowledge-residuals --acknowledge-unverified --allow-drawn-survivors --output {out} {prev}", only=("redact/", "text/")),
    # --- signing and encryption (create-digital-id is left out: its stdout carries a random key fingerprint) -
    case("sign", f"sign {PFX} --output {{out}} {{in}}", only=("hello.pdf", "minimal.pdf", "pageops/", "signature/")),
    case("sign-certify", f"sign {PFX} --certify --mdp-level form-fill --output {{out}} {{in}}", only=("hello.pdf", "minimal.pdf", "pageops/")),
    case("sign-then-verify", f"sign {PFX} --output {{out}} {{in}}", "verify-signatures {prev}", "list-signatures {prev}", only=("hello.pdf", "minimal.pdf", "pageops/")),
    case("sign-then-edit-refused", f"sign {PFX} --output {{out}} {{in}}", "rotate --degrees 90 --output {out} {prev}", only=("hello.pdf", "minimal.pdf")),
    case("encrypt", "encrypt --user-password u --owner-password o {in} {out}", nondeterministic=True),
    case("encrypt-then-decrypt", "encrypt --user-password u --owner-password o {in} {out}", "remove-encryption --open-password o {prev} {out}", nondeterministic=True),
    case("remove-encryption", "remove-encryption --open-password ownerpw {in} {out}", only=("encryption/",)),
    # --- ce dimensions --------------------------------------------------------
    case("dimension-add-linear", "dimension-add --page 1 --kind linear --points '100,100 300,100' --verify-undo --output {out} {in}", only=("dimension/",)),
    case("dimension-add-radius", "dimension-add --page 1 --kind radius --points '100,100 140,140 100,180 60,140' --output {out} {in}", only=("dimension/",)),
    case("dimension-add-area", "dimension-add --page 1 --kind area --points '100,100 300,100 300,200 100,200' --output {out} {in}", only=("dimension/",)),
    case("dimension-add-path", "dimension-add --page 1 --kind path --points '100,100 200,150 300,100' --mode full --output {out} {in}", only=("dimension/",)),
    case("dimension-add-offset", "dimension-add --page 1 --kind linear --points '100,100 300,100' --offset 25 --output {out} {in}", only=("dimension/",)),
    case("dimension-then-list", DIM, "dimension-list --style {prev}", only=("dimension/",)),
    case("dimension-then-delete", DIM, "dimension-delete --dimension 0 --verify-undo --output {out} {prev}", only=("dimension/",)),
    case("dimension-then-label", DIM, "dimension-label --dimension 0 --text AB --output {out} {prev}", only=("dimension/",)),
    case("dimension-then-style", DIM, "dimension-style --dimension 0 --output {out} {prev}", only=("dimension/",)),
    case("dimension-then-rotate", DIM, "dimension-rotate --dimension 0 --degrees 15 --pivot-x 100 --pivot-y 100 --output {out} {prev}", only=("dimension/",)),
    case("dimension-then-group", DIM, "dimension-group --dimension 0 --group 0 --verify-undo --output {out} {prev}", only=("dimension/",)),
    case("dimension-symbols", "dimension-symbols"),
    # --- command log under a full save of a long chain -------------------------
    case("chain-annot-form-text", "annotate --type square --page 1 --rect 72,72,200,160 --output {out} {in}", "set-info --title AB --output {out} {prev}", "rotate-page --page 1 --degrees 90 --verify-undo --output {out} {prev}", only=("hello.pdf", "pageops/", "forms/")),
    case("round-trip", "round-trip --output {out} {in}"),
)

# Blanked before hashing, and only when variance was first proven (see module
# doc). Group "v" is overwritten with zeros of the same length.
VOLATILE = (
    re.compile(rb"/ID\s*\[\s*<(?P<v>[0-9A-Fa-f\s]*)>\s*<(?P<w>[0-9A-Fa-f\s]*)>"),
    re.compile(rb"/(?:CreationDate|ModDate)\s*\((?P<v>[^)]*)\)"),
    re.compile(rb"<xmp:(?:CreateDate|ModifyDate|MetadataDate)(?:\s[^>]*)?>(?P<v>[^<]*)</"),
    re.compile(rb"xmp:(?:CreateDate|ModifyDate|MetadataDate)=\"(?P<v>[^\"]*)\""),
    re.compile(rb"<xmpMM:(?:InstanceID|DocumentID|OriginalDocumentID)(?:\s[^>]*)?>(?P<v>[^<]*)</"),
    re.compile(rb"(?:InstanceID|DocumentID)[=>]\s*\"?(?:uuid:|xmp\.iid:|xmp\.did:)?(?P<v>[0-9A-Fa-f-]{8,})"),
)


def blank(data: bytes) -> bytes:
    """Zero the volatile fields in place, preserving every byte offset."""
    out = bytearray(data)
    for rx in VOLATILE:
        for m in rx.finditer(data):
            for g in ("v", "w"):
                if g in rx.groupindex and m.group(g) is not None:
                    lo, hi = m.span(g)
                    out[lo:hi] = re.sub(rb"[0-9A-Za-z]", b"0", bytes(out[lo:hi]))
    return bytes(out)


@dataclass
class Run:
    code: int
    out: str
    err: str
    files: dict[str, str] = field(default_factory=dict)  # rel path -> sha256
    blanked: dict[str, str] = field(default_factory=dict)  # rel path -> sha256 of blanked bytes


def normalise_text(text: str, work: Path, fix_dir: Path, binary: Path) -> str:
    # Longest first: the work directory sits under the scratch root and the
    # binary may sit under the repo root, so the specific paths must win.
    for p, token in ((work, "<WORK>"), (fix_dir, "<FIX>"), (binary.parent, "<BIN>"), (ROOT, "<ROOT>")):
        for form in {str(p), p.as_posix(), str(p).replace("\\", "\\\\")}:
            text = text.replace(form, token)
    # The binary's own name, only where it is a whole token (not a substring of
    # a fixture or option name that happens to contain the stem).
    for name in sorted({binary.name, binary.stem}, key=len, reverse=True):
        text = re.sub(r"(?<![\w.-])" + re.escape(name) + r"(?![\w-])", "pdfcer", text)
    return text.replace("\r\n", "\n")


def run_case(binary: Path, c: Case, fixture: Path, work: Path) -> Run:
    work.mkdir(parents=True, exist_ok=True)
    prev = str(fixture)
    code, outs, errs = 0, [], []
    for n, step in enumerate(c.steps, 1):
        outdir = work / f"step{n}-dir"
        outfile = work / f"step{n}.pdf"
        outdir.mkdir(exist_ok=True)
        argv = [
            a.replace("{in}", str(fixture)).replace("{prev}", prev).replace("{out}", str(outfile))
            .replace("{outdir}", str(outdir)).replace("{fix}", FIX_ROOT.as_posix())
            for a in step
        ]
        try:
            r = subprocess.run(
                [str(binary), *argv],
                stdin=subprocess.DEVNULL, capture_output=True, timeout=TIMEOUT_S, cwd=work,
            )
            code, o, e = r.returncode, r.stdout.decode("utf-8", "replace"), r.stderr.decode("utf-8", "replace")
        except subprocess.TimeoutExpired:
            code, o, e = -999, "", f"harness: timeout after {TIMEOUT_S}s"
        outs.append(f"[step {n} exit {code}]\n{o}")
        errs.append(e)
        if outfile.exists():
            prev = str(outfile)
        if code != 0:
            break
    res = Run(code, normalise_text("".join(outs), work, fixture.parent, binary),
              normalise_text("".join(errs), work, fixture.parent, binary))
    if not c.nondeterministic:
        for f in sorted(p for p in work.rglob("*") if p.is_file()):
            data = f.read_bytes()
            rel = f.relative_to(work).as_posix()
            res.files[rel] = hashlib.sha256(data).hexdigest()
            res.blanked[rel] = hashlib.sha256(blank(data)).hexdigest()
    return res


def same(x: Run, y: Run, use_blanked: bool) -> list[str]:
    diffs = []
    if x.code != y.code:
        diffs.append(f"exit {x.code} != {y.code}")
    if x.out != y.out:
        diffs.append("stdout differs")
    if x.err != y.err:
        diffs.append("stderr differs")
    fx, fy = (x.blanked, y.blanked) if use_blanked else (x.files, y.files)
    for rel in sorted(set(fx) | set(fy)):
        if fx.get(rel) != fy.get(rel):
            diffs.append(f"file {rel}: " + ("missing in A" if rel not in fx else "missing in B" if rel not in fy else "sha256 differs"))
    return diffs


def one(a: Path, b: Path, c: Case, fixture: Path, scratch: Path, normalize: bool) -> dict:
    tag = f"{c.name}__{fixture.stem}"
    ra1 = run_case(a, c, fixture, scratch / tag / "a1")
    rb = run_case(b, c, fixture, scratch / tag / "b")
    ra2 = run_case(a, c, fixture, scratch / tag / "a2")
    mode = "raw"
    if same(ra1, ra2, False):
        if not normalize:
            return {"case": c.name, "fixture": fixture.name, "status": "UNSTABLE", "diffs": same(ra1, ra2, False)}
        if same(ra1, ra2, True):
            return {"case": c.name, "fixture": fixture.name, "status": "UNEXPLAINED-VARIANCE", "diffs": same(ra1, ra2, True)}
        mode = "normalised"
    diffs = same(ra1, rb, mode == "normalised")
    return {"case": c.name, "fixture": fixture.name, "status": "DIFF" if diffs else "same",
            "mode": mode + ("(output files skipped)" if c.nondeterministic else ""), "diffs": diffs,
            "exit": ra1.code}


def build_rev(rev: str, target: Path) -> Path:
    wt = Path(tempfile.mkdtemp(prefix="ab-wt-"))
    shutil.rmtree(wt)
    subprocess.run(["git", "worktree", "add", "--detach", str(wt), rev], cwd=ROOT, check=True)
    env = {**os.environ, "CARGO_TARGET_DIR": str(target), "RUSTC_WRAPPER": ""}
    try:
        subprocess.run(["cargo", "build", "-p", "pdfcer-cli"], cwd=wt, check=True, env=env)
    finally:
        subprocess.run(["git", "worktree", "remove", "--force", str(wt)], cwd=ROOT, check=False)
    exe = target / "debug" / ("pdfcer.exe" if os.name == "nt" else "pdfcer")
    dest = target / f"pdfcer-{re.sub(r'[^0-9A-Za-z]', '_', rev)}{exe.suffix}"
    shutil.copy2(exe, dest)
    return dest


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    ap.add_argument("--a"), ap.add_argument("--b"), ap.add_argument("--a-rev"), ap.add_argument("--b-rev")
    ap.add_argument("--target-dir")
    ap.add_argument("--fixtures", default="fixtures/synthetic/**/*.pdf")
    ap.add_argument("--limit", type=int, default=0)
    ap.add_argument("--cases")
    ap.add_argument("--list-cases", action="store_true")
    ap.add_argument("--jobs", type=int, default=4)
    ap.add_argument("--normalize-volatile", action="store_true")
    ap.add_argument("--keep")
    ap.add_argument("--report")
    ap.add_argument("--verbose", action="store_true")
    args = ap.parse_args()
    if args.list_cases:
        for c in CASES:
            print(c.name, "(nondeterministic)" if c.nondeterministic else "", f"only={','.join(c.only)}" if c.only else "")
        return 0
    bins = []
    for side in ("a", "b"):
        path, rev = getattr(args, side), getattr(args, f"{side}_rev")
        if bool(path) == bool(rev):
            ap.error(f"give exactly one of --{side} and --{side}-rev")
        if rev:
            if not args.target_dir:
                ap.error("--a-rev/--b-rev need --target-dir")
            path = str(build_rev(rev, Path(args.target_dir)))
        if not Path(path).is_file():
            print(f"ab-harness: no such binary {path}", file=sys.stderr)
            return 2
        bins.append(Path(path).resolve())
    wanted = set(args.cases.split(",")) if args.cases else None
    cases = [c for c in CASES if wanted is None or c.name in wanted]
    if wanted and len(cases) != len(wanted):
        print("ab-harness: unknown case in --cases", file=sys.stderr)
        return 2
    fixtures = sorted(p for p in ROOT.glob(args.fixtures) if p.is_file())
    if args.limit and len(fixtures) > args.limit:
        step = math.ceil(len(fixtures) / args.limit)
        fixtures = fixtures[::step]
    if not fixtures or not cases:
        print("ab-harness: nothing to run", file=sys.stderr)
        return 2
    scratch = Path(args.keep) if args.keep else Path(tempfile.mkdtemp(prefix="ab-harness-"))
    scratch.mkdir(parents=True, exist_ok=True)
    def wanted_for(c: Case, f: Path) -> bool:
        rel = f.relative_to(FIX_ROOT).as_posix() if f.is_relative_to(FIX_ROOT) else f.name
        return not c.only or any(rel.startswith(p) for p in c.only)

    jobs = [(c, f) for c in cases for f in fixtures if wanted_for(c, f)]
    results = []
    try:
        with cf.ThreadPoolExecutor(args.jobs) as ex:
            futs = [ex.submit(one, bins[0], bins[1], c, f, scratch, args.normalize_volatile) for c, f in jobs]
            for fut in cf.as_completed(futs):
                r = fut.result()
                results.append(r)
                if args.verbose or r["status"] != "same":
                    print(f"{r['status']:<22} {r['case']} / {r['fixture']} {'; '.join(r['diffs'])}")
    finally:
        if not args.keep:
            shutil.rmtree(scratch, ignore_errors=True)
    results.sort(key=lambda r: (r["case"], r["fixture"]))
    tally: dict[str, int] = {}
    for r in results:
        tally[r["status"]] = tally.get(r["status"], 0) + 1
    normalised = sorted({r["case"] for r in results if r.get("mode", "").startswith("normalised")})
    ok0 = sum(1 for r in results if r.get("exit") == 0)
    print(f"ab-harness: {len(cases)} case(s) over {len(fixtures)} fixture(s) = {len(results)} comparison(s); "
          + ", ".join(f"{k}={v}" for k, v in sorted(tally.items()))
          + f"; {ok0} exited 0")
    if normalised:
        print("ab-harness: compared with /ID and dates blanked (variance proven first): " + ", ".join(normalised))
    if args.report:
        Path(args.report).write_text(json.dumps(results, indent=1), encoding="utf-8")
    return 0 if set(tally) == {"same"} else 1


if __name__ == "__main__":
    sys.exit(main())
