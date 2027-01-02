# pdfcer-core Consumer API Map — Part 1: Reading and the Object Model

> **Covers.** Everything you can learn from a PDF without mutating it:
> loading (`document`, `xref`, `parser`, `lexer`, `objstm`, `recover`,
> `linearization`, `crypto` read paths), the COS object model (`object`,
> `span`), the graph/view abstraction (`graph`, `view`), page structure
> (`page_tree`), content streams (`content`), text extraction
> (`text_extract`, `textstring`, `text_state`), fonts (`fontinfo`,
> `fontdata`, `text_extract::font`, `text_extract::cmap`), vector geometry
> and picking (`vector`, read/query half), stream + image decoding
> (`filters`, `image_codec`, `color`, `function`), and the read half of
> navigation/metadata (`outline`, `attachments`, `layers`, `annot`,
> `wrapper`, `signature` census), plus `settings`.
>
> **Does NOT cover.** `edit` / `EditSession` mutation verbs, the writer and
> save path, ce dimensions, form authoring/filling, annotation authoring,
> redaction, OCR, printing, `pageops` mutation, `export`. Those are
> **`02-editing-and-saving.md`** and **`03-capabilities.md`**.
>
> **Date.** 2026-08-13.
> **Verified against commit.** `6c5124c`. (Enumeration was performed at
> `5c37c7c`; `git diff --stat 5c37c7c 6c5124c -- crates/` is empty — no
> source file changed between the two, only `docs/`. Every `file:line`
> below is therefore valid at `6c5124c`.)
>
> **★ `crates/pdfce-gui/...` citations.** That crate was removed from this
> workspace in `Pass 247.0`. Every `pdfce@cce414e:crates/pdfce-gui/...`
> reference below is a *reference implementation* frozen at the last commit
> that carried it — read it with
> `git -C D:\Dev\pdfce show cce414e:crates/pdfce-gui/src/<file>` (the
> untouched backup repository) or on GitHub at `KenM76/pdfce` (archived). The shipping
> GUI is the separate `pdfcer-gui` project.
>
> **Audience.** An engineer or agent building a new GUI shell at
> `D:\dev\pdfcer-gui` against this crate, in a different session, with no
> ability to ask questions here. Rustdoc already exists and is good; this
> document is the thing rustdoc cannot be — *"I want to do X, what do I
> call, in what order, and what will bite me?"*

---

## 0. How to read this

- **`file:line` is a promise.** Every symbol named below was read from
  source at the stated line. If a name here does not compile, trust the
  compiler and treat this document as stale — do not assume you typoed.
- **`UNVERIFIED — …`** marks a genuine gap. It is never filler; it names
  exactly what you would have to check.
- Paths are relative to `D:\Dev\pdfcer\crates\pdfcer-core\`.
- Rust snippets are **compiling-shaped**, not copy-paste-complete: they
  assume `use` statements shown, elide error plumbing behind `?`, and
  assume a `doc`/`view`/`page` binding where obvious.

### The one architectural fact you must not break

`pdfcer-core` has **zero GUI/windowing dependencies** and must keep them
(`CLAUDE.md` rule 2, `ARCHITECTURE.md` §3; enforced in CI by grepping
`cargo tree -p pdfcer-core`). Its entire dependency set is `thiserror`,
`flate2`, `zune-jpeg`, `weezl`, `hayro-ccitt`, `hayro-jbig2`,
`hayro-jpeg2000` (optional, `jpx` feature), `jpeg-encoder`, `aes`, `cbc`,
`sha2` (`crates/pdfcer-core/Cargo.toml`). Your GUI depends on core; core
never learns your GUI exists. This is what keeps a future WASM fork a
shell swap rather than a rewrite.

`pdfcer-core` is also **panic-free by policy** on untrusted input
(`lib.rs`): `clippy::unwrap_used`, `expect_used`, `panic`, and
`indexing_slicing` are `deny` crate-wide, and `unsafe_code` is
`forbid`ed. Fallible paths return `Result`; unresolvable lookups return
`Option` or `Object::Null`. **Do not "fix" a function that returns
`Option` by unwrapping it in your shell** — the `Option` is usually
carrying a spec-mandated degradation, not an oversight.

### Feature flags

`default = ["jpx"]`. One strippable capability today: `jpx` gates JPEG 2000
decoding via `hayro-jpeg2000`. A gated-out path **refuses by name**
(`ImageCodecError::FeatureUnsupported`), never silently renders blank. CI
builds `--no-default-features`, so both configurations compile.

---

## 1. Capability index

*"I want to…"* → *"call this"*. Grep this table first.

| I want to… | Call this | Section |
|---|---|---|
| Check a file is a PDF without parsing it | `pdfcer_model::probe_file(&Path)` / `probe_header(&[u8])` — `lib.rs`, `lib.rs` | §3.1 |
| Load a PDF from disk | `Document::load(&Path)` — `document.rs` | §3.2 |
| Load a PDF from memory | `Document::from_bytes(Vec<u8>)` — `document.rs` | §3.2 |
| Open a password-protected PDF | `Document::load_with_password(&Path, Option<&[u8]>)` — `document.rs` | §3.5 |
| Know whether the open document was encrypted, and how | `Document::encryption() -> Option<&DocumentEncryption>` — `document.rs` | §3.5 |
| Know which streams an open without the password left locked | `DocumentEncryption::has_key()`, `::locked_streams()`, `crypto::check_unlocked` | §3.5.1 |
| Read the author's declared permission bits | `enc.config.permissions()` — `crypto/standard.rs`, then `Permissions::granted(bit)` — `standard.rs` | §3.5 |
| Detect that the file was structurally damaged and rebuilt | `Document::loaded_via_recovery() -> bool` — `document.rs`; detail via `Document::recovery()` — `document.rs` | §3.6 |
| **Open a file that contradicts itself, and see what pdfcer decided** | `Document::from_bytes` (tolerant by default) + `Document::load_anomalies() -> &[LoadAnomaly]`; take the other value with `Document::from_bytes_with_options` or `Document::load_with_options` + `LoadOptions` | §3.6b |
| Warn that saving will destroy Fast Web View | `Document::linearization()` — `document.rs`, then `Linearization::save_invalidates_fast_web_view()` — `linearization.rs` | §3.7 |
| Detect an ISO 32000-2 §7.6.7 encrypted-payload wrapper | `wrapper::detect(&graph) -> WrapperInfo` — `wrapper.rs`; message via `WrapperInfo::message()` — `wrapper.rs` | §3.8 |
| Get the effective PDF version (header + catalog `/Version`) | `Document::version()` — `document.rs` | §3.2 |
| Fetch one indirect object | `Document::get(ObjId) -> Option<&IndirectObject>` — `document.rs` | §4 |
| Follow a reference to a real value | `ObjectGraph::resolve(&Object)` / `::resolved(ObjId)` — `graph.rs`, `graph.rs` | §5 |
| Get the document catalog | `ObjectGraph::catalog_dict() -> Option<&Dict>` — `graph.rs` (or `Document::catalog() -> Result` — `document.rs`) | §5 |
| Iterate every object in the file | `Document::objects()` — `document.rs`; count via `object_count()` — `document.rs` | §4 |
| Read a dictionary key (null-collapsing, per spec) | `Dict::get(&[u8]) -> Option<&Object>` — `object.rs` | §4.2 |
| Get a page list with inheritance resolved | `page_tree::pages(&Document) -> Result<Vec<Page>, _>` — `page_tree.rs` | §6 |
| …skipping a bad kid instead of failing (drawing only) | `page_tree::pages_tolerant(&Document) -> Result<TolerantPages, _>` — `page_tree/tolerant.rs` | §3.6b |
| Do the same over an edit session or any graph | `page_tree::pages_in::<G: ObjectGraph>(&G)` — `page_tree.rs` | §6 |
| Read pages, decoded streams and named resources over any graph (the renderer's read surface; a foreign object model implements `ObjectGraph` and gets it free) | `source::ObjectSource` — `page_list`, `decoded_stream`, `page_content`, `resource_entry`, `named_resource`; errors `SourceError` — `pdfcer-model` `source.rs` | §6, §7 |
| Get a page's MediaBox / CropBox / rotation | `Page::media_box`, `::crop_box`, `::rotate` — `page_tree.rs` | §6 |
| Build a read view to pass to render/vector/content | `Document::view() -> DocumentView<'_>` — `document.rs` | §5.2 |
| Decode + tokenize a page's content streams | `ContentStream::from_page(&DocumentView, &Page)` — `content.rs` | §7 |
| Read a page, form or any content stream a window at a time (no size ceiling; what the renderer uses) | `ContentChunks::from_page` / `::from_form` / `::from_stream` (`::from_graph` when `/Filter` or `/DecodeParms` may be indirect, §7.3.10), then `next_chunk()` until `None`; `truncation()` says why it stopped early; `.keep_damaged_prefix()` reads damaged content up to the damage (§3.6b); `.with_decode_floor(floor)` opts into the `MAX_DECODE_RATIO` budget (off by default: content is read to its end whatever its expansion, a run of whitespace and comments at the window's size) — `content/chunked.rs` | §7 |
| Walk content-stream operators semantically | `ContentStream::operations()` — `content.rs`; name via `Operation::operator_name(buf)` — `content.rs` | §7 |
| Extract all text from one page | `text_extract::extract_page(&Document, &Page, idx, &ExtractOptions)` — `text_extract/mod.rs` | §8 |
| Extract all text from the whole document | `text_extract::extract_document(&Document, &ExtractOptions)` — `mod.rs` | §8 |
| Extract text reflecting unsaved edits | `text_extract::extract_page_view` / `extract_document_view` — `mod.rs`, `mod.rs` | §8 |
| Get text as one string | `ExtractedText::plain_text()` — `mod.rs`; file-sourced only: `sourced_text()` — `mod.rs` | §8.3 |
| Get per-glyph positions for a selection highlight | `PageText::runs[].glyphs[]` → `ExtractedGlyph{x,y,advance,size}` — `mod.rs` | §8.4 |
| Get the byte-exact origin of a glyph (for editing) | `ExtractOptions::default().with_provenance(true)` then `ExtractedGlyph::provenance` — `mod.rs`, `mod.rs` | §8.4 |
| Separate OCR-layer text from the page's own | `ExtractOptions::default().with_ocr_layer(OcrLayerFilter::OnlyOcrLayer)`, or read `TextRun::in_ocr_layer` — `ocr_layer.rs` | §8.2 |
| Compare two documents' text, with page places | `compare::compare_documents(&Document, &Document, &CompareOptions)` — `pdfcer-compare/src/lib.rs` | §8.10 |
| Mark a comparison's changes on the new document | `compare::mark_changes(&mut EditSession, &CompareReport, &ResultOptions)` — `edit/compare_marks/result.rs` | §8.10 |
| Mark a visual comparison's changed regions on the new document | `compare::mark_regions(&mut EditSession, &[RegionMark], &ResultOptions)` — `edit/compare_marks/region_marks.rs` | §8.10 |
| Mark both kinds as one undo entry | `compare::mark_comparison(&mut EditSession, Option<&[RegionMark]>, &CompareReport, &ResultOptions)` — `edit/compare_marks/mark_all.rs` | §8.10 |
| Search for text across the document | `EditSession::find_text_with(&needle, &TextSearchOptions)` — `edit.rs` **(read-only in effect, but needs a session)** | §8.5 |
| Search for text **and learn what was unreadable** | `EditSession::search_text(&needle, &TextSearchOptions)` — `edit.rs` → `TextSearch { matches, diagnostics }` | §8.5 |
| Render-setting preset for a subset standard (PDF/X, PDF/A, PDF/UA) | `pdfcer_settings::presets::RenderPreset::for_standard(RenderStandard)` | §8.5a |
| Decode a PDF text string (`/Title`, `/Author`, bookmark labels) | `textstring::decode_text_string(&[u8]) -> DecodedText` — `textstring.rs` | §8.6 |
| Inventory every font the document uses | `fontinfo::inventory(&DocumentView) -> FontInventory` — `fontinfo.rs` | §9.1 |
| Know if a font is embedded / subsetted / removable | `FontRecord::program`, `::removability` — `fontinfo.rs`; `split_subset_tag` — `fontinfo.rs` | §9.1 |
| Read a font's embedding permission (`OS/2 fsType`) | `fontinfo::read_fs_type(&[u8])` — `fontinfo.rs` | §9.1 |
| Resolve one font resource for text decoding | `ExtractFont::resolve(&DocumentView, &Dict)` — `text_extract/font.rs` | §9.2 |
| Map a character code to Unicode via `/ToUnicode` | `ToUnicodeCMap::parse(&[u8])` → `::lookup(u32)` — `cmap.rs`, `cmap.rs` | §9.3 |
| Get Base-14 metrics without any font file | `fontdata::std14_width`, `std14_descriptor` — `fontdata/mod.rs` | §9.4 |
| Turn a page into selectable vector/text/image objects | `vector::decompose_page(&DocumentView, &Page, Matrix)` — `vector/decompose.rs` | §10.1 |
| **Find what the user clicked** | **`vector::hit_test_point_deep(&PageObjects, Point, tolerance)` — `vector/hit.rs`** | §10.3 |
| Find what the user clicked, **page stream only** | `vector::hit_test_point(&PageObjects, Point, tolerance)` — `vector/hit.rs` | §10.3 |
| Cycle through overlapping objects under the cursor | `vector::hit_test_point_all` — `vector/hit.rs` | §10.3 |
| **Click through an image's transparent pixels** | `vector::hit_test_point_deep_with` / `_with` / `_all_with` + `DocumentImageAlpha::new(&view)`, or an owned `ImageAlphaCache` + `cache.with_view(&view)` across views — `vector/hit.rs`, `vector/image_hit.rs` | §8.9.6, §11.6.5.3 |
| Reach objects drawn **inside** a form XObject | `PageObjects::leaves` → `vector::decompose::FormLeaf` — `vector/decompose.rs` | §10.3 |
| **Marquee-select a region** | **`vector::hit_test_rect_deep(&PageObjects, Bounds, MarqueeMode, FormMarquee)`** — `vector/hit.rs`. `hit_test_rect` still exists and is **shallow**: it cannot see inside a form, so a rubber band and a click disagree about what is selectable | §10.3 |
| Drill into which text run / subpath was clicked | `vector::hit_test_text_runs` / `hit_test_text_runs_of(&TextObject, ..)` — `hit.rs`; `vector::hit_test_subpaths` / `hit_test_subpaths_of(&PathObject, ..)` — `hit.rs`. The `_of` forms take the object, so they work on a `FormLeaf::object` | §10.3 |
| Snap a point to geometry | `vector::snap_candidates(Point, &SnapConfig, &PageObjects)` — `vector/snap.rs` | §10.4 |
| Snap to markups as well | `EditSession::markup_snap_geometry(page_index, &hidden_layers)` then `vector::snap_candidates_with_markups(Point, &SnapConfig, Option<&PageObjects>, &[SnapGeometry])` — `vector/snap_annot.rs` | §10.4 |
| Snap to every page object (images, text, widgets, ce dimensions, stamps, links, highlights) | `session.objects().page_snap_geometry(page_index, Some(&model), &hidden_layers)` then `snap_candidates_skipping` with `hidden_objects` as `skip` (so hidden-layer paths give nothing); `SnapCandidate::source` names the object kind (`vector::SnapSource`) — `edit/markup_snap.rs`, `vector/snap_page.rs` | §10.4 |
| Pick a straight edge (CAD-style measuring) | `vector::linepick::pick_line_in_page` — `vector/linepick.rs` | §10.5 |
| Classify two picked edges as parallel/angled | `vector::linepick::classify_two_lines` — `vector/linepick.rs` | §10.5 |
| Decode a stream through its `/Filter` chain | `filters::decode_stream(&Dict, &[u8])` — `filters/mod.rs` | §11.1 |
| Resolve an indirect `/Filter`, `/DecodeParms` or `/DP` (and their array elements) before decoding (§7.3.10) | `filters::with_direct_filter_entries(&graph, &Dict) -> Cow<Dict>` — `filters/indirect.rs`; `ObjectSource::decoded_stream` and `ContentChunks::from_graph` already do it | §11.1 |
| Decode one stream a chunk at a time under a ratio budget | `filters::StreamDecoder::new(&Dict, &[u8])`, `read(&mut Vec<u8>) -> ReadStatus` — `filters/stream.rs` | §11.1 |
| Know which image codec a stream ends in, without decoding | `image_codec::terminal_codec(&Dict)` — `pdfcer-image-codec/src/lib.rs` | §11.2 |
| Decode an image XObject to samples | `image_codec::decode_image(&Document, &Dict, &[u8], inline)` — `pdfcer-image-codec/src/lib.rs` | §11.2 |
| Encode 1-bit samples as CCITT Group 4 | `image_codec::ccitt::encode_g4(&[u8], width, height, one_is_black)` — `pdfcer-image-codec/src/ccitt/encode.rs` | §11.2 |
| Encode 1-bit samples as a JBIG2 generic region | `image_codec::jbig2::encode_generic(&[u8], width, height)` — `pdfcer-image-codec/src/jbig2/generic.rs` | §11.2 |
| Convert a device colour to sRGB | `color::{gray_to_srgb, rgb_to_srgb, cmyk_to_srgb}` — `color/mod.rs` | §11.3 |
| Convert sRGB to the CMYK that renders as it | `color::{srgb_to_cmyk, srgb_to_cmyk_with}` — `color/inverse.rs` | §11.3 |
| Resolve a full `/ColorSpace` object (Separation, ICCBased, Indexed…) | **Not in `pdfcer-core`** — `pdfcer_render::ColorSpace`, `pdfcer-render/src/color.rs` | §11.3 |
| Evaluate a PDF function (type 0/2/3/4) | `function::PdfFunction::load(&DocumentView, &Object)` then `::eval` / `::eval_into` — `function.rs` | §11.4 |
| Evaluate a type 4 function at many inputs at once (results equal `eval_into` per input; ISO 32000-1 §7.10.5) | `function::PdfFunction::batches()` says whether it can; `::eval_batch(&mut BatchScratch, inputs, out, done) -> u64` fills `out` where `done[i]`, leaves the rest to `eval_into`, and returns the work done — `function/compiled.rs` (compiler: crate `pdfcer-calc`) | §11.4 |
| Where a one-input function stops being affine (exact break list, `None` for type 4 or a curved type 2) | `function::PdfFunction::affine_breaks(cap)`; when the consumer also clamps each output to a colour space's range, `::affine_breaks_clamped(cap, bounds)` (pass this one to `reexpress_mesh_with_breaks`) — `function/breaks.rs` | §7.10 |
| Re-express a mesh shading in another colour space as triangles, split to a tolerance | `mesh_shading::reexpress_mesh`; with a parametric mesh's function breaks (misses no band) `mesh_shading::reexpress_mesh_with_breaks` — `mesh_shading/reexpress.rs` | §8.7.4.5.5 |
| Enumerate bookmarks as a tree, pages already resolved | `outline::read_outline(&graph)` — `outline.rs`; flat list `Outline::flatten()` — `outline.rs` | §12.1 |
| List embedded attachments | `attachments::list_attachments_with_notes(&graph)` — `attachments.rs` | §12.2 |
| Extract an attachment's bytes | `attachments::extract_attachment(&DocumentView, &Attachment)` — `attachments.rs`. An indirect `/Filter` or `/DecodeParms`, or an indirect element of either array, is followed before decoding (§7.3.10). | §12.2 |
| Page labels each page shows (i, ii, 1, A-1) | `page_labels::page_labels(&graph) -> Result<Vec<String>, PageTreeError>` — `page_labels.rs`. Decimal from 1 before the first range or with no tree. Roman spelled with repeated `M` above 3999 and letters to 100 repeats; decimal past either. | §12.4.2 |
| Page-label ranges as stored | `page_labels::label_ranges(&graph) -> Vec<LabelRange>` (`first_page`, `format: LabelFormat { style: LabelStyle, prefix, start: NonZeroU32 }`). Empty with no tree. A `/St` below 1 reads as 1; an unknown `/S` as `LabelStyle::PrefixOnly`. `LabelFormat::label(offset)` formats one page. Set with `EditSession::set_page_labels`. | §12.4.2 |
| List embedded 3D models (U3D/PRC/STEP) | `threed::list_3d_with_notes(&graph)` — `pdfcer-threed`'s `lib.rs` | §12.2 |
| Extract a 3D model's bytes | `threed::extract_3d(&DocumentView, &ThreeDArtwork)` — `pdfcer-threed`'s `lib.rs` | §12.2 |
| Read the view a 3D model opens on (camera, projection) | `threed::default_3d_view(&graph, &ThreeDArtwork)` — `pdfcer-threed`'s `view.rs` | §12.2 |
| List every saved view of a 3D model, with the named default | `threed::saved_3d_views(&graph, &ThreeDArtwork) -> SavedViews` — `pdfcer-threed`'s `view_list.rs` | §12.2 |
| List a PRC model's assembly tree (names, hierarchy, stored visibility, markup and view counts) | `pdfcer_3d::PrcFile::model_tree() -> Result<Vec<ModelNode>, PrcError>` — `pdfcer-3d/src/prc/container.rs` (the walk: `pdfcer-3d/src/prc/tree/`). `ModelNode::markups` / `views` count the PMI markups and views the occurrence and its part carry; the tree reads past them (and past scene lights and clipping planes) rather than refusing the file. | §12.2 |
| Build a PRC model from triangle meshes, or from a glTF 2.0 / GLB file | `pdfcer_3d::write_prc(&MeshScene) -> Result<PrcWriteReport, PrcWriteError>`; `pdfcer_3d::read_gltf(data, &mut resolve, GltfOptions) -> Result<GltfImport, GltfError>` — `pdfcer-3d/src/write/`, `pdfcer-3d/src/gltf/` | §12.2 |
| Turn a saved 3D view into a camera (`pdfcer_3d::Camera`) | `ThreeDSavedView::aim(aspect)` → `SavedViewAim::camera(&Bounds, aspect)` / `frame` — `pdfcer-threed`'s `view_aim.rs` | §12.2 |
| Turn a saved 3D view into navigation input (`pdfcer_3d_nav::SavedAim` / `ViewFrame`) | `ThreeDSavedView::saved_aim()` / `view_frame(aspect)` — `pdfcer-threed`'s `view_aim.rs` | §12.2 |
| The model point under a pixel of a 3D render (`G245`) | `Camera::ray_through(x, y, w, h)` → `pdfcer_3d::pick(&meshes, &ray) -> Option<Hit>` — `pdfcer-3d/src/camera/pick.rs` | §12.2 |
| The image position of a model point (`X056`): draw a measurement, label or marker over a render | `Camera::pixel_of(point, width, height) -> Option<[f64; 2]>`, y down, the inverse of `ray_through` under every projection and lens. `None`: nearer than the near plane or behind the eye (orthographic draws behind it), at the eye, straight behind a radial fisheye, a non-finite point, a zero size, or a camera the renderer refuses. Outside the picture or past a fisheye's circle is a position, not `None`, so a line can be clipped. Under the 360° panorama every direction has a position: straight behind lands on the left or right edge, straight up or down on the top or bottom edge, and two positions more than half the width apart mean the line between them crosses the seam and must be split there — `pdfcer-3d/src/camera/pick.rs` | §12.2 |
| Level a camera for a 360° picture (`X055`) | `Camera::levelled_panorama(self, up, front) -> Option<Camera>`: same eye and distance, target turned level with `up`, `up` as the camera's up, projection `Fisheye { fov: 360, Equirectangular }`, so the horizon is flat. `front` is the heading when the camera looks straight along `up`. Neither need be unit. `None`: `up` zero or not finite, eye equals target, or no heading and `front` along `up` — `pdfcer-3d/src/camera/sphere.rs` | §12.2 |
| A partial panorama of a view (`G338`): a horizontal × vertical angle round the eye, levelled or tilted | `Camera::panorama(self, up, front, PanoramaExtent { horizontal, vertical: Option<f64>, tilt: PanoramaTilt, mapping: PanoramaMapping }) -> Result<Camera, RenderError>`: levelled as `levelled_panorama`, projection `Panorama { horizontal, vertical, pitch, mapping }`. `vertical: None` takes the view's own (perspective `fov_y`, fisheye `fov` capped at 180, a panorama's `vertical`; orthographic errs `Camera`). `PanoramaTilt::Level` (default) centres the band on the horizon; `View` on asin(look · up), moved inside the poles. Errs `Camera` when it cannot be levelled, `PanoramaField` for angles it does not draw — `pdfcer-3d/src/camera/panorama.rs` | §12.2 |
| Repeated picks on one model, skipping hidden parts (`G251`) | `PickIndex::new(&meshes)` once, then `index.pick(&ray)` or `index.pick_where(&ray, max_distance, |mesh| visible[mesh])` -> `Option<Hit>`; same answers as `pick`, ties to the lower (mesh, triangle); rebuild when the meshes change — `pdfcer-3d/src/camera/pick_index.rs` | §12.2 |
| Ray queries through holes and see-through surfaces (closest-hit, any-hit) | `index.first_hit(&ray, max_distance, |mesh| visible[mesh], |hit, weights| is_hole)` -> `Option<Hit>`: nearest hit not reported clear (cut-out holes); `index.transmittance(&ray, max_distance, include, |hit, weights| share)` -> `f64` in 0..=1: product of each surface's share let through (0 opaque, `1 - alpha` see-through, 1 hole), stops at the first 0, clamps out-of-range and NaN to 0..=1. `weights` are the hit's barycentric weights on the triangle's corners, for sampling texture alpha — `pdfcer-3d/src/camera/pick_index.rs` | §12.2 |
| Orbit, walk, lens and fit for an interactive 3D viewer (`X047`) | the `pdfcer-3d-nav` crate — see [`04-3d-navigation.md`](04-3d-navigation.md) | — |
| Enumerate optional-content layers + default visibility | `layers::read_layers(&graph)` — `layers.rs` | §12.3 |
| Whether anything still draws on a layer | `layers::group_in_use(&DocumentView, group: ObjId) -> bool` (G173): page content in an `/OC` section bound to it, an annotation or XObject whose `/OC` names it (directly or via a membership dictionary), or a form that binds it; undecodable content counts as using it — `pdfcer-ocr/src/group.rs` | §8.11.2.2, §8.11.3.2 |
| Compute hidden layers, correctly for print/export | `annot::optional_content_default_off(&graph)` — `annot.rs` | §12.3 |
| Refine layer visibility for on-screen view only | `annot::apply_view_usage(&graph, …)` — `annot.rs` **(never on a print path — T-12.8)** | §12.3 |
| Layer state for an interactive viewer's print | `annot::apply_print_usage(&graph, &mut off)` over the current hidden set — `annot.rs`; never on a batch print | T-12.8 |
| List annotations on a page with their rects | `annot::page_annotations(&graph, page.id)` — `annot.rs` | §12.4 |
| Make hyperlinks clickable | `annot::page_link_destinations(&graph, page.id, &reader)` — `annot.rs`, with `outline::DestinationReader::new(&graph)` — `outline.rs` built ONCE per document. Returns rect + fully resolved `Destination` per `/Link`. **`Pass 222.0` — this row previously said "no direct API"; that is obsolete.** | §12.4, §12.6.4 |
| Resolve where ONE annotation goes (incl. a `/Widget` pushbutton) | `Annotation::destination(&graph, &reader)` — `annot.rs`. Needs `Annotation::id`; use `page_link_destinations` when completeness matters. | §12.5.6.5 |
| Report dangling cross-references (document health) | `pageops::references::census_dangling` — `pageops/references.rs` ⚠️ **Counts REFERENCES only.** `/ResetForm`, `/SubmitForm` and `/Hide` name their targets by fully-qualified **name string**, and a name is not a reference — so deleting such a field leaves this report at zero while the buttons stop working. `is_empty() == true` is therefore **not** a clean bill of health on its own; pair it with `delete_field`'s `action_targets_orphaned` and `rename_field`'s `action_targets_retargeted` (`Pass 184.0`). | §12.4 |
| Census digital signatures, their byte coverage, and (`Pass 10.1`) their integrity | `signature::census(&graph)` — `signature.rs`; `signature::byte_range_coverage` — `signature.rs`; `signature::verify_all(&graph, bytes)` / `verify(&graph, bytes, index)` — `signature_verify.rs` | §12.5 |
| Read `/Info` title / author / subject / keywords | `EditSession::info_text(InfoField)` — `edit.rs` **(needs a session; only those 4 fields)** | §12.6 |
| Read `/Producer`, `/CreationDate`, XMP, or page labels | **No public reader** — read the raw `/Info` dict via `ObjectGraph` | §12.6 |
| Load / persist user settings | `settings::resolve_store()` — `pdfcer-settings/src/lib.rs`; `Settings` — `pdfcer-settings/src/lib.rs` | §13 |

---

## 2. Conventions: coordinate spaces, units, errors

### 2.1 Coordinate spaces — read this before writing any geometry code

This is the single most common integration defect, so it is stated once,
here, and then restated per function.

| Space | Y direction | Origin | Units | Where it appears |
|---|---|---|---|---|
| **PDF default user space** (a.k.a. "page space" in `vector`) | **y-UP** | bottom-left of the page | points (1/72 inch), `f64` | `Rect`, `Page::media_box`, `Bounds`, `Point`, all `vector` read APIs, `TextRun::bbox`, `Quad` |
| **Text space** | y-up | text-object relative | unscaled `Tf`/`Tc`/`Tw`/`Tz` operand units, `f64` | `TextStateParams`, `AmbientValue`, `TextFont::size`, `GlyphProvenance::tf_size` |
| **Glyph space** | y-up | glyph origin | 1/1000 em, `i16`/`u16` | `fontdata::std14_width`, `Std14Descriptor` |
| **Content-buffer byte offsets** | — | byte 0 of the *decoded* content stream | bytes, `usize` | `ContentToken::span`, `GlyphProvenance::operator_span` |
| **File byte offsets** | — | byte 0 of the retained file buffer | bytes, `usize` | `ByteSpan` in `Provenance`, `Stream::data_span` |
| **Screen / canvas space** | **y-DOWN** | top-left of your widget | pixels, your choice of type | **Does not exist anywhere in `pdfcer-core`.** |

**★ `pdfcer-core` never takes or returns screen space.** Not a point, not a
rectangle, and — critically — **not a tolerance**. Converting screen
pixels to page units, including the hit-test/snap catch radius, is
entirely your shell's job and nothing in core will check it for you. See
Trap T-1.

Two coordinate subtleties inside user space itself:

- `Rect` (`page_tree.rs`) is **normalised**: `llx ≤ urx`, `lly ≤ ury`
  always, because ISO 32000-1 §7.9.5 permits the two corners in either
  order. Build one with `Rect::from_corners` (`page_tree.rs`), never by
  assigning the raw array positionally.
- `Quad` (`annot_author.rs`) has `ul`/`ur`/`ll`/`lr`. Because y is UP,
  **`ul.1` is the LARGER y** — see `Quad::from_rect` at
  `annot_author.rs`, which sets `ul: (rect.llx, rect.ury)`. A quad is a
  general quadrilateral (`/QuadPoints`, §12.5.6.10), so take bounds over
  all four corners, never from `ll`/`ur` alone.

### 2.1a Page ↔ device pixels at deep zoom (`pdfcer-render`)

The renderer's own mapping, for a shell that draws overlays or reads a
pointer over a region render. `region_base_geometry(&Page, scale, Rect)`
returns `RegionGeometry`; its `ctm64` (`Mat64`, `f64`) is default user space
→ the region raster's pixels, exactly the transform `render_page_region`
paints with.

- `RegionGeometry::page_to_device(x, y) -> (f64, f64)` — where a page point
  lands in the returned raster.
- `RegionGeometry::device_to_page(x, y) -> Option<(f64, f64)>` — a pointer
  or pixel position back to the page; `None` only for a degenerate page box.
- `Mat64::invert(self) -> Option<Mat64>` — the general `f64` inverse.

Do the mapping in `f64` end to end; `RegionGeometry::ctm` (`f32`) is
quantised to hundreds of pixels at deep zoom and is for handing straight to
`tiny_skia` only. Paths, clips, strokes, glyphs, images, form `/BBox` clips,
soft masks and annotation appearances land within 0.5 px of
`page_to_device` up to `MAX_GUARANTEED_REGION_SCALE`. Shading colour
boundaries (`sh`, shading patterns) are the exception: they are laid
relative to the raster in `f64` but evaluated in `f32`, so they can sit about
`d × 6e-8 × scale` px off, where `d` is the shading's own extent in points
(an axis length, a type 1 `/Domain` mapped size, a mesh triangle): 0 px
wherever `d × scale ≤ 10^6`, and for `d = 500 pt` 1 px at 10^5 and 6 to 18 px
at 10^6. Where the shading sits on the page no longer matters.

**Overlays a shell draws itself (request G361).** An `f32` page coordinate
near 2,384 pt steps by 0.000244 pt, half a pixel at 2,000 px per point, and
an `f32` translation of a few million pixels steps by half a pixel too. Each
verb below has a precise form that holds 0.1 px at 2,000 and 20,000 px per
point at the far edge of a 2,384 pt page; the `f32` forms are unchanged.

| To draw | Precise form | Notes |
|---|---|---|
| A ce dimension drag preview | `edit_preview::paint_dimension_preview64(&view, &preview, &RenderOptions, page_to_device: Mat64, &mut Pixmap) -> Diagnostics` | pass `RegionGeometry::ctm64`, or your own six coefficients through `Mat64::from_row`. Same pixels as `render_page_region` paints for the committed `/AP` |
| A text box preview | `edit_preview::paint_text_annotation_preview64(&view, &authored, &RenderOptions, page_to_device: Mat64, &mut Pixmap) -> Diagnostics` | as above; the shift to `authored.rect` is composed in `f64` |
| Typing preview outlines | `edit_preview::preview_outlines_at_origin(&view, &preview, &env) -> PreviewOutlines` | `space == OutlineSpace::GlyphOrigin`: path `i` is page space minus the glyph's origin, so small and exact in `f32`. Place it at `(preview.glyphs[i].matrix[4], matrix[5])`, which is `f64`. `preview_outlines` returns `OutlineSpace::Page` |
| A caret or selection from extraction | `ExtractedGlyph::precise: PreciseGlyph { x, y, advance, size: f64 }`, `ExtractedGlyph::advance_end64() -> (f64, f64)` | composed in `f64` from the operands as written (`cm`, `Tm`, `Td`, `TJ`, form `/Matrix`). `Tfs`, `Tc`, `Tw`, `Tz`, `Ts` and font widths enter as the `f32` the walk and the renderer both hold, so a glyph late in a show string can sit a few 1e-7 of its advance per earlier glyph from the render |
| The same from provenance | `GlyphProvenance::{text_matrix64, ctm64}: [f64; 6]` | `text_matrix` and `ctm` without the narrowing |

`ExtractedGlyph` is not `#[non_exhaustive]`, so a struct literal of it must
now name `precise` (`PreciseGlyph::from_f32(x, y, advance, size)` for a
synthesised glyph, or `PreciseGlyph::new`).

### 2.2 Page rotation is NOT applied to geometry

`Page::rotate` (`page_tree.rs`) is a display instruction — 0/90/180/270
clockwise. Every geometry value core hands you (`media_box`, `TextRun::bbox`,
`Bounds`, `Point`, snap candidates, hit-test input) is in **unrotated** page
space. Your canvas applies the rotation. Passing a rotation-adjusted point
back into `hit_test_point` will miss.

### 2.3 Page indices

Core is **0-based** everywhere (`PageText::page_index`, `TextMatch::page_index`,
the index into `page_tree::pages()`'s `Vec`). Humans are 1-based, and
`pdfcer` converts at the print boundary (`cmd_find_text` in `crates/pdfcer-cli/src/fields.rs`:
*"1-based page, matching every other page-addressing surface in this CLI.
The extraction is 0-based and the operator is not."*). Do the same, once, at
your presentation layer.

### 2.4 Error style

Every error type is `thiserror`-derived and **`#[non_exhaustive]`**. Your
`match` arms **must** carry a wildcard, and new variants will arrive. This is
deliberate (`lib.rs`) — treat a wildcard arm as "an unexpected
structural failure I will report verbatim", not as dead code.

`Option` vs `Result` is meaningful, not stylistic:
- `Result` = a real failure the caller must handle.
- `Option::None` = a spec-sanctioned absence or degradation (a dangling
  reference, an absent optional key, an inference that could not be made).
- `Object::Null` = the resolution of anything unresolvable, per §7.3.10,
  which explicitly *"shall not be considered an error"*.

---

## 3. Loading a document

**Module set:** `document`, `xref`, `parser`, `lexer`, `objstm`, `recover`,
`linearization`, `crypto`, `wrapper`.

**★ The headline: you touch almost none of it.** `lexer`, `parser`, `xref`,
`objstm`, `recover`, and all of `crypto::{standard,r5,aes,rc4,md5,apply}`
are `pub` for crate-internal reuse and for `pdfcer`/tests. They are
driven exclusively from inside `Document::from_bytes_with_password`
(`document.rs`). A GUI calls `Document::load*`, matches on `DocError`,
and then reads four accessors: `encryption()`, `recovery()`,
`linearization()`, `version()`.

### 3.1 Cheap probe (no parse)

```rust
use pdfcer_model::{probe_file, probe_header, PdfVersion, HEADER_SCAN_WINDOW};

let v: PdfVersion = probe_file(std::path::Path::new("in.pdf"))?;  // lib.rs
println!("declares {v}");                                          // Display -> "1.7"
```

Reads **at most `HEADER_SCAN_WINDOW` = 1024 bytes** (`lib.rs`), so it is
safe on a hostile multi-gigabyte file. The 1024-byte tolerance for a
leading BOM/whitespace is **empirical practice, not spec** — `lib.rs`
says so explicitly and records that an earlier revision miscited it.

Use this for a file-picker filter or a drag-and-drop hover check. It says
only *"looks like a PDF, declares M.N"* — nothing about whether it opens.

### 3.2 The real load

```rust
use pdfcer_model::document::{Document, DocError};

let doc = Document::load(std::path::Path::new("in.pdf"))?;   // document.rs
let version = doc.version();                                  // document.rs
let n_objects = doc.object_count();                           // document.rs
```

`Document::load` = `from_bytes(std::fs::read(path)?)` (`document.rs`).
`Document` **owns the complete source bytes for its lifetime**
(`document.rs`) — this is the provenance substrate that makes
minimal-diff saving possible, and it means a loaded `Document`'s memory
cost is at least the file size. Budget for it; do not hold twenty open.

`version()` reconciles the header against the catalog's `/Version` and
returns the **max** of the two (§7.5.5) — an incremental update can raise
the version without touching byte 0.

### 3.3 The load pipeline (what actually happens, in order)

Useful for mapping an error back to a stage and for a progress UI.

1. **Header probe** — `probe_header` — called at `document.rs`.
2. **Strict xref chain load** — `xref::load_xref_chain` — `document.rs`,
   defined `xref.rs`. Walks `/Prev`, cycle-guarded.
3. **`Document::assemble`** — `document.rs`, defined `document.rs`:
   1. **Phase 1** — eagerly parse every in-use file-level object
      (`document.rs`).
   2. **Phase 1.5** — decrypt in place (`document.rs`, defined
      `document.rs`).
   3. **Phase 2** — inflate object streams and parse compressed objects
      (`document.rs`, defined `document.rs`).
   4. **Linearization detect** — `linearization::detect` — `document.rs`.
4. **On xref failure of a recoverable kind** → rebuild-by-scan recovery
   (`recover::recover`, `document.rs`) then the same assemble.
5. **On header-probe failure** → recovery is still attempted
   (`document.rs`), succeeding only if the scan finds objects **and** a
   `/Catalog`; otherwise the original "not a PDF" error stands.

The load is **eager and strict**: every in-use object is parsed before
`load` returns. There is no lazy-object mode. For a large file this is
your dominant open cost — put it on a worker thread (see §5.3, the
`Send + Sync` note).

### 3.4 `DocError` — the complete table

`document.rs`, `#[non_exhaustive]`.

| Variant | Meaning | Your action |
|---|---|---|
| `Io(io::Error)` | file unreadable | report; not recoverable |
| `Encryption(EncryptionUnsupported)` | encrypted with a config pdfcer refuses (e.g. `/R` 6) | **no password will help** — show the specific reason |
| `PasswordRequired` | decryptable in principle; empty password already tried silently and failed | **prompt and retry** |
| `PasswordRequiresNormalisation` | `/R` 5 + non-ASCII password; pdfcer does not implement SASLprep so a *correct* password can be rejected | **do NOT say "wrong password"** — say pdfcer cannot verify this one |
| `Header(PdfError)` | not a PDF, and recovery also found nothing | report "not a PDF" |
| `Xref(XrefError)` | unrecoverable xref failure | not recoverable |
| `BadObject{id,offset,source}` | an xref-declared object failed to parse | not recoverable |
| `ObjectIdMismatch{expected,found,offset}` | table and body disagree | not recoverable |
| `ObjectStreamMissing{container,num}` | type-2 entry names an absent container | not recoverable |
| `ObjectStream{container,source}` | container present but undecodable | not recoverable |
| `ObjectStreamIdMismatch{…}` | pair table contradicts the xref | not recoverable |
| `NoCatalog` | trailer `/Root` missing or not a dict | not recoverable |
| `Recovery(RecoverError)` | recovery was attempted and failed cleanly | not recoverable — never a partial document |

Nested enums you may want to surface verbatim: `xref::XrefErrorKind`
(`xref.rs`, 12 variants), `parser::ParseErrorKind` (`parser.rs`, 12
variants), `lexer::LexErrorKind` (`lexer.rs`, 9), `objstm::ObjStmError`
(`objstm.rs`, 12), `recover::RecoverError` (`recover.rs`, 4),
`crypto::EncryptionUnsupported` (`crypto/standard.rs`, 7). All are
`#[non_exhaustive]`. Their `Display` strings are written to be shown to an
operator — prefer printing them over re-wording them.

### 3.5 Encryption: driving a password prompt

```rust
use pdfcer_model::document::{Document, DocError};
use pdfcer_model::crypto::AuthKind;

// ★ `None` is NOT the empty password. It means "no password known".
//   §7.6.3.1 requires trying the empty user password first and silently
//   in either case, so `None` still opens a permissions-only document
//   with no prompt (document.rs).
let doc = match Document::load_with_password(path, None) {          // document.rs
    Ok(doc) => doc,
    Err(DocError::PasswordRequired) => {
        // Genuinely has a non-empty user password. Prompt, then retry.
        let pw = prompt_for_password();
        match Document::load_with_password(path, Some(pw.as_bytes())) {
            Ok(doc) => doc,
            Err(DocError::PasswordRequired) => return Err("wrong password".into()),
            Err(DocError::PasswordRequiresNormalisation) => {
                // ★ NOT "wrong password". pdfcer cannot verify this one.
                return Err("password contains non-ASCII characters pdfcer cannot normalise".into());
            }
            Err(e) => return Err(e.into()),
        }
    }
    // No password will ever help for this one.
    Err(DocError::Encryption(e)) => return Err(e.into()),
    Err(e) => return Err(e.into()),
};

// Disclose what happened.
if let Some(enc) = doc.encryption() {                    // document.rs
    match enc.auth {                                      // document.rs
        AuthKind::EmptyUser => { /* no prompt was needed */ }
        AuthKind::User      => { /* user password: /P-limited access */ }
        AuthKind::Owner     => { /* owner password: full access, /P advisory */ }
    }
    let perms = enc.config.permissions();                 // crypto/standard.rs
    let can_print = perms.granted(pdfcer_model::crypto::PermissionBit::Print); // standard.rs
    // `granted` returns Option<bool>: None == "not applicable at this /R".
    let _ = enc.perms; // PermsCheck — Algorithm 3.13 verdict; see below.
}
```

Three things a shell gets wrong here:

- **Permissions are a disclosure, not a gate.** §7.6.3.1 states plainly
  that *"there is nothing inherent in PDF encryption that enforces the
  document permissions"* — quoted at `document.rs`. `permissions()`
  returns the dictionary's declared `/P`, and pdfcer never substitutes the
  decrypted copy. If you choose to grey out a button because of a
  permission bit, project rule 4 requires you to **say that you did**.
- **`PermsCheck::NotApplicable` is the ordinary answer for every `/R` ≤ 4
  document**, not a failed check. `PermsCheck::KeyUnavailable` likewise means
  "not checked": the document was opened without a key (§3.5.1). `document.rs` says so and warns
  a front end must not render it as one.
- **`AuthKind::EmptyUser` vs `Some(b"")`.** `None` means no password known;
  `Some(b"")` means the operator explicitly submitted an empty box. Same
  key, different `AuthKind`, and shells use it to know whether a prompt was
  ever shown (`crypto/standard.rs`).

#### 3.5.1 Attachments-only encryption: an open without the key

ISO 32000-1 §7.6.5 lets an encryption dictionary leave `/StmF` and `/StrF`
`/Identity` and name a real filter only in `/EFF`, so only embedded files are
encrypted. When the empty user password does not authenticate such a file,
pdfcer still opens it: pages, text, render and `/Info` read normally, and
`enc.auth` is `AuthKind::EmptyUser`. A file whose `/StmF` or `/StrF` names a
real filter is refused as before.

| Ask | Call | Meaning |
|---|---|---|
| Was a key derived? | `DocumentEncryption::has_key() -> bool` | `false` only for the keyless open above. `enc.perms` is then `PermsCheck::KeyUnavailable` (`/Perms` cannot be checked) and `/P` is unverified. |
| Which streams stay encrypted? | `DocumentEncryption::locked_streams() -> &[ObjId]` | Sorted. Embedded files `/EFF` governs (an untyped stream counts when a filespec's `/EF` or `/RF` names it), plus any stream whose own `/Crypt` names a real filter. Disclose the count (project rule 4). |
| May I read this stream? | `crypto::check_unlocked(id, &stream.dict) -> Result<(), crypto::StreamLocked>` | A locked stream's dict carries a leading `/Crypt` naming its filter, so every decoder refuses it; this gives the typed error. `StreamLocked` is `thiserror`, `Copy`, `Send + Sync + 'static`. |
| Is this attachment locked? | `pdfcer_attach::Attachment::locked: bool` | `extract_attachment` returns `AttachmentError::Locked(StreamLocked)` for it; ciphertext is never returned. |

`EncryptionConfig::embedded_file_cipher` reports `/EFF`'s cipher (default:
`/StmF`'s). Reopen with the password to unlock everything.

A keyless open edits and saves incrementally (`save_incremental`,
`to_incremental_bytes`): everything pdfcer writes is plaintext, as `/StmF` and
`/StrF` `/Identity` require, and the locked streams, `/Encrypt` and the first
`/ID` element are never rewritten (ISO 32000-1 §7.5.6, §7.6.2, §14.4).
`SaveReport::keyless` is then `Some(KeylessSave)`; disclose it (project rule 4).
The open is held to the declared `/P` like any user-password open:
`edit_refusal` returns `PermissionDenied` for a bit `/P` withholds and `None`
otherwise.

| Keyless | Outcome |
|---|---|
| Edit pages, annotations, forms, metadata; save incrementally | Allowed. `KeylessSave::locked_carried` counts the streams left as they were. |
| Detach a locked attachment | Allowed. `KeylessSave::locked_removed` counts it; its ciphertext stays in the earlier revision. |
| Add an attachment | Allowed by default (`UnencryptedAttachments::Allow`): the new embedded file stream is written with a leading Identity `/Crypt` filter (§7.4.10, §7.6.5) and named in `KeylessSave::unencrypted_attachments`. It is NOT encrypted, and the shell must say so on every such save. After `Document::set_unencrypted_attachments(UnencryptedAttachments::Refuse)` or `session.attachments_mut().set_unencrypted_attachments(..)` it is refused instead: `AttachmentKeyRefusal::NewAttachment` (`EditError::AttachmentKey`) from `attach_file`, `paste_attachment`, `add_file_attachment_annotation` and `add_screen_annotation`, before anything is staged, and `WriteError::AttachmentKeyUnavailable { id }` at save for an embedded file staged any other way. CLI: `--refuse-unencrypted-attachment`. |
| Copy or cut a locked attachment | `AttachmentKeyRefusal::Locked`. |
| Save a change to a locked stream, or one that stops it being an embedded file | `WriteError::LockedStreamChanged { id }`. |
| Save a change to `/Encrypt` or the first `/ID` element, or a stream naming a real crypt filter | `WriteError::EncryptionKeyUnavailable`. |
| Full rewrite (`save_full`, `to_full_bytes`, `rebuild`), so also applying redactions and a print-ready copy | `WriteError::KeylessFullRewriteRefused`; redaction is never downgraded to an appended revision. |
| Remove or change security | `EncryptError` (owner password required; `StreamLocked` once past that gate). |

`EncryptedRefusal::KeyUnavailable` and `WriteError::EncryptionKeyUnavailable`
remain for a keyless document whose strings or ordinary streams are encrypted.
With the key, an incremental save that writes an embedded file while `/EFF` differs
from `/StmF` returns `WriteError::EmbeddedFileFilterUnsupported` rather than
encrypt it under the wrong filter.

### 3.6 ★ Recovery detection — check this before offering "Save"

```rust
if doc.loaded_via_recovery() {                       // document.rs
    let r = doc.recovery().expect("just checked");    // document.rs -> &RecoveryReport
    // recover.rs — reason, file_level_objects, objstm_objects,
    // last_wins_collisions, stream_lengths_recovered,
    // missing_endobj_recovered, objects_dropped, candidates_unexamined,
    // objstm_encrypted_skipped, trailer_source, offset_start
    show_banner(r);
    disable_incremental_save();
}
```

Recovery is **automatic and not opt-in**: when the strict xref path fails
with a recoverable kind, or the header probe fails, core rebuilds the table
by scanning for `N G obj` headers and tells you afterwards. A recovered
document **cannot be saved incrementally** (`ARCHITECTURE.md` §5.10 / R67;
the writer refuses, `document.rs`). Both accessors are `const fn`
— free to call, so gate your save UI on them rather than on catching the
refusal.

`RecoveryReport` is a *counted* disclosure by design (project rule 4,
"fuzzy, never sneaky"): show the counts, do not summarise them to "the file
was repaired".

Recovery parses each scanned candidate, and parsing is metered: past about
sixteen times the file's size in parse work (plus 64 MiB) the remaining
candidates are left unparsed and counted in `candidates_unexamined`. Non-zero
means a **partial** document: objects defined later in the file are absent.
If nothing was confirmed by then, the open fails with
`RecoverError::WorkLimit { unexamined }` instead.

An **encrypted** file recovers too, and needs its password exactly as an
intact one does (same `PasswordRequired` / `Encryption(_)` errors; §7.6.1
leaves object headers plaintext, so the scan reads them). Its object streams
are ciphertext, so their members cannot be listed: they are counted in
`objstm_encrypted_skipped`, and non-zero means a **partial** document.


### 3.6b A file that contradicts itself OPENS, and says what pdfcer decided (`Pass 283.0`)

**The operator ruling this implements**, verbatim:

> *"We should be making pdfcer so that it opens pdfs that have errors, and have
> a way that it manages those errors such that they aren't fatal, and if the
> user can intervene in a decision that should always be an option along with
> them not having to intervene."*

Three obligations, and the API carries all three:

```rust
let doc = Document::from_bytes(bytes)?;              // 1. NOT FATAL
for a in doc.load_anomalies() {                      // 2. what was decided
    // LoadAnomaly::DuplicateDictKey { object, key, kept, discarded }
    // LoadAnomaly::StreamLengthRecovered { object }
    // LoadAnomaly::MissingEndobjRecovered { object }
    // LoadAnomaly::StreamEolRecovered { object }
    // LoadAnomaly::XrefRenumbered { subsections }
}
// 3. the operator takes the other value — re-load, do not patch
let other = Document::from_bytes_with_options(
    bytes,
    None,
    LoadOptions::new().with_duplicate_keys(DuplicateKeyPolicy::KeepFirst),
)?;
```

**What changed.** Three malformations that used to cost the whole document are
now decided and recorded: a dictionary naming one key twice (§7.3.7), a stream
whose `/Length` is absent or unusable (§7.3.8.2), and an object with no
`endobj` (§7.3.10). Each was already recoverable — the last two by policies
that existed and were reachable only from the cross-reference-recovery path.
A `stream` keyword ended by CR alone (§7.3.8.1) is read from the byte after the
CR only where `/Length` from there ends at `endstream` (`StreamEolRecovered`).
A classic subsection headed `1 n` over object 0's free entry is read from 0
when its objects carry the shifted numbers (§7.5.4, `XrefRenumbered`).

**Why a policy and not a fix.** §7.3.7 *is* a genuine `shall not` — *"Multiple
entries in the same dictionary shall not have the same key"*, identical in both
editions — but it binds the **file**. §2.1/§2.3 make conformance a property of
files and writers; clause 1 excludes validation methods. ISO 32000 therefore
neither obliges pdfcer to render such a file nor obliges it to refuse, and
`pdf-issues` #199 (open since 2022) says so directly: *"beyond the scope of
ISO 32000."* Which value wins is pdfcer's to choose **and to disclose**.

**Keep-last, on evidence.** qpdf, pdf.js and pdfium all keep the last
occurrence; none refuses. qpdf even warns in the same terms pdfcer now does.
★ This is **not** argued from §7.5.6's incremental-update ordering — that
ordering the standard makes meaningful, where §7.3.7's preceding sentence says
the ordering of a dictionary's entries *"shall be ignored"*. ISO's one resolved
duplicate-key erratum (#3, inline images) picked its winner by **content** and
rejected positional logic by name.

**Refusing the whole document was the strict reading plus two unstated
escalations** — dictionary → object → document — neither of which §7.3.7
authorises.

| you want | call |
|---|---|
| open a damaged file (the default) | `Document::from_bytes` |
| see what pdfcer decided | `Document::load_anomalies() -> &[LoadAnomaly]` |
| take the other value | `Document::from_bytes_with_options` + `LoadOptions::with_duplicate_keys` |
| …from a **path**, which is how shells open files | `Document::load_with_options(path, password, options)` |
| refuse malformed files instead | `LoadOptions::strict()` |

★ **Both entry points carry the options, and the second one is why.** `Pass
283.0` shipped the alternative reading on the **bytes** form only, and every
shell opens a **path** — the GUI's open-file action, `pdfcer`'s path argument.
Reaching the intervention therefore meant re-implementing `Document::load`'s
`std::fs::read` at each call site. That is **R245**'s shape — a facility
present on one route and absent on its twin — applied to an *affordance*
rather than a guard: the route the intended caller actually uses did not have
it. An intervention only reachable by rewriting the route beside it is
present, not offered.

★ **`LoadAnomaly::DuplicateDictKey` carries BOTH values, not a count.** A count
says pdfcer chose; only the pair lets a shell show the operator what it chose
between. Without that the intervention is theoretical.

★ **The alternative is taken by RE-LOADING, not by patching.** A decision made
during parsing is not a value that can be edited afterwards — the discarded one
was never built into the document. Carrying both would make every dictionary
lookup ambiguous for the life of the session to serve a case that is one
re-read away.

★ **`LoadOptions::default()` is NOT the derived default.**
`DuplicateKeyPolicy::default()` is `Refuse` — right for a parser, wrong for a
loader. The parser stays strict for every caller that constructs one directly
(fuzz targets, the recovery confirmation pass); the **loader** opts in.

CLI: `pdfcer --on-malformed keep-last|keep-first|refuse`, and `inspect` prints
every decision.

**A trailer `/Size` that under-reports** (§7.5.5 Table 15: entries numbered at
or above `/Size` "shall be ignored and defined to be missing"). Default
`SizePolicy::KeepListedEntries` keeps every entry the cross-reference section
lists and records `LoadAnomaly::SizeUnderReported { size, highest, kept }`
(`kind() == "size_under_reported"`); `LoadOptions::with_size_policy(SizePolicy::HideAboveSize)`
or `LoadOptions::strict()` takes the clause literally, and an edit that would
create an object number hidden that way is refused.

**A trailer `/Encrypt` that names no object** (§7.3.10: a reference to an
undefined object is null; §7.3.7: a null entry is an absent one). The document
loads as not encrypted and records `LoadAnomaly::EncryptUndefined { object }`
(`kind() == "encrypt_undefined"`); no key is derived and nothing is decrypted,
so protected content reads as damaged. `UnreadableObjectPolicy::Refuse`
(`LoadOptions::strict()`) refuses the file, and an `/Encrypt` naming an object
that exists but is not a dictionary is always refused.

**An in-use cross-reference entry whose offset is at or past the end of the
file** (§7.5.4) sends the load to recovery by scan, reported as
`RecoveryReason::EntryOutsideFile`; if the scan finds no document the table is
used as written.

**Damaged pages draw; the document is not rewritten.** Two read-side recoveries
for drawing shells, neither of which changes what an edit or save sees:

| you want | call |
|---|---|
| the pages of a tree with one bad kid | `page_tree::pages_tolerant(&doc) -> Result<TolerantPages, _>`: `pages` plus `repairs: Vec<PageTreeRepair>` (`KidSkipped { kid, error }`, `RootIsPage { root }`, `ResourcesReplaced { page, inherited }` for a `/Resources` that is not a dictionary, `MediaBoxReplaced { page, source }` for a `/MediaBox` that is missing, malformed or without area: the page's `CropBox`, `TrimBox`, `BleedBox` or `ArtBox` is used, else `page_tree::DEFAULT_MEDIA_BOX`, 612 x 792 pt; `PageTreeRepair::drops_pages()` tells a skipped kid from a kept page). Depth, page-count and cycle guards stay fatal, and a tree with every kid skipped fails with the first skip's error. `page_tree::pages` stays strict; editing uses it. |
| content read up to its damage | `ContentChunks::from_page(..)?.keep_damaged_prefix()` (any constructor); afterwards `damage() -> Option<&ContentError>` and `keywords_skipped() -> usize` (operator keywords dropped from array operands). Content with nothing readable before the damage still errors. `ContentStream::from_page` stays strict. |

Show the repairs and the damage to the operator (the CLI prints both, as notes);
they are inferences, not silent fixes.

### 3.7 Linearization

```rust
use pdfcer_model::linearization::Linearization;
match doc.linearization() {                                    // document.rs
    Linearization::None => {}
    l => if l.save_invalidates_fast_web_view() {               // linearization.rs
        warn("saving will remove Fast Web View");
    }
}
```

`Linearization` (`linearization.rs`) is `None | Live{declared_length} |
Stale{declared_length, actual_length}`. pdfcer **never repairs it and never
strips a stale `/Linearized` dictionary** (`document.rs`).
`linearization::detect(&[u8])` (`linearization.rs`) is infallible.

### 3.8 Encrypted-payload wrapper (§7.6.7)

```rust
use pdfcer_attach::wrapper;
let info = wrapper::detect(&doc);                    // wrapper.rs, takes any &G: ObjectGraph
if let Some(msg) = info.message() {                   // wrapper.rs
    show_banner(&msg);   // "the visible page is a cover sheet"
}
```

Cheap enough to run on **every** open (`wrapper.rs`: *"a detector an
operator has to remember to run is a detector that does not fire on the day
it matters"*). `WrapperInfo{is_wrapper, payload_name, payload_count}` —
`wrapper.rs`.

### 3.9 Resource limits (guards you must not remove)

All are pdfcer policy per `ARCHITECTURE.md` §10.1 unless noted.

| Constant | Value | Guards |
|---|---|---|
| `HEADER_SCAN_WINDOW` | 1024 B | header scan |
| `document::MAX_RESOLVE_DEPTH` | 32 | reference cycles → `Object::Null`, not an error |
| `lexer::MAX_TOKEN_LEN` | 1 MiB | unbounded token |
| `lexer::MAX_STRING_LEN` | 16 MiB | unbounded string |
| `parser::MAX_NESTING_DEPTH` | 256 | `[[[[…` stack bomb |
| `xref::STARTXREF_SCAN_WINDOW` | 4096 B | trailing scan |
| `xref::MAX_XREF_SECTIONS` | 1024 | `/Prev` cycle |
| `xref::MAX_XREF_ENTRIES` | 10,000,000 | table size |
| `xref::MAX_W_FIELD_WIDTH` | 8 | xref-stream `/W` |
| `xref::MAX_XREF_STREAM_ROW` | 32 | xref-stream row |
| `objstm::MAX_OBJSTM_OBJECTS` | 1,000,000 | `/N` before allocation |
| `objstm::MAX_OBJSTM_NODES` | 10,000,000 | values parsed from one object stream across its members; past it a member fails `ParseErrorKind::BudgetSpent` and loads as an unreadable object (`LoadAnomaly::ObjectUnreadable`) |
| `filters::MAX_DECODED_LEN` | 256 MiB | decompression bomb, enforced **incrementally** |
| `filters::MAX_DECODE_RATIO` | 64 | windowed decode (`StreamDecoder`; `ContentChunks` only after `.with_decode_floor(floor)`, off by default): budget is `max(floor, 64 × encoded length)`; past it the prefix is kept and `ReadStatus::BudgetSpent` / `ChunkTruncation::Budget` reported |
| `page_tree::MAX_TREE_DEPTH` | 64 | page-tree nesting, `page_slots` only (`pages`/`pages_in`/`pages_tolerant` walk iteratively, no depth cap) |
| `page_tree::MAX_TREE_NODES` | 4,000,000 | page-tree objects one walk visits |
| `page_tree::MAX_PAGES` | 1,000,000 | page count |
| `crypto::r5::MAX_PASSWORD_LEN` | 127 B | `/R` 5 truncation (spec) |
| `linearization::LINEARIZATION_SCAN_WINDOW` | 1024 B | **spec-mandated** (Annex F.3.3), not policy |

### 3.10 Traps — loading

- **T-3.1 `None` ≠ empty password.** `document.rs`. Passing
  `Some(b"")` when you meant "user hasn't typed anything" changes the
  reported `AuthKind` and therefore your UI's story.
- **T-3.2 `PasswordRequiresNormalisation` must not be shown as "wrong
  password".** `document.rs`: doing so *"would send the operator to
  re-check a password that was correct."*
- **T-3.3 A damaged **and** encrypted file is recovered** (§3.6) and then
  authenticated like any other: its password errors are the ordinary ones.
  `XrefErrorKind::EncryptionUnsupported` is never raised.
- **T-3.4 Object-level failures never trigger recovery.** `recover.rs`:
  recovery is scoped strictly to the xref-parse stage, so `BadObject`,
  `ObjectIdMismatch`, `ObjectStream*` after a clean xref load are terminal.
  Documented limitation, not an oversight — do not build a "try harder"
  retry on top.
- **T-3.5 `Document` retains the whole file buffer.** `document.rs`.
  Memory scales with file size, not object count.
- **T-3.6 Permissions are advisory.** §3.5 above. Enforcing one silently
  violates project rule 4.

### 3.11 Stability

Settled. `lexer.rs`, `objstm.rs`, `linearization.rs`, `span.rs` have only
their initial implementation commit (`d8b3903`, 2026-08-01). `parser.rs` and
`recover.rs` took two robustness fixes (`409a6b5`, `49dfe81`). `xref.rs`
took encryption and writer-fidelity work. **`crypto/*` is the youngest and
most active part** — `/R` 5 / AES-256 landed most recently (`bb6d678`,
`3618072`, 2026-08-12), and `/R` 6 is explicitly and currently unsupported
(`EncryptionUnsupported::UnsourcedRevision`, `crypto/standard.rs`).
Expect new `DocError`/`EncryptionUnsupported` variants; the
`#[non_exhaustive]` attributes already protect your match arms.

---

## 4. The object model

**Module set:** `object`, `span`.

### 4.1 `Object` — the COS value

`object.rs`, `#[non_exhaustive]`:

```
Null | Boolean(bool) | Integer(i64) | Real(f64) | String(Vec<u8>)
| Name(Name) | Array(Vec<Object>) | Dict(Dict) | Stream(Stream)
| Reference(ObjId)
```

Accessors, all `Option`-returning (`object.rs`): `as_int`,
`as_number` (widens `Integer` to `f64` per §7.3.3 NOTE 2 — **use this, not
`as_int`, for anything a producer may write either way**), `as_name`,
`as_dict`, `as_array`, `as_reference`.

`Integer` and `Real` are deliberately distinct. `String(Vec<u8>)` is **raw
bytes**, escapes already applied — interpreting it as *text* is
`textstring::decode_text_string`'s job (§8.6), never `String::from_utf8`.

### 4.2 `Dict` — and its one spec-driven surprise

`object.rs`: `pub struct Dict(pub Vec<(Name, Object)>)` — an ordered
`Vec`, not a hash map, so parsed entry order is preserved for minimal-diff
re-emission.

**★ `Dict::get` collapses null.** `object.rs`: an entry whose value is
`Object::Null` returns `None`, because §7.3.7/§7.3.9 make a null-valued
entry identical to an absent one. This is implemented once so no call site
needs a second null check. Consequently `Dict::len()` (`object.rs`) is
the **physical** count including explicit nulls and may exceed the number of
keys `get` will answer for. Use `len` only for serialisation; use `get` /
`contains_key` for semantics.

`Name` (`object.rs`) stores the **decoded** bytes with `#`-escapes
expanded, so `/Type` and `/Ty#70e` hash and compare equal. Names are raw
bytes, not guaranteed UTF-8. Look keys up with byte literals:
`dict.get(b"MediaBox")`.

### 4.3 `IndirectObject`, `ObjId`, `Provenance`

- `ObjId{num: u32, generation: u16}` — `object.rs`. `Display` renders
  `"num gen"`.
- `IndirectObject{id, value, provenance}` — `object.rs`.
- `Provenance` — `object.rs`, `#[non_exhaustive]`:
  `File(ByteSpan)` | `RecoveredFile(ByteSpan)` | `ObjectStream{container, index}`.

**★ `Provenance::file_span()` and `is_verbatim_safe()` answer different
questions.** `object.rs` returns `Some` for both `File` and
`RecoveredFile` — the bytes genuinely exist and a UI showing "where is this
object defined" is right to ask. `object.rs` (`is_verbatim_safe`) is
`true` only for `File`. The doc comment states the reason: testing
`file_span().is_some()` *"would silently start copying self-contradictory
bytes the day the third variant appeared."* Read-only shells only need
`file_span`; do not repurpose it as a save-safety test.

### 4.4 `ByteSpan`

`span.rs`: `{start: usize, len: usize}`, `Copy`, ordered, hashable.
Methods: `new`, `from_range`, `end`, `range`,
`slice(&[u8]) -> Option<&[u8]>`.

`slice` returning `None` *"always indicates a logic error (a span applied to
a buffer it wasn't produced from)"* — surfaced as `Option` rather than a
panic per the crate policy. If you see `None`, you mixed up buffers (very
likely base vs. session — see §5.2). `from_range` on an inverted range
degrades to a zero-length span rather than panicking (`span.rs`).

### 4.5 Worked sequence — read an arbitrary catalog key

```rust
use pdfcer_model::graph::ObjectGraph;
use pdfcer_model::object::Object;

let catalog = doc.catalog_dict().ok_or("no catalog")?;      // graph.rs
// /PageLayout is a name; /OpenAction may be an array or a dict.
let layout = catalog.get(b"PageLayout")                      // object.rs
    .map(|o| doc.resolve(o))                                 // graph.rs
    .and_then(Object::as_name)
    .map(|n| String::from_utf8_lossy(n.as_bytes()).into_owned());
```

Note the shape: `get` → `resolve` → `as_*`. **Always `resolve` before
`as_*`**, because any value position may hold an indirect reference
(§7.3.10 substitutability). Forgetting it produces a silent `None` on files
that happen to write the value indirectly — a bug that passes on your
fixtures and fails on a customer's file.

### 4.6 Stability

`object.rs` and `span.rs` are effectively frozen — `span.rs` has only
`d8b3903` (2026-08-01), `object.rs` took one fix (`409a6b5`, 2026-08-03,
adding `Provenance::RecoveredFile`). Treat as settled.

---

## 5. The graph abstraction and views

**Module set:** `graph`, `view`.

### 5.1 `ObjectGraph` — why most read APIs are generic

`graph.rs`:

```rust
pub trait ObjectGraph: Send + Sync {
    fn value(&self, id: ObjId) -> Option<&Object>;              //  REQUIRED
    fn trailer_entry(&self, key: &[u8]) -> Option<&Object>;     //  REQUIRED
    fn resolve<'a>(&'a self, obj: &'a Object) -> &'a Object;    //  provided
    fn resolved(&self, id: ObjId) -> &Object;                   //  provided
    fn catalog_dict(&self) -> Option<&Dict>;                    //  provided
    fn catalog_id(&self) -> Option<ObjId>;                      //  provided
    fn stream_raw(&self, stream: &Stream) -> Option<&[u8]>;     //  provided, None
    fn unreadable_object(&self, id: ObjId) -> bool;             //  provided, false
    fn unreadable_in_chain(&self, obj: &Object) -> bool;        //  provided
}
```

`resolve` reads an object that would not load as null, the same as one that
does not exist. `unreadable_object(id)` tells them apart: `true` when the file
defines `id` but loading it failed (`LoadAnomaly::ObjectUnreadable`); `false`
for an undefined object (§7.3.10: null, nothing missed). `unreadable_in_chain`
follows a reference chain and is `true` when it ends at such an object or runs
past the resolve depth limit. `Document` and `DocumentView` answer it; the
`EditSession` graphs and custom implementors keep the default `false`.

Implementors: `Document` (`graph.rs`), `DocumentView<'_>`
(`view.rs`), and `EditSession`'s overlay views. The trait exists so
there is exactly **one** page-tree walk, one outline walk, one copier —
correct for both the file-as-loaded and the file-as-edited
(`graph.rs`). The §7.3.10 resolution rules (dangling → null, cycle
depth-guarded) live in the provided methods so no view can get them subtly
different (`graph.rs`).

`stream_raw` returns a stream's undecoded data bytes (feed them to
`filters::decode_stream`). The default is `None`; `Document`,
`DocumentView` and the `EditSession` graphs override it, so a custom
implementor that does not reads every stream as absent.

**Which do you pass?** If a function takes `&G: ObjectGraph`, pass
`&doc` for the base file or `&session` for edited state. If it takes
`&DocumentView`, see §5.2 — that choice is load-bearing.

`Document` also has inherent `resolve` (`document.rs`) and `catalog`
(`document.rs`, `Result`-returning) with identical semantics; inherent
methods win method resolution, so both spellings work.

### 5.2 ★ `DocumentView` — and the base-vs-session trap

`view.rs`. Built by `Document::view()` (`document.rs`) or
`EditSession::view()` (`edit.rs`). It bundles three things: a
`&dyn ObjectGraph`, a **byte source**, and the version.

The byte source is the point. `StreamSource` (`view.rs`) is
`Contiguous(&[u8])` | `Split{base, staged}`. A `Document` has one buffer;
an `EditSession` has two, because content rewritten this session lives in a
staging buffer. So:

```rust
let v = doc.view();          // base revision — the file as it is on disk
let v = session.view();      // edited state — what the operator is looking at
```

`content.rs` states the consequence bluntly: *"Getting this wrong is
not a crash, it is the Pass 17.0 defect: the content parses fine and shows
the wrong document."* Every function in §7–§10 that takes a
`&DocumentView` inherits this choice.

Accessors: `graph()`, `source()`, `slice(ByteSpan)`,
`bytes() -> Option<&[u8]>`, `version()`.

**★ Use `view.slice(span)`, never `span.slice(doc.bytes())`.**
`DocumentView::bytes()` returns `Option` and is `None` for a split
(session) view (`view.rs`) — deliberately, because *"any answer
other than 'there isn't one' would be the X5 mis-slice hazard wearing a
plausible face."* If you find yourself unwrapping `bytes()`, you are about
to read a session's authored appearance streams off the end of the base
buffer.

`Document::view()` is cheap — *"two borrows plus a version probe. Building
one per call is the intended usage; there is nothing to cache"*
(`document.rs`).

### 5.3 Threading

`ObjectGraph: Send + Sync` (added 2026-08-07, `e4256f2`) exists specifically
so **a page can be rasterized off the UI thread** (`graph.rs`). The
doc comment quantifies why: inline rasterization of a real CAD sheet is
*"~10 s at 1× and ~58 s at 2× — not a slow redraw but a dead application."*
`DocumentView<'a>` is what crosses the thread boundary.

Build your shell assuming render and text extraction run on a worker from
day one. `pdfcer-render` also gained a `RenderCancel` / `RenderOptions.cancel`
mechanism in the same commit — see part 3.

### 5.4 Stability

`graph.rs` changed once since inception (the `Send + Sync` supertrait,
`e4256f2`, 2026-08-07). `view.rs` has one commit (`3a56b55`, 2026-08-02,
decision 018 — the change that created it). Both settled; note that
`view.rs`'s current signature *is* the post-migration shape, so the
base-vs-session distinction is a decided design, not a transitional state.

---

## 6. Pages

**Module:** `page_tree`.

### 6.1 Entry points

```rust
use pdfcer_model::page_tree::{self, Page, Rect, PageTreeError};

let pages: Vec<Page> = page_tree::pages(&doc)?;        // page_tree.rs
// Generic over any graph — use for an EditSession:
let pages = page_tree::pages_in(&session)?;            // page_tree.rs
```

**★ `pages(&doc)` is the base revision, not the edited state.**
`page_tree.rs` flags this with a warning marker: anything that must
see unsaved structural edits calls `EditSession::pages()` (`edit.rs`),
which walks the overlay through the same code. After a page delete, a base
walk still returns the deleted page.

Also available: `page_slots(&G) -> Vec<PageSlot>` (`page_tree.rs`) with
`PageSlot` and `InheritedRaw` — the unresolved view, for
writers that need to know where an attribute physically lives. A read-only
GUI wants `pages`/`pages_in`.

### 6.2 `Page` — `page_tree.rs`

| Field | Type | Notes |
|---|---|---|
| `id` | `ObjId` | always known (pages are reached via indirect `Kids`) |
| `resources` | `Arc<Dict>` | resolved: own, inherited, explicit empty, or **defaulted** — see the next row. Pages inheriting one dictionary share one `Arc` (5,000 pages inheriting 50,000 `/ExtGState` keys hold one copy, not 5,000); `(*page.resources).clone()` for an owned `Dict` |
| `resources_defaulted` | `bool` | **see below** (`Pass 290.0`) |
| `media_box` | `Rect` | normalised, user space, points |
| `crop_box` | `Rect` | the **effective** crop box: the written one ∩ `media_box` (ISO 32000-2 §14.11.2.1), defaulting to `media_box`; **this is what you clip display to** (Table 30). Do not intersect it again |
| `crop_box_resolution` | `BoxResolution` | `Defaulted` / `AsWritten` / `Clipped` / `Unusable` (no overlap with the media box → `media_box` used; ambiguity PB-A1). Report `Clipped`/`Unusable` off-canvas |
| `bleed_box`, `trim_box`, `art_box` | `Rect` | the page's **own** entry (not inheritable) ∩ `media_box`, defaulting to the effective `crop_box`. Not clipped to the crop box: the spec gives the crop box "no defined relationship" with them |
| `bleed_box_resolution`, `trim_box_resolution`, `art_box_resolution` | `BoxResolution` | as above; `Unusable` also covers a malformed array, which (unlike a malformed `/CropBox`) does not fail the page |
| `rotate` | `u16` | 0/90/180/270 clockwise, display only — see §2.2 |
| `contents` | `Vec<ObjId>` | in order; concatenate. Empty = empty page, **not** an error |
| `contents_unresolved` | `usize` | **see below** |
| `contents_flattened` | `usize` | nested `/Contents` arrays flattened on the way in (damage a pre-`Pass 111.0` pdfcer wrote) |
| `user_unit` | `f64` | `/UserUnit` (Table 30, not inheritable): one box unit is `user_unit / 72` inch. `1.0` when absent or not a finite positive number. Physical size = box × this; the renderer applies it (§ geometry in `03-capabilities.md`) |

**Building one (fixtures): `Page::with_boxes(id, media_box, crop_box, rotate) -> Page`.**
The page `pages` resolves for a page that writes no bleed/trim/art box: those
three equal `crop_box`, every `*_resolution` is `Defaulted`, `resources` empty,
`contents` empty, counters zero. `rotate` is normalised as the walk does
(`630` → `270`; not a multiple of 90 → `0`). `crop_box` is taken as given — pass
the effective (already clipped) box. Override other fields with struct-update
syntax, `Page { contents, ..Page::with_boxes(..) }`; a field added later gets a
default here, so such fixtures keep compiling. `Page` is deliberately **not**
`#[non_exhaustive]`: that would forbid struct-update syntax outside the crate.

**★ `contents_unresolved` is a count you must surface.** `page_tree.rs`:
a `/Contents` element naming an object not in the file degrades to nothing
(§7.3.10 makes a dangling reference the null object; Table 30 makes absent
`/Contents` an empty page). Non-zero means *"content the page asked for
could not be drawn or extracted."* The doc comment states the obligation
directly: *"a silently-empty page is indistinguishable from a genuinely
blank one, and the operator would have no way to tell that text they
expected is missing."* Under project rule 4 this is a disclosure, not a
diagnostic to swallow.

Note the boundary: an element of the wrong *type* (a number, a dict, a
non-reference) is still a hard `PageTreeError::BadContents`. Only
resolves-to-null degrades.

**★★ `resources_defaulted` is the same obligation one attribute along
(`Pass 290.0`).** `true` means `/Resources` was on neither the page nor any
ancestor, so `resources` is an empty dictionary **pdfcer supplied**. Until
`Pass 290.0` that case returned `MissingRequired("Resources")` — and because
the walk returns one `Result` for the whole tree, one such page cost the
caller EVERY page of the document. Acrobat writes such pages (a blank spacer
in a user-created stamp collection), and so did `fixtures/synthetic/minimal.pdf`.

What to do with it: report it off-canvas, never as a mark on the page (rule
4). When the flag is `true` and the page has content, expect a page-wide
scatter of resource-name failures — `fonts_unsupported`, `cs_unresolved`,
unpainted form XObjects — all with this one cause. Do **not** tell the
operator a contentless page is automatically harmless: §7.8.3 lets a form
XObject, including an annotation `/AP` stream (per ISO 32000-2's erratum),
inherit the page's resource dictionary.

The file is genuinely non-conforming — ISO considered conditioning
`/Resources` on `/Contents` and decided against it (`pdf-issues` #81, ISO
approved) — so say so if you are validating. Just do not charge the operator
the document for it: §2.2 scopes a reader's rendering duty to *conforming*
files and §1 puts conformance validation outside the standard's scope, so
refusal was a choice, never an obligation.

Same boundary as `/Contents`: a `/Resources` that is present and is not a
dictionary is a hard `PageTreeError::BadResources`. Absent, or a reference
that dangles (§7.3.10 + §7.3.9), degrades.

### 6.3 `Rect` — `page_tree.rs`

`{llx, lly, urx, ury}: f64`, **always normalised** (min,min)→(max,max)
because §7.9.5 allows the corners in either order. Construct via
`Rect::from_corners(x1,y1,x2,y2)`. `width()` and `height()`
 are non-negative by construction.

### 6.4 `PageTreeError` — `page_tree.rs`, `#[non_exhaustive]`

`NoPageTreeRoot` · `BadKid(ObjId)` · `Cycle(ObjId)` ·
`TooDeep` (`page_slots` only) · `TooManyPages` · `TooManyNodes` ·
`MissingRequired(&'static str)` · `BadResources` ·
`BadRectangle(&'static str)` · `BadRotate(i64)` · `BadContents` ·
`ContentsTooLarge`. **Twelve variants.**

★ `MissingRequired` means `MediaBox` and nothing else since `Pass 290.0`.
An absent `/Resources` no longer fails the page — see `resources_defaulted`
below — because Table 30 itself names the empty dictionary as the value for
*"the page requires no resources"*, while no clause anywhere names a default
media box. `BadResources` is the narrow survivor: `/Resources` present and
not a dictionary.

A well-formed empty tree (`/Count 0`, empty `Kids`) returns an **empty
vec, not an error** (`page_tree.rs`).

### 6.5 Worked sequence — page list for a thumbnail rail

```rust
use pdfcer_model::page_tree;

let pages = page_tree::pages(&doc)?;
for (i, p) in pages.iter().enumerate() {
    let w = p.crop_box.width() * p.user_unit;   // physical points
    let h = p.crop_box.height() * p.user_unit;
    // Swap for display if the page is rotated 90/270.
    let (dw, dh) = if p.rotate % 180 == 90 { (h, w) } else { (w, h) };
    push_thumbnail(i, dw, dh, p.contents_unresolved > 0 /* show a damage pip */);
}
```

### 6.6 Traps — pages

- **T-6.1 `pages()` is the base document.** Use `EditSession::pages()` for
  edited state (`page_tree.rs`).
- **T-6.2 Clip to `crop_box`, size from `crop_box`, not `media_box`.**
  Table 30; `page_tree.rs`.
- **T-6.3 `rotate` is not applied to any geometry core returns.** §2.2.
- **T-6.4 An empty `contents` vec is legal.** Do not treat it as failure.
- **T-6.5 `contents_unresolved > 0` is silent data loss unless you show it.**

### 6.7 Stability

Settled — `page_tree.rs` has two commits: initial (`d8b3903`) and the
dangling-`/Contents` degradation (`409a6b5`, 2026-08-03) that added
`contents_unresolved`.

---

## 7. Content streams

**Module:** `content`.

This is the lossless token layer beneath text extraction and the vector
model. You need it directly only if you are inspecting or annotating raw
operators; for selection and text, prefer §8 and §10.

### 7.1 Entry points

```rust
use pdfcer_model::content::{ContentStream, ContentError, ContentTokenKind};

// Decode + concatenate + tokenize a page's /Contents.
let cs = ContentStream::from_page(&doc.view(), &page)?;   // content.rs
// Or tokenize bytes you already have:
let cs = ContentStream::parse(decoded_bytes)?;            // content.rs

for op in cs.operations() {                                // content.rs
    match op.operator_name(&cs.buf) {                      // content.rs
        Some(b"Tj") | Some(b"TJ") => { /* operands in op.operands */ }
        Some(name) => { /* other operator */ }
        None => { /* ★ an inline image (BI…EI) — NOT an operator */ }
    }
}
```

`ContentStream{buf: Vec<u8>, tokens: Vec<ContentToken>}` — `content.rs`.
`buf` is the **decoded, concatenated** content; every `ContentToken::span`
indexes into it (not into the file). `ContentTokenKind` (`content.rs`) is
`Operand(Object)` | `Operator` | `InlineImage{params, data}`.

Multiple `/Contents` streams are joined with a single LF (`content.rs`),
because §7.7.3.3 guarantees the split falls on a token boundary but not that
the boundary carries whitespace.

`ContentError` — `content.rs`, `#[non_exhaustive]`: `Lex`, `BadOperand`,
`TooDeep`, `BadInlineParams`, `UnterminatedInlineImage`, `Decode`,
`NotAStream`.

### 7.2 Traps — content

- **T-7.1 `operator_name` returns `None` for an inline image**, not
  `b"BI"` (`content.rs`). `.unwrap()` here panics on any page with
  an inline image.
- **T-7.2 `operations()` silently drops trailing operands with no
  operator** (`content.rs`) — the tolerance every real viewer
  applies. The tokens remain in `self.tokens` for lossless re-emission, so
  a token-count and an operation-count will legitimately disagree.
- **T-7.3 Spans index the decoded buffer, not the file.** Mixing a
  `ContentToken::span` with `doc.bytes()` gives garbage, not an error.
- **T-7.4 `from_page` takes a `DocumentView`** — base vs session, §5.2.

### 7.3 Stability

Two commits; the `from_page(view, page)` signature is the *result* of
decision 018 (`3a56b55`, 2026-08-02), so treat it as post-migration settled.

---

## 8. Text extraction

**Module set:** `text_extract` (+ `textstring`, `text_state`).
`text_extract` and `text_state` live in `crates/pdfcer-text/src/`, re-exported
at their `pdfcer_core::` paths; line references in this section are into that crate.

**★ Structural fact:** `text_extract/mod.rs` declares
`mod layout;` and `mod page;` — **private**. Everything in `page.rs` and
`layout.rs` is internal. `pub mod cmap;` and `pub mod font;`
 are public. Do not attempt to build against
`text_extract::page::*` or `::layout::*`; they do not exist outside the
crate.

### 8.1 The six entry points

```rust
// text_extract/mod.rs
pub fn extract_page(doc: &Document, page: &Page, page_index: usize,
                    options: &ExtractOptions) -> Result<PageText, ExtractError>;      //
pub fn extract_page_view(doc: &DocumentView<'_>, page: &Page, page_index: usize,
                    options: &ExtractOptions) -> Result<PageText, ExtractError>;      //
pub fn extract_document(doc: &Document,
                    options: &ExtractOptions) -> Result<ExtractedText, ExtractError>; //
pub fn extract_document_view(doc: &DocumentView<'_>,
                    options: &ExtractOptions) -> Result<ExtractedText, ExtractError>; //
pub fn extract_pages(doc: &Document, indices: &[usize],
                    options: &ExtractOptions) -> Result<ExtractedText, ExtractError>; //
pub fn extract_pages_view(doc: &DocumentView<'_>, indices: &[usize],
                    options: &ExtractOptions) -> Result<ExtractedText, ExtractError>; //
```

The `_view` variants exist for the base-vs-session choice (§5.2). Use them
for anything reflecting unsaved edits.

`ExtractError` — `mod.rs`: `PageTree(PageTreeError)`,
`NoSuchPage{index, count}`, `Content(ContentError)`.

**★ The plural and singular forms have different failure semantics.**
`extract_document*` / `extract_pages*` **swallow** a per-page content
failure: the page becomes an empty-`runs` `PageText` and the failure is
counted in `TextDiagnostics::pages_unreadable` (`mod.rs`).
`extract_page` / `extract_page_view` **propagate** `ExtractError::Content`
for the one page requested (`mod.rs`). A whole-document extract
that "worked" may therefore have lost pages — check the diagnostic.

### 8.2 `ExtractOptions` — `mod.rs`, `#[non_exhaustive]`, builder-style

| Field | Default | Note |
|---|---|---|
| `include_artifacts` | `false` | policy, not conformance — §14.8.2.2 requires nothing |
| `word_gap_ratio` | `0.20` | derived word space |
| `word_gap_auto` | `false` | `with_word_gap_auto(true)`: measure the threshold per page (G209) — the midpoint of the widest gap between the page's letter-gap and word-gap clusters, searched in 0.06–0.60 em; a page with no such valley (under 12 positioned gaps, or one cluster) keeps `word_gap_ratio`. Each `PageText` reports `word_gap_ratio: f32` (the threshold used) and `word_gap_measured: bool` — disclose them off-canvas ("spaces at gaps over 0.11 em, measured"). Persisted as `Settings::word_gap_auto`; CLI `extract-text --auto-word-gap` |
| `line_gap_ratio` | `0.30` | derived line break |
| `backward_jump_ratio` | `0.50` | two-column detection |
| `max_form_depth` | `64` | corpus-corrected; a conformant PDF/A file has a 32-deep chain |
| `capture_provenance` | `false` | **must opt in** for per-glyph provenance |
| `unmappable_code` | `ReplacementChar` | the sentinel for an unmappable code |
| `actual_text` | `Always` | whether `/ActualText` replaces glyph-derived characters |
| `ocr_layer` | `All` | `OcrLayerFilter::{All, OnlyOcrLayer, WithoutOcrLayer}` (`with_ocr_layer`); applied during the walk, so `plain_text`, `block_layout`, table detection and the docx/xlsx/ods exports all see the same subset |

**★ The three gap ratios have zero spec basis** (`mod.rs`, negative
results S3/S4). If you expose them as settings, label them as heuristics,
not conformance knobs. The last two are `settings::UnmappableCode` /
`settings::ActualTextPrecedence` — spec ambiguities deliberately made
settings per the operator's standing directive (R169), not hard-coded.

### 8.3 Getting a string out

```rust
use pdfcer_text::text_extract::{self, ExtractOptions};

let opts = ExtractOptions::default();
let all = text_extract::extract_document(&doc, &opts)?;   // mod.rs
let s = all.plain_text();      // mod.rs — sourced chars + derived whitespace
let s2 = all.sourced_text();   // mod.rs — ONLY characters the file actually contains
```

**★ Pages are joined by U+000C (form feed), never `\n`** (`mod.rs`).
Splitting on `\n` will not separate pages and may merge one page's last line
with the next page's first.

**★ `sourced_text()` is not readable prose.** Line breaks are *always*
derived, even in Tagged PDF (`mod.rs`, negative result S5), so
`sourced_text` for a two-line file is `"HelloworldSecond line"` with no
separator. Use `plain_text()` for anything a human reads;
`sourced_text()` only when you must prove a character came from the file.

### 8.4 Positioned runs and glyphs — what a highlight needs

```rust
use pdfcer_text::text_extract::{self, ExtractOptions, TextOrigin};

let opts = ExtractOptions::default().with_provenance(true);   // mod.rs
let all = text_extract::extract_document(&doc, &opts)?;

for page in &all.pages {                       // Vec<PageText>            mod.rs
    for run in &page.runs {                    // Vec<TextRun>, content order  mod.rs
        if run.artifact.is_some() { continue; }         // ★ see T-8.3
        let bbox = run.bbox;                            // Option<Rect>, USER SPACE, f64
        if run.origin == TextOrigin::Glyphs {
            for g in &run.glyphs {                       // ExtractedGlyph     mod.rs
                let (x, y) = (g.x, g.y);                 // user space, f32, points
                let adv    = g.advance;                  // user space, f32
                let size   = g.size;                     // EFFECTIVE size, user space, f32
                // ★ NOT one char per glyph:
                let text = &run.text[g.text_start as usize
                                    ..(g.text_start + g.text_len) as usize];
            }
        }
    }
}
```

`TextRun`: `text`, `origin`, `glyphs`, `artifact`, `mcid`, `mcid_stream`
(which content stream's MCID namespace `mcid` belongs to),
`artifact_subtype: Option<ArtifactSubtype>` (`Header` | `Footer` |
`Watermark` | `Other(name)`, Table 363 — how to tell a running head from
a running foot),
`bbox: Option<Rect>`,
`in_ocr_layer: bool` (inside pdfcer's own OCR layer: the `pdfc_OCR` tag with
`/Producer (pdfcer)`; another tool's invisible text is `false` — use
`ExtractedGlyph::invisible` for that); method `direction() -> (f32, f32)`.
★ `text` is **not** one `char` per glyph and the run is **not** one show
operator — see §8.4.0 before building anything that locates an edit from a
run.
`TextOrigin`: `Glyphs` | `ActualText` | `DerivedWordSpace` |
`DerivedLineBreak`. Only `Glyphs` runs have glyphs.
`ExtractedGlyph`: `code`, `rung`, `text_start`, `text_len`,
`x`, `y`, `advance`, `size`, **`direction: (f32, f32)`**, `invisible`,
`weight`, `precise`, `provenance`; methods `up()`, `advance_end()`, `advance_end64()`, `cell()`.
`FontWeight { value: u16, source: WeightSource }`; `is_bold()` is
`value >= 600`; `FontWeight::UNKNOWN` is 400/`Default`. The source is
chosen in this order:
1. `Declared`: the descriptor's `/FontWeight` (Table 122), clamped to
   100–900. A Type0 font's descendant descriptor is used too.
2. `FontName`: a style word in `/BaseFont`, with the subset tag stripped
   and the longest word tried first. For example, `SemiBold` gives 600,
   not 700.
3. `Synthetic`: text drawn with `Tr` 2 or 6 (fill+stroke) over a font
   lighter than 700 reads as 700.

`/ForceBold` and `/StemV` are ignored, per Table 332.
`GlyphProvenance`: `operator_span`, `text_matrix`, `ctm`, `text_matrix64`, `ctm64`,
`tf_size`, `line_width`, `composite`, … — `None` for every glyph unless
`capture_provenance` was set.

**Is this run synthetic bold or italic? (`G087`)** Call
`text_edit::synth::detect_at(base_font, &prov) -> StyleSynthesis`; you
supply the `/BaseFont` (provenance does not carry it). Synthetic bold is
`Tr` 2 or 6 with a stroke between 0.5× and 2× `BOLD_STROKE_RATIO` of the
font size in text space (`line_width / (tf_size × matrix_scale(text_matrix))`),
on a face whose name does not claim bold. So a `2 Tr 0.1 w` outline at 12 pt,
or a `0 w` hairline, is NOT bold. Synthetic italic is a shear in
`text_matrix` (`synth::shear_of`, which also handles rotated matrices) on a
face whose name does not claim italic. `prov.render_mode()` is the `Tr`
in force. `prov.line_width` is the `w` in force, set by `w` or an
`/ExtGState /LW`, in **user space**; multiply by the `ctm` scale to get
page units.
CLI twin: `pdfcer text-locate` prints a `target … font=F render_mode=M
line_width=W synthetic=S` line per located run, resolving `/BaseFont` from
the drawing stream's own `/Resources` (the form's, else the page's).

#### ★★★ 8.4.0 A run's `text` is not one character per glyph, and a run is not one show operator (`Pass 145.0`)

**Two facts a caller building an edit locator out of a run needs, both of
which were true and neither of which was written down anywhere they would
look.** A consuming project got each of them wrong in turn, on the same
afternoon, and the operator-facing symptom was *"eleven pieces of text went
bold and the twelfth refused"* on a page where nothing is unusual.

##### `text.chars().count()` is not `glyphs.len()`

`/ToUnicode` maps a character **code** to a **string**, not to a character
(ISO 32000-1 §9.10.3). So **one glyph can carry several characters**: an
`ffl` ligature is one glyph and three `char`s; a code mapping above the BMP
is one glyph and two `char`s. `ExtractedGlyph::text_start` / `text_len`
already say this — they are a **range**, not an index — but a caller reading
"what text is in this run" lands on `TextRun::text` and sees a `String`.

Measured over pdfcer's fixture corpus: **1 of 191 synthetic runs** has
`len(text) != len(glyphs)` (`text/identity-h-tounicode.pdf` — 8 characters
over 6 glyphs). That ratio is the trap, not a reassurance: **it is near-zero
on synthetic test text and routine on real typeset copy**, so a locator built
on a 1:1 assumption passes every fixture a shell writes for itself and fails
on the customer's document.

⇒ **Do not rebuild a `find` string from a run and expect it to match the
content stream.** Use `FormatRequest::whole_operator(page, span)` to
restyle it, or `EditRequest::whole_operator(page, span, replacement)` to
replace its text — see `02-editing-and-saving.md`.

Both halves are named here deliberately. This paragraph previously named only
the restyle verb, and it is the paragraph a consuming project was acting on
when it filed a defect saying the edit verb could only be addressed by `find`
(2026-08-28, `Pass 152.0`). A locator-facing sentence that names one of two
sibling verbs reads as a statement that the other has no such route.

##### A `TextRun` is NOT a show operator

`text_extract::layout` closes a run on **geometry** (a gap, a direction
change, a style change). A producer closes a `Tj`/`TJ` wherever its writer
felt like. The two agree often enough to look like a rule and **do not**:

| measured over `fixtures/` — 4,289 files, 1,623 with text | |
|---|---:|
| runs | 18,559 |
| glyphs | 669,436 |
| distinct `operator_span` groups | 29,246 |
| **runs carrying glyphs from MORE THAN ONE show operator** | **2,420 (13 %)** |

`crates/pdfcer-core/tests/operator_span_invariant.rs` is that measurement, and
it re-runs on every `cargo test`.

##### ★ The invariant you may rely on, now that it is measured

> **The glyphs sharing one `GlyphProvenance::operator_span` slice a
> contiguous, matchable range out of their run's `text`.**

**0 exceptions in 29,246 operator groups.** Both halves are asserted by that
test file: contiguity (no other operator's glyphs interleave inside the
range) and clean indexing (the slice lands on `char` boundaries inside
`run.text`). This was previously undocumented load-bearing behaviour that a
downstream project had already shipped against without being able to check
it; it is now a guarantee, and a `layout` refactor that breaks it turns that
test red rather than a customer's document.

**What is NOT guaranteed:** that a run has only one such group — see the 13 %
above.

##### Getting a span from outside the library

`pdfcer extract-text --json --spans` emits `op_start`, `op_len` and
`stream` per glyph. Without `--spans` those three fields are **absent**, not
zero, because provenance capture is off by default and "not captured" must
not read as "offset 0". `stream` is `"page"` or `"form:N"`, and it is not
optional to read: a page's `/Contents` are concatenated into one decoded
buffer and every form XObject is a separate one, so a form's span pinned
against the page names a different operator or none.

#### ★★★ 8.4.1 Text is not always horizontal — `direction` (`Pass 139.0`)

**`advance` and `size` are MAGNITUDES.** They are the lengths of the two
transformed basis vectors of §9.4.4's text rendering matrix. Until
`Pass 139.0` the directions were discarded, and every consumer downstream
had no choice but to assume the text ran along `+x`.

That assumption holds for virtually every word-processor page and **fails on
every CAD title block**, which stamps its source path with
`Tm = [0 1 -1 0 e f]` — ordinary horizontal-mode text placed by a rotated
matrix, **not** §9.7.4.3 vertical writing mode.

| you want | use | not |
|---|---|---|
| the next glyph's origin | `g.advance_end() -> (f32, f32)` | `g.x + g.advance` |
| a glyph's page-space box | `g.cell() -> Rect` | `min(x, x+advance)`, `y-0.25*size` … |
| which way a run reads | `run.direction() -> (f32, f32)` | assuming `(1, 0)` |
| "up" from the baseline, for a caret or `/QuadPoints` | `g.up()` | `(0, 1)` |
| a caret's page-space point | `model.caret_point(pos) -> Option<(f32,f32)>` | `model.caret_x(pos)` |

`(1.0, 0.0)` for ordinary horizontal text and for a degenerate matrix, so a
consumer that ignores `direction` entirely behaves exactly as it did before
the field existed.

**Every glyph in one run shares that run's direction**, guaranteed:
`text_extract::layout` closes a run on a direction change, and
`EditableTextModel`'s Stage 1 splits a line on one. So `TextRun::direction()`
answers from the first glyph without a scan, and `Line::direction` is a claim
about the whole line rather than about its head.

**What `direction` is not.** It is not `/WMode 1`. It is not a reading order
(§14.8.2.3.1's *"may or may not coincide"* still stands — content order is
unchanged). And `advance` is still **unsigned**: a glyph whose §9.4.4
displacement came out negative (a negative `Tc` larger than the glyph, a
negative `Tz`) steps *backward* along `direction` and that sign is not
published. No such glyph exists in the corpus; the alternative would have
flipped `direction` by 180° mid-run, which is worse for every consumer that
wants to orient a caret.

**The measurement**, so the size of this is not in doubt: on a SOLIDWORKS
drawing set whose title block carries the source path stamped vertically,
extraction returned that one line as **82 glyphs in 72 runs separated by 71
derived line breaks**. It pasted into a text editor as one character per
line. Acrobat returns one line.

Coordinate summary for this section:

| Value | Space | Units | Type |
|---|---|---|---|
| `ExtractedGlyph::{x,y,advance,size}` | default user space (y-UP) | points | `f32` |
| `ExtractedGlyph::precise.{x,y,advance,size}` | the same four, for deep zoom (§2.1a) | points | `f64` |
| `ExtractedGlyph::direction` | default user space, **unit vector** | — | `(f32, f32)` |
| `TextRun::bbox` | default user space | points | `Option<Rect>` (`f64`) |
| `GlyphProvenance::tf_size` | **text space** — the raw `Tf` operand | unscaled | `f32` |
| `GlyphProvenance::drawn_size()` / `em_scale()` | default user space — `tf_size × em_scale`, `em_scale` = length of text space's vertical unit through `Tm` then the CTM | points / ratio | `f32` |
| `GlyphProvenance::{text_matrix, ctm}` | §8.3.3 row-vector `[a b c d e f]` | — | `[f32; 6]` |
| `GlyphProvenance::{text_matrix64, ctm64}` | the same two, unnarrowed (§2.1a) | — | `[f64; 6]` |
| `GlyphProvenance::operator_span` | decoded-content byte offsets | bytes | `ByteSpan` |
| `GlyphProvenance::line_width` | **user space**, the `w` operand (§8.4.3.2) | unscaled by the CTM | `f32` |

Note the pairing: `ExtractedGlyph::size` is the **effective** size (the
y-scale of the text rendering matrix); `GlyphProvenance::tf_size` is the
**raw operand**. `mod.rs` contrasts them explicitly. Use `size` to
draw; use `tf_size` only to reason about the source operator.
`GlyphProvenance::drawn_size()` is the same number from provenance alone
(`tf_size × em_scale()`; `Tz` and `Ts` do not enter), and
`FormatRequest::drawn_size(points)` is its inverse: the engine solves the
`Tf` operand per matched operator, so a CAD run at `1 Tf` under a 13.2×
`Tm` asked for 24 is drawn at 24 (G208). Show `drawn_size()`, send
`drawn_size(points)`; a shell needs no matrix arithmetic of its own.

### 8.4.2 The structure tree — reading order and element types (`Pass 372.0`)

```rust
use pdfcer_text::structure_tree::{self, StructKid, StructTreatment};

let tree = structure_tree::read_structure_tree(&doc, &opts)?;   // untagged: Ok, empty
for (i, e) in tree.elements.iter().enumerate() {   // pre-order = logical reading order
    // e.resolved_type: role-mapped standard name ("H1", "TD"); e.raw_type: /S as written
    // e.standard: false when the chain never reached a standard type
    // e.treatment: Normal | NonStruct | Private | Artifact
    let text = tree.element_text(i);               // ActualText replaces the subtree
    let boxes = tree.element_bbox(i);              // Vec<(page_index, Rect)>, user space
}
```

- `StructElement`: `raw_type`, `resolved_type`, `namespace`, `standard`,
  `treatment`, `parent`, `depth`, `object`, `id`, `title`, `alt`,
  `actual_text`, `expansion`, `lang`, `effective_lang` (inherited),
  `page_index`, `kids`, and for standard `TH`/`TD` `row_span`/`col_span`
  (default 1), `scope`, `headers`; `list_numbering` (inherited). Attributes
  resolve `/A` then `/C` via ClassMap, later wins (ISO 32000-2 §14.7.6).
- `StructKid`: `Element(index)` (always a later index), `MarkedContent
  { page_index, stream, mcid, runs, declared }` (`runs` index into the
  `runs` of the `tree.text.pages` entry with that `page_index`), `Object { page_index, object,
  subtype, rect }` (an annotation or XObject by OBJR).
- Role mapping always applies once, even to a standard name (ISO 32000-2
  §14.7.3 NOTE 3), then follows the chain; `/NS` elements use that
  namespace's `RoleMapNS`. PDF 2.0 namespace accepts `Hn`.
- `tree.diagnostics` counts every disagreement between the tree and the
  content (`named_not_declared`, `declared_unclaimed`, `claimed_twice`,
  `role_map_cycles`, `elements_revisited`, `page_unresolved`, …). Nothing
  is guessed silently; a broken tree still returns what it could read.
- `PageText::marked_content_ids` lists every `(ContentStreamRef, mcid)` a
  `BDC` declared on the page, including sequences with no text — the join
  needs it to tell "declared, no text" from "absent".
- `structure_tree::has_structure_tree(&view) -> bool` reads the catalog
  only: whether `/StructTreeRoot` is a dictionary. Use it before paying for
  any extraction (G067).
- `structure_tree::read_structure_tree_in_pages(&view, &indices, &opts)`
  extracts only those pages (view page list, in the order given;
  `NoSuchPage` past the end). The whole tree is still walked, so
  `elements` and depths match a full read. Marked content on other pages
  stays unjoined (`runs` empty, `declared: false`) and is counted in
  `diagnostics.content_on_other_pages`, not in `named_not_declared`,
  `claimed_twice` or `declared_unclaimed`. `tree.text.pages` follows
  `indices`.
- CLI: `pdfcer extract-tags in.pdf [--json] [--painted-bounds] [-o out]`.

#### 8.4.2a Painted bounds — what an element actually paints (`Pass 706.0`)

`element_bbox` is the glyph hull: a table cell with no text has none, and
a cell's fill or rule is ignored. `structure_bounds` walks the same pages'
content once more and records, per `(page, stream, MCID)`, the box of
everything the sequence paints.

```rust
use pdfcer_text::structure_bounds::{self, NoBoundsReason};

let painted = structure_bounds::read_painted_bounds(&view, &tree)?; // walks tree.text.pages
let rects = tree.element_painted_bounds(i, &painted); // Vec<(page_index, Rect)>, one per page
for u in tree.elements_without_painted_bounds(&painted) {
    // u.element, u.reason: PageUnresolved | McidNotFound | NothingPainted | NoContent
}
```

- What counts as painted, all in default user space and intersected with
  the clip in force: text (the extraction runs' boxes, clipped by the
  clip at show time); filled paths; stroked paths widened by half the
  line width under the CTM; images and inline images (the unit square
  under the CTM); `sh` (the clip, or the crop box when there is none). A
  form XObject's `/BBox` clips its content; a form with no MCIDs of its
  own paints into the enclosing sequence (ISO 32000-2 §14.7.5).
- Nested `BDC`: the innermost MCID owns the paint; `BMC` and property
  lists without an MCID inherit the outer one (ISO 32000-1 §14.7.4).
  MCIDs are per stream: a `/Stm` form's MCID 0 is a different sequence
  from the page's MCID 0.
- `/OBJR` to an annotation gives its `/Rect`; to an XObject, its placed
  bounds on its `/Pg` page (the image's unit square or the form's `/BBox`
  under the CTM, clipped), unioned over every placement on that page.
- `PaintedBounds::sequence(page, stream, mcid)` and `placement(page,
  ObjId)` expose the raw maps (non-text paint only for `sequence`).
- Reasons, in precedence when an element's content disagrees:
  `PageUnresolved` (no `/Pg` reached), `McidNotFound` (no `BDC` declares
  it), `NothingPainted` (declared, or an `/OBJR` placed nowhere, but no
  paint survives the clip), `NoContent` (no content kids at all). An
  element whose only content is on a page this read did not walk (a
  `read_structure_tree_in_pages` tree) is not listed. `#[non_exhaustive]`.
- `painted.diagnostics`: `pages_walked`, `pages_unreadable`,
  `pages_truncated` (a 4,000,000-operation budget per page, counting form
  content per invocation), `form_cycles`, `form_depth_overflows`
  (`MAX_FORM_DEPTH`). A truncated page's bounds cover what was walked.
- `element_bbox` is unchanged.
- CLI: `extract-tags --painted-bounds` appends ` painted=p<page>:[llx,lly,urx,ury]`
  per page (or ` painted=none:<reason>`) to each text line, adds
  `"painted_boxes"` per element and a top-level `"unbounded": [{"element",
  "reason"}]` to `--json`, names each unbounded element on stderr and
  appends `painted_unbounded`, `painted_pages_unreadable`,
  `painted_pages_truncated`, `painted_form_cycles` and
  `painted_form_depth_overflows` to the result line. Reason codes:
  `page_unresolved`, `mcid_not_found`, `nothing_painted`, `no_content`.
  Without the flag the output is unchanged.

#### 8.4.2b Which element paints at a point (`G341`)

```rust
let q = tree.element_at(&view, page_index, x, y, tolerance)?; // PointQuery
if let Some(hit) = q.hit { /* hit.element, hit.exact, hit.distance */ }
// q.untagged: the paint there belongs to no element; q.incomplete: page not fully read
```

- One page walk per call; no `PaintedBounds` needed. `(x, y)` and
  `tolerance` are default user space. A page out of range gives
  `PointQuery::default()`.
- The **topmost** paint wins (content order, ISO 32000-1 §8.2); an
  `/OBJR` kid's annotation `/Rect` covers page content. With nothing
  exactly under the point, the nearest paint within `tolerance` is
  returned with `exact == false` and its `distance`.
- Coverage: fills by their winding rule (`f` nonzero, `f*` even-odd,
  Béziers flattened), strokes within half the width of the path (no
  joins, caps or dashes), images as their transformed unit square, `sh`
  as the clip, text as its glyph cells. Clips are their bounding boxes.
  A sequence's glyphs take their place in paint order at each of its
  text-showing operators; untagged text does not cover other paint.
- `hit.element` is the element whose **own** kid is the content (the MCR
  or `/OBJR`); walk `parent` for ancestors. Paint by an image or form
  XObject outside any sequence belongs to an `/OBJR` naming it.
- `untagged == true` with `hit == None`: the topmost (or nearest) paint
  is untagged, an artifact, or a sequence no element references.
- CLI: `pdfcer tag-at in.pdf --page <1-based> --x <x> --y <y>
  [--tolerance <pt>]` prints `tag-at <file> page= x= y= element=<i>|none
  type= exact= distance= untagged= incomplete=`; a page out of range or a
  non-finite coordinate exits 2.

### 8.4.3 Untagged block layout — headings, paragraphs, lists, running text (`Pass 373.0`)

For a file with no structure tree. Everything is inferred from geometry and
type, so every kind decision is counted in `diagnostics` and the shell must
say so (CLAUDE.md rule 4).

```rust
use pdfcer_text::block_layout::{self, BlockKind, BlockSource, LayoutOptions};

let layout = block_layout::analyze_layout(&doc, &opts, &LayoutOptions::default())?;
for page in &layout.pages {
    // page.columns: Vec<Rect> (user space), empty or one entry when single-column
    for block in &page.blocks {                 // reading order
        // block.kind: Heading{level} | Paragraph | ListItem{marker} | Caption
        //           | RunningHeader | RunningFooter | PageNumber
        // block.source: Inferred, Tagged (the file's /Artifact /Subtype),
        //               or Structure (a structure element, §8.4.5)
        // block.lines: indices into page.lines; each LayoutLine.runs indexes
        //              layout.text.pages[i].runs
        let text = block.text(page);
    }
}
let n = layout.diagnostics.inferred();          // untagged blocks, paragraphs included
```

- Analysis runs in display space (`/Rotate` applied); every box returned is
  in user space. `layout_text(text, &[PageGeometry], &opts)` runs the same
  analysis on an extraction you already have.
- Running text is found by **repetition**: text in the top or bottom
  `margin_band` (default 15% of the page) repeating within 4 pt on at least
  `max(2, ceil(pages × running_min_fraction))` pages (default 0.4). Digits
  and lone roman numerals compare equal. A one-page file therefore has no
  running text unless tagged. A heading-sized group whose text differs page
  to page (`Chapter 1`, `Chapter 2`) stays headings.
- A tagged `/Artifact /Subtype /Header|/Footer` beats the heuristic;
  `/Background` and `/Watermark` artifacts are left out
  (`runs_watermark_skipped`), as is non-horizontal text
  (`runs_not_horizontal`).
- Headings: at most 3 lines, size ≥ 1.15 × body, or bold (≤ 2 lines) when
  body text is not. Levels rank (size, bold) across the whole document,
  capped at 6 — level 1 is the largest style in the file, not on the page.
  A heading is never more than one level below the previous one in reading
  order, so the first is level 1 and none is skipped going down (ISO 14289-1
  §7.4.2); tagged headings (`tagged_layout`) keep the file's own levels.
- Heading weight comes from `ExtractedGlyph::weight` (§8.4): `/FontWeight`,
  then the font name, then synthetic bold from `Tr` 2/6.
- Columns need a gutter ≥ 0.5 em with lines on both sides at the same
  height; a line crossing a gutter spans the page and splits reading order
  into bands (`spanning_lines`).
- `alignment` is measured from line extents against the column (running
  text: against the page); `first_line_indent` is the first line's x
  minus the rest's, in points.
- CLI: `pdfcer extract-layout in.pdf [--json] [-o out]`.

### 8.4.4 Tables — ruled and aligned cell grids (`Pass 374.0`)

A page's tables as rows, columns and cells, from drawn rules or from
whitespace alignment. Every table,
merged cell and header guess is an inference and is counted in
`diagnostics`; the shell must say so (CLAUDE.md rule 4). A tagged file's own
`/Table` elements are §8.4.5 (`source` `Tagged`), not this.

```rust
use pdfcer_structure::table_detect::{self, HeaderEvidence, TableOptions};

let found = table_detect::detect_tables(&doc, &opts, &TableOptions::default())?;
for t in &found.tables {                        // by page, then top to bottom
    // t.page_index, t.bbox (user space), t.source: Ruled | Aligned | Tagged (§8.4.5)
    // t.rows / t.columns: Vec<Rect> bands, user space, top-to-bottom /
    //                     left-to-right as displayed
    // t.header_rows: 0 or 1 (Tagged: any); t.header_evidence: Bold | Filled | HeavyRule
    //                  | RuleBelow | Tagged
    for c in &t.cells {                         // row-major by top-left
        // c.row, c.col, c.row_span, c.col_span (>= 1), c.bbox
        // c.glyphs: Vec<GlyphRef{run, glyph}> into found.text.pages[t.page_index]
        // c.text: a space at a word gap, '\n' between lines
    }
    let cell = t.cell(0, 0);                    // by top-left position
}
let n = found.diagnostics.inferred();           // ruled + aligned tables, merged cells, headers
```

- Rules are stroked axis-aligned segments (per subpath segment, so a CAD
  view drawn as one path still yields its lines) and filled rectangles at
  most `thin_fill` (2 pt) thick, from the page and its form XObjects. White
  ink and curves are ignored. Rules within `snap_tolerance` (3 pt) merge;
  collinear pieces within `join_tolerance` (3 pt) join; rules under
  `min_rule_length` (3 pt) are dropped.
- A cell is the smallest rectangle closed by four connected rule crossings.
  Cells sharing a corner form one table; a lone box is a frame, not a table
  (`single_cell_frames`). Spans come from the table's distinct cell edges.
- A glyph belongs to the smallest cell containing its centre.
- Header row: row 0's glyphs ≥ 60% bold and the rest < 30%; else a
  non-white fill covering ≥ 80% of row 0 and not of row 1; else the rule
  under row 0 ≥ 1.5 × the median of the table's other horizontal rules.
- Over 50,000 rules or 20,000 crossings on a page, that page is skipped and
  counted (`pages_over_limit`) rather than searched.
- Analysis runs as displayed (`/Rotate` applied); boxes are user space.
- Aligned tables come from the glyphs no ruled table took (horizontal as
  displayed, not whitespace). Lines split into chunks at gaps
  ≥ `min_gutter_em` (1.0) × font size; `min_aligned_rows` (3) or more
  consecutive rows of ≥ 2 chunks, each ≤ 2.5 × size below the last, form a
  candidate. Columns are the union of chunk extents. The candidate is
  rejected (`aligned_blocks_rejected`) with fewer than 2 columns, a column
  only one row uses, or a mean above `max_mean_cell_chars` (30) characters
  per non-empty cell (prose in columns). The grid is full: an empty cell is
  a cell with empty text, and no aligned cell spans. Column edges sit
  mid-gutter; row edges midway between rows, 0.6 × size outside the first
  and last.
- `RuleBelow` (aligned only, checked before `HeavyRule`): a horizontal rule
  spanning ≥ 80% of the table lies between rows 0 and 1, and no other
  interior row gap has one (booktabs style; rules above the first and below
  the last row are allowed).
- **A page subset:** `detect_tables_in_pages(&doc, &[2, 0], &opts, &TableOptions::default())`
  reads only those page-tree indices, in the order given, and every count
  (`found.text.pages.len()`, `diagnostics`) covers only them. An index past
  the end is `TableError::Extract(ExtractError::NoSuchPage { index, count })`.
  `t.page_index` stays the page-tree index, so `found.text.pages[t.page_index]`
  is only right for a full-document detect; otherwise find the `PageText`
  whose `page_index` equals it.
- CLI: `pdfcer extract-tables in.pdf [--json] [-o out] [--pages 1-3]`; `export-xlsx`
  and `export-docx` take the same `--pages` (1-based, order honoured).

### 8.4.4a Cell-aware text blocks — each cell's paragraphs as blocks (`Pass 434.0`, `Pass 612.0`)

pdfcer-gui request G080. `text_edit::EditableTextModel::recognize` knows
nothing of tables: a ruled row's cells share a baseline, so the row becomes
one line and the table one paragraph. Give the model the page's cells and
each cell becomes its own block.

```rust,ignore
use pdfcer_core::text_edit::{
    detect_cell_regions, reflow_recognition_options, BlockKind, EditableTextModel,
};
let cells = detect_cell_regions(&doc.view(), page_index)?; // ruled tables only
let model = EditableTextModel::recognize_with_cells(&page, &reflow_recognition_options(), &cells);
for b in model.blocks() {
    if let BlockKind::TableCell { table, row, column } = b.kind {
        let rect = b.cell_rect; // Some(cell rect) exactly when kind is TableCell
    }
}
```

| item | contract |
|---|---|
| `CellRegion { table, row, column, row_span, column_span, rect }` | One cell, page space. `#[non_exhaustive]`: build it with `CellRegion::new(table, row, column, rect)` (spans 1), `.with_span(rows, columns)` (0 is stored as 1), or `CellRegion::from_tables(&[table_detect::Table], page_index)` for the cells of any detected table, aligned ones included. |
| `detect_cell_regions(&DocumentView, page_index) -> Result<Vec<CellRegion>, TableError>` | `table_detect` on one page, **ruled tables only**: an aligned table is inferred from the same text alignment the model already reads, so it adds no evidence. |
| `recognize_with_cells(page, options, cells) -> Self`; `model.cells() -> &[CellRegion]` | `recognize` is `recognize_with_cells(.., &[])`, unchanged. A glyph belongs to the smallest cell containing its centre. |
| `Line::cell: Option<usize>` | Index into `model.cells()`. A line never spans two cells, nor a cell and the body. |
| `BlockKind::TableCell { table, row, column }`, `Block::cell_rect: Option<Rect>` | One block per paragraph of each non-empty cell: a line continues the paragraph whose last line sits at most 1.6 em above it and overlaps it horizontally (G206: a drawing border detected as one cell yields each note and label as its own block, all sharing the cell's kind and `cell_rect`). **Order:** every paragraph block first (columns as before), then cell blocks by table, row, column. An empty cell yields no block. |
| `BlockDiagnostics::{lines_split_by_cell, lines_split_by_gutter, table_cell_blocks}` | Counts. |
| `BlockRecognitionOptions::{gutter_min_em, gutter_min_lines}` | The column-gutter rule (defaults 1.5 em, 3 lines): a horizontal gap of at least `gutter_min_em` × size, at the same x on at least `gutter_min_lines` consecutive baselines, splits those lines into two columns. Cell lines are exempt, and a gap crossed by at least as many body lines as it aligns is a tab stop, not a gutter (G205: numbered headings). `f64::INFINITY` / `usize::MAX` turn it off. |
| blank-line break | A whitespace-only line (a word processor's empty paragraph, set at the normal line pitch) closes the paragraph above it and is its own one-line `Paragraph` block, under every option set including `reflow_recognition_options()`. Counted in `BlockDiagnostics::paragraph_breaks_by_blank_line`; CLI `paragraph_breaks_blank_line=`. |
| same-row piece | A line on the previous line's baseline (within half an em: a heading drawn in two pieces) continues that line's block; it starts no paragraph, list item or indent break. |
| column bands (`column_overlap_ratio`) | Body lines are banded in content order, then bands that came to overlap by `column_overlap_ratio` × the narrower are merged, so one column is never split by the order its pieces were drawn in. Cell lines are banded after the merge. |
| indent break (`indent_ratio`) | A line set in further than the line above it, by more than `indent_ratio` × size, starts a paragraph. Measured from the line above (or the column margin, whichever is further in), so a body set in from its headings is not split on every line. |
| leading break (`paragraph_leading_ratio`, default 0.5) | A gap over `(1 + ratio)` × the column's line pitch starts a paragraph. The pitch is the median of the gaps within 0.6–1.6 × the larger line size (G205: so a page of spaced paragraphs is not measured at its blank-line gap); with no gap in that band, the median of all. |
| wide-gap break (`paragraph_max_gap_em`, default 3.0) | A gap over that many ems of the larger line size starts a paragraph whatever the pitch, so a column whose only gaps are wide (two lines 8 em apart, G320) is not one paragraph with that leading. Double spacing stays joined; `f32::INFINITY` turns it off. |

**Navigation.** Inside a cell, `caret_up`/`caret_down` move to the next line
in the same cell, else to the nearest line of the cell above/below (the one
under `desired_x`, else one sharing the current cell's columns; rows of empty
cells are skipped), else to the nearest line outside the table. They never
step sideways into a neighbouring cell. From above a table, Down enters the
cell under `desired_x`.

**Reflow.** `reflow_preview` and `EditSession::reflow_block` resolve
`block_index` against `recognize_with_cells(page, &reflow_recognition_options(),
&detect_cell_regions(..)?)`. **On a page with a ruled table this changes block
indices** relative to plain `recognize`: a shell naming a block for reflow
must build its model the same way. A cell block with no `ReflowRequest::wrap_width`
wraps at the cell's inner width (block left edge to the cell's right edge
less `max(0, min(left inset, right inset))`). Text that no longer fits is
**emitted and disclosed, never prevented**: `ReflowPreview::cell_overflow` /
`ReflowApplyReport::cell_overflow: Option<CellOverflow { past_bottom_pt,
past_right_pt, lines_outside }>`, plus a `does not fit its table cell` line in
the disclosures. The cell, its rules and the rows below are not moved.

**List items (`Pass 432.0`).** `BlockKind::ListItem` is a horizontal
left-to-right block whose first line opens with a bullet or enumerator
(`•`, `-`, `1.`, `a)`, `(iv)`, …) ended by a space glyph or a positioned gap
of at least 0.15 em. Such a line starts an item when it would start a block
anyway, follows another item, or the next line sits at its hanging indent
(the x of the first glyph after the marker). Following lines stay in the
item while they sit at that indent (± 0.25 em) with no paragraph break; a
nested deeper item is a separate item. Counted in
`BlockDiagnostics::list_item_blocks` and disclosed. CLI kind string:
`list-item`. Reflow: see `02-editing-and-saving.md`, "A list item keeps its
marker".

CLI: `inspect --text-blocks [--json]` prints `kind=table-cell cell=t0r1c0` /
`"cell": {"table", "row", "column", "rect"}` and the three counters;
`inspect --reflow-preview` and `reflow` print `cell_overflow`.

### 8.4.4b Wrapped or typed — how each line ends (`Pass 554.0`)

pdfcer-gui request G163. A block's lines are all just lines on the page; the
engine reads which ended because the text wrapped and which ended at a typed
break, so a shell re-opening a block for editing gets the same answer as the
CLI.

| item | contract |
|---|---|
| `text_edit::LineEnd` | `Break`, `Wrap`, `Last` (`#[non_exhaustive]`; `as_str()` gives `break` / `wrap` / `last`). |
| `model.line_ends(&block) -> Vec<LineEnd>` | One per line, in `block.line_indices` order; the last is `Last`, an empty block gives `[]`. |
| `model.block_text_with_breaks(&block) -> String` | Lines joined by a space after a `Wrap` and by `\n` after a `Break`: the spelling `edit_block_text` takes, so writing it back keeps the block's lines (`G162`). `block_text` (every line joined by `\n`) is unchanged. |
| `BlockHit::{text, line_ends, line_end_source, line_gaps}` | `block_at_point` returns this spelling, the per-line ends, where they were read from, and the marked break counts. |
| `text_edit::LineEndSource` | `Marked` (read from pdfcer's own marks: exact) or `Inferred` (`#[non_exhaustive]`; `as_str()` gives `marked` / `inferred`). |
| `text_edit::LineMarks::scan(&ContentStream) -> LineMarks` | The marks in a page's own content (`ContentStream::from_page`); `is_empty()`. `Default` is no marks. |
| `model.with_line_marks(marks) -> Self` | Attach them; the model must come from an extraction with provenance. Also merges adjacent blocks of one kind and column that lie in one marked text object, so a pdfcer-written block with blank lines stays one block. **Block indices change**: build every model whose index you pass to `edit_block_text`/`reflow_block` with marks. `block_at_point`, `edit_block_text` and `reflow_block` do this themselves. |
| `model.line_end_source(&block) -> LineEndSource` | Which reading `line_ends` used for `block`. |
| `model.line_gaps(&block) -> Option<Vec<usize>>` | The marked break count at each line end but the last: 0 wrap, 1 break, `n` a break followed by `n - 1` blank lines (`G183`). `None` when the ends are inferred; inference finds no blank lines. Use it to re-open a paragraph with its blank lines while walking the block's own glyphs. |

**The rule.** A greedy breaker (pdfcer's, and the usual word processor's)
moves a word down only when it does not fit. So a line is a `Break` when the
next line's first word, after one space, would have fitted on it within the
block's wrap width; otherwise `Wrap`. The width is the block's own extent
along its writing direction (a table cell block's inner width); that is never
wider than the width the producer wrapped at, so a real wrap is never read as
a break. The space is the block's median space glyph, else its median word
gap, else a third of an em. A line is measured from the block's leftmost line
start.

**pdfcer's own text is exact (`Pass 559.0`, `Pass 574.0`).** `edit_block_text` writes its
block (and `add_text` its run, so `place_text` too) as one `BT … ET` opening with a `/pdfc_TextBlock MP` marked-content
point and puts a `/pdfc_Break MP` after each line a typed break ends, blank
lines included (ISO 32000-1 §14.6 Table 320; private second-class names,
Annex E, which other readers ignore). A block whose glyphs all lie in one such
text object of the page's own content reads `Break` where a break point sits
between two lines, else `Wrap`, with `line_end_source == Marked`; and
`block_text_with_breaks` gives `\n` per break point, so blank lines survive a
re-edit. Any other block (foreign text, a form XObject, pdfcer text written
before the marks) is read by the rule above and is `Inferred`.

**The uncertainty, to disclose off-canvas (rule 4), for `Inferred` blocks
only.** A break typed at a line already too full for the next word
reads as `Wrap`; a centred or right-aligned short line reads as `Wrap` unless
it is short enough anyway; a producer that balances its lines instead of
filling them can produce a `Break` that was a wrap. Show the result as
inferred, never as a marking on the page.

CLI: `edit-block-text --at x,y` prints `line ends (inferred): wrap,break,last`
(or `(marked)`) beside `old text:`; `inspect --text-blocks --json` gives each
block a `"line_ends"` array after `"text"`, then `"line_end_source"`.

### 8.4.4c Formatted copy (`rich_text`)

Copy a selection or a page so a word processor pastes it with its
formatting: one paragraph per recognised block, runs carrying size, weight,
slant, family, underline/strikethrough and colour.

| item | contract |
|---|---|
| `model.rich_text(range: Option<(TextPosition, TextPosition)>, &RichTextSources) -> RichText` | `None` is the whole page; a range (either order) includes a glyph lying wholly inside it. One `RichParagraph` per block the range touches, in block order; a blank-line block is a paragraph with no spans. Inside a block a `Wrap` joins with a space and a `Break` with `\n` (as `block_text_with_breaks`). A paragraph's leading and trailing whitespace is trimmed. |
| `RichTextSources::default().with_fonts(&PageFonts).with_decorations(&PageDecorations)` | Both optional. Without them a run still has size and bold; family and italic need `PageFonts`, underline/strikethrough need `text_edit::decoration::page_decorations`. Both need an extraction made with `ExtractOptions::with_provenance(true)`. |
| `PageFonts::read(&DocumentView, &Page) -> PageFonts`; `face(stream, resource) -> Option<&FontFace>` | Every `/Font` resource of the page and of the forms it paints. `FontFace { family, family_as_named, italic }`: family is `/FontDescriptor /FontFamily`, else DERIVED from `/BaseFont` (subset tag, style suffix and `PSMT`/`MT`/`PS` removed, camel case and a remaining `-` spaced: `ABCDEF+TimesNewRomanPSMT` → `Times New Roman`, `MS-Gothic` → `MS Gothic`). A `,` always opens the style suffix; a `-` only when a style word follows (Bold, Italic, Oblique, Regular, Roman, Light, Medium, Black, Condensed, MT, PS and similar). `family_as_named` is the family as `/BaseFont` spells it (`SimSun`, `MS-Gothic`) when derived and different, else `None`; italic is the descriptor Italic flag (bit 7), a non-zero `/ItalicAngle`, or `Italic`/`Oblique` in the name. |
| `SpanStyle { family, family_as_named, size, bold, italic, underline, strikethrough, color }` | Size to the nearest half point; bold is `FontWeight::is_bold`; `color` is 8-bit RGB for DeviceGray/DeviceRGB fills only (the engine converts no colour), `None` otherwise. |
| `RichParagraph { spans, size, space_after }` | `space_after` (pt, DERIVED): the gap to the next block of the same column beyond 0.2 em of leading, when over half an em. |
| `RichTextOutcome { paragraphs, weights_derived, families_missing, colours_dropped, decoration_forms_unread, truncated }` | The disclosure (rule 4): glyphs whose weight came from a font name or fill-and-stroke, glyphs with no family, glyphs whose fill colour space is not carried (they paste in the target's default colour), the supplied decorations' `forms_unread` (forms whose underline/strikethrough could not be read; 0 without decorations), and `truncated`: the copy stopped at a cap and holds the range only up to the last glyph written. |
| Caps: `RICH_COPY_MAX_PARAGRAPHS` (10 000), `RICH_COPY_MAX_SPANS` (10 000 runs in all), `RICH_COPY_MAX_TEXT_BYTES` (1 MiB), `RICH_COPY_MAX_OUTPUT_BYTES` (32 MiB) | `rich_text` stops before the glyph that would pass the first three and sets `truncated`. The writers apply the paragraph and run caps too and never return more than the output cap; a copy from `rich_text` always fits (a compile-time bound), so only a hand-built `RichText` is cut there, between characters, with every tag and RTF group closed and no flag. |
| Sizes: `RICH_COPY_MIN_SIZE_PT` (1), `RICH_COPY_MAX_SIZE_PT` (1638), `RICH_COPY_DEFAULT_SIZE_PT` (12) | Every size written (and `SpanStyle::size`) is clamped to 1-1638 pt; a NaN or infinite size becomes 12 pt. A NaN or infinite `space_after` is written as 0. |
| `RichText::plain_text()` | Paragraphs joined by `\n`. |
| `RichText::to_html()` | UTF-8 HTML: `<p>` per paragraph with inline-styled `<span>`s, between `<!--StartFragment-->` and `<!--EndFragment-->`. |
| `RichText::to_cf_html()` | `to_html` behind the Windows `CF_HTML` header (`Version:0.9`, ten-digit `StartHTML`/`EndHTML`/`StartFragment`/`EndFragment` byte offsets); clipboard format name `HTML Format`. |
| `RichText::to_rtf()` | RTF with font and colour tables, `\pard\saN … \par` per paragraph, `\line` for a break, `\tab` for a tab, non-ASCII as `\uN?`; clipboard format name `Rich Text Format`. A font-table name loses `;` and control characters and keeps `\ { }` escaped, so the table has one entry per font. |
| Text from the file | HTML, RTF and `plain_text` all leave out C0 and C1 control characters other than tab and line feed (NUL included). HTML writes `font-family` as the family then, when set and different, `family_as_named` (`'Sim Sun','SimSun'`); RTF names `family` only. A space after a space, a line break or the paragraph start is written `&nbsp;`, across runs, so no space collapses when pasted. In HTML each family name is cut at 64 characters, control characters dropped, and every ASCII character other than letters, digits, space, `-`, `_` and `.` written as a CSS hex escape `\HH ` (CSS Syntax 3 §4.3.7), so neither the CSS string nor the `style` attribute can end early. `plain_text` is otherwise the model's text unchanged. |

A shell offering formatted copy puts `to_cf_html`, `to_rtf` and
`plain_text` on the clipboard together, and shows the outcome counts
off-canvas when any is non-zero.

CLI: `copy-text f.pdf --pages 1-3` places those three formats (Windows);
`-o file --format html|cf-html|rtf|text` writes one. The result line is
`copied paragraphs= weights_derived= families_missing= colours_dropped=
decoration_forms_unread= truncated= to=`, with a stderr note when
`decoration_forms_unread` or `colours_dropped` is non-zero or the copy was
truncated.

### 8.4.5 Tagged layout — blocks and tables from the structure tree (`Pass 395.0`)

For a tagged file: the same `DocumentLayout` §8.4.3 returns, and the
tables, taken from the file's own structure elements instead of inferred.
Use it to drive an export by the author's structure.

```rust
use pdfcer_text::tagged_layout::{self, LayoutSourceUsed, TaggedLayoutOptions, StructureUse};
use pdfcer_structure::table_detect::tables_from_structure;

let tree = structure_tree::read_structure_tree(&doc, &opts)?;
// or, for a page selection: read_structure_tree_in_pages(&doc, &pages, &opts)
// geometry[i] belongs to tree.text.pages[i], as for layout_text
let tagged = tagged_layout::layout_from_structure(
    &tree, &geometry, &LayoutOptions::default(),
    &TaggedLayoutOptions::default(),             // Auto, min_coverage 0.5
);
match tagged.report.source {
    LayoutSourceUsed::StructureTree => {
        let tables = tables_from_structure(&tagged.tables, &tagged.layout.text);
        // write_docx(&tagged.layout, &geometry, &tables, ..) / write_xlsx(&tables, ..)
    }
    _ => { /* tagged.report.fallback says why; tagged.layout is layout_text's */ }
}
```

- `StructureUse`: `Auto` (default) uses the tree when it exists and owns at
  least `min_coverage` of the laid-out non-artifact characters; `Always`
  uses any tree; `Never` returns the inferred layout. `report.fallback`:
  `Disabled | NoStructureTree | NoTextClaimed | LowCoverage`;
  `report.coverage` is the fraction owned (0 when the tree is not read).
  Coverage is judged over the pages the tree was read for, so a
  page-scoped read decides on the selection, not the document; that is
  what the CLI's `--pages` does.
- Blocks carry `BlockSource::Structure`. `H1`–`H6`/`Hn` → `Heading
  { level }` (capped at 6); `H` → level = enclosing `Sect` count; `Title`
  → level 1; `P`, `TOCI`, `BibEntry`, `FENote` → `Paragraph`; `LI` →
  `ListItem`, marker = its first `Lbl`'s text; `Caption` → `Caption`.
  Inline elements are part of their block; a grouping element inside a
  block starts fresh blocks. A block element inside a `P`, `H`, `Hn` or
  `Title` is its own block (producers nest body `P`s in heading `P`s);
  inside an `LI`, `Caption` or `TOCI` it stays part of that block.
- Content under no block-level element becomes a `Paragraph`, counted in
  `report.non_standard_as_paragraph` (its type never reached a standard
  name) or `report.untyped_as_paragraph`.
- Content the tree does not own (untagged text, artifacts) keeps its
  inferred block (`BlockSource::Inferred`), after the structure block that
  precedes it; `report.inferred_blocks_kept`. Table cell text is not in
  any block — it is in `tagged.tables`.
- A line whose runs belong to two elements is split; alignment, indent and
  column are borrowed from the inferred block holding the element's first
  line.
- `TaggedTable` (one per `Table` element per page): `element`,
  `page_index`, `bbox`, `rows`/`columns` bands (user space, as displayed),
  `header_rows` (leading rows in `THead` or all-`TH`), `cells:
  Vec<TaggedCell{element, row, col, row_span, col_span, bbox, runs, text,
  header}>`. `RowSpan`/`ColSpan` place cells on the grid (ISO 32000-1
  §14.8.5.7). A table in a cell is flattened into the cell text
  (`nested_tables_flattened`); table content outside any cell is
  `stray_table_content`; `broken_references` is the tree's
  `named_not_declared`.
- `tables_from_structure(&[TaggedTable], &ExtractedText) -> Vec<Table>`
  converts for the spreadsheet and Word writers: `source` =
  `BoundarySource::Tagged`, `header_evidence` = `HeaderEvidence::Tagged`,
  glyphs = every glyph of the cell's runs.
- `tagged.retain_pages(&[page_index, ..])` keeps those pages and their
  tables and recounts the report; it does not reorder.
- CLI: `export-docx`, `export-xlsx`, `export-ods` take `--structure
  auto|tree|layout` (default `auto`) and end their result line with
  `structure=tree|layout structure_fallback=none|disabled|no-tree|no-text-claimed|low-coverage
  structure_coverage= structure_blocks= non_standard_as_paragraph=
  untyped_as_paragraph= nested_tables_flattened= stray_table_content=
  broken_references=` (`export-docx` adds `inferred_blocks_kept=`). With
  the tree used, tables are the tree's only; none are detected.

### 8.5 ★ Search — it lives on `EditSession`

There is no read-only search entry point. Text search is:

```rust
use pdfcer_core::edit::EditSession;
use pdfcer_text_edit::search::TextSearchOptions;

let mut session = EditSession::new(doc);                    // edit.rs (takes ownership)
let opts = TextSearchOptions::default()                     // edit.rs
    .with_case_insensitive(true);
let hits = session.find_text_with("total", &opts);          // edit.rs -> Vec<TextMatch>
for h in &hits {
    let _page = h.page_index;      // 0-based, SESSION page space
    let _quad = h.quad;            // annot_author::Quad, unrotated page space, y-UP
    let _text = &h.text;           // what was actually matched, not the needle
}
```

`TextMatch` — `edit.rs`: `page_index`, `quad`, `text`. `quad` follows the
text's direction: on rotated text (a `/Rotate` page's OCR layer, a vertical
label) it is a turned quad, so draw all four corners rather than
`ul`-to-`lr` as a rectangle. It needs
`&mut self` (an internal cache), so hold the session, not a `&Document`.

**★★ A ZERO MATCH COUNT IS NOT EVIDENCE THE NEEDLE IS ABSENT, and
`find_text_with` structurally cannot tell you so.** Two completely different
situations produce the identical empty `Vec<TextMatch>`:

1. the needle genuinely is not in the document; or
2. the document's text was **never recoverable as Unicode**, so no needle
   could ever have matched it.

Case 2 is not exotic, and its populations render *perfectly* — which is
exactly what makes it invisible. A **Type 3** font (ISO 32000-1 §9.6.5) draws
each glyph with a content stream named by an arbitrary `/CharProcs` key, so
`/g13` carries no Unicode meaning and §9.10.2 method 2's precondition is
false by construction: without a `/ToUnicode` CMap there is **no sourced route
to Unicode at all**. `Identity-H` with no `/ToUnicode` is the composite twin.
Acrobat is gated on the identical entry — this is parity, not a pdfcer
shortfall — and Acrobat's answer is to give up silently, which pdfcer's rule 4
forbids.

```rust
let found = session.search_text("total", &opts);            // edit.rs
for h in &found.matches { /* ... same TextMatch as before ... */ }

let d = &found.diagnostics;                                 // TextDiagnostics
d.type3_fonts_without_to_unicode;   // Type 3 fonts with no /ToUnicode
d.identity_fonts_without_to_unicode;// Identity-H fonts with no /ToUnicode
d.ladder_failures;                  // per-CODE total, every cause
d.codes_total;                      // denominator for the above
```

**For a new GUI:** when a search returns nothing and any of those three is
non-zero, say so beside the result — *“no matches; N font(s) in this
document carry text that cannot be searched”* — rather than a bare
“0 results”. `pdfcer`'s `find-text` does exactly this: the counters ride
its machine-readable summary line (`unreadable_codes=`,
`type3_no_tounicode=`, `identity_no_tounicode=`) and the prose goes to
stderr. The disclosure belongs **off-canvas** (rule 4 as narrowed by
decision 059) — a status line or results panel, never a mark drawn into the
page view.

**★★ `find_text` and `find_text_with` have different default matching
semantics, and this has already caused a real defect.**
`EditSession::find_text(needle, case_insensitive)` (`edit.rs`) passes
`with_wildcards(true)`: **`#` matches any ASCII digit and `?` matches any
single character.** `TextSearchOptions::default()` has `wildcards: false`.

The doc comment records what happened (`edit.rs`): pdfcer's own
Find bar ran through `find_text`, so *"typing `?` into it matched every
character on the page and nothing said why."* It was fixed in the **front
end**, not the function — `find_text`'s pattern behaviour is its documented
contract. The sibling verb `mark_redactions_by_search` matches **literally**,
so a Find bar on `find_text` highlights hits that a "redact every hit"
control then declines to mark.

**For a new GUI: use `find_text_with` with an explicit `TextSearchOptions`,
and expose wildcards as a visible toggle.** Never wire a search box to
`find_text`.

`TextSearchOptions` (`edit.rs`) also carries `whole_word` and
`word_boundary` — the latter because ISO 32000-1 §14.8.2.5 NOTE 1 declines
to define "word" at all, so pdfcer exposes NOTE 4's own menu of strategies
as a setting rather than picking one (R169).

Case-insensitive matching is **ASCII-only and byte-offset preserving** by
design (`edit.rs`): lower-casing would shift byte offsets for
non-ASCII text and the offsets are what map a match back to its glyphs.

### 8.5a Render presets for the subset standards (PDF/X, PDF/A, PDF/UA)

`pdfcer_settings::presets`, shipped `Pass 128.1` (`1f79cc1`).

A preset is a **named bundle of values for settings that already exist**,
applied in one act and individually editable afterwards. It adds no rendering
mode, decides no conformance verdict, and validates nothing.

```rust
use pdfcer_settings::presets::{RenderPreset, RenderStandard};

let preset = RenderPreset::for_standard(RenderStandard::PdfX4);
let changed: Vec<_> = preset.apply(&mut settings);   // the keys it MOVED
for line in preset.disclosures() { /* show off-canvas */ }
```

**★★ EVERY ENTRY CARRIES ITS OWN EVIDENCE TIER, and that is the whole point.**
`Evidence::{Sourced, Implied, BestEffort, NotApplicable}`. A control labelled
`ISO 15930-7` carries that standard's authority whether or not you intended it
to, so the interesting column is not the value — it is how much weight the
value can bear. For PDF/X-4, **two of seven** entries are a claim about the
standard at all, and both are `Implied` rather than `Sourced`.

**★ Axis 7 — `PresetKey::SpotColorantDeviceModel` (`Pass 237.0`, asked by
pdfcer-gui 2026-09-02).** Every PDF/X level pins
`PresetAction::SpotModel(SimulateSeparations)` at tier `Implied`; every PDF/A
level and PDF/UA leave it alone (`Sourced` — ISO 19005's Scope excludes
rendering). This is the one axis pinned **without a clause that reaches it**:
no ISO 15930 part says a word about a device colorant model. It is pinned
anyway because the two values render visibly differently (a spot under an
overprinting white is preserved under one and knocked out under the other)
and a control labelled `ISO 15930-7` carries the expectation "show me what
the press will get" — leaving it alone would silently ship whatever global
override the operator last set into a view read as authoritative. The
inference is ISO 15930-1 §6.3.1 (print elements exchanged as *separation*
colour data for one printing condition ⇒ the target device carries the
separations ⇒ ISO 32000-1 §8.6.6.4 keeps the spot on that device). **Show
the entry's `why` beside the control** — it names the device, not the
setting, and ends *"No ISO 15930 clause requires this"*. Because the pinned
value is pdfcer's shipped default, `apply()` reports the key as changed only
when it corrected a stale global override. Spec corpus:
`pdfx__ref__conformance_and_rendering_axes.md` Axis 7.

**★ `PresetAction::LeaveAlone` is a real state and your UI needs it.** Roughly
a third of the grid is axes a standard does not reach — the complete clause
lists of ISO 15930-7 and -9 contain no shading clause at all, so no PDF/X part
reaches mesh padding. Render those rows differently from rows with values
(greyed, or "this standard does not specify"), **never blank**: a blank cell
reads as missing data. `RenderPreset::left_alone()` gives you the keys and each
entry carries a `why`.

**Three things to surface, all from `disclosures()`:**

1. Applying a preset **does not make a file conformant and does not check
   whether it is.**
2. PDF/X itself concedes more than one conforming rendering may exist, and its
   stated remedy is embedded **job ticket** data pdfcer does not read.
3. Every PDF/X and PDF/A level guarantees a **colorimetric** device-colour
   definition that pdfcer does not apply — `CmykIntent` picks among fixed
   built-in tables and is not an ICC path. That is a capability gap, not a
   mis-set value, and it is invisible by construction: a colour transform that
   did not happen leaves nothing on screen.

**`RenderStandard::PdfUa1` sets nothing, and that is the sourced answer** —
measured at zero hits for nine rendering terms across all 197 veraPDF PDF/UA
rules. Surface it rather than hiding it; an absent entry reads as unfinished.

`PresetAction::value_string()` formats a value for display. Use it rather than
matching — the type is `#[non_exhaustive]`, so your `match` needs a wildcard,
and that wildcard silently prints a future variant as the fallback.

### 8.6 Text strings (`/Title`, `/Author`, bookmark labels)

```rust
use pdfcer_fonts::textstring::{decode_text_string, DecodedText, TextStringForm};

let d: DecodedText = decode_text_string(bytes);   // textstring.rs, infallible
// d.text: String, d.form: TextStringForm (PdfDocEncoding | Utf16Be | Utf8 | Utf16Le), plus flags
```

Also: `decode_utf16be_bytes`, `encode_text_string`,
`pdf_doc_char(u8) -> Option<char>`.

**Never `String::from_utf8` a PDF string.** §7.9.2 strings are
PDFDocEncoding by default, UTF-16BE behind `FE FF`, UTF-8 behind `EF BB BF`
(PDF 2.0), and UTF-16LE behind `FF FE` (a leniency: no edition defines it,
real exporters write it). A doubled BOM leaves no U+FEFF; malformed bytes
become counted U+FFFD. This function is the only correct decoder.

**Naming trap:** there is a *second* `decode_text_string` at `edit.rs`
returning an `InfoText` — a different type for the `/Info`-dictionary path.
Import explicitly and check which you have.

### 8.7 `text_state` — ambient text-state tracking

`text_state.rs`. `TextStateParam`, `TextStateParams`,
`AmbientTextState`, `AmbientValue`, `AmbientOrigin`,
`AmbientRestoreError`.

You need this only if you are building text *editing* on top of extraction
(part 2's territory). The read-side relevance is one trap:

**★ `AmbientValue::value` for `HorizScale` is the raw `Tz` percentage
(e.g. `90.0`); `TextStateParams::h_scale` for the same parameter is the
ratio (`0.9`).** Both live in `text_state.rs`. Mixing them scales advances
by 100×.

`AmbientOrigin::Unobservable` means the value is known but a byte-faithful
restore must be **refused, never guessed** — that refusal is
`AmbientRestoreError`, not a silent default (`text_state.rs`).

### 8.8 Traps — text extraction

- **T-8.1 `ExtractedGlyph::text_len` is not 1.** `mod.rs`: *"**Not
  one.** One code may produce many code points — §9.10.3's own example
  decomposes `ffl` from a single code."* Slice with
  `[text_start .. text_start+text_len]`.
- **T-8.2 `ActualText` runs have NO glyphs, by design.** `mod.rs`:
  §14.9.4 N4 records no length relationship between replacement and replaced
  content, so character-level mapping back to glyph positions is
  *"**impossible**, not merely unimplemented."* Highlight such a run at
  `bbox` granularity or not at all.
- **T-8.3 Artifact runs are ALWAYS in `PageText::runs`.** `mod.rs`:
  `include_artifacts` filters only the `plain_text()`/`sourced_text()`
  *accessors*. Iterate `runs` directly and you will leak watermarks and
  running heads into your UI. Check `run.artifact`.
- **T-8.4 `origin.is_sourced() == true` ≠ every character is trustworthy.**
  `mod.rs`: a `Glyphs` run may still contain U+FFFD from
  `LadderRung::Failed`. Per-character confidence is `ExtractedGlyph::rung`.
- **T-8.5 Page separator is U+000C.** `mod.rs`.
- **T-8.6 `capture_provenance` defaults to `false`.** `mod.rs`.
  `provenance.unwrap()` panics without it.
- **T-8.7 `include_artifacts` is captured at extraction time** and is
  private on both `PageText` and `ExtractedText` (`mod.rs`,
). Changing the policy means re-extracting.
- **T-8.8 Plural extract swallows per-page failures; singular does not.**
  §8.1. Check `TextDiagnostics::pages_unreadable`.
- **T-8.9 `unmappable_code` changes the sentinel, never the count.**
  `mod.rs`: `TextDiagnostics::ladder_failures` counts every failure
  regardless. Do not infer "no failures" from the absence of U+FFFD.
- **T-8.10 `Tw` (word spacing) is spec-void on composite 2-byte runs**
  (§9.3.3). `GlyphProvenance::composite` tells you per-run
  (`mod.rs`).
- **T-8.11 `TextDiagnostics::via_cid_collection` is always zero this Pass**
  (`mod.rs`). Do not build a feature that depends on it firing.

`TextDiagnostics` (`mod.rs`) carries ~30 honesty counters plus
`notes: Vec<String>`. It is the read-side embodiment of project rule 4 —
if you show extracted text, show the diagnostics too, or at least a pip
when they are non-zero.

### 8.9 Stability

`textstring.rs` is frozen (initial commit only). `text_extract/layout.rs`
likewise. `mod.rs`, `font.rs`, `page.rs` and `fontinfo.rs` are the
**highest-churn** files in the crate's read side (most recent: `6d63d81`,
2026-08-08). Expect *additive* change — `mod.rs` explains the
`#[non_exhaustive]`-plus-builder pattern exists precisely so new fields do
not break callers. `text_state.rs` is young (introduced Pass 19.0, two
commits).

### 8.10 Comparing two documents' text (`Pass 645.0`) — `pdfcer-compare/src/lib.rs`

`compare::compare_documents(&old, &new, &CompareOptions) -> Result<CompareReport, CompareError>`
diffs the **words** of two documents (shortest edit script, Myers) and
places every change on its pages. Read-only; takes two `&Document`s.

- **Compared:** every glyph run's text, including invisible (mode-3 / OCR)
  text. Words are maximal non-whitespace runs; inferred spaces and line
  breaks end a word, so reflow across lines or pages is **not** a change.
- **Not compared:** artifact text (unless `with_artifacts(true)`), images,
  vector art, annotations, form values.
- **Order is content order**, not visual order: text an edit moved to the
  end of a content stream shows as a deletion plus a later insertion.

`CompareOptions` (`#[non_exhaustive]`, builders):

| Builder | Default | Effect |
|---|---|---|
| `with_pages(Side, Vec<usize>)` | all pages | 0-based pages read from that side, in the given order |
| `with_formatting(bool)` | off | also report equal words whose size, weight or fill colour changed |
| `with_artifacts(bool)` | off | include `/Artifact` text (running heads, page numbers) |
| `with_step_budget(u64)` | `DEFAULT_STEP_BUDGET` (100M) | work ceiling; past it a stretch is reported as one replacement and `CompareReport::truncated` is set |

`CompareReport`: `changes: Vec<Change>` in old-document order,
`old_word_count`/`new_word_count`, `old_pages`/`new_pages` (0-based, as
read), `unreadable_pages: (usize, usize)` (pages whose content could not be
read — their text is missing from the comparison), `truncated`;
`is_identical()`, `count(ChangeKind)`.

`Change`: `kind: ChangeKind` (`Inserted` / `Deleted` / `Replaced` /
`Formatting`, `#[non_exhaustive]`), `old_words`/`new_words` (word index
ranges), `old_text`/`new_text` (words joined by one space), `old_places`/
`new_places: Vec<Place>` (one `Place { page, rect }` per line, user-space
points), `anchor: Option<(Side, Place)>` — for an insertion, a zero-width
place in the **old** document where the words would go (deletion: in the
new), `formatting: Option<FormattingDelta>` (`size`, `weight`, `color`, each
`Option<(old, new)>`; an unset colour equals DeviceGray 0).

`CompareError`: `CopyNotPermitted { side }` (encryption withholds the copy
permission — the same rule as text extraction), `NoSuchPage { side, index,
count }`, `Extract { side, source }`.

**Annotated result (`Pass 645.1`)** — `edit/compare_marks/result.rs`.
`compare::mark_changes(&mut EditSession, &CompareReport, &ResultOptions) ->
Result<ResultReport, ResultError>` marks the report's changes on a session
holding the **NEW** document it was computed against (page indices are used
as-is). Palette (decision 199, `pub const`s): inserted → `/Highlight`
`INSERTED_COLOR` (blue); replaced → `/Highlight` `REPLACED_COLOR`
(orange); formatting → `/Underline` `FORMATTING_COLOR` (purple); deleted →
`/Caret` `DELETED_COLOR` (red) at the change's `anchor`. Each mark's note
(`/Contents`): `Inserted: …`, `Replaced. Was: <old>`, `Deleted: <old>`,
`Formatting changed: …`. One annotation per change **per page it touches**;
the whole call, summary page included, is **ONE undo entry**,
`CommandKind::MarkComparison` (`Pass 646.4`, request G229). At full depth it
evicts one old entry, not one per mark. Do not `coalesce_last` after it.

- `ResultOptions` (`#[non_exhaustive]`): `with_summary_page(bool)` (default
  **on**: a text page inserted before page 1 with counts and the colour key,
  via `place_text`), `with_author(..)` (`/T`), `with_labels(old, new)`.
- `ResultReport`: `annotations`, `changes_marked`, `unmarked: Vec<Unmarked {
  change, reason }>` (no new-side place, or the author verb refused — the
  rest still get marked), `summary: Option<PlaceTextReport>` (its
  `disclosures` belong in the caller's output).
- `ResultError`: `Pages` (before anything is authored), `Summary` (after the
  marks).
- **Trap:** a deletion's caret sits at its *content-order* position, which on
  a drawing can be far from where the words were drawn.
- `ResultOptions::with_summary_note(text)` appends `text` to the summary
  page (`pdfcer_render::VisualCompareReport::summary_note()` is the visual
  comparison's).

**Region marks (`Pass 645.2`)** — `edit/compare_marks/region_marks.rs`. Core cannot
render, so a visual comparison's regions arrive already in each page's
default user space (`pdfcer_render::visual_compare`, `03-capabilities.md`
§7). `compare::mark_regions(&mut EditSession, &[RegionMark], &ResultOptions)
-> Result<RegionReport, ResultError>` authors one `/Square` per mark
(decision 200):

- `RegionMark::changed(page, rect, note)` — `RegionKind::Changed`: an
  orange (`REPLACED_COLOR`) revision cloud (`/BE /S /C /I 1`), border 1.5 pt,
  drawn 3 pt outside `rect`.
- `RegionMark::inserted_page(page, crop_box, note)` —
  `RegionKind::InsertedPage`: a blue (`INSERTED_COLOR`) frame 4 pt inside the
  page box, for a page with no counterpart.
- `RegionReport { annotations, unmarked: Vec<Unmarked> }` (`change` indexes
  the marks slice). Only `ResultOptions::author` is read.
- **Order:** call it **before** `mark_changes` when that inserts a summary
  page, which shifts every page index by one.
- ONE undo entry, `CommandKind::MarkComparison`, as `mark_changes`.

**Both at once (`Pass 646.4`)** — `edit/compare_marks/mark_all.rs`.
`compare::mark_comparison(&mut EditSession, Option<&[RegionMark]>,
&CompareReport, &ResultOptions) -> Result<ComparisonMarks, Box<MarkComparisonError>>`
runs `mark_regions` (when given) then `mark_changes`, in that order, as
**ONE** undo entry, `CommandKind::MarkComparison` — one Ctrl+Z removes every
mark and the summary page. `ComparisonMarks { regions: Option<RegionReport>,
changes: ResultReport }` (`#[non_exhaustive]`).
- `MarkComparisonError { error: ResultError, regions: Option<RegionReport>,
  authored: bool }` (`#[non_exhaustive]`; `Display` is `error`'s). A `Pages`
  error can come from either stage — from the second, the region marks are
  already in — so read `authored`, not the variant: when `true`, what was
  authored is in the session as the one entry, and `regions` holds the
  region report if that stage completed.

CLI: `pdfcer compare OLD NEW [--pages-old] [--pages-new] [--formatting]
[--artifacts] [--json] [--exit-code] [--output RESULT.pdf [--no-summary]
[--author NAME]] [--visual [--dpi N] [--tolerance LEVELS] [--min-region PX]
[--match-threshold S] [--map 1=1,2=3]]` (exit 16 when the text, or with
`--visual` the appearance, differs under `--exit-code`; 9 for
`CopyNotPermitted`; 2 when `--output` names OLD or NEW). The result is an
incremental update of NEW written to RESULT; the sources are only read.

---

## 9. Fonts

**Module set:** `fontinfo`, `fontdata`, `text_extract::font`,
`text_extract::cmap`.
`fontinfo`, `fontdata` and `textstring` live in `crates/pdfcer-fonts/src/`,
re-exported at their `pdfcer_core::` paths; line references below are into
that crate.

Two different jobs live here. `fontinfo` answers *"what fonts does this
document use, and what may I do with them?"* — a document-level inventory
for a Fonts panel. `text_extract::font` + `cmap` answer *"how do I turn
this font's character codes into text?"* — per-resource decoding.

### 9.1 Document font inventory

```rust
use pdfcer_fonts::fontinfo::{self, Removability};

let inv = fontinfo::inventory(&doc.view());     // fontinfo.rs — INFALLIBLE, no Result
for f in &inv.fonts {                            // Vec<FontRecord>, first-discovery order
    // FontRecord: fontinfo.rs
    let embedded = matches!(f.program, fontinfo::Program::Embedded(_));
    let pages = fontinfo::format_page_ranges(&f.pages);    // fontinfo.rs -> "1-3, 7"
}
println!("{} embedded, {} bytes", inv.embedded_count(), inv.embedded_bytes()); //,
println!("not walked: {:?}", inv.coverage.not_walked());                        //
```

`FontInventory{fonts, coverage, diagnostics}` — `fontinfo.rs`.
`Program`: `NotEmbedded` | `Unreadable{key, why}` | `Embedded(EmbeddedProgram)`.
`Removability`, `RemovabilityUnknown`.
`SurfaceCoverage` with `includes`, `walked`,
`not_walked`.

Embedding permission from an embedded program's `OS/2` table:

```rust
let bits = fontinfo::read_fs_type(program_bytes)?;   // fontinfo.rs -> FsTypeBits
```

`FsType`, `FsTypeBits`, `EmbeddingPermission`,
`FsTypeError`. For a face another parser already holds (a collection
member), `FsTypeBits::decode(raw_fs_type, os2_version)` applies the same
version rule: bits 8–9 (no subsetting, bitmap only) are ignored below `OS/2`
version 2. `text_edit::embedding_refusal(&FsTypeBits)` says whether an edit
may embed a subset of the face, and why not (decision 178 §3).

Subset tags: `split_subset_tag`; standard-14 test `is_standard_14`
.

Guards: `MAX_RESOURCE_NODES`, `MAX_FONTS`,
`MAX_RESOURCE_NAMES_PER_FONT`, `MAX_SFNT_TABLES`.

### 9.2 Per-resource decoding font

```rust
use pdfcer_text::text_extract::ExtractFont;

let font = ExtractFont::resolve(&doc.view(), &font_dict);  // font.rs — INFALLIBLE
let composite = !font.is_simple();                          // font.rs
if let Some(cmap) = font.to_unicode_cmap() { /* … */ }
let text = font.unicode_for_code(code);                     // Option<String>: None when the ladder FAILS (no sentinel)
```

Only `base_font: String` and `notes: Vec<FontNote>` are public fields
(`font.rs`). `LadderRung` (`font.rs`) is the §9.10.2 decoding
ladder: `ToUnicode` | `EncodingAgl` | `CidCollection` | `GlyphNameExtension`
| `HexGlyphName` (a `/G41`-style name read as a code in the base encoding;
counted in `TextDiagnostics::via_hex_glyph_name`, not sourced) | `Failed`. `Rung3Gap`, `FontNote`. All four re-exported at
`text_extract::` (`mod.rs`).

### 9.3 `/ToUnicode` CMaps

```rust
use pdfcer_text::text_extract::cmap::ToUnicodeCMap;

let cmap = ToUnicodeCMap::parse(bytes);              // cmap.rs — INFALLIBLE
let s: Option<String> = cmap.lookup(code);            // cmap.rs
let stats = cmap.stats();                             // cmap.rs -> CMapStats
```

Guards: `MAX_BF_ENTRIES` 500_000, `MAX_BF_RANGES` 100_000,
`MAX_DST_BYTES` 512 (**spec-stated**), `MAX_CMAP_TOKENS` 10_000_000
.

### 9.4 Base-14 metrics without a font file

`fontdata` is compiled-in metrics only — `pdfcer-core` contains **no font
program parser** (rule R21; that lives in `pdfcer-render`).

`Std14` with `Std14::ALL` · `std14_by_base_font` ·
`std14_base_font_name` · `std14_width` ·
`Std14Descriptor` · `std14_descriptor` ·
`BaseEncoding` · `encoding_glyph_name` ·
`glyph_name_to_unicode` · `glyph_name_to_unicode_string` ·
`unicode_to_glyph_name` (the inverse, for a `/Differences` entry: an
encoding-table name, else `uniXXXX`/`uXXXXX`; always reads back) ·
`is_standard_latin_or_symbol_name` · `std14_builtin_encoding`.

`fontdata::tables` is **private**; its contents are `pub(crate)`.

**Units:** `std14_width` returns **glyph space, 1/1000 em** (`u16`), and
`Std14Descriptor`'s `font_bbox`/`ascender`/`descender` are the same
(`fontdata/mod.rs`). Multiply by `font_size / 1000.0` to get text
space.

### 9.5 Traps — fonts

- **T-9.1 `FsType::permission()` returning `None` is NOT "permissive".**
  `fontinfo.rs`: an absent `OS/2` table, a `ttcf`
  collection, or a decode failure all give `None`, and the spec defines
  **no default** for the absent case. Treating `None` as unrestricted is
  exactly the bug this API is shaped to prevent.
- **T-9.2 `EmbeddingPermission` is a value, not a bitmask.**
  `fontinfo.rs`: `0` is the *most* permissive (Installable). Never
  test `fsType != 0` for "restricted".
- **T-9.3 A subset tag is EXACTLY six uppercase letters.**
  `fontinfo.rs`: `"ABCDE+Arial"` (five) and `"AbCdEf+Arial"`
  (mixed case) are not tagged — the whole string is the family name.
- **T-9.4 `FontRecord::pages` empty ≠ unused.** `fontinfo.rs`: a
  font reached only through the AcroForm `/DR` has no page list but is a
  live form-default font.
- **T-9.5 `glyph_name_to_unicode` (char) silently drops ligatures.**
  `fontdata/mod.rs`: it returns `None` for `f_i` and
  multi-group `uni` names. **For extraction use
  `glyph_name_to_unicode_string`**; the `char` form is the rendering-side
  convenience and will lose text if misused.
- **T-9.6 `ToUnicodeCMap::lookup` returning `None` means "this CMap does
  not cover this code", not "no character".** `cmap.rs`: the
  fallthrough to rung 2 happens one level up in `ExtractFont`. Using
  `ToUnicodeCMap` directly means implementing the ladder yourself.
- **T-9.7 `ToUnicodeCMap::injective_inverse()` is O(entries) and can
  refuse.** `cmap.rs`: it materialises up to `MAX_BF_ENTRIES` and
  returns `Err(NotInjective::TooLarge)` past that. Never call it per glyph.
- **T-9.8 `fontinfo::inventory` and `ExtractFont::resolve` and
  `ToUnicodeCMap::parse` are all infallible.** They report problems in
  `notes`/`diagnostics`, not `Result`. An empty error path does not mean a
  clean document — read the notes.

### 9.6 Stability

`fontdata/{mod,tables}.rs` frozen (initial commit). `fontinfo.rs` is high
churn (`d2f1ed3`, 2026-08-11). `font.rs` active — `is_simple()` was made
`pub` recently (Pass 19.0). `cmap.rs` three commits, feature-driven
(`injective_inverse` added Pass 21.1).

---

## 10. Vector geometry, hit-testing, snapping

**Module set:** `vector` (read/query half: `decompose`, `geometry`, `hit`,
`snap`, `linepick`, `centerline`). `vector::edit` is part 2.

This is the subsystem a canvas needs for selection, highlighting and
CAD-style measurement.

### 10.1 Decomposing a page into selectable objects

```rust
use pdfcer_model::page_tree;
use pdfcer_vector::{Matrix, PageObjects, VectorObject, decompose_page};

let page = &page_tree::pages(&doc)?[0];
// ★ Matrix::IDENTITY gives geometry in genuine PDF default user space.
let model: PageObjects = decompose_page(&doc.view(), page, Matrix::IDENTITY)?; // decompose.rs
for obj in &model.objects {                    // paint order, back to front
    let bbox = obj.page_bbox();                 // decompose.rs — page space
}
let _ = model.diagnostics;                      // DecomposeDiagnostics, decompose.rs
```

Lower-level forms if you already have a `ContentStream`:
`decompose(&cs, initial, &dyn XObjectResolver)` — `decompose.rs`
(geometry only, `NoFonts`) and `decompose_with_fonts(&cs, initial,
&dyn XObjectResolver, &dyn FontResolver)` — `decompose.rs` (the true
entry point). Resolvers: `NoXObjects` / `DocumentXObjects`;
`NoFonts` / `DocumentFonts::new`.

`VectorObject` — `decompose.rs`: `Path(PathObject)` | `Text(TextObject)`
| `Image(ImageObject)`.

**`obj.oc() -> Option<ObjId>`** and the `oc` field on all three object types
(and `FormLeaf::oc()`) give the **optional-content group (layer)** the object
was painted under — a `BDC /OC /Pn` section (§8.11.3.2) or an XObject's own
`/OC` (§8.11.3.3), `Pass 250.0` (`pdfcer-gui` request 2026-09-04). This is what
connects a canvas selection to a Layers-panel row. Three contract points:

- **Membership, not visibility.** It never resolves whether the layer is on/off
  (that needs `/OCProperties`, which this walk does not hold); a shell keeps the
  visibility side itself. An OCMD is reported as its own `ObjId`, never expanded.
- **`None` means "on no layer", NOT "could not tell".** A `BDC /OC` whose `/Pn`
  did not resolve is counted in `DecomposeDiagnostics::oc_unresolved` and its
  object still reports `oc == None` — read the counter to tell the two apart.
- **No default is substituted** — an object under no `/OC` section is `None`,
  never the document's first OCG. `FormLeaf::oc()` delegates to the wrapped
  object: the innermost `/OC` inside the form's own stream only.

**Hidden or not — ask `is_hidden_under`, not `oc()` (G211).**
`obj.oc_chain() -> &[ObjId]` (field `oc_chain` on all three types) is **every**
resolved `/OC` in force, **outermost first**: each open `BDC /OC`, then the
XObject's own `/OC`. `obj.is_hidden_under(&graph, &off) -> bool` is true when
**any** entry is hidden by `annot::oc_is_hidden` — the renderer's rule (it hides
by `BDC` nesting and by a form's `/OC`), so `/OC /Outer BDC /OC /Inner BDC …`
with Outer off is hidden although `oc()` is the shown Inner.
`FormLeaf::oc_chain()` / `FormLeaf::is_hidden_under()` are **page-relative**:
the sections around each enclosing form's `Do` and each form's own `/OC` come
first. Unresolvable `/OC` names are absent (the renderer draws them).
A membership dictionary written **in place** (as the `/Properties` value or
an XObject's `/OC` value, ISO 32000-1 §8.11.3.3) has no id, so it goes in the
parallel field `oc_in_place: Vec<Dict>` instead; `is_hidden_under` checks both.
An implementer's `XObjectResolver` supplies them through the default-`None`
methods `oc_in_place(key)` and `xobject_oc_in_place(name)`.
`ImageObject` is no longer `Copy` (it holds the chain); clone it.

An `/OC` value as written (a reference, or a membership dictionary written in place, §8.11.3.2) is evaluated by `optional_content::oc_object_is_hidden(&graph, &Object, &off) -> bool`; any other direct value is visible.

### 10.2 The object types

**`PathObject`** — `decompose.rs`.
`subpaths: Vec<Subpath>` is **user space**; `page_subpaths()`
maps them through `ctm` to **page space**. `style: PaintStyle`,
`line_width: f64` (**user space**), `fill_color`/`stroke_color: Rgb`
, `tokens: TokenRange`, `bytes: ByteSpan`,
`page_bbox: Bounds` (page space, control-point hull).
`fill_alpha`/`stroke_alpha` (`/ca`/`/CA`, clamped) come with
`fill_alpha_known`/`stroke_alpha_known: bool` — `false` when a `gs` in force
was unresolvable or held a non-numeric value, so the alpha is only the last
one known. Each flag is independent (a bad `/ca` leaves `/CA` known).

`PageObjects::page_bbox()` is the drawn extent: the union of every object's
`page_bbox` **except** paths whose `style.is_invisible()` (ended by `n`, a
clip or bare end-path). The off-page scan skips those paths too (Pass 467.0,
request G109).

`Subpath`: `{start, segments, closed, tokens, starts_implicitly}`;
`anchors()` yields on-curve points only.
`Segment`: `Line{to}` | `Cubic{c1, c2, to}` — control points
**already resolved** (see T-10.2).

**`TextObject`** — `decompose.rs`. `page_bbox` (approximate),
`runs: Vec<TextRun>` (per-show-op boxes), `approximate: bool`
(**always `true`**), `bounds_basis: TextBoundsBasis`, `preview`,
`font: Option<TextFont>`, `inherited: vector::TextInherited` (`text_inherited.rs`) - the `fill` and `stroke` `PathPaint` and the `text_state` (`Tc`, `Tw`, `Tz`, `TL`, `Ts`, `Tr`) in force at the object's `BT`: what it starts with, not what an operator inside it may change. `copy_objects` / `copy_objects_in_form` write it ahead of the copied bytes (both colours always, a text-state parameter when it is not its initial value; a named colour space travels as a bound resource), so pasted text keeps its colour and spacing. Not carried: a pattern colour and `gs` alpha.

**Text opacity reader (G225).** `vector::TextRun::fill_alpha: Option<f64>` is
the `/ca` (§8.4.5 Table 58) in force when that run is shown, clamped `0..=1`,
`Some(1.0)` with no `gs`. `None` = unknown: a `gs` in force named an
`/ExtGState` the walker could not resolve, or its `/ca` is not a number — the
state `FormatError::OpacityUnrestorable` refuses a write in, so a `None` here
predicts that refusal. `q`/`Q` restore it; a later readable `/ca` makes it
known again. `NoFonts` resolves no `gs`, so text after one reads `None` there.
Plain struct: a literal needs the field.

`TextBoundsBasis`: `FontMetrics` | `MetricAdvancesNominalHeight` |
`EstimatedAdvances` | `EmBox`. Four bases, not two, deliberately — a Type 3
or descriptor-less CIDFont has real advances but a guessed height, and
collapsing that into `FontMetrics` would misrepresent confidence
(`ARCHITECTURE.md` §4, Pass 18.6). **Show the basis if you show the box.**

**`ImageObject`** — `decompose.rs`: `{ctm, page_bbox, source, pixel_size,
fill_alpha, stroke_alpha, tokens, bytes}`. `ImageSource`: `Inline` |
`XObject` | `Form`. `fill_alpha`/`stroke_alpha` are the `/ca`/`/CA` in force
at the `Do` or inline image (clamped `0..=1`; a soft mask is not reflected):
an image paints with `fill_alpha`, a form's content starts from both.
`fill_alpha_known`/`stroke_alpha_known` as on `PathObject`. Plain struct — a
literal needs every field.

**Form leaves inherit the alpha at `Do`** (§8.4.1): a `FormLeaf`'s path, image
or text run reads the `/ca`/`/CA` (and known-ness) in force at the form's `Do`
until the form's own `gs` changes it. A **transparency-group** form (`/Group`
with `/S /Transparency`, §11.6.6) starts at 1.0 instead — §8.4.1 resets the
alpha constants at the start of a group. Leaves previously read 1.0 regardless.

**`Bounds`** — `geometry.rs`: `{min, max: Point}`, with `EMPTY`,
`union_point`, `union`, `inflate`, `contains`,
`contained_by`, `intersects`.
**`Point`** — `geometry.rs`: `{x, y: f64}`.
**`Matrix`** — `geometry.rs`: PDF row-vector affine `{a,b,c,d,e,f}`, with
`IDENTITY`, `map_point`, `map_vector`, `post_concat`
, `inverse -> Option<Matrix>`, `determinant`.

### 10.3 Hit-testing

```rust
use pdfcer_vector::{Bounds, MarqueeMode, Point, hit_test_point, hit_test_point_all, hit_test_rect, hit_test_subpaths, hit_test_text_runs, subpath_bounds};

// ★ tolerance is PAGE space. Convert your screen pixels first.
let tol = screen_px_tolerance / zoom;
let at = Point::new(page_x, page_y);

let top: Option<usize>  = hit_test_point(&model, at, tol);        // hit.rs
let all: Vec<usize>     = hit_test_point_all(&model, at, tol);    // hit.rs  (topmost first)
let marquee: Vec<usize> = hit_test_rect(&model, rect, MarqueeMode::Enclosed); // hit.rs

// Drill down inside one object:
let runs: Vec<usize>     = hit_test_text_runs(&model, obj_idx, at, tol);  // hit.rs
let subpaths: Vec<usize> = hit_test_subpaths(&model, obj_idx, at, tol);   // hit.rs
let b: Option<Bounds>    = subpath_bounds(&model, obj_idx, subpath_idx);  // hit.rs
```

`hit_test_point` is defined as the head of `hit_test_point_all` — one
private iterator underneath both, so they cannot disagree (`hit.rs`,
`ARCHITECTURE.md` §4 continuation-60). Use `hit_test_point_all` for alt-click
cycling; never reimplement either.

#### ★★★ For a click, use `hit_test_point_deep`. The others cannot see inside a form.

```rust
use pdfcer_vector::{HitTarget, hit_test_point_deep};

match hit_test_point_deep(&model, at, tol).first() {              // hit.rs
    Some(HitTarget::Object(i)) => { /* model.objects[*i] -- editable */ }
    Some(HitTarget::Leaf(i))   => { /* model.leaves[*i]  -- read-only  */ }
    None => { /* nothing drawn here */ }
}
```

**`hit_test_point` treats a form XObject as its bounding box, so on a page
whose body is wrapped in a form it answers with the wrapper no matter where
you click.** That is what the operator hit: *"when I click on one of the
objects all I get is the page selected."* He was selecting a real object.

A **raster image** is tested against its own placed parallelogram (the unit
square under its CTM, §8.9.4), widened by `tolerance` at the edge — so a
rotated image is missed at its bounding-box corners. A bbox is wrong for a
**form**, whose `/BBox` is a §8.10.1 clipping-**extent**
declaration that says nothing about coverage — a form declaring the whole
MediaBox and drawing one small line is legal and common. So
`hit_test_point_deep` **excludes forms outright** and answers with what is
drawn inside them. A click on empty space inside a form's bbox returns nothing.

The form is still reachable: `FormLeaf::containment` names every enclosing
form, so "select the container" is available as a **deliberate second act**,
which is a different thing from winning by default.


#### Image transparency: the `_with` queries

```rust
use pdfcer_vector::{DocumentImageAlpha, hit_test_point_deep_with};

let alpha = DocumentImageAlpha::new(&view);   // keep it across clicks: it memoizes
let hits = hit_test_point_deep_with(&model, at, tol, &alpha);
```

`hit_test_point`, `_all` and `_deep` ignore masks (they pass `NoImageAlpha`).
**Across views** (Pass 578.0, pdfcer-gui G181): a shell that cannot keep a
`DocumentView` alive between frames owns a `vector::ImageAlphaCache`
(`new`, `len`, `is_empty`, `clear`; `Send + Sync`) and borrows a resolver per
query with `cache.with_view(&view)` (a `DocumentImageAlpha` that reads and
fills the cache). Entries are keyed by image object only, so the cache is
valid for ONE document state: drop or `clear` it when the edit epoch
(`page_content_generation`, undo position) moves.

Their `_with` siblings take any `&dyn ImageAlpha`; `DocumentImageAlpha`
decodes each image's mask once per XObject and misses an image wherever the
**nearest sample** is fully transparent, so the click reaches what is drawn
underneath. Precedence and polarity follow the spec:

- `/SMask` (§11.6.5.3) wins over `/Mask`; clear where the decoded value is 0.
- `/SMaskInData 1` (JPX) uses the codestream's own alpha channel.
- `/ImageMask true` or a stencil `/Mask` stream (§8.9.6.2/.3): decoded 1 is
  masked, so `/Decode [1 0]` reverses it.
- Colour-key `/Mask [min max …]` (§8.9.6.4): raw pre-`/Decode` samples, ranges
  inclusive, every component in range.

Failure contract: a mask that cannot be decoded, exceeds 2^26 samples, or
belongs to an inline image keeps the image a **hit** — undecodable never
means invisible. Form XObjects keep their bbox test.

#### ★★ For a MARQUEE, use `hit_test_rect_deep`. `hit_test_rect` is shallow.

```rust
use pdfcer_vector::{FormMarquee, HitTarget, MarqueeMode, hit_test_rect_deep};

// Paint order, front-most LAST -- see the ordering note below.
let picked: Vec<HitTarget> =
    hit_test_rect_deep(&model, rect, MarqueeMode::Enclosed, FormMarquee::Exclude);
```

`hit_test_rect` filters `PageObjects::objects` only, so a rubber band across
an object drawn inside a form selects **nothing** while a click on the
identical object selects it. Two gestures that both mean *"select this"*,
disagreeing about what is selectable, is an inconsistency an operator meets in
the first minute — so if you have adopted `hit_test_point_deep`, adopt this in
the same change.

**★ THE ORDER IS THE OPPOSITE OF THE POINT QUERY'S, AND THAT IS DELIBERATE.**
`hit_test_point_deep` returns **topmost first**, because it answers *"which
one?"* and the winner belongs at the head. `hit_test_rect_deep` returns
**paint order, front-most last**, because it answers *"which ones?"* and a
caller iterating them to draw handles, group them or re-emit them wants paint
order. Reversing at your call site is one line; guessing which order a `Vec`
is in is a bug.

##### `FormMarquee` — both readings ship, and the default is `Exclude`

| variant | a form XObject is… |
|---|---|
| `Exclude` *(default)* | never selected; only what is drawn inside it |
| `Include` | selected on its own terms, **alongside** its leaves |

For a *point*, excluding forms needs no argument: a `/BBox` is a clipping
extent, so a point inside it is not evidence the operator aimed at the form.
For a *rect* the case is genuinely weaker — fully enclosing a rectangle **is**
a deliberate statement about that rectangle, and a form is a legitimate
operand.

**The tie-breaker is not which reading is better supported.** It is that a
click can *never* yield a form. If a marquee can, the operator acquires — by
one gesture and not the other — a selection that every edit verb then refuses.
**A capability reachable only by accident is a trap, not a feature.**

**★ `Include` is NOT a route back to `hit_test_rect`.** It returns the form
**and** its leaves; the shallow query returns the container alone. A caller
migrating between them is changing two things, and the leaf half is the one
that will surprise it.

#### The line picker also reaches inside forms, and its result says which list

```rust
use pdfcer_vector::HitTarget;
use pdfcer_vector::linepick::pick_line_in_page;

if let Some(line) = pick_line_in_page(&model, at, tol) {
    match line.target {
        HitTarget::Object(i) => { /* model.objects[i] */ }
        HitTarget::Leaf(i)   => { /* model.leaves[i]  */ }
    }
}
```

Both lists are searched and the nearest straight segment wins, regardless of
which list it came from. A form is never a candidate — only a `PathObject`
reaches the picker at all, so unlike the point and rect queries there is no
`FormMarquee` analogue to choose: there is no defensible reading under which a
`/BBox` edge is a line the operator drew.

**Nothing here is gated on `FormLeaf::is_editable()`, and that is correct.** A
ce dimension placed against a line inside a form is a **new annotation on the
page**, not a change to the form. You still need `target` — to report which
list the line came from, and to re-resolve it after an edit.

Three lower-level entry points exist if you already hold the object:
`hit_test_subpaths_of(&PathObject, Point, f64)`,
`hit_test_text_runs_of(&TextObject, Point, f64)` (which run of a text leaf;
`hit_test_text_runs` delegates to it, so the rule is one copy) and
`pick_line_of(&PathObject, HitTarget, Point, f64)`. All take the object
rather than an index, because **the geometry never needed the index; only the
lookup did** — and an index-based API is structurally incapable of naming a
leaf.

##### Headless equivalents

`pdfcer object-list` mirrors all three, so a script can reproduce what a
click, a marquee or a measure pick would resolve to without a window:

```
object-list <pdf> --page N --hit X,Y [--all-hits] [--hit-scope deep|page]
object-list <pdf> --page N --line-pick X,Y [--tolerance T]
```

`--hit` is **deep by default** since `Pass 138.0`; `--hit-scope page` restores
the old shallow query. A form leaf is reported as `leaf=N containment=…
paint_order=… in_form_index=… placement=… editable=0|1` with `kind=leaf:…`,
**never** as `index=N` — `--object` writes to the *page's* stream, so a leaf
ordinal under that key would be in range and would corrupt the page.

★ `editable=` was a hard-coded `false` until `Pass 188.0` and is now the leaf's
real answer. `subpath-move` and `node-move` take **`--leaf N`** as the
alternative to `--object N`; the two are mutually exclusive and passing both or
neither is refused by name.

#### `PageObjects::leaves` — and why it is a second list

`decompose_page` descends into every reachable form and returns the objects
inside on `PageObjects::leaves`. Each `FormLeaf` carries:

| field / method | meaning |
|---|---|
| `object` | the object, geometry already in **page space** — one hit test serves both lists |
| `containment` | enclosing forms, **outermost first**; never empty |
| `paint_order` | index in `objects` of the **outermost** enclosing form |
| `stream()` | `ContentStreamRef::Form { object }` — **which buffer** its token range indexes |
| `placement` | the CTM at the enclosing form's `Do`, composed with its `/Matrix` and every outer form's placement (`Pass 188.0`) |
| `form_object_index` | this object's index in its **own form's** decomposition — what a form-scoped verb addresses (`Pass 188.0`) |
| `is_editable()` | `true` for a **path**. It was a hard `false` until `Pass 188.0`; it now answers about the **object**, not about whether the feature exists |

**★★ It is a separate list for a safety reason, not a stylistic one.** Eleven
call sites in `edit.rs` resolve a paint-order index and apply content-stream
surgery **to the page's stream**. A leaf's token range indexes the **form's**
stream — a different buffer, and an *in-range* one. A leaf in `objects` would
be handed to those verbs and corrupt the page silently. Keeping the lists apart
makes them correct by construction, and means **your stored paint-order indices
do not move**.

⇒ For **selection**, use the deep test. **★ For editing, use the deep test too,
since `Pass 188.0`** — this line used to say *"use `hit_test_point` and you get
back something you can actually edit"*, which was true while nothing inside a
form was editable and is now advice that throws away the reach.

A leaf is edited through the **form-scoped** verbs (`move_node_in_form`,
`move_nodes_in_form`, `move_handle_in_form`, `move_subpath_in_form`,
`move_objects_in_form`, `delete_objects_in_form`), addressed by its index in
`leaves` and taking **page-space** coordinates exactly as the page verbs do.
`02-editing-and-saving.md` §1.10.1 has the contract, including the one thing a
shell must show the operator: a form has one set of bytes, so the edit reaches
every place that form is drawn, and `FormSurgeryOutcome` says how many.

The safety property above is **unchanged** — leaves are still absent from
`objects`, and the form verbs write to the form's stream, never the page's.
What changed is only that the second list now has verbs of its own.

**★ Ordering is an interleave, not a concatenation.** Leaves and page objects
are two lists but **one paint order**: a form's contents are painted where its
`Do` sits, so something drawn after a form is on top of everything inside it.
`hit_test_point_deep` interleaves on `paint_order`. If you build your own
ordering, do the same — "leaves first" and "leaves last" are both wrong on any
page that draws anything outside its forms.

**Vocabulary note.** `FormLeaf::stream()` and `is_editable()` are deliberately
the **same** `ContentStreamRef` / `is_editable` pair `text_extract` uses for a
`TextRun` inside a form. A form-interior path and a form-interior text run
describe themselves identically, so one selection model covers both.

**Guards, and their disclosure.** Nesting is bounded by
`content::MAX_FORM_DEPTH` (64 — corpus-corrected: veraPDF ships a *conformant*
32-deep chain), and cycles are caught by a guard keyed on the form's **object
number**, because the same stream is reachable under different resource names
and a name-keyed guard misses the cycle. Both are counted on
`DecomposeDiagnostics::{form_depth_overflows, form_cycles}` — **non-zero means
the leaf list is incomplete**, and presenting it as "everything on the page"
would be wrong.

`MarqueeMode` — `hit.rs`: `Enclosed` | `Touched`.
`FLATTEN_STEPS` = 16 — `hit.rs` (Bézier flattening for hit-testing).

All of the above are at the crate root, `pdfcer_vector::*`
(`vector/mod.rs`) — verified directly.

### 10.4 Snapping

```rust
use pdfcer_vector::{AxisConstraint, SnapCandidate, SnapConfig, SnapKind, constrained_second_point, measured_length, snap_candidates};

let cfg = SnapConfig::new(tol_in_page_units)      // snap.rs
    .with_intersections(true)                      // snap.rs — default FALSE, costs perf
    .with_grid(grid)                               // snap.rs
    .with_axes(true)                               // snap.rs
    .with_from(Some(first_pick));                  // snap.rs — tangent targets; default None
let cands: Vec<SnapCandidate> = snap_candidates(query_point, &cfg, &model); // snap.rs
// SnapCandidate: snap.rs — {point (page space), kind, source_object, source_annotation, source,
//                            ce_dimension: Option<CeDimensionTarget>}
// SnapKind: snap.rs variants, in priority order (0 = highest): Node, Endpoint, Center,
//           Quadrant, Tangent, Midpoint, Intersection, DerivedCenterline,
//           SegmentCenterline, RimNearest, Axis. SnapKind::all() lists them.
//           is_derived() — TRUE only for DerivedCenterline.

// Axis constraint for a second pick (Shift-drag):
let p2 = constrained_second_point(first, raw_second, AxisConstraint::Horizontal); // snap.rs
let len = measured_length(first, p2, AxisConstraint::Horizontal);                  // snap.rs
```

Guards: `SNAP_FLATTEN_STEPS` 16, `MAX_NEIGHBOURHOOD_SEGMENTS` 256
, `MAX_CANDIDATES` 4096.

**Markups are snap targets too.** `snap_candidates` sees page content only.
To include the page's markups:

```rust
use pdfcer_vector::{SnapGeometry, snap_candidates_with_markups};

// Once per page, and again after any edit to the page's annotations.
let markups: Vec<SnapGeometry> =
    session.markup_snap_geometry(page_index, &hidden_layers)?;   // edit/markup_snap.rs
// Per pointer move. `None` for a page with no content of its own.
let cands = snap_candidates_with_markups(query_point, &cfg, Some(&model), &markups);
```

- One list, one order: the same kinds and priority as page paths. With an
  empty `markups` the answer is `snap_candidates`' own.
- A candidate from a markup has `source_annotation: Some(ObjId)` and
  `source_object: None`. **`SnapCandidate` gained the public field
  `source_annotation`**; a struct literal must name it.
- What a markup gives: `/Square` and `/FreeText` box corners (`Node`), edge
  middles, the centre, and the nearest point on an edge; `/Circle` its
  centre, four axis ends (`Node`) and the nearest point on the ellipse;
  `/Line` its two ends and middle; `/PolyLine` and `/Polygon` their vertices
  and edges; `/Ink` each stroke's two ends and the nearest point on it; a
  `/FreeText` callout as a polyline.
- The box is the one drawn: `/Rect` less `/RD`, inset by half the border
  width. A cloudy border snaps to the box under the scallops.
- A `/Line` with leader lines (`/LL`) or a caption (`/Cap`) gives its two
  `/L` points only.
- Left out: ce dimensions (the session excludes them), popups, widgets and
  every other subtype, anything `/F` Hidden or NoView, anything on a layer
  in `hidden_layers`, and an annotation written directly in `/Annots`.
- No intersections are found with a markup edge.
- `vector::markup_snap_geometry(&graph, page_id, &hidden_layers, &exclude)`
  is the same reader without a session; `exclude` is yours to fill.
- `SnapGeometry::annotation()` (`Option<ObjId>`; `MarkupSnapGeometry` is
  an alias of `SnapGeometry`) and `bounds()` let you skip a markup far from
  the pointer. Guard: `MAX_MARKUP_SNAP_POINTS` 4096 per geometry.

**Every page object is a snap target** with `objects().page_snap_geometry` (request
G324), a superset of `markup_snap_geometry`:

```rust
use pdfcer_vector::{SnapGeometry, SnapSource, hidden_objects, snap_candidates_skipping};

// Once per page, and again after any edit to the page or a layer toggle.
let model = session.page_objects(page_index)?;
let all: Vec<SnapGeometry> =
    session.objects().page_snap_geometry(page_index, Some(&model), &hidden_layers)?; // pdfcer-vector verbs/page_snap.rs
let skip = hidden_objects(&session.view(), &model, &hidden_layers); // vector/snap_page.rs
let cands = snap_candidates_skipping(query_point, &cfg, Some(&model), &all, &skip);
match cands[0].source { SnapSource::Image => { /* "image corner" */ } _ => {} }
```

`SnapCandidate::source: SnapSource` (`vector/snap_source.rs`,
`#[non_exhaustive]`, `Default` = `Page`) names what the candidate came from,
for the shell's label. It does not affect order. **`SnapCandidate` gained the
public field `source`**; a struct literal must name it.

| `SnapSource` | From | Targets |
|---|---|---|
| `Page` | axes, grid | as before |
| `Path` | content paths, intersections | as before |
| `Image` | image XObject / inline image | the quad the CTM maps the unit square to (rotated/skewed = real corners): corners `Node`, edge middles, centre, nearest edge point. A form XObject gives nothing itself |
| `Text` | each text run | baseline start (`Endpoint`) and box centre; a run along a page axis also gives box corners, edge middles and baseline end. A rotated run gives start + centre only; an em-box-guessed box gives baseline starts only |
| `Markup` | the seven shape markups | as above |
| `TextMarkup` | `/Highlight` `/Underline` `/StrikeOut` `/Squiggly` | each `/QuadPoints` quad (any corner order) as a closed outline plus its centroid; no usable quads = `/Rect` |
| `FormField` | `/Widget` | `/Rect` corners, edge middles, centre, nearest edge point |
| `CeDimension` | ce dimensions | linear: dimension line ends, middle, nearest point, and each drawn extension line's two ends; circular: centre and its circle's rim; angular: apex; perimeter: its points; centre line: ends and middle; centre mark: centre, arm and extension ends, and the rim of its fitted circle |
| `Annotation` | any other subtype (stamp, note, link, attachment) | its `/Rect` as for `FormField` |

- **Rim of a ce dimension's circle** (request G328), for a radius/diameter
  ce dimension and for a centre mark's fitted circle: `RimNearest` is the
  exact projection `c + r·(q − c)/|q − c|` (not a chord ring, so no sagitta
  error reaches a measurement); `Quadrant` the four rim points at 0°, 90°,
  180° and 270° in page axes; `Tangent` the two points where a line from
  `SnapConfig::from` touches the rim, offered only when `from` lies outside
  the circle. Markup `/Circle`s keep their sampled ring and give no tangent.
- **Which ce dimension, and is it drawn.** Every `CeDimension` candidate
  carries `ce_dimension: Some(CeDimensionTarget { id: DimensionId, drawn })`
  (`vector/snap_source.rs`, `#[non_exhaustive]`, build with
  `CeDimensionTarget::new`); every other source `None`. `drawn` is `false`
  on a centre mark's fitted circle, which is not stroked: the snap is
  offered and the shell owes a word that the rim is not visible (rule 4).
  `SnapGeometry::dimension()` gives the same id per geometry. ⚠️ **Breaking:**
  `SnapCandidate` gained the public field `ce_dimension` and `SnapConfig`
  the public field `from` (struct literals must name them), and `SnapKind`
  gained three variants (exhaustive `match`es need arms).
- **A ce dimension target on a drawn target ranks with it** (request G339).
  When a `CeDimension` candidate lies on the same point as a higher-ranked
  candidate from any other source, it takes that candidate's rank and
  distance and sorts **just ahead of it**; both stay in the list. So a pick
  on a drawn hole that a radius ce dimension measures gives the ce
  dimension's `RimNearest` (or `Quadrant`) first, with its anchor, and the
  drawn `SegmentCenterline` (or `Node`/`Endpoint`), which commits without an
  anchor, is the next candidate. "Same point" is within 1/1000 pt, plus,
  for a rim target, the error a drawn circle's on-segment projection can
  carry: `2·r·(1 − cos(π/(4·SNAP_FLATTEN_STEPS))) + 2.7e-4·r` (about
  0.08 pt at r = 30, 0.8 pt at r = 300). A drawn circle 1 pt off the ce
  dimension's is not the same point. The shell does not re-rank: index 0 is
  the default pick, and Tab reaches the unanchored drawn target.
- Images and text come from `PageObjects::objects` (`source_object:
  Some(index)`) and from form-XObject leaves (`source_object: None`).
  `model: None` leaves them out. Paths stay `snap_candidates`' own.
- **Hidden-layer paths:** `page_snap_geometry` cannot drop them (they are
  `snap_candidates`' own). Pass `vector::hidden_objects(&graph, &model,
  &hidden_layers)` as the `skip` of `vector::snap_candidates_skipping`
  (`vector/snap_annot.rs`): a skipped object gives no node, centre,
  centreline or intersection. `snap_candidates_with_markups` is it with an
  empty `skip`, so a path on a layer switched off still snaps there.
- Left out: anything on a layer in `hidden_layers` (content by
  `is_hidden_under`, annotations by `/OC`), annotations `/F` Hidden or
  NoView, popups, a ce dimension whose group is hidden.
- Without a session: `vector::annotation_snap_geometry(&graph, page_id,
  &hidden_layers, &exclude)` (non-shape annotations) and
  `vector::content_snap_geometry(&graph, &model, &hidden_layers)` (images
  and text). Combine them with `markup_snap_geometry`.

`SnapKind::is_derived()` is your rule-4 hook: a `DerivedCenterline`
candidate is something pdfcer **inferred** — there is no such line in the
file, pdfcer worked it out from two edges — so the operator has to be able to
tell it apart from a real edge. The API hands you the flag; the disclosure is
your shell's job.

**Disclose it in the snap INDICATOR, not in the placed geometry** (decision
059). A snap indicator is a *pre-commit affordance* — it is the
cursor, describing what is about to happen — so distinguishing a derived
candidate there is exactly right. Once the point is placed, the resulting
geometry renders like any other: **no residual marking on applied content**.
See `03-capabilities.md`'s rule-4 block for why that line is drawn where it is.

Related: `centerline::page_candidates(&model)` (`centerline.rs`) and
`derive_from_path(index, &path)`, with
`CENTERLINE_ASPECT_THRESHOLD` = 8.0 and `CenterlineCandidate`
.

### 10.5 Line picking (CAD measurement)

```rust
use pdfcer_vector::linepick::{ParallelPolicy, PickedLine, TwoLineRelation, classify_two_lines, measured_angle_degrees, pick_line, pick_line_in_page};

let a: Option<PickedLine> = pick_line_in_page(&model, at, tol);   // linepick.rs
let b = pick_line_in_page(&model, at2, tol);
match classify_two_lines(&a?, &b?, ParallelPolicy::default()) {    // linepick.rs
    Some(TwoLineRelation::Parallel { distance }) => {}
    Some(TwoLineRelation::Collinear) => {}
    Some(TwoLineRelation::Angled { degrees, apex, apex_is_real }) => {}
    None => {}
}
```

**★ `linepick` is NOT re-exported at `pdfcer_vector::*`.** Verified
against `vector/mod.rs`: there is no `pub use linepick::{…}` block,
unlike `centerline`, `decompose`, `edit`, `geometry`, `hit` and `snap`.
Reach it as `pdfcer_vector::linepick::…`. (`pub mod linepick;` is at
`vector/mod.rs`.) This is consistent with it being the newest module
(2026-08-12) and is the kind of thing that may change — do not assume the
flat path will keep failing, and do not assume it works.

`PickedLine` — `linepick.rs`: `{target, subpath, segment, start, end,
pick}`; `page_object_index()`, `direction()`, `length()`.

**★★★ BREAKING, `Pass 138.0` (2026-08-27): the first field was
`object_index: usize` and is now `target: HitTarget`.** Code written against
v0.14.0 will not compile, and that is deliberate rather than incidental.

A `usize` can only name an entry in `PageObjects::objects`. It cannot name a
`FormLeaf`, so **the old signature made an answer about form contents
unrepresentable** — which is why `pick_line_in_page` returned `None` on every
page whose drawing lives inside a form XObject, i.e. most CAD exports.
Measured on one: **129,758 page objects, one form, 10,256 leaves**, every one
of them a candidate line and every one invisible. The tool was not degraded
there; it was inert.

Migration: `page_object_index() -> Option<usize>` gives you the old value
where one exists. **It is an `Option`, not a sentinel**, on purpose — a leaf
ordinal handed to something expecting a page index is a number that is *in
range and wrong*, which is the worst failure available. If you `unwrap()` it,
you are stating in one visible place that you do not handle form contents.
`ParallelPolicy`: `{epsilon_degrees, force_parallel}`, with
`default`, `from_setting`, `forcing_parallel`.
`measured_angle_degrees` returns the raw angle folded to `[0, 90]`.

### 10.6 ★ Coordinate space table — `vector` read side

| Function / field | Input space & units | Output space & units | Evidence |
|---|---|---|---|
| `decompose*`'s `initial: Matrix` | caller's starting CTM (`IDENTITY` ⇒ page space) | — | `decompose.rs` |
| `PathObject::subpaths` | — | **user space**, `f64` | `decompose.rs` |
| `PathObject::page_subpaths()` | user space via `ctm` | **page space**, `f64` | `decompose.rs` |
| `*::page_bbox`, `TextRun::bounds` | — | **page space** `Bounds`, `f64` | `decompose.rs` |
| `PathObject::line_width` | **user space** points | — (scaled by `√\|det(ctm)\|` at hit time) | `decompose.rs`; `hit.rs` |
| `PathObject::line_width_pt()`, `dash_pt()` | user space × `stroke_scale()` | **page-space points** (geometric mean when `!stroke_scale_is_uniform()`) | `vector/stroke_style.rs` |
| `TextFont::size` | **text space** — raw `Tf` operand, unscaled | — | `decompose.rs` |
| `ImageObject::pixel_size` | — | **sample count**, not a page size | `decompose.rs` |
| `hit_test_point/_all/_rect` (and `_with`) point/rect | **page space**, `f64` | index(es) | `hit.rs` |
| `ImageAlpha::is_clear_at` `(u, v)` | **image unit square**, `v = 0` at the bottom | `bool` | `image_hit.rs` |
| every `tolerance` argument | **page-space distance** | — | `hit.rs` |
| `hit_test_text_runs`/`_subpaths` | page space / page distance | `Vec<usize>` nearest-first | `hit.rs` |
| `subpath_bounds` | — | **page space** | `hit.rs` |
| `snap_candidates` query & `SnapCandidate::point` | **page space** | **page space** | `snap.rs` |
| `SnapConfig::tolerance` | **page-space** catch radius | — | `snap.rs` |
| `constrained_second_point`, `measured_length` | page space | page space / page-space length | `snap.rs` |
| `polyline_length`, `polygon_area` | page space | page-space length / **square points**, either winding | `snap.rs` |
| `CenterlineCandidate::{start,end}` | — | **page space** | `centerline.rs` |
| `PickedLine::{start,end,pick}` | — | **page space** | `linepick.rs`; built from `page_subpaths()` at `linepick.rs` |
| `TwoLineRelation::Angled{apex}` | — | **page space** | `linepick.rs` |

Everything is `f64` except `Rgb` (`f32`, `geometry.rs`).
`geometry.rs`: *"Values are `f64` … narrowing to `f32` only at the
render/GUI boundary."*

### 10.7 Traps — vector

- **★ T-10.1 (THE tolerance trap) Every `tolerance` / `SnapConfig::tolerance`
  is PAGE space, and nothing in core checks it.** `hit.rs`:
  *"`tolerance` is a page-space slack (the GUI converts a few screen pixels
  into page units and passes it here)."* Pass raw screen pixels and your
  hit-testing silently gets more forgiving as the user zooms out and
  unusably tight as they zoom in. The existing shell converts at the call
  site (`pdfce@cce414e:crates/pdfce-gui/src/canvas.rs`'s `screen_tolerance_to_page`); a new shell
  must implement the same conversion itself.
- **T-10.2 `v` and `y` operators have implicit control points.**
  `geometry.rs`: `cubic_from_v`'s *"first control point is the
  current point — the classic 'v/y trap' that silently mis-renders if
  forgotten"*; `cubic_from_y`'s *"second control point is the endpoint."*
  You avoid this entirely by reading `Segment::Cubic{c1,c2,to}`, which is
  already resolved. Only re-deriving from raw operands re-opens it.
- **T-10.3 Use `Matrix::map_vector` for deltas, `map_point` for
  positions.** `geometry.rs`: `map_point` on a delta folds in the
  CTM's translation and *"would shove the object across the page."*
- **T-10.4 Hit-test text per RUN, not per object bbox.** `hit.rs`,
  commit `627c807`: a CAD sheet can have one text object holding 237
  dimension labels, whose bbox *"at one point over a real line beat 57
  genuine objects underneath it."* Use `hit_test_text_runs` / `TextObject::runs`.
- **T-10.5 The drill-down queries return EMPTY on a bad index; they do not
  fall back.** `hit.rs`. The top-level point query
  *does* fall back to `page_bbox` when `runs` is empty. Do not assume
  matching behaviour.
- **T-10.6 `pick_line*` skips curves entirely — it never chords them.**
  `linepick.rs`: *"A Bézier is deliberately NOT approximated by its
  chord: dimensioning 'the line' of a curve would measure something the
  drawing does not contain."* A click near a curve returns `None`.
- **T-10.7 `PickedLine::pick` is load-bearing, not a diagnostic.**
  `linepick.rs`: two crossing lines bound four angles, and
  `classify_two_lines` picks which one is meant from where the operator
  clicked. Store `pick`; discarding it makes the angle unreconstructible.
- **T-10.8 `ParallelPolicy::force_parallel` is checked BEFORE
  `epsilon_degrees`, unconditionally.** `linepick.rs`.
- **T-10.9 `TextObject::approximate` is always `true`** (`decompose.rs`)
  and `TextFont::size` is the raw `Tf` operand — `/F1 1 Tf` then
  `12 0 0 12 x y Tm` renders 12 pt and reports `1` (`decompose.rs`).
- **T-10.10 `ImageObject::pixel_size` is a sample count.**
  `decompose.rs` quotes §8.9.5: printed size comes from the CTM and
  *"has no fixed relationship to these numbers."* Use `page_bbox`.
- **T-10.11 `SnapKind::Midpoint` never appears on curved segments** —
  cubics contribute only a `SegmentCenterline` projection
  (`snap.rs`).
- **T-10.12 `SnapKind::Node` vs `Endpoint` depends on `Subpath::closed`.**
  `snap.rs`: **every** anchor of a closed subpath is `Node`;
  `Endpoint` requires an open subpath's free terminus.
- **T-10.13 `SnapConfig::intersections` defaults `false`** and is
  neighbourhood-bounded (`snap.rs`). Enabling it on a dense page is a
  documented perf trade, not free.
- **T-10.14 `ARCHITECTURE.md`'s line numbers for `hit.rs` are drifted.**
  Verify against source, not against the architecture doc.

### 10.8 Stability

| Module | Signal |
|---|---|
| `geometry.rs` | **Stable.** 3 commits ever; safe foundation. |
| `centerline.rs` | **Stable.** Single commit (`e13f3e6`, Pass 9a). |
| `snap.rs` | Single commit (`801a748`). Whole design landed at once — stable but *young*, not iterated. |
| `hit.rs` | **Evolving** in lockstep with the text sub-model (`d26d269`, `7fc943a`, `627c807`). Base point/rect queries older and settled; run/subpath drill-down recent. |
| `decompose.rs` | **Highest churn in the crate's read side.** `TextRun`/`RunPositioning`/`TextBoundsBasis` are Pass 30/32 additions. Expect the text sub-model to keep moving. |
| `linepick.rs` | **Newest — 2026-08-12, two commits.** Least baked; `ParallelPolicy` and `TwoLineRelation` shapes may still move. Not yet flat-re-exported. |
| `mod.rs` | Re-export list lags new submodules. **Check the submodule, not `mod.rs`, to decide whether something is public.** |

---

## 11. Filters, images, colour, functions

**Module set:** `filters`, `image_codec`, `color`, `function`.

### 11.1 Stream decoding

```rust
use pdfcer_model::filters::{decode_stream, decode_stream_with_notes, FilterError, FilterNotes};

let bytes: Vec<u8> = decode_stream(&stream.dict, raw)?;                 // filters/mod.rs
let (bytes, notes) = decode_stream_with_notes(&stream.dict, raw)?;      // filters/mod.rs
```

Runs the **full `/Filter` chain** with `/DecodeParms`, including PNG/TIFF
predictors. `FilterError` — `filters/mod.rs`, `#[non_exhaustive]`.
`FilterNotes`, `#[non_exhaustive]`, currently
`lzw_framing_anomalies: usize`. Use the `_with_notes` form anywhere the
notes have somewhere to go; every other caller (xref/object/content
streams) uses the plain form.

Individual filters are also public if you need one directly:
`ascii::decode_hex` / `decode_85`, `flate::decode`
(`flate::decode_miniz_only` is the same result from `miniz_oxide` alone),
`lzw::decode`, `runlength::decode`, `predictor::Params`
 / `::from_dict` / `unpredict`. Encoders: `flate::encode_with_level`,
`runlength::encode` (ends with EOD, never fails), `lzw::encode`
(`/EarlyChange 1`, so the key is omitted; `Result` because `weezl` returns one).

**Flate backend.** `pdfcer-model`'s `fast-inflate` feature (default on)
makes whole-stream FlateDecode try `zlib-rs` and keep its output only for
a stream that ends cleanly; every other stream is decoded again by
`miniz_oxide`. Results are identical with the feature off
(`default-features = false` on `pdfcer-model`), only slower. `StreamDecoder`
always uses `miniz_oxide`.

**★ `decode_stream` deliberately refuses image codecs.** `filters/mod.rs`:
hitting `DCTDecode`/`CCITTFaxDecode`/`JBIG2Decode`/`JPXDecode` returns
`FilterError::ImageCodec` — a **distinct** variant from `UnsupportedFilter`,
meaning *"you called the wrong entry point"*. Route images through
`image_codec::decode_image*` (§11.2).

### 11.2 Image decoding

Source: `crates/pdfcer-image-codec/src/lib.rs`, re-exported as
`pdfcer_image_codec`.

```rust
use pdfcer_image_codec::{decode_image, decode_image_view, terminal_codec,
                              CodedImage, CodecColorModel, Codec};

let which: Option<Codec> = terminal_codec(&image_dict)?;   // lib.rs — no decode
let img: CodedImage = decode_image(&doc, &image_dict, raw, /*inline=*/false)?; // lib.rs
// session-aware form:
let img = decode_image_view(&doc.view(), &image_dict, raw, false)?;            // lib.rs
// explicit CMYK-JPEG polarity (R169 setting) and decode limits (decision 227):
// decode_image_view_with(view, dict, raw, inline, DecodeOptions::default()
//     .with_cmyk_jpeg_polarity(p).with_limits(limits))                        // lib.rs
// decode_image_view_cancellable(view, dict, raw, inline, options, &cancelled) // lib.rs
```

`Codec` — `lib.rs`: `Dct | Ccitt | Jbig2 | Jpx | Jxl`; `Codec::name`,
`Codec::allowed_inline` (§8.9.7 — `Jbig2`/`Jpx`/`Jxl` are `false`),
`Codec::is_self_describing` (`Jpx`/`Jxl`: Table 89's JPX dictionary rules —
`/ColorSpace` optional, `/BitsPerComponent` and `/Decode` ignored). `Jxl` is
the **non-standard** `/JXLDecode` (JPEG XL; not in ISO 32000; `jxl` feature,
default on): read, never written.
`CodedImage` — `lib.rs`, `#[non_exhaustive]`.
`CodecColorModel` — `lib.rs`: `Gray | Rgb | Untransformed3 | Cmyk |
Bilevel | Unspecified | Unknown{components}`.
`CodecNotes` — `lib.rs`: `geometry_mismatch`, `cmyk_image`,
`cmyk_polarity_unverifiable`, `jpx_smask_in_data_preblended`,
`lzw_framing_anomalies`, `jxl_nonstandard` (set on every `/JXLDecode`
image, decoded or not; render counts it in
`RenderDiagnostics::jxl_nonstandard_images` and notes it — disclose it).
`ImageCodecError` — `lib.rs`: `Filter | Unsupported | FeatureUnsupported
| Corrupt | AllocationFailed { bytes } | NotAllowedInline
| CodecNotTerminal`. `AllocationFailed` (also `render::image::ImageError::AllocationFailed(u64)`
and `MaskRefusal::AllocationFailed(u64)`, key `mask/allocation-failed`)
means the image is within the budget but the allocator refused it; it
is a refusal, never an abort.
`DeclaredGeometryExceedsData { codec, declared: DeclaredGeometry, min_bytes,
have_bytes }` (`evidence.rs`, decision 227) refuses a DCT, JPX or CCITT
codestream that declares more geometry than its bytes could encode, before
anything is sized from it; `Display` names both figures.
`DeclaredGeometry` (`#[non_exhaustive]`): `Pixels{width,height} |
Tiles{count} | Rows{rows}`. `ImageCodecError::refusal_key() -> Option<&'static
str>` gives `image/evidence/{dct,jpx,ccitt}` for it, `None` otherwise.
`DeclaredSizeExceedsStream { expected_bytes, max_bytes, have_bytes }`
(`stream_bound.rs`, decision 227) refuses an image with no terminal codec
whose stream cannot decode to `h * ceil(w*nc*bpc/8)`: `max_bytes` is the
stream length times each filter's largest expansion (Flate 1032, RunLength
64, LZW 2560, ASCII85 4, ASCIIHex 1/2). Only a chain with a Flate, RunLength
or LZW stage is checked: short raw or ASCII-only data is a truncated image, drawn and
marked truncated; a chain with Brotli (no useful bound) is never refused
this way. Key `image/evidence/stream`. A stream that passes decodes only to
the expected length, so a legitimate image past `MAX_DECODED_LEN` decodes and
at most one decoder pull (64 KiB) after the image is decoded.
Render surfaces it as `ImageError::UnsupportedFilter(message)`.
`LimitExceeded { limit: SizeLimit, needed, allowed }` (`limits.rs`, decision
227) refuses an image over the caller's `DecodeLimits` before the filter
chain runs, and again inside each codec against the codestream's own
declared geometry (Pass 780.5: there is no fixed pixel ceiling).
`SizeLimit` (`#[non_exhaustive]`): `MemoryBudget` (figures in
bytes: `predict_peak` plus `width * height * downstream_bytes_per_pixel`; a
`None` prediction counts as 0, so only the downstream term is checked; in a
codec, that codec's output or working set) |
`OperatorPixelCap` (figures in pixels; checked first) | `FormatField` (a side
past what the format itself can carry: JBIG2 through `hayro-jbig2`, 65,535).
`SizeLimit::refusal_key` gives `image/limit/memory-budget`,
`image/limit/pixel-cap` or `image/limit/format-field`, `unit` gives
`bytes` or `pixels`, and `ImageCodecError::refusal_key` returns the same.
A value exactly at a limit is admitted. `DecodeOptions { cmyk_jpeg_polarity,
limits }` (`#[non_exhaustive]`, `Default`; `with_cmyk_jpeg_polarity`,
`with_limits`) is the last argument of `decode_image_view_with` and
`decode_image_view_cancellable`; `decode_image` and `decode_image_view` use
its default, the fallback budget.

`image_codec::jxl` exports `is_jxl(&[u8]) -> bool` and
`decode_pixels(&[u8]) -> Result<JxlPixels, ImageCodecError>` (frame 0, 8-bit,
alpha split and unpremultiplied; `JxlPixels { width, height, colour_channels,
colour, alpha, icc_profile, srgb }`, `#[non_exhaustive]`) — the `.jxl` import
path's decoder.

`image_codec::peak` (`peak.rs`, decision 227) predicts a decode's peak heap
from headers alone. `predict_peak(&DocumentView, &Dict, raw) -> Option<u64>`
covers the whole `decode_image*` call: the copy of `raw`, any lone
`FlateDecode` (with PNG/TIFF predictor) and the codec's working set,
including the returned samples. `codec_working_bytes(&DocumentView, Codec,
data, &Dict) -> Option<u64>` is the codec part alone, above its filter-decoded
input. Neither counts `width * height * downstream_bytes_per_pixel`; add
that yourself. `None` means the headers cannot bound the decode: a filter
before a codec, a chain other than none or one `FlateDecode`, a JBIG2 symbol
dictionary, more than one page or an unknown page height, JPEG XL, or
unreadable headers. Each predictor is pinned by the `peak_memory` test to
`measured <= predicted <= 1.5 * measured`. `DecodeLimits { memory_budget,
max_pixels, downstream_bytes_per_pixel }` (`#[non_exhaustive]`; `new(budget)`,
`for_physical_memory(total)` = total / 2, `with_max_pixels`,
`with_downstream_bytes_per_pixel`; `Default` uses `FALLBACK_MEMORY_BUDGET`,
4 GiB on 64-bit and 1 GiB on 32-bit) is the budget the predictions are
checked against, by `decode_image_view_with` and the render pipeline
(`RenderOptions::with_decode_limits`, capabilities §7.3e). The fixed
ceilings below still apply as well.

**Over the budget is drawn smaller, not left out.**
`decode_image_reduced(view, dict, raw, inline, options, Reduction { x, y,
average }, &cancelled) -> Result<Option<CodedImage>, _>` decodes at `1/x` by
`1/y` of the declared size and is charged at that size. An uncoded image
(none, Flate, LZW, Brotli with any predictor, RunLength as the last filter)
is read row by row through `filters::RowReader::new(&Dict, &[u8]) ->
Result<Option<RowReader>, _>` / `read(&mut [u8]) -> usize` and each box is
averaged (8- and 16-bit samples) or centre-sampled (`average: false`, for
palette indices and colour-keyed samples). `JPXDecode` stops at the largest
resolution level no smaller than the request, so `CodedImage::width` and
`height` say how far it went. `None` means no reduced decode exists: DCT,
CCITT, JBIG2, JPEG XL, or an ASCII filter applied last. The renderer calls
it when the full decode answers `LimitExceeded { MemoryBudget }`, starting
at the device's own reduction and doubling until it fits, and reports
`ImageNotes::reduced_decode` (`ReducedDecode { declared, decoded }`) as an
image note, counted in `Diagnostics::images_reduced` with the largest in
`Diagnostics::largest_reduction` (capabilities, decode limits); an image
with no reduced decode keeps the refusal and adds a note saying so.

**Deriving the budget is the shell's job.** The engine never queries the
machine. The `pdfcer-host` crate (not a core or render dependency) does:
`physical_memory_bytes() -> Option<u64>` (Windows `GlobalMemoryStatusEx`,
macOS `hw.memsize`, Linux `/proc/meminfo` capped by the cgroup v2/v1 limit;
`None` elsewhere, including wasm32); `decode_limits(memory: Option<u64>,
max_pixels: Option<u64>) -> DerivedLimits`, which reads the machine only
when `memory` is `None`; the pure `resolve_decode_limits(memory, max_pixels,
physical)` for tests; and `default_decode_limits() -> DecodeLimits`.
Precedence: the operator's figure, else half of physical memory, else
`FALLBACK_MEMORY_BUDGET`. `DerivedLimits { limits, source: BudgetSource,
physical_bytes }`; `BudgetSource::{Operator, PhysicalMemory, Fallback}`,
`describe()` gives the words to disclose it with. A GUI that decodes on
several workers at once should divide the budget among them.

The per-codec modules (`image_codec::{dct, ccitt, jbig2, jpx}`,
`lib.rs`) expose no decoder — every `decode` is `pub(super)`, and
`decode_image*` is the only door. The public items are two writers. One is
`ccitt::encode_g4(samples, width, height, one_is_black) -> Vec<u8>`
(`ccitt/encode.rs`, ITU-T T.6, `/K -1`): rows packed MSB first and padded
to a byte (§8.9.3), pad bits not coded, the block ended by EOFB with zero
pad bits. It carries no parameters: the stream needs `/K -1` and
`/Columns width`, should carry `/Rows height`, and pairs
`one_is_black = true` with `/BlackIs1 true` and `false` with `/BlackIs1`
omitted; both decode to `samples` (ISO 32000-1 §7.4.6 Table 11). Which is
smaller depends on the picture, so encode both to get the smaller.
The other is `jbig2::encode_generic(samples, width, height) -> Vec<u8>`
(`jbig2/generic.rs` over `jbig2/mq.rs`; ITU-T T.88 §6.2.5, §7.2, §7.4.6,
§7.4.8, Annex E), taking the same sample layout and returning a whole
`/JBIG2Decode` stream in the embedded organisation (Annex D.3): a page
information segment for a `width` x `height` page and one immediate
lossless generic region over it, template 0, typical prediction on,
nominal AT pixels, MQ coded. No `/JBIG2Globals`, so no `/DecodeParms`. A
sample 1 is coded JBIG2 white, so the stream decodes to `samples` and the
image keeps its `/Decode`. The image needs `/BitsPerComponent 1` and
matching `/Width` `/Height`, must be an XObject (§7.4.7 forbids the filter
inline), and needs PDF 1.4.

#### ★ Image output format — exact

Evidence: `mod.rs`, `bilevel.rs`.

| Property | Value |
|---|---|
| Row order | **top-down**, row 0 at the top |
| Layout | row-major, interleaved, packed to `bits_per_component`, **each row padded to a byte boundary** (§8.9.3) |
| Bit depth | `CodedImage::bits_per_component` — **codestream-declared**. DCT always 8; CCITT/JBIG2 always 1; JPX codestream-authoritative (`/BitsPerComponent` is ignored, Table 89) |
| Channel count | `CodedImage::components` — codestream-declared; `0` = not declared by any codec |
| Channel order | **RGB, not BGR** (`dct.rs` via `zune_core::colorspace::ColorSpace::RGB`); no BGR path exists |
| CMYK order | C,M,Y,K, **raw** — no `/Decode`, no inversion applied here |
| Alpha | **not premultiplied**, and normally absent. `CodedImage::embedded_alpha` is populated only by JPX with `/SMaskInData == 1`. The opacity channel is **always stripped out of `samples`** — leaving it interleaved *"would shift every colour one position to the right"* (`mod.rs`) |
| Bilevel polarity | normalised by both adapters to **`0 = black`** regardless of codec-native polarity (`bilevel.rs`) |
| `width`/`height` units | **pixels/samples**, as the codestream declares — may disagree with `/Width`/`/Height`; see `CodecNotes::geometry_mismatch` |
| `samples` / `embedded_alpha` units | **bytes** (`Vec<u8>`), per the packed+padded layout — not a sample count |

**★ `/Decode` arrays and any polarity flip are `pdfcer-render`'s job, never
this crate's** (rule R26, `mod.rs`). If your shell rasterizes itself
rather than calling `pdfcer-render`, you must apply `/Decode` and the
colour-space mapping yourself; `decode_image` hands you the codec's raw
samples plus an honest statement of what they are.

### 11.3 Colour

**★ There is no `/ColorSpace` object parser in `pdfcer-core`.** `color/mod.rs`
has exactly three device converters plus an intent variant (source:
`crates/pdfcer-color/src/color/`, re-exported by `pdfcer-core` at the same path):

```rust
use pdfcer_color::color::{gray_to_srgb, rgb_to_srgb, cmyk_to_srgb, cmyk_to_srgb_with};
let rgb = cmyk_to_srgb(0.0, 0.0, 0.0, 1.0);   // color/mod.rs
```

`gray_to_srgb`, `rgb_to_srgb`, `cmyk_to_srgb`,
`cmyk_to_srgb_with(CmykIntent, …)`. All take/return `f32` components
in **0.0–1.0**, returning `[f32; 3]` sRGB.

Full `/ColorSpace` resolution (`Separation`, `DeviceN`, `ICCBased`,
`Indexed`, …) lives in **`pdfcer-render`** (`pdfcer-render/src/color.rs`,
`pub enum ColorSpace`). This split is deliberate per rule R26 — *"the codec
layer never decides colour"* — not a gap. A `Separation`/`DeviceN` colour is
a two-step composition: `PdfFunction::eval` (tint → alternate-space
components), then the matching `*_to_srgb`.

**★ `DeviceGray` 0.0 = black; `DeviceCMYK` 0.0 = white.** `color/mod.rs`
exists to keep that polarity trap visible: *"The two device spaces run
opposite ways."*

**★ `cmyk_to_srgb` is a calibrated house choice, never "colorimetrically
correct".** `color/mod.rs`: *"There is no 'correct' answer
to be spec-compliant about … it should never be described as
'colorimetrically correct'."* It uses a calibrated 6⁴ node grid — so
`cmyk_to_srgb(0,0,0,1)` is a rich near-black, **not** `[0,0,0]`. Do not
describe it to users as exact, and do not swap in a naive
`255*(1-c)*(1-k)` formula expecting a match.

**The other direction: `srgb_to_cmyk(r, g, b) -> CmykFit`** (`Pass 617.8`,
G224) is the inverse of `cmyk_to_srgb`: the CMYK that pdfcer draws as the
given colour. Use it for a picker's RGB→CMYK switch, not ISO 32000-2
§10.4.2's `k = min(1-r, 1-g, 1-b)`, which inverts the naive forward formula
and darkens every colour through the calibrated one.
`srgb_to_cmyk_with(CmykIntent, BlackGeneration, r, g, b)` inverts
`cmyk_to_srgb_with` at that intent. `BlackGeneration::Most` (default) takes
the most black ink that still draws the colour; `::Least` the least;
`::Medium` sets K `MEDIUM_BLACK_FRACTION` (0.15) of the way from the least
to the most (decision 202 — the rule the renderer uses for RGB entering a
`DeviceCMYK` blending space).
`CmykFit { cmyk: [f32; 4], residual, in_gamut }` is `#[non_exhaustive]`:
- `residual` is the largest per-channel error (0..1) of the CMYK's rendering;
- `in_gamut` is `residual <= CMYK_FIT_TOLERANCE` (half an 8-bit count), and
  then an 8-bit colour renders back as the same bytes;
- out of gamut, `cmyk` is the nearest drawable colour (least squares in
  sRGB). A saturated blue such as `0,160,255` comes back as `0,172,237`.

Disclose `in_gamut == false` to the operator; it is the only signal that the
CMYK is not the colour picked. About 0.3 ms a call in a release build.

**Per-pixel: `srgb_to_cmyk_fast(CmykIntent, r, g, b) -> [f32; 4]`**
returns the `::Medium` separation by trilinear lookup over a baked grid of
`INVERSE_GRID_NODES`³ (17³) solver results per intent: exact at the nodes,
white is no ink, within 3 8-bit counts of the solver between them. No
`in_gamut`; call `srgb_to_cmyk_with` when that matters.

### 11.4 PDF functions

```rust
use pdfcer_function::function::{PdfFunction, FunctionType, FunctionError};

let f = PdfFunction::load(&doc.view(), &function_obj)?;   // function.rs — validates structure
let outs: Vec<f64> = f.eval(&inputs)?;                     // function.rs
// Per-pixel path — reuse the buffer:
let mut buf = Vec::new();
f.eval_into(&inputs, &mut buf)?;                           // function.rs
```

`FunctionType`: `Sampled | Exponential | Stitching | PostScript`
(0/2/3/4). Accessors: `function_type`, `inputs`, `outputs`
, `domain`, `range`, `cubic_downgraded`, `cost` (`function/cost.rs`:
an upper bound on one evaluation's work in type 4 operator units, both
`ifelse` branches counted; deterministic, for callers that meter work).
`FunctionError`, `#[non_exhaustive]`, ~28 variants.

### 11.5 Resource limits

| Guard | Constant / value | Error |
|---|---|---|
| Decoded byte-stream ceiling (incremental) | `filters::MAX_DECODED_LEN` = 256 MiB; an uncoded image's last stage stops at its expected length instead | `FilterError::OutputTooLarge` |
| Uncoded image stream vs. its expected length (evidence) | `h * ceil(w*nc*bpc/8)` <= stream length x product of filter expansions (Flate 1032, RL 64, A85 4, AHx 1/2); checked only when the chain has a Flate or RunLength stage | `DeclaredSizeExceedsStream` |
| Image decode memory (dictionary geometry before the filters, each codec's declared geometry inside it) | `DecodeLimits::memory_budget`, default 4 GiB (64-bit) / 1 GiB (32-bit); no fixed pixel ceiling (decision 227) | `ImageCodecError::LimitExceeded{MemoryBudget}` |
| Display-list recording (`pdfcer_render::record_page`) | `display_list_budget(&options.decode_limits)` = a quarter of `memory_budget`; op storage, clips and each distinct image's texels once (`DisplayList::memory_bytes`). Replaces `MAX_DISPLAY_LIST_BYTES` | `RenderError::PageNotRecordable{TooLarge}`: render that page with `render_page_region` |
| JPEG dimension | `MAX_IMAGE_DIMENSION` = 65,535: T.81's 16-bit SOF field, a format fact | `Corrupt` |
| DCT progressive scans | `dct::MAX_PROGRESSIVE_SCANS` = 100 *(private)* | `Corrupt` |
| JPX/JXL working memory, JPEG remux grid (128 B per block) | the memory budget | `LimitExceeded{MemoryBudget}` |
| Any large sample/texel/mask buffer | allocator refusal | `AllocationFailed` |
| Declared geometry vs. data (evidence, checked first) | DCT: first scan's fewest-block component x 2 bits (sequential) or 1 bit (progressive DC); JPX: 14 bytes per tile past `MAX_TILES`; CCITT: `Rows` <= 8 x len + 1 | `DeclaredGeometryExceedsData` |
| JPX tile count | `jpx::MAX_TILES` = 4096 *(private)*: tiles up to it need no evidence | `DeclaredGeometryExceedsData` |
| JPX component bit depth | `jpx::MAX_COMPONENT_BIT_DEPTH` = 31 *(private)* | `FeatureUnsupported` |
| CCITT/JBIG2 sink budget | `BilevelSink::budget` = min(declared geometry, memory budget) (latched, since vendor sinks are infallible) | `LimitExceeded{MemoryBudget}`, or `Corrupt` past the declared geometry |
| JBIG2 bitmap side | `hayro-jbig2`'s `u16::MAX` | `LimitExceeded{FormatField}` |
| Type-4 PS stack | `PS_STACK_LIMIT` = 100 — **spec floor+ceiling**, not policy | `StackOverflow{limit}` |
| Type-4 PS steps | `MAX_PS_STEPS` = 1,000,000; settable per function (`with_max_ps_steps`) and per render (`RenderLimits::max_ps_steps`, capabilities §7.3g) | `StepLimit{limit}` |
| Type-4 brace nesting | `MAX_PS_NESTING` = 32 | `PostScriptNestingTooDeep{limit}` |
| Type-0 input dimensions | `MAX_SAMPLED_INPUTS` = 32 (past `MAX_MULTILINEAR_AXES` = 8 active axes the blend is simplex, linear in m) | `TooManyInputs{got,limit}` |
| Type-3 recursion (also catches `/Functions` cycles) | `MAX_FUNCTION_DEPTH` = 8 | `NestingTooDeep{limit}` |
| PRC decoded elements per file structure per reading pass (schema entries + tokens, triangles; a `TESS_3D` triangle costs what its corner arrays hold in 8-byte units, 2–22: corners 2, normal slots 2, 2 per texture set any face of the mesh uses, graphics 2; faces reusing one index range charged per face) | `pdfcer_3d::MAX_DECODED_ELEMENTS` = 8,388,608 | `PrcError::TooManyElements{limit}` |
| PRC texture-coordinate sets per `TESS_3D` face | `tess_face::MAX_TEXTURE_SETS` = 8 *(private)* | `PrcError::Malformed` |
| PRC decoded bytes per stream (inflated sections + copied uncompressed blocks, each block charged once per file structure that copies it) | `pdfcer_3d::MAX_INFLATED_BYTES` = 512 MiB | `PrcError::TooLarge{limit}` |
| 3D render pixel/texel-centre tests per frame (each triangle's box clipped to the image or shadow map, charged before anything is scanned) | `pdfcer_3d::MAX_RENDER_PIXEL_TESTS` = 2^37 | `RenderError::TooMuchWork{limit}` |

**There is no runtime API to raise any of these.** The private ones you
cannot even observe. Do not attempt to bypass them; the only deliberate
configurability in this area is `CmykJpegPolarity` (a polarity choice under
R169, not a limit override).

### 11.6 Traps — decoding and colour

- **T-11.1 `decode_stream` on an image filter is an error by design**
  (`filters/mod.rs`) — `FilterError::ImageCodec`, not
  `UnsupportedFilter`.
- **★ T-11.2 CCITT `BlackIs1` polarity — *"the single most likely
  correctness bug"*.** `image_codec/ccitt.rs`: the mapping is the
  **direct** assignment `invert_black = BlackIs1`, not the negation.
  *"Getting this backwards renders every fax image as its own negative,
  which looks deliberate rather than broken."*
- **T-11.3 JBIG2 polarity is unconditional; there is no `/BlackIs1`
  equivalent.** `image_codec/jbig2.rs`.
- **T-11.4 For JPEG, an APP14 marker outranks `/DecodeParms`
  unconditionally**, and the fallback default is component-count dependent
  — *"a 4-component JPEG with neither defaults to `0`, i.e. no transform,
  not to `1`"* (`image_codec/dct.rs`).
- **★ T-11.5 pdfcer NEVER applies an "Adobe CMYK inversion" (rule R29).**
  `image_codec/dct.rs`: *"not on APP14 presence, not on transform-byte
  value, not on component count."* `CmykJpegPolarity::NeverInvert` is the
  default; only the explicit R169 setting changes it. If your shell
  "corrects" CMYK JPEGs by inverting them, you are reintroducing the bug
  four reference engines agree is not there. The residual ambiguity is
  **reported, never repaired**, via `CodecNotes::cmyk_polarity_unverifiable`
  (`mod.rs`).
- **T-11.6 The YCCK→CMYK step *is* performed** — because zune-jpeg has no
  YCCK arm — and is *"not a polarity guess"* (`dct.rs`). Do not
  conflate it with T-11.5.
- **T-11.7 For JPX, a present `/ColorSpace` WINS over the codestream.**
  `image_codec/jpx.rs`: *"the trap is to read 'the codestream is
  authoritative for JPX' as unconditional"* — it wins only when the
  dictionary is silent.
- **T-11.8 `/SMaskInData == 2` is recognise-and-defer.** `mod.rs`:
  `embedded_alpha` stays `None` and a note is set, because the colour
  samples are already composited over an unknown backdrop and
  un-premultiplying needs a `Matte` this crate does not have.
- **T-11.9 RunLengthDecode literal-run off-by-one.** `filters/runlength.rs`:
  writing `L <= 128` for the literal branch *"consumes the EOD marker as
  data."*
- **T-11.10 PNG Average predictor is not modulo-256.** `filters/predictor.rs`:
  `left + prior` reaches 510 and must be computed wide before the
  floor-divide. And **Paeth's tie-break order (a, then b, then c) is
  normative** — a different order is wrong on only *some* inputs.
- **T-11.11 LZW: `BitOrder::Msb` is mandatory** (GIF's LSB packing is a
  different codec) and `/EarlyChange` changes the code-width switch points
  (`filters/lzw.rs`).
- **T-11.12 Function `/C0`/`/C1` default to the SCALARS `[0.0]`/`[1.0]`,
  not "n zeros".** `function.rs`: *"A type 2 with neither entry
  present is therefore a 1-output function, and a 4-output tint transform
  must carry explicit four-element arrays."*
- **T-11.13 `PdfFunction::range()` returning `None` means NO clipping and
  must not be defaulted.** `function.rs` quoting Table 38: *"If this
  entry is absent, no clipping shall be done."*
- **T-11.14 NaN inputs are refused, never clamped** (`FunctionError::NonFiniteInput`)
  — *"a NaN tint clamped to /Domain would silently become the domain's lower
  bound — a fabricated value wearing the shape of a real one."*
- **T-11.15 There is no `/FunctionType` 1.** `function.rs`:
  `UnknownFunctionType` reports `1` exactly as it reports `7`.
- **T-11.16 `/Order 3` may be silently downgraded to linear.** pdfcer always
  evaluates multilinearly and exposes whether a downgrade happened via
  `cubic_downgraded()` (`function.rs`) — surface it if you show
  gradients.

### 11.7 Stability

`filters/` is effectively **frozen** since the initial import.
`function.rs` landed as **one unit** (`9e70247`) and has not been iterated —
young but untouched. `color/` is **recent**: the calibrated CMYK table is a
rewrite (`edf7c02`), not legacy. `image_codec/` is the **most active** of
the four (`fbcb946`, `6d63d81`, `f51675d`).

**UNVERIFIED — decision record `034` (write-side CMYK/YCCK polarity) does
not exist as a file at HEAD**, only as an `ARCHITECTURE.md` log entry
claiming it. Irrelevant to the read side (which is fully covered by
decision 006 / R29 / R30), but do not go looking for the document.

---

## 12. Navigation, annotations, metadata

**Module set:** `outline`, `attachments`, `layers`, `annot`,
`pageops::references` (read half).

### 12.1 Outline (bookmarks)

```rust
use pdfcer_annot::outline::{read_outline, parse_outline, Destination, DestView};

let outline = read_outline(&doc);          // outline.rs — generic over ObjectGraph
for item in outline.flatten() {             // outline.rs — document order, flat
    let label = &item.title;                // already text-decoded
    let (bold, italic) = (item.is_bold(), item.is_italic());   //,
    match &item.destination {
        Some(Destination::Page { page_index, view }) => {
            // page_index is ALREADY 0-based into pages_in(&doc) — resolution done for you
            match view {
                DestView::Xyz { left, top, zoom } => { /* target page USER space */ }
                DestView::Fit | DestView::FitB => { /* whole page */ }
                _ => {}
            }
        }
        // ★ The disclosure variants — render as "cannot navigate", never drop:
        Some(Destination::UnmappedPage { .. }) => {}
        Some(Destination::Named(_))            => {}
        Some(Destination::Remote { .. })       => {}
        Some(Destination::NonNavigation)       => {}
        None => {}
    }
}
```

`Outline` — `outline.rs`: `{items: Vec<OutlineItem>, diagnostics}`,
`#[non_exhaustive]`. It is a **real tree** (`OutlineItem` has
children); `flatten()` gives you the document-order flat list a rail wants.
`visible_item_count()` implements Table 152's root `/Count`.
`parse_outline` is `read_outline(g).items` with diagnostics
discarded — prefer `read_outline`.

`Destination`, `#[non_exhaustive]`, 6 variants.
`DestView`, `#[non_exhaustive]`: `Xyz | Fit | FitH | FitV | FitR |
FitB | FitBH | FitBV | Unknown | Absent`, with `rect()` and
`zoom_is_retain()`.
`RemoteTarget`, `page_index()`.
`OutlineDiagnostics`, ~25 counters.
`MAX_OUTLINE_DEPTH` = 32.

**Coordinates:** `outline.rs` — *"Coordinates are in the target
page's **user space**, unmodified. pdfcer does not apply `/CropBox`,
`/Rotate` or any viewer-side clamping here."* Your scroll-to code applies
those.

### 12.2 Attachments (read half)

```rust
use pdfcer_attach::{list_attachments, list_attachments_with_notes,
                              attachment_bytes, extract_attachment};

let view = doc.view();                                  // required for extraction
let (found, notes) = list_attachments_with_notes(&doc);  // attachments.rs
for att in &found {
    let display = &att.name;
    let file    = att.safe_name();                       // attachments.rs — sanitized
    match &att.kind { /* DocumentLevel{..} | PageAnnotation{..} */ }  //
    if notes.may_be_encrypted { warn_user(); }           // ★ see T-12.4
    let data = attachment_bytes(&view, att);             // -> Option<Vec<u8>>
    // or extract_attachment(&view, att) -> Result<ExtractedAttachment, _> 
}
```

`Attachment`, `#[non_exhaustive]`: `name`, `name_bytes`, `kind`,
`declared_size`, `mime`, `stream_id`, `filespec_id`.
`ExtractedAttachment`: `{data, declared_size, size_check}`.
`DeclaredSizeCheck`. `AttachmentNotes`.
`AttachmentError`. `NameHazard`, `SafeName`,
`sanitize_attachment_name`.
Caps: `MAX_ATTACHMENTS`, `MAX_SAFE_NAME_CHARS`,
`FALLBACK_SAFE_NAME`.

**★ Extracted bytes are UNTRUSTED** (`attachments.rs`). Never
auto-open, never execute. The declared `mime` and the name extension are
producer claims — `attachments.rs` says the caller *"must not treat
it as a safety signal"*. The checksum is **reported, never verified**.

#### 3D models (read-only)

```rust
use pdfcer_threed::{list_3d_with_notes, extract_3d, sniff_3d_format,
                          ThreeDSource, ThreeDFormat};

let (found, notes) = list_3d_with_notes(&doc);   // page order, then /Annots order
for art in &found {
    let _ = (art.page_index, art.annot_id, art.view_count, art.has_poster);
    match &art.source {
        ThreeDSource::Stream { shared } => {}       // /3D annot; shared = via /3DRef
        ThreeDSource::RichMediaAsset { name, filespec_id } => {} // name UNTRUSTED
        _ => {}
    }
    let got = extract_3d(&doc.view(), art)?;     // Result<Extracted3D, ThreeDError>
    if got.contradicts(art.declared.as_ref()) { disclose(); }  // declared != magic
}
```

Carriers: `/Subtype /3D` annotations (ISO 32000-1 §13.6, `/3DD` a 3D stream
or a `/3DRef`) and `/3D` instances in RichMedia annotations (ISO 32000-2
§13.7; each asset stream once per annotation). `ThreeDArtwork`,
`#[non_exhaustive]`: `page_index`, `annot_id`, `source`, `stream_id`,
`declared: Option<ThreeDFormat>` (stream `/Subtype`, else asset MIME, else
file extension), `view_count` (`/VA` length; 0 for RichMedia), `has_poster`
(`/AP /N`), `activation: ThreeDActivation` (when a reader turns the model on: `/3DA /A`, ISO 32000-1 Table 299, or RichMedia `/RichMediaSettings /Activation /Condition`, ISO 32000-2 Table 335; `Click` (`XA`, the default and the reading of an unknown name), `PageOpen` (`PO`), `PageVisible` (`PV`); `name()` / `from_name(&[u8])`). A viewer should show the poster until then: `Click` means poster until the operator clicks. `ThreeDFormat`: `U3d | Prc | Step | Other(Vec<u8>)`, with
`extension()` and `label()`. `Extracted3D { data, sniffed }` — `data` is
the filter-decoded model, untrusted and uninterpreted. `ThreeDNotes`:
`truncated`, `page_tree_unwalkable`, `annotations_without_stream`.
`ThreeDError`: `NoStream`, `StreamUnresolvable`, `SpanUnservable`, `Decode`.
Caps: `MAX_3D_ARTWORKS`, `MAX_RICH_MEDIA_ENTRIES`. `pdfcer-core` decodes no
model. CLI: `3d-list`, `3d-extract --index N -o FILE`.

**Every saved view.** `threed::saved_3d_views(&graph, &art) -> SavedViews`
(`#[non_exhaustive]`, `Default`): `views: Vec<ThreeDSavedView>`, every `/VA`
dictionary in file order read as `default_3d_view` reads one (non-dictionary
entries skipped, at most 4,096), and `default: Option<usize>`, the index the
file names — `/3DV` (unless `/D`), else `/DV`; `None` when neither names a
`/VA` entry (a reader opens on the first) or names an inline dictionary.
Empty for a RichMedia asset. Edit one entry and pass the list to
`set_3d_views` to keep the rest. CLI: `3d-list` prints a `view index=I
name="…" default=yes|no` line per view.

**The opening view.** `threed::default_3d_view(&graph, &art) ->
Option<ThreeDSavedView>` — the view a reader opens on: the annotation's
`/3DV` (view dict, `/VA` index, `/IN`-or-`/XN` name, `/F` `/L` `/D`), else
the stream's `/DV`, else `/VA[0]` (§13.6.2 Table 298, Table 300). `None`
when nothing names one (the artwork's own camera applies), for a RichMedia
asset, or when `/3DV` is malformed. `ThreeDSavedView`, `#[non_exhaustive]`:
`name` (`/XN`), `camera_to_world: Option<[f64; 12]>` (`/C2W` when `/MS
/M`; columns 0-2, 3-5, 6-8 are the camera's x, y, z axes in world space,
9-11 its position; it looks along +z, and **its y column is the image's up**
— measured against an operator-confirmed CAD export, §13.6.5 does not say),
`orbit_distance` (`/CO`), `orthographic` (`/P /Subtype /O`),
`ortho_scale` (`/P /OS`, default 1), `ortho_binding: OrthoBinding`
(`/P /OB`: `Absolute` default, `Width`, `Height`, `Min`, `Max`;
`#[non_exhaustive]`), `view_box: Option<[f64; 2]>` (width and height of the
annotation's `/3DB`, else `/Rect`, in user space units; Table 305 scales
onto a target system centred on it). The standard gives `OS` no unit;
pdfcer reads a binding as the bound side spanning `1/OS` camera units, and
`Absolute` as one camera unit per `OS` user space units — an
interpretation, disclosed. `ThreeDSavedView` implements `Default` (no
matrix, perspective, `OS` 1, `Absolute`). `field_of_view: Option<f64>` is
`/P /FOV` in degrees for a perspective view (Table 305: horizontal under the
default `/PS /W`), `None` when absent. `lighting: Option<ThreeDLighting>` is `/LS /Subtype` (Table 309: `Artwork`, `None`, `White`, `Day`, `Night`, `Hard`, `Primary`, `Blue`, `Red`, `Cube`, `Cad`, `Headlamp`; `#[non_exhaustive]`; `as_name()` / `from_name`), `None` when absent or unlisted. `render_mode: Option<ThreeDRenderMode>` is `/RM` (§13.6.4.4 Table 307), `None` when absent, not a dictionary, or naming a `/Subtype` Table 308 does not list (the whole dictionary is then ignored, as the table requires); `ThreeDRenderMode { kind: ThreeDRenderModeKind, aux_colour: [f64; 3], face_colour: Option<[f64; 3]> (None = /BG), opacity, crease_angle }` (`#[non_exhaustive]`, `Copy`, `PartialEq`; `new(kind)` gives Table 307's defaults: black, `/BG`, 0.5, 45). Only `[/DeviceRGB r g b]` with components in 0–1 is read as a colour; a malformed `/AC`, `/FC`, `/O` or `/CV` reads as its default. `ThreeDRenderModeKind` (15 variants, `#[non_exhaustive]`, `as_name() -> &'static [u8]`, `from_name(&[u8])`). Behind feature `3d`, `pdfcer_3d::RenderMode::from(mode)`. A node's `/RM` (PDF 2.0) is not read. `measurements: Vec<ThreeDMeasurement>` is
`/MA` (ISO 32000-2 Table 315, §13.6.7.3), in file order, at most
`MAX_3D_MEASUREMENTS` (4096); an entry that is not a dictionary or names no
listed subtype is skipped. `ThreeDMeasurement` (`#[non_exhaustive]`, every
field `pub`; `new(kind)`): `kind: ThreeDMeasureKind` (`Linear` `/LD3`,
`Perpendicular` `/PD3`, `Angular` `/AD3`, `Radial` `/RD3`, `Comment` `/3DC`;
`#[non_exhaustive]`), and each Table 327-331 key as an `Option`, `None` when
absent or malformed: `name` (`/TRL`), `plane` (`/AP`), `a1`-`a4` (`/A1`-`/A4`),
`node1`/`node2` (`/N1`/`/N2`), `d1`/`d2`, `text_anchor` (`/TP`), `text_x`
(`/TX`), `text_up` (`/TY`), `text_size` (`/TS`, default 12), `color` (`/C`,
DeviceRGB, default white), `value` (`/V`), `units` (`/U`), `places: Option<u32>`
(`/P`, default 3), `user_text` (`/UT`), `degrees` (`/DR`), `extension` (`/EL`),
`show_circle` (`/SC`), `radius` (`/R`), `text_box: Option<[u32; 2]>` (`/TB`);
`has_comment: bool` is whether `/S` links a Projection annotation (read only).
Points are world space. **`/V` is the stored value; pdfcer never re-measures.**
`value_text()` formats it as pdfcer shows it (`/V` to `/P` places, then
` /U`, then `/UT`; a `Radial` value is preceded by `R`, or `⌀` when `/R` is
false; an `Angular` value with no `/U` is followed by `°`, or ` rad` when `/DR`
is false; a `Comment` returns `/UT`; the spec leaves the rest of the formatting
to the reader). Builders, each `#[must_use]` and returning a measurement that
passes `set_3d_views`, or `None` when a number is not finite or what follows
holds; the value is computed from the points and never re-measured:

- `linear(a1, a2, plane, units)`: value = distance, text at the midpoint, up =
  `plane × (a2 - a1)` normalised. `None`: the points coincide or the line is
  along `plane`.
- `perpendicular(a1, a2, normal, plane, units)`: value = `|(a2 - a1) · normal|`
  with `normal` made unit. `/AP` is the plane holding `normal` nearest `plane`,
  since the drawn line must lie in it to be as long as the value, so `plane` is
  a preference (the direction facing the camera); `/D1 = /AP × normal`. `None`:
  no separation along `normal`, `plane` parallel to `normal`, or either zero.
- `angular(vertex, a1, a2, plane)`: value in degrees at `vertex` (0–180), `/D1`
  and `/D2` the unit directions to `a1` and `a2`. The arc lies in the plane of
  the three points; `plane` only chooses which way `/AP` faces, as a facing
  direction must not tilt a true angle. Text inside the angle at the nearer
  anchor's distance. No `/U`, so `value_text` says `°`. `None`: an anchor on the
  vertex, the lines parallel or opposed, or `plane` zero.
- `radial(p1, p2, p3, units)`: the circle through three points on the feature.
  `/A1` is the centre, `/A2` is `p2`, `/A3` and `/A4` are `p1` and `p3`, value =
  radius, `/AP` the circle's plane. `None`: the points are collinear or coincide.
- `comment(at, text)`: `/UT` at `at`, nothing measured. `None`: empty text.

Each leaves the markup colour unset, which a reader takes as white (the `/C`
default), so set `color` for a light background. 3D units (`/3DU`, Table 325) are not
read. The write side of these fields is
`session.annotations_mut().three_d().set_3d_views` (`02-editing-and-saving.md`).

**Named views and the up axis** (`pdfcer-3d`, no feature gate).
`NamedView` — `Iso`, `Front`, `Back`, `Left`, `Right`, `Top`, `Bottom`
(`ALL`, menu order) — and `UpAxis` — `X`, `Y`, `Z` (`ALL`; default `Z`).
`view.direction(up) -> ([f64; 3], [f64; 3])` is the look direction and the
image's up, defined for a Z-up model (Front looks along +Y) and cyclically
rotated onto `up`, so handedness is kept; `up.vector()` is the unit axis.
`as_str()` is the lower-case CLI spelling (`front`, `z`), `label()` the
reader-facing name (`Front`), `Display` prints `as_str`, and `FromStr`
accepts those names case-insensitively, else `UnknownName` (opaque; its
message names the kind and the rejected text).
The type is `UpAxis`, not `Axis`, to leave `Axis` free for geometry.

**The view as a camera.** `view.aim(aspect) -> Option<SavedViewAim>` for an
image of `aspect` (width / height); `None` without `camera_to_world`.
`SavedViewAim`, `#[non_exhaustive]`: `name`, `direction` (the z column),
`up` (the y column), `orthographic`, `fit: ViewFit` — `FittedToModel`
(perspective, or no usable scale) or `Framed { position, height }` (an
orthographic view fixing its centre axis through `position` and showing
`height` model units vertically, by the reading above). `aim.source()` is
the sentence `3d-render` prints, naming the view and disclosing the reading.
Behind feature `3d`: `aim.camera(&pdfcer_3d::Bounds, aspect) ->
Result<pdfcer_3d::Camera, RenderError>` fits the bounds along the aim and
then applies `aim.frame(&mut camera)`, which moves any fitted camera onto a
`Framed` view's axis and height (no-op for `FittedToModel`). `target - eye`
is parallel to `direction`; `up` is `up`. To ignore the view's own framing
(e.g. the operator picked a target), set `aim.fit = ViewFit::FittedToModel`
— `source()` then says "zoomed to fit the model". Also behind `3d`:
`view.saved_aim() -> Option<pdfcer_3d_nav::SavedAim>` (direction, up,
the `/C2W` translation as `position`, `orthographic`, `framed`) and
`view.view_frame(aspect) -> Option<pdfcer_3d_nav::ViewFrame>` (`None`
unless the fit is `Framed`), the input `Orbit::saved` and `Walk` take. CLI: `3d-render` with no
camera option uses exactly this (fitting the meshes rather than the box, via
`Camera::fit_meshes`, then `frame`) and prints `note: camera:` with
`source()`.

#### Decoding and drawing a PRC model (`pdfcer-3d`, feature `3d`)

A separate crate, no GUI or network dependency, wasm-clean. Feed it
`Extracted3D::data` when `sniffed` is PRC.

```rust
use pdfcer_3d::{PrcFile, Tessellation, Camera, RenderOptions, render_coloured};

let prc = PrcFile::parse(&got.data)?;                 // Result<_, PrcError>
let tess = prc.file_structures[0].tessellations()?;   // Vec<Tessellation>, per file structure
let placements = prc.placements()?;                   // Vec<Placement { file_structure, tessellation, matrix, colour }>
// meshes = each placement's Tessellation::Mesh (or rebuilt Compressed { mesh: Some(..) })
//          .transformed(&placement.matrix)
// colours[i]: placement.colour as straight RGBA bytes, None = RenderOptions::colour
let camera = Camera::fit_coloured(&meshes, &colours, view_dir, up, /*perspective*/ true, w as f64 / h as f64)?;
let image = render_coloured(&meshes, &colours, &camera, &RenderOptions { width: w, height: h, ..Default::default() })?;
// image.rgba: w*h*4 straight RGBA, row-major from the top
```

- `render_coloured` is a CPU z-buffer: flat, double-sided shading lit from
  the eye. Opaque meshes first; translucent ones blend over them (hidden by
  nearer opaque surfaces, not by each other); alpha 0 is not drawn.
  `render(meshes, camera, options)` draws everything in the one
  `RenderOptions::colour`.
- **Picking** (`G245`): `camera.ray_through(x, y, width, height) ->
  Result<Ray, RenderError>` inverts the renderer's projection for image
  position (`x`, `y`) of a `width` × `height` render (pixel `(i, j)`'s centre
  is `(i + 0.5, j + 0.5)`, y down); `pick(&meshes, &ray) -> Option<Hit>` is
  the nearest triangle, both faces counted as the renderer draws both.
  `Ray { origin, direction (unit), min_distance }` — the near plane under
  perspective, `-inf` under orthographic (which draws behind the eye).
  Under a fisheye (`G268`) the ray inverts the lens exactly: origin the
  eye, `min_distance` the near distance along the drawing face's axis, and
  a pixel outside the lens's picture circle is
  `Err(RenderError::OutsideLens)` (the CLI prints `pick x= y= refused:
  the pixel lies outside the fisheye lens's picture circle`).
  `Hit { mesh, triangle, point, normal, distance }`: `mesh` indexes the
  slice passed (e.g. `AssembledModel::meshes`), `normal` is the unit face
  normal from the winding, not turned towards the viewer. Pass the camera
  the image was drawn with and the hit is the surface shown at that pixel.
  CLI: `3d-render … --360` levels the camera and prints `note: photo sphere: the
  camera was levelled with <axis> up (<how>), keeping its eye and heading, so the
  horizon is flat`.
  CLI: `3d-render … --project X,Y,Z` (repeatable) prints `project point=x,y,z
  x= y=`, or `not drawn`, from `Camera::pixel_of`.
  CLI: `3d-render … --pick X,Y` (repeatable) prints `pick x= y= mesh=
  triangle= point= normal= distance=` or `pick x= y= miss`.
- **Illuminance at a surface point** (`G288`, `render` feature):
  `LightMeter::new(&model, &prepared, &camera, &options, &settings) ->
  Result<LightMeter, IlluminanceError>` prepares the lights the picture is
  drawn with (the model's own, the light at the camera, an aimed sun, the
  scheme's, and the bounce `options.indirect` asks for); build it once and
  call `read(&IlluminanceQuery) -> Result<Illuminance, IlluminanceError>`
  per point. `IlluminanceQuery::new(mesh, point, normal)` or
  `from_pick(&hit, &ray)` (the side the ray came from);
  `.over_disc(radius, samples)` averages over a disc of `radius` model
  units on the surface (sunflower samples; a sample is kept when it lands
  on mesh `mesh` within 60 degrees of the query's normal).
  `Illuminance { unit, total, direct, bounced, ambient, emitted, lights:
  Vec<LightShare { name, model_light: Option<usize>, direct }>,
  on_surface, off_edge }`: `total = direct + bounced + ambient +
  emitted`, `direct`
  is the sum of `lights`, shadows by the model's geometry counted;
  `on_surface` / `off_edge` count the disc's samples that landed and that
  fell off the picked mesh (`1` / `0` for a point). Numbers are scalar:
  Rec. 709 luminance of the RGB light.
  `meter.unit()` is `IlluminanceUnit::Lux` only when `meter.reasons()` is
  empty; otherwise `Relative` (the picture's shading units, 1.0 lights a
  white surface to full white) and `reasons(): &[RelativeReason]` says why:
  `Asked`, `PictureLights` (not lit by lights of the model), `Headlight`,
  `Sun`, `UnitlessLights(n)`, `NoUnits`, `Sky` (bounce sky is the
  background colour), `GlowingParts(n)`. `meter.notes(): &[IlluminanceNote]` states what was
  assumed or left out (`PictureScaleUnused`, `AmbientFillLeftOut`,
  `UnitAssumed`, `UnitGiven`, `TintApplied`, `DirectOnly`,
  `BounceEstimated`, `BounceStrength(s)`, `GlowLeftOut(n)`,
  `GlowNotBounced`, `GlowLuminance(n)`); both implement `Display`.
  **Glowing surfaces (`G291`).** A mesh whose
  `MaterialFinish::emissive` is not black lights what it faces:
  `MeterSettings::glow: GlowLight::{Counted (default), LeftOut}`.
  Counted, the light arriving straight from glowing meshes (shadowed
  by the model, gathered with `gather_rays` rays per sample) is
  `Illuminance::emitted`, in the emissive colour's own units: a point
  that sees nothing but emissive white reads 1. With bounce on, what
  other surfaces reflect of it lands in `bounced`; with bounce off the
  note `GlowNotBounced` says none is reflected. A glow whose finish
  states `emissive_nits` L (finite, > 0) adds lux (`G308`): it counts
  as a Lambertian emitter of luminance L × the emissive colour per
  channel, so a point seeing nothing but it reads π·L·Y(colour)
  (`Neutral` takes the colour's luminance Y, `Coloured` weighs each
  channel; same total), and the note `GlowLuminance(n)` says how many
  glows were counted that way. A glow stating no luminance has no
  physical strength, so a model with `n` such counted glows reads
  `Relative` with `RelativeReason::GlowingParts(n)`; stated glows are
  not in `n`. `LeftOut` restores lamps-only
  figures (lux where the lamps allow) and carries the note
  `GlowLeftOut(n)`. A model with no glowing mesh gets neither reason
  nor note. A reading of 0 lux with no reason is a true zero: nothing
  in force lights the point. Pictures are unchanged: a glow never
  lights another surface in `render`.
  In lux each light counts at `ModelLight::photometric`, point and spot
  lights fade as `1 / d²` with `d` in metres, and `RenderOptions::light_gain`
  and `lamp_cut` are not applied.
  `MeterSettings { basis: MeterBasis::{Auto, Relative}, tint:
  LightTint::{Neutral, Coloured}, mm_per_unit: Option<f64> (overrides
  `AssembledModel::units`), gather_rays (128, at most 4096), glow }` is
  `#[non_exhaustive]`: start from `MeterSettings::default()` and assign.
  Refusals: `IlluminanceError::{BadQuery("normal" | "point" | "radius"),
  OffSurface, TooManySamples { asked, limit: MAX_ILLUMINANCE_SAMPLES
  (4096) }, TooMuchWork { rays, limit: MAX_ILLUMINANCE_RAYS (4,000,000) },
  Render(RenderError)}`. A reading is CPU-only and uses
  `options.threads`.
  `ModelLight::photometric: Option<Photometric>` (`Photometric::{Candela(f64),
  Lux(f64)}`, `value()`) is the strength the source file states, beside the
  scaled `intensity` the picture draws with: the glTF importer sets it on
  every light (point and spot candela, directional lux, the ambient fill
  it adds `Lux(0.0)`) in every `GltfLights` mode; `write_prc` stores it as
  a `pdfcer:photometric` attribute on the light (no bytes are written for
  `None`) and `assemble` reads it back. A light from any other PRC file
  has `None`.
  CLI: `3d-render ... --illuminance X,Y` (repeatable; with
  `--illuminance-radius`, `-samples`, `-rays`, `-basis`, `-tint`,
  `-unit-mm`, `-glow counted|left-out`) prints `illuminance x= y= mesh=
  point= radius= samples_on= samples_off= unit=lux|relative total=
  direct= bounced= ambient= emitted=`, one
  `illuminance-light x= y= name= direct=` per light, `illuminance x= y=
  miss` or `refused: <why>`, then `note: illuminance: ...` lines for the
  reasons and notes.
- **Light map: illuminance over a whole model** (`G309`, `render` feature):
  `meter.map(spacing: Option<f64>, side: MapSide, &mut progress) ->
  Result<IlluminanceMap, IlluminanceError>` measures every drawable
  triangle with the same lights, settings, unit and reasons as `read`
  (each figure is `Illuminance::total`: direct + bounced + ambient +
  emitted). Each triangle's edges are cut into `d` equal parts so none is
  longer than `spacing` model units (`None` or not > 0: corners only;
  `d` at most 1024), lit along the stored normals blended across it, else
  the face normal. `MapSide::{FacingCamera (default), AlongNormals}`:
  the side the meter's camera sees (as `read`/the picture take it; right
  for an open sheet wound either way, for that view) or the side the
  normals face (right for a closed solid, from any view). A point shared
  by triangles lit along the same normal is measured once; meshes drawn
  fully transparent are `None`. `progress(MapProgress { done, total })`
  is called before the first point and after every 4096; returning
  `false` gives `IlluminanceError::Cancelled`. Caps: `MAX_MAP_POINTS`
  (4,000,000) → `TooManySamples`, `MAX_MAP_RAYS` (2e9) → `TooMuchWork`.
  `IlluminanceMap { unit, reasons, notes, meshes: Vec<Vec<Option<MapPatch>>> }`
  (by mesh, then triangle), `patch(mesh, t)`, `range() -> Option<(lo, hi)>`,
  `triangles()` (every small triangle as `([[f64;3];3], [f64;3])`), and
  `vertex_buffer() -> Vec<f32>`: a triangle list, `MAP_VERTEX_FLOATS` (4)
  floats per vertex, x y z in model coordinates then the figure.
  `MapPatch { corners, divisions, figures }`: lattice point `(i, j)`,
  `i + j <= d`, at `c0 + (i/d)(c1 - c0) + (j/d)(c2 - c0)`, its figure
  `figures[patch.index(i, j)]` (row by row, row `j` holding `d + 1 - j`).
  **On the GPU:** `meter.gpu_map(spacing, side) ->
  Result<Option<GpuLightMap>, IlluminanceError>` lays out the same lattice
  (same caps and errors, less `Cancelled`) and packs the scene, every lamp
  then the bouncing lamps, each mesh's glow, the points, their normals,
  the gather directions and the meter's bounce atlas (`bounce:
  Option<FrameBounce>`, origin made local) as `FloatTexture`s plus the
  `ByteTexture` of pictures, positions less `origin`. The host draws
  `GLSL_ES_300_LIGHT_METER_MAP_FRAGMENT` over
  `GLSL_ES_300_BOUNCE_BUILD_VERTEX` once into an RGBA32F target of
  `target_width` (2,048) × `target_height`, one fragment per point (point
  `i` at texel `i`), optionally in scissored row bands; reads it back and
  calls `finish(self, &read) -> Result<IlluminanceMap, IlluminanceError>`
  (`BadQuery("read")` when short), which adds red + green + blue (direct,
  bounced, emitted luminance) and the ambient. The rustdoc on
  `GpuLightMap` lists every sampler and uniform. `None` past a 4,096
  texture side: map on the CPU. Rays leave a surface `eps` (1e-5 × `far`)
  off it against the CPU's 1e-9. Measured (WebGL 2, headless Edge) against
  `map`, over every point: lit test room (2,700 points), direct only max
  |d| 1.2e-7, with bounce max 7.3e-4, glowing wall max 1.5e-7, none off by
  more than 5%. Bancroft white-ceiling file without textures (430,592
  triangles, 733,044 points, 84 lamps, 1,494 glowing meshes) on an Intel
  Arc Pro B50 (D3D11): direct only mean bias +3.6e-5 of the CPU mean,
  relative L1 7.9e-5, 0.89% of points off by more than 5% (shadow edges),
  1.4 s against 23.7 s on 20 CPU threads; with glow mean bias -0.15%,
  relative L1 2.3%, 6.1% of points off by more than 5%, 11.9 s against
  130 s; with bounce (8 gather rays) mean bias +0.21%, relative L1 1.9%,
  10% of points off by more than 5%, 15.0 s against 139 s. The glow and
  bounce misses are hemisphere rays leaving vertices of curved meshes at
  grazing angles, where f32 and f64 disagree on which neighbouring face is
  hit; matching the CPU's offset to the GPU's leaves 4.6%. At the default
  128 gather rays the CPU refuses that file's bounce map (`TooMuchWork`,
  8e9 rays); the GPU path has the same cap. `map` stays the oracle and the
  path for exports and the CLI.
  **Meter bounce built on the GPU:** `LightMeter::gpu_new(&model,
  &prepared, &camera, &options, &settings) -> Result<GpuLightMeter,
  IlluminanceError>` makes the meter as `new` does (same errors) but
  leaves its bounce unbuilt: `GpuLightMeter::build: Option<GpuBounceBuild>`
  is the meter's volume (bouncing lamps and glowing meshes) packed as
  `PreparedModel::gpu_bounce_build` packs a frame's, with
  `glow`/`glow_count` filled (bind `u_glow`, `u_glow_count`). Run its
  passes, read the last atlas back (RGBA32F, `atlas_width` ×
  `atlas_height`) and call `finish(self, &atlas) -> Result<LightMeter,
  IlluminanceError>` (`BadQuery("atlas")` when the size is wrong); every
  read and map then uses that bounce. `build` is `None` when the meter has
  no bounce, or past a 4,096 texture side, where `gpu_new` built it on the
  CPU and `finish` ignores its argument. Measured (Intel Arc Pro B50,
  D3D11): glowing test room, every map point within 6e-10 of the CPU-built
  meter; Bancroft real file (430,592 triangles, 3,192 probes, 84 lamps,
  1,494 glowing meshes) setup 0.70 s packing + 0.83 s passes against
  9.9 s on 20 CPU threads, 400 sampled reads mean |d| 1.4e-4 of the CPU
  mean, max 0.4%, none off by more than 5%.
  **Meter readings gathered on the GPU:** `meter.gpu_scene() ->
  Option<GpuLightMap>` packs the scene, lights, glow and bounce once with
  no lattice (`point_count` 0; `None` past a 4,096 texture side: read on
  the CPU). Per reading, `meter.gpu_read(&query) -> Result<GpuLightRead,
  IlluminanceError>` (same checks and errors as `read`) measures the
  direct light per lamp on the CPU and packs the disc's samples as
  `points`/`normals` (`point_count`, `target_width` 2,048 ×
  `target_height`; `needs_pass` false when the meter has no bounce and no
  glow). Draw the map pass against the scene's textures with these
  points and `u_lamp_count` 0, read back, and `finish(self, &read) ->
  Result<Illuminance, IlluminanceError>` (`BadQuery("read")` when short)
  takes bounced and emitted as the mean of each sample's green and blue;
  `direct`, `lights`, `ambient`, `on_surface` and `off_edge` are the CPU's
  exactly. Many readings can share one draw (concatenate their points).
  The map fragment takes `u_direction_first`/`u_direction_stop`
  (exclusive; 0 = every direction) so a host under a GPU watchdog splits
  each point's gather into runs and adds the read-backs; a single
  256-direction gather on the Bancroft file outlives the Windows watchdog
  in one draw and reads back zeros. Measured (Intel Arc Pro B50, D3D11,
  16-direction runs): glowing test room, max |d| 6e-7; Bancroft real file,
  2,002 point readings in one batch 6.8 s against 74.7 s on 20 CPU
  threads, bounced + emitted mean bias +4e-5 of the CPU mean, relative L1
  1.8%, 7.1% of readings off by more than 5% in that part — the map's
  grazing-ray band. `read` stays the oracle and the path for exports and
  the CLI.
  **Bands.** `LuxBands::new(Vec<LuxBand { from, colour: [u8;3] }>,
  BandBlend::{Stepped (default), Graded})` (1 to `MAX_LUX_BANDS` = 16,
  bounds finite and strictly rising, else `LuxBandsError::{Empty,
  TooMany, NotAscending(i)}`); `colour(f)` (below the first bound or NaN:
  the first colour; `Graded` mixes sRGB bytes linearly to the next
  bound); `uniforms() -> BandUniforms { from, colour (0–1), count,
  graded }`. **CPU:** `render_light_map(&map, &bands, &camera, &options)
  -> Result<Image, RenderError>` draws unlit, opaque, depth-tested, the
  figure interpolated perspective-correct; only the options' size and
  background are used. **GPU:** `GLSL_ES_300_LIGHT_MAP_VERTEX` /
  `_FRAGMENT`: upload `vertex_buffer()` with stride 16 bytes,
  `a_position` (location 0) at offset 0, `a_figure` (location 1) at 12;
  set `u_band_from[16]`, `u_band_colour[16]`, `u_band_count`, `u_graded`
  from `uniforms()` plus `u_view` and `u_projection` as the picture shaders
  take them; draw as a triangle list, depth-tested and depth-writing. The
  shell does no lighting. **Recommended levels.** `CANADA_OHS:
  &[LuxLevel { schedule: LuxSchedule::{Office, Industrial, General,
  ScreenWork}, item, area, lux, limit: LevelLimit::{MinimumAverage,
  Maximum} }]` (61 rows) is the Canada Occupational Health and Safety
  Regulations, SOR/86-304 Part VI, Schedules I to IV, reproduced under
  SI/97-5; `CANADA_OHS_SOURCE: LevelSource { title, citation,
  current_to, url, reproduced, scope }` is the citation to show with it.
  `LuxBands::canada_ohs_steps(blend)` is a 14-band table at its distinct
  levels (0, 10 … 1000 lx). `LuxBands::for_map(&map, blend)` is the
  default table for any map: `canada_ohs_steps` in lux; for a relative
  map the same colours spread evenly from `map.range()`'s low to high
  (0 to 1 for an empty map), where the regulation's levels do not apply.
  `bands.spread(lo, hi)` keeps a table's colours and blend with band `i`
  of `n` from `lo + (hi - lo) * i / n`; an empty, reversed or non-finite
  range is widened so the table stays valid. EN 12464-1, the IES Lighting Handbook and
  the CIBSE/SLL Code are paywalled and not reproduced; pass their levels
  as your own `LuxBands`. The legend (bands, unit, range, source,
  reasons) goes off the canvas; the map never marks the picture.
  CLI: `3d-render … --light-map [--light-map-bands FROM:RRGGBB,…]
  [--light-map-blend stepped|graded] [--light-map-spacing UNITS]
  [--light-map-side seen|normals]` (default spacing: the model's
  diagonal / 64; 0 = corners only) draws the map and prints one
  `light-map-band from= unit=lux|relative colour=rrggbb` per band, then
  `note: light-map:` lines for the range, the source (default bands), the
  relative reasons and the notes. Conflicts with `--exposure-lux`.
- **Fixed exposure** (`G302`, `render` feature): `Exposure::{Metered
  (default), Fixed { white_lux: f64 }}` (`#[non_exhaustive]`, `Copy`).
  `exposure.lighting(&model, &options, &settings: &MeterSettings) ->
  Result<ExposedLighting, ExposureError>` gives `ExposedLighting { lights:
  Vec<ModelLight>, options: RenderOptions, white_lux: Option<f64>, notes:
  Vec<IlluminanceNote> }`. `Metered` returns `model.lights` and `options`
  unchanged: the picture is byte-identical to `PreparedModel::render`.
  `Fixed` lights the picture as `LightMeter` would read it in lux (each
  light at `ModelLight::photometric`, point/spot fading `1/d²` in metres,
  the fill `Lux(0.0)` lighting nothing, `settings.tint` and
  `settings.mm_per_unit` applied, glow always left out), divided by
  `white_lux`, with `options.light_gain` set to 1: a white surface
  receiving `white_lux` lux draws full white, others in proportion,
  each channel clipped at full white. No per-model metering, no added
  ambient. The import scale (`GltfLights::{Stored, Normalise, Exposure}`)
  and `GltfAmbient` do not change a `Fixed` picture. Draw it with
  `exposed.render(&prepared, &model, &camera)`; for the GPU path pass
  `exposed.lights` and `exposed.options` to every frame-data call
  (`exposed.frame_lights(&camera)` = `FrameLights::for_model`,
  `exposed.frame_bounce(&prepared, &model, &camera)` =
  `PreparedModel::frame_bounce`,
  `exposed.gpu_bounce_build(&prepared, &model, &camera)` =
  `PreparedModel::gpu_bounce_build`, the same bounce built on the GPU,
  and `FrameLampShadows::for_model`,
  `FrameExtraShadows::for_model`, `FrameShadow`, `FrameAmbientOcclusion`
  with `exposed.options`). Ambient occlusion is the caller's
  `options.ambient_occlusion`, kept. Refusals: `ExposureError::WhiteLux`
  (not positive and finite); `ExposureError::Relative(Vec<RelativeReason>)`
  whenever `LightMeter` would read relative (`PictureLights`,
  `Headlight`, `Sun`, `UnitlessLights(n)`, `NoUnits`, `Sky`; `Asked` if
  `settings.basis` is `Relative`), so a shell can grey the option and
  name the reason; `Display` joins the reasons. Over range:
  `exposed.options.over_range` is `options.over_range` with `Auto` read
  as `TowardWhite` (see **Over-range colour** below). CLI: `3d-render ... --exposure-lux LUX` (uses
  `--illuminance-tint` and `--illuminance-unit-mm`) prints `note:
  exposure: fixed, full white at LUX lux; ...` and any meter notes as
  `note: exposure: ...`, or refuses (exit 9) with `--exposure-lux: the
  picture cannot be drawn in lux: <reasons>`.
- **Over-range colour** (`G305`, `render` feature):
  `RenderOptions::over_range: OverRange::{Auto (default), Clip,
  TowardWhite}` (`#[non_exhaustive]`, `ALL`, `as_str()` = the CLI name,
  `rolls()`). What a lit colour with a channel above full white draws as,
  identical on the CPU path and the GPU (`FrameLights::toward_white` →
  `u_toward_white`, applied as the last step before the clip). `Clip`:
  each channel stops at full white alone (a warm lamp lens turns amber).
  `TowardWhite`: `pub fn toward_white([f64; 3]) -> [f64; 3]` (linear,
  white 1) — scale so the brightest channel is 1, then mix with white
  until the channel sum equals `min(sum, 3)`; order kept, continuous at 1,
  negative/NaN as 0; the channel total is kept, not a weighted luminance.
  `Auto`: `TowardWhite` under `Exposure::Fixed` (which rewrites the
  options), `Clip` otherwise, so an unexposed picture is unchanged. CLI:
  `3d-render --over-range auto|clip|toward-white`; when it rolls, prints
  `note: over-range: a colour brighter than full white is rolled toward
  white (--over-range clip clips each channel)`.
- **Glow of stated luminance** (`G306`, `render` feature):
  `MaterialFinish::emissive_nits: Option<f64>` — cd/m² a channel of
  `emissive` at 1 gives off. Set from glTF `emissiveFactor` ×
  `KHR_materials_emissive_strength.emissiveStrength` (default 1 when the
  extension is present; `None` when it is absent, so a plain glTF glow
  stays relative), written into the PRC as pdfcer's attribute
  `pdfcer:emissive`/`nits` on the material and read back by `assemble`
  (`SceneMaterial::emissive_nits` on the writer side; must be finite).
  `RenderOptions::emissive_white_lux: Option<f64>` (default `None`): the
  white point a stated glow is drawn against — emissive × `nits·π / white`
  of full white (the luminance of a white surface at `white` lux), on both
  paths (CPU and `DrawFinish`, so build GPU finishes from
  `exposed.options`). `Exposure::Fixed` sets it to its white point; a
  glowing material without nits is drawn at its stored colour and adds
  `IlluminanceNote::GlowRelative(n)` (CLI: `note: exposure: n glowing
  material(s) state no luminance ...`).
- **Measure between two surfaces** (`pdfcer-3d`, feature `render`):
  `measure_surfaces(&model.meshes, &a, &b, &tolerance) ->
  Result<SurfaceMeasure, SurfaceMeasureError>` with `a`, `b` a
  `SurfacePick { mesh, triangle, point }` (`SurfacePick::from(&hit)` from
  `pick`). `SurfaceMeasure { a, b: SurfacePatch, angle_degrees (0-90, how
  far off parallel), normals_degrees (0-180, between the outward normals;
  180 is the two sides of a plate), relation, pick_distance, delta }`;
  `relation` is `SurfaceRelation::Parallel { distance, forced }` when
  `angle_degrees <= tolerance.parallel_degrees` or
  `tolerance.force_parallel` (then `forced` says the pair was wider),
  otherwise `Angled { degrees }`. `distance` is from `b.point` to the
  plane of `a`'s surface, in model units (multiply by
  `AssembledModel::units` for a real length).
  `SurfaceTolerance { parallel_degrees (0.5), force_parallel (false),
  flat_degrees (0.5) }` is `#[non_exhaustive]`: start from `default()` and
  assign; `DEFAULT_PARALLEL_DEGREES`, `DEFAULT_FLAT_DEGREES`.
  A model keeps triangles, not planes, so a surface is fitted:
  `surface_at(&meshes, &pick, flat_degrees) -> SurfacePatch { mesh, face:
  Option<usize>, whole_face, triangles, area, centroid, normal,
  flatness_degrees }` gathers the triangles of the picked triangle's face
  (`TriangleMesh::faces`, else `triangle_faces`, else the whole mesh) that
  face within `flat_degrees` of it and lie in its plane, and fits an
  area-weighted plane. `whole_face == false` means the patch is only the
  flat part round the pick (a curved or stepped face, or a file that
  separates no faces): disclose it (rule 4). No edges or points yet: a
  curved face measures as the flat patch at the pick (use `face_figures`
  for its cylinder).
  Refusals: `SurfaceMeasureError::{NoSuchTriangle { mesh, triangle },
  Degenerate, BadTolerance("parallel tolerance" | "flat tolerance"),
  BadPoint}`.
  CLI: `3d-render ... --measure-surfaces X1,Y1,X2,Y2` (repeatable; with
  `--measure-parallel-tolerance DEG`, `--measure-force-parallel`,
  `--measure-flat-tolerance DEG`) prints `measure-surfaces a= b=
  relation=parallel distance= forced=yes|no` or `relation=angled angle=`,
  then `off_parallel= normals_angle= point_distance= delta=`, a
  `measure-surface side=a|b mesh= triangle= face= whole_face= triangles=
  area= flatness= point= normal=` line per side, `miss at X,Y` or
  `refused: <why>`, and `note: measure-surfaces: ...` when a patch is not
  a whole face.
- **Measure one face** (`pdfcer-3d`, feature `render`):
  `face_figures(&model.meshes, &pick, flat_degrees) -> Result<FaceFigures,
  SurfaceMeasureError>` measures the whole face the pick is on (the whole
  mesh when the file separates no faces). `source: FaceSource` says which
  triangles: `File` (the file's face, `face == Some(i)`), `WholeMesh` (no
  faces in the file, `face == None`), or `Grown` (`face == None`): the
  file's face, or the whole mesh, is not one surface (fits neither plane
  nor cylinder, or is closed with no outline, e.g. a part given as one
  face), so the figures are the flat patch round the pick, gathered as
  `surface_at` does. Disclose `Grown` and `WholeMesh` (rule 4); the CLI
  prints `source=file|whole-mesh|grown` and a `note: measure-face:
  source=grown` line. A perimeter is never `-0.0`.
  `FaceFigures { mesh, face: Option<usize>, source, triangles, area,
  perimeter, shape }` (`#[non_exhaustive]`): `perimeter` sums the edges no second
  triangle of the face shares (outline plus hole rims; corners at the same
  position weld, so loose triangles still give the true outline; a curved
  rim is the sum of its chords). `shape: FaceShape` is
  `Plane { normal, flatness_degrees }` when every triangle faces within
  `flat_degrees` of the area-weighted normal, else
  `Cylinder { centre (axis point midway along the face), axis (unit, sign
  arbitrary), radius, residual (farthest corner off the fitted cylinder),
  length (extent along the axis), sweep_degrees (360 for a whole tube,
  less for an arc face) }` when every normal lies within `flat_degrees` of
  square to the least-scatter axis of the normals and the corners fit a
  circle (algebraic least squares) round it, else `Unfitted`. Diameter is
  `2 * radius`. Fitted, never read from the file: show `residual` /
  `flatness_degrees` beside the figure (rule 4). All lengths are model
  units (scale by `AssembledModel::units`). Refusals as `surface_at`.
  CLI: `3d-render ... --measure-face X,Y` (repeatable; tolerance
  `--measure-flat-tolerance`) prints `measure-face at=X,Y triangle= mesh=
  face= triangles= area= perimeter=` then `shape=plane normal= flatness=`,
  `shape=cylinder radius= diameter= centre= axis= length= sweep=
  residual=` or `shape=unfitted` (lengths also in mm, area in mm2, when
  the model's unit is known), `miss` or `refused: <why>`, and a `note:
  measure-face: ...` line saying the shape is fitted.
- **Measure one edge or vertex** (`pdfcer-3d`, feature `render`):
  `edge_at(&model.meshes, &pick, flat_degrees, corner_degrees) ->
  Result<EdgeFigures, SurfaceMeasureError>` measures the model edge of the
  picked triangle nearest `pick.point`. A triangle edge is a model edge
  where the faces either side differ, where one triangle alone uses it, or
  (no faces in the file) where the triangles turn more than `flat_degrees`.
  The edge runs on through each corner where exactly one more model edge
  between the same two faces continues it, turning no more than
  `corner_degrees` (0 to 180; `DEFAULT_CORNER_DEGREES` = 45, so a circle of
  eight or more pieces is one edge and a square corner ends one).
  `EdgeFigures { mesh, faces: [Option<usize>; 2], points (in order, a closed
  edge's first not repeated), closed, length (sum of its pieces), chord
  (end to end, 0 when closed), shape }` (`#[non_exhaustive]`).
  `shape: EdgeShape` is `Line { direction }` when every corner lies on the
  end-to-end line, `Circle { centre, axis (plane normal, sign arbitrary),
  radius, residual (farthest corner off the circle, in or out of its
  plane), sweep_degrees (360 when closed), arc_length }` when the corners
  fit a circle (least-scatter plane, then algebraic least squares), else
  `Curve`. Both fits allow a slack of 1e-5 of the edge's length. Fitted,
  never read from the file (rule 4). Refusals: those of `surface_at`,
  `BadTolerance("corner tolerance")`, and `NoEdge` when no side of the
  picked triangle is a model edge.
  `vertex_at(&model.meshes, &pick) -> Result<[f64; 3], SurfaceMeasureError>`
  is the picked triangle's corner nearest `pick.point`.
  CLI: `3d-render ... --measure-edge X,Y` (repeatable; tolerances
  `--measure-flat-tolerance`, `--measure-corner-tolerance`) prints
  `measure-edge at=X,Y triangle= mesh= faces=A,B points= closed=yes|no
  length= chord=` then `shape=line direction=`, `shape=circle radius=
  diameter= centre= axis= sweep= arc_length= residual=` or `shape=curve`
  (lengths also in mm when the model's unit is known), and a `note:
  measure-edge: ...` line. `--measure-vertex X,Y` prints `measure-vertex
  at=X,Y triangle= mesh= point=X,Y,Z` (and `point_mm=` when the unit is
  known). A face side with no face is `none`.
- `Placement::colour: Option<[f64; 4]>` is the part's colour from its tree
  (style inheritance and father/son heritage resolved, material diffuse and
  transparency applied), straight RGBA 0–1. `None`: no style reaches it or it
  names a textured material with no plain base. Lights are separate
  (**Model lights** below; the opening view IS read — see above); say so in the shell. A style's index
  resolves in the globals of the file structure whose occurrence set it,
  not the one defining the part.
- `StyleAlpha` (`ZeroUnset` default, `StyleWins`, `Multiply`): how a
  style's transparency meets its material's diffuse alpha, which ISO 14739-1
  leaves open (`prc__8137__graphics_materials.md` §12). `StyleWins` replaces
  it with the style's value when the style has one (SolidWorks writes alpha
  0 on every material and means the style's value); otherwise the material
  alpha stands, 0.0 invisible. `ZeroUnset` is `StyleWins`, except a
  material alpha of exactly 0.0 under a style with no transparency is read
  as unset, so opaque — CAD exports write that on parts meant to be seen.
  `Multiply` multiplies. Pass it via `prc.placements_with(rule)` or
  `pdfcer_3d::assemble_with(data, rule)`; `placements()` / `assemble()` use
  the default. Offer the choice as a setting. `AssembledModel::alpha_unset:
  usize` counts the placed meshes `ZeroUnset` drew opaque; disclose it —
  `3d-render` prints `inferred: N mesh(es) drawn opaque: each material's
  alpha is 0 and its style states no transparency, read as unset rather
  than invisible`.
- **Measure between two entities** (`pdfcer-3d`, feature `render`):
  `entity_distance(&model.meshes, &a, &b, flat_degrees, corner_degrees) ->
  Result<EntityDistance, SurfaceMeasureError>`, where each side is a
  `Selection { pick: SurfacePick, entity: MeasureEntity }` and
  `MeasureEntity` (`#[non_exhaustive]`) is `Vertex` (as `vertex_at`),
  `Edge` (as `edge_at`, tolerances passed through) or `Face` (the
  triangles `face_figures` measures for the same pick: the file's face, or
  the grown flat patch). `EntityDistance { minimum, maximum,
  centres: Option<Span>, a_source, b_source: Option<FaceSource> }`
  (`#[non_exhaustive]`; a source is `Some` for a `Face` side and equals
  that pick's `FaceFigures::source`); `Span { length, from (on
  a), to (on b) }` with `delta() = to - from`, `projected(normal) ->
  Option<Span>` (the span in the plane with that normal: `to` moves along
  it) and `along(direction) -> Option<f64>` (the signed part removed);
  both `None` for a zero vector. `minimum` is exact over the
  triangles and segments (0 when they touch or cross); `maximum` is between
  corners, so a curved entity's can fall short of the true curve's;
  `centres` is present when both sides have a centre: a vertex, or a
  `Circle` edge's fitted centre (rule 4). Refusals: those of `vertex_at` /
  `edge_at` / `face_figures`. CLI: `3d-render ... --measure-distance A B` (repeatable; each
  operand `vertex:X,Y`, `edge:X,Y` or `face:X,Y`) prints
  `measure-distance a= b= minimum= minimum_from= minimum_to=
  minimum_delta= maximum= ... centres=none|centres= ... [a_source=] [b_source=]`
  (`file|whole-mesh|grown`, face sides only; lengths also in
  mm when the unit is known), a refusal or miss on the same head, then one
  `note: measure-distance:` line, plus a second when a source is `grown`. `--measure-project-onto screen|NX,NY,NZ`
  adds `NAME_projected=` and `NAME_normal=` after each figure (`screen` is
  the view direction, target minus eye).
- **Length units for a readout** (`pdfcer-3d`, no feature): `LengthUnit`
  (`Micrometre`, `Millimetre`, `Centimetre`, `Metre`, `Inch`, `Foot`;
  non_exhaustive), `LengthUnit::ALL` (smallest first), `mm_per_unit()`
  (an inch is exactly 25.4), `symbol()` (`um mm cm m in ft`, also its
  `Display`) and `FromStr` (the symbol; else `UnknownLengthUnit`). A model
  length in a unit is `v * ModelUnits::mm_per_unit / unit.mm_per_unit()`;
  an area uses both factors squared. CLI: `3d-render --measure-units`,
  `--measure-dual-units`, `--measure-decimals` (0 to 12, the unit figures
  only; model-unit figures keep 6).
- **Projected area of a face** (`pdfcer-3d`, feature `render`):
  `face_projected_area(meshes, &SurfacePick, direction) -> Result<ProjectedArea, SurfaceMeasureError>`
  projects the face `face_figures` would measure onto the plane square to
  `direction` (any length). `ProjectedArea { toward, away }` splits it by
  which way each triangle faces; a face that never turns edge-on has one
  zero and the other is its shadow, while a face that turns past edge-on
  (a whole cylinder side-on) counts overlap once per side. Refusals:
  `NoSuchTriangle`, `Degenerate`, `BadDirection` (zero or non-finite).
  CLI: `--measure-project-onto` adds `projected_toward=`/`projected_away=`
  to each `--measure-face` line.
- **Measure in a coordinate system** (`pdfcer-3d`, feature `render`):
  `CoordinateFrame::new(origin, x_axis, y_toward) -> Option<CoordinateFrame>`
  (right-handed: X along `x_axis`, Y the part of `y_toward` square to X,
  Z = X x Y; `None` for a non-finite value, a zero X or a Y parallel to it);
  `origin()`, `axes() -> [[f64; 3]; 3]` (unit X, Y, Z),
  `point_to_local(p)` and `vector_to_local(v)` (a delta: no origin). The
  model has no coordinate-system features of its own, so the caller supplies
  the frame. CLI: `3d-render ... --measure-frame OX,OY,OZ,XX,XY,XZ,YX,YY,YZ`
  (refused at parse time when degenerate) adds `point_frame=` to each
  `measure-vertex` line and `NAME_from_frame= NAME_to_frame=
  NAME_delta_frame=` after each `--measure-distance` figure, then one
  `note: measure-frame:` line naming the origin and the X, Y, Z used.
- **Textures** (ISO 14739-1 picture / texture definition / texture
  application; `prc__8137__graphics_materials.md` §13). Draw a model with
  them in one call: `let m = pdfcer_3d::assemble_with_options(data,
  &AssembleOptions)?; let image = pdfcer_3d::render_model(&m, &camera,
  &RenderOptions)?;` (`render_model` behind `pdfcer-3d`'s `render`
  feature). `AssembledModel` adds `textures: Vec<Texture>`,
  `mesh_textures: Vec<Option<usize>>` (parallel to `meshes`, an index into
  `textures`), `textured: usize` and `texture_notes: Vec<(String, usize)>` —
  each reason a texture was not drawn as stored, a sentence fit to show,
  with how many placed meshes it applied to. A mesh splits by colour *and*
  texture. `Texture` (`#[non_exhaustive]`): `width`, `height`, `rgba`
  (straight RGBA, top row first), `wrap: [TextureWrap; 2]` (`Repeat`,
  `MirroredRepeat`, `Clamp`), `function` (`TextureFunction::{Modulate,
  Replace, Blend { colour }, Decal}`), `uv_matrix`, `uv_set`, `origin`;
  `sample([u, v]) -> [u8; 4]` is bilinear, `apply(base, texel)` combines
  per `function`, `is_opaque()`. Drawn: PNG, JPEG (feature `textures`, on
  with `render`; without it a PNG/JPEG picture draws its base colour and
  says so) and zlib raw RGB/RGBA/grey/grey+alpha pictures up to
  `MAX_TEXTURE_PIXELS` (16M), mapped by stored coordinates, first level
  only, perspective-correct. `TriangleMesh::uvs: Vec<[f64; 2]>` and
  `triangle_uvs: Vec<Vec<Option<[u32; 3]>>>` (per coordinate set, per
  triangle, indices into `uvs`) carry the stored coordinates.
  `AssembleOptions` (`#[non_exhaustive]`, `Default`; set fields on a
  default) holds every reading the standard leaves open — offer each as a
  setting: `style_alpha`; `texture_origin: TextureOrigin::{BottomLeft
  (default), TopLeft}` (which picture row v = 0 names); `wrap_base:
  WrapBase::{ZeroBased (default), OneBased}` (how stored wrap modes count);
  `picture_files: PictureFiles::{StructureFirst (default), HeaderFirst}`
  (which uncompressed-file list a picture's file number counts in first).
  Disclose `textured` and every `texture_notes` entry; `3d-render` prints
  `note: N mesh(es) drawn with their texture picture` and `note: texture on
  N mesh(es): <why>` — copy that wording.
- **Entity-reference overrides** (ISO 14739-1 `MISC_EntityReference` on a
  product occurrence; `prc__8137__model_tree_asm.md` §12). An assembly
  occurrence can recolour, hide or re-place an item (`ReferenceOnPRCBase`)
  or individual B-rep faces (`ReferenceOnTopology`, 0-based face indices)
  of the parts beneath it; CAD exports carry their only transparency this
  way. Precedence: face override > item override > the item's resolved
  style; an outer occurrence's override beats an inner one's; style 0
  leaves colour alone. The standard does not say *which placements* an
  override reaches, so `AssembleOptions::entity_overrides:
  EntityOverrides::{Subtree (default), Everywhere, Ignore}` (`Copy`,
  `Hash`, `#[non_exhaustive]`, re-exported at the crate root) — offer it
  as a setting. `AssembledModel::overridden: usize` counts the placements
  an override recoloured; disclose it — `3d-render` prints `note: N
  placement(s) drawn in a colour an enclosing assembly overrides them with
  (`--entity-overrides ignore` draws their own)`. A face reference with
  Show clear or Removed set (WD 7.2.4.2) removes that face's triangles from
  the placed mesh, whatever its style; a shown one reveals a face an inner
  occurrence hid. Hidden faces are not counted in `overridden`.
- **Assembly refusals.** Under `MeshFit::Unique`, a placement naming a
  tessellation its file structure does not hold is
  `AssembleError::Prc(PrcError::Malformed)`; under every other fit it is
  damage (next bullet). Wire, markup and compressed tessellations left out
  are skipped and counted. Placing copies each shared mesh once per placement, so the
  totals are capped before each copy: `AssembleError::PlacedTooLarge {
  what: &'static str, limit: usize }` past `pdfcer_3d::MAX_PLACED_TRIANGLES`
  (2^25) triangles or `MAX_PLACED_ATTRIBUTES` (2^25) vertex attributes
  (positions, normals, texture coordinates and wire points, counted once
  per look a placement splits into plus the transform's copy).
  Fixture: `fixtures/synthetic/prc/overridden.prc` — three copies; the
  first recoloured translucent blue, the second face 0 only, the third
  hidden. CLI: `3d-render --entity-overrides subtree|everywhere|ignore`.
- **Damaged models draw what survives.** Under any `MeshFit` but `Unique`
  (which refuses with `PrcError::Malformed`, as before), each defect drops
  the smallest unit it corrupts and the rest draws: a point missing a
  coordinate drops that point and every triangle or polyline using it; a
  face behaviour wider than 16 bits drops the face; any other malformed
  tessellation (a Huffman code prefixing another, a bad index) drops that
  tessellation, and, since PRC entities carry no length, every later one in
  its section; a placement naming a missing tessellation drops the
  placement; a model-file end past the data is read to the data end.
  Disclosure, additive and apart from the compressed-mesh fields:
  `AssembledModel::damaged: usize` (units dropped),
  `damaged_why: Vec<(String, usize)>` (each `defect: what is left out`
  with its count; counts sum to `damaged`) and `damaged_parts:
  Vec<String>` (labelled as `left_out_parts`). **Show `damaged_why` and
  `damaged_parts` beside the model.** When nothing draws once damage is
  dropped, assembly fails with `AssembleError::Damaged { count: usize,
  reasons: String }`. Resource ceilings (`TooLarge`, `TooManyElements`,
  `PlacedTooLarge`, `MAX_INFLATED_BYTES`, `TooMuchWork`, the schema's step
  and nesting ceilings) stay refusals under every fit. The CLI prints
  `note: N damaged unit(s): <why>` per reason and `note: parts missing
  damaged data (K): ...`.
- **Lighting** (ISO 32000-1 §13.6.4.5, Table 310; `pdfcer-3d`'s `render`
  feature). `RenderOptions::lighting: LightingScheme` (`Copy`,
  `#[non_exhaustive]`, default `Artwork`; `ALL`, `name()` gives the PDF
  `/Subtype` name, `lights() -> Lights::{Headlight, Unlit, Set(LightSet)}`)
  — the 12 named schemes. `None` draws every surface in its own colour;
  the 10 fixed schemes use the table's infinite lights plus ambient
  (`LightSet { lights: &[Light { colour, direction }], ambient }`).
  `Artwork` draws the model's own lights (below); a model with none is lit
  from the camera (ISO 32000-1 says Acrobat draws a light-less model black;
  pdfcer does not). `pdfcer_threed::ThreeDLighting` converts with `.into()`
  (core feature `3d`), so a saved view's `lighting` feeds it directly. The
  standard does not say which frame the light directions are in:
  `RenderOptions::light_frame: LightFrame::{Camera (default), World}` —
  offer it as a setting. Disclose the scheme and where it came from;
  `3d-render` prints `note: lighting: <Name> (<source>): <how>`. CLI:
  `3d-render --lighting <scheme>|auto --light-frame camera|world`.
- **Model lights** (PRC scene display parameters 741 with lights 731-734,
  WD 7.5.15-7.5.19; `G261`). `PrcFile::lights() -> Result<Vec<ModelLight>,
  PrcError>` reads every 741 on an occurrence the roots reach, in model
  space; `PrcFile::view_lights() -> Result<Vec<ViewLights>, PrcError>`
  reads every view (`MKP_View` 501) with scene display parameters, on an
  occurrence or the part it draws: `ViewLights { view: Option<String>
  (its name), default: bool (is_default_view, 8016 on), active: bool,
  node: Option<usize>, lights: Vec<ModelLight> }` (`#[non_exhaustive]`). `AssembledModel::lights:
  Vec<ModelLight>` holds the lights it is drawn with in the meshes' space
  (empty when placements were not applied), `view_lights` every lit view,
  `lights_view: Option<usize>` which view supplied `lights` (`None`: the
  occurrences'). `AssembleOptions::view_lights: ViewLightUse::{DefaultView
  (default: the first default view that is active and holds a light
  replaces the occurrences' lights, the scene the model opens on; PRC does
  not say which wins), Ignore}`. `ModelLight { kind, colour: [f64; 3] (0-1), ambient:
  [f64; 3] (an added ambient part), intensity, name: Option<String>,
  node: Option<usize>,
  specular: Option<[f64; 3]> (the colour its highlights take, when the
  file gives one apart from `colour`; `None` highlights in `colour`) }`
  (`#[non_exhaustive]`; build with `ModelLight::new(kind, colour)`).
  **Which tree node carries a light (`G289`).** `ModelLight::node` and
  `ViewLights::node` index `AssembledModel::tree` (and
  `PrcFile::model_tree()`): the product occurrence whose scene display
  parameters hold the light, or, for a view, the occurrence that holds the
  view or whose part does; every light in a `ViewLights` names its view's
  node, so `AssembledModel::lights[i].node` is valid whichever of the
  occurrences or a default view supplied `lights`. `None` for a light not
  read from a PRC occurrence (glTF, one built with `ModelLight::new`).
  **A hidden or suppressed occurrence's lights are listed** in `lights` and
  `view_lights` like any other and are drawn with: the walk does not test
  `drawn` for lights, under either `StoredVisibility`. A caller that wants
  a node's lamps to go dark with it leaves out the lights whose `node` is
  that node or a descendant (`tree[node].drawn` says what the file
  stored). `ModelLightKind::{Ambient, Point {
  position, attenuation }, Directional { direction }, Spot { position,
  direction, attenuation, angle (half-angle, radians), exponent }}`
  (`#[non_exhaustive]`; `name()` gives `ambient`/`point`/`directional`/
  `spot`). `attenuation` is `[constant, linear, quadratic]`: fade =
  `1 / (c + l·d + q·d²)`. Readings the standard leaves open, pdfcer's
  defaults: a direction is the way the light travels; a spot fades as
  `cos(θ)^exponent` inside its cone and is cut off outside. Under
  `LightingScheme::Artwork`, `render_model` and `PreparedModel::render`
  draw them, point and spot lights per pixel, so a lamp makes a pool of
  light on a large face; `RenderOptions::artwork_headlight: bool` (default
  false) adds the camera light too, for a model whose lights leave the
  viewer's side dark.
  **An empty light list (`G290`).** `RenderOptions::empty_artwork:
  EmptyArtwork` says what `Artwork` draws with when `lights` is empty.
  `Headlight` (the default): the file carries no lights, so the light at
  the camera. `Dark`: the model has lamps and the caller left every one
  out, so no lamp light: surfaces show what they emit, plus
  `artwork_headlight`, an aimed sun and the bounce's sky when those are
  asked for. A list with any light in it is drawn the same under either.
  The switch is the caller's because an empty list alone cannot say which
  it is: to switch lamps off, leave them out of `lights` and set `Dark`.
  `LightMeter` follows it: under `Dark` an empty list reads 0 with no
  light listed, and is not a reason for a relative figure
  (`RelativeReason::PictureLights` is the headlight's). `BounceStats`,
  `LampStats`, shadows and the GPU frame take the same decision. CLI:
  `3d-render --dark-without-lights`. The brightest directional light is the shadow key;
  under `ShadowCasters::EveryLight` (the default) the others cast too. Show the list off-canvas: `3d-render` prints one
  `light index=… kind=… name=… [position=… direction=… attenuation=…
  angle=… exponent=…] colour=… intensity=… [specular=…] [node=N]` line per light
  under Artwork (`node` the tree row that carries it, when it has one),
  and one `view-light view=… view-name=… default=yes|no active=yes|no
  used=yes|no index=… kind=…` line per view light, after a note naming the
  view whose lights are used. CLI: `3d-render --artwork-headlight
  --no-view-lights`. U3D has no reader yet, so its lights are not read.
- **Light gain** (`G269`, `render` feature): `RenderOptions::light_gain: f64`
  (default 1.0) is ONE multiplier on every light of every scheme -- the
  scheme's lights, the model's lights and lamps, the camera headlight and
  the ambient, diffuse and specular alike; a material's emission is not a
  light and is not scaled. Each colour channel is clamped after shading,
  the same on CPU and GPU, so a high gain washes bright areas to white.
  Outside `MIN_LIGHT_GAIN` (0.25) ..= `MAX_LIGHT_GAIN` (4.0), or not finite,
  it is `RenderError::LightGain` from `render*`, `FrameLights::for_model`
  and every frame-shadow constructor (a refusal, never a clamp). 1.0 draws
  byte-identically to the engine before the field. `RenderOptions` stays
  `Eq` (the gain compares by bits); adding the field breaks an exhaustive
  struct literal outside the crate -- use `..RenderOptions::default()`.
  The GPU carries the gain in `FrameLights` (`ambient`, `colours`,
  `specular`, `local_colours`, `local_specular`), so no new uniform: under
  `ShadeMode::Headlight` the frame now has `count` 1, `ambient` 0.3·gain and
  one light row (direction `[0,0,0,1]`, colour and specular 0.7·gain) that
  the shaders read -- re-upload `u_ambient`, `u_count` and the light table
  for Headlight frames too. CLI: `3d-render --light-gain F` (prints a
  `note: lighting: every light times F` line when F is not 1).
- **Aimed sun** (`G270`, `render` feature): `RenderOptions::shadow_light =
  ShadowLight::AimedSun(SunLight { up: UpAxis, negative: bool,
  azimuth_deg: f64, elevation_deg: f64, colour: SunColour, gain: f64 })`
  ADDS one directional light, fixed in the model, to the scheme's lights
  (appended last; under `Headlight` the frame becomes the 0.3 ambient +
  0.7 camera light plus the sun; `Unlit` stays unlit, no sun, no shadow).
  The sun is the key light: it casts the shadow and only its own share is
  removed where blocked; under `ShadowCasters::EveryLight` the scheme's
  other directional lights cast too. Aim: in the Z-up frame the direction
  towards the sun is `(sin a·cos e, −cos a·cos e, sin e)` — azimuth 0 is
  the model's front (−Y), 90 its right (+X), counter-clockwise seen from
  above `up` — then carried to `up` like `Sun` (Y up: front +Z; X up:
  front −Z, right +Y); `negative` applies `Sun`'s half-turn.
  `SunLight::direction()` returns it. Colour: `SunColour::Kelvin(k)`
  (`MIN_SUN_KELVIN` 1000 ..= `MAX_SUN_KELVIN` 40000) or
  `SunColour::FromElevation` (`2000 + 3500·√(sin e)` K: 2000 on the
  horizon, 5500 overhead; `SunLight::kelvin()` gives the value used).
  `kelvin_rgb(k)` is the Tanner Helland blackbody fit divided per channel
  by its 6500 K value, so 6500 K is `[1,1,1]` and lower is warmer; the
  light's colour is `kelvin_rgb × gain × light_gain` (`SunLight::rgb()`
  omits `light_gain`). Refused with `RenderError::Sun(reason)` from
  `render*`, `FrameLights::for_model` and the frame-shadow constructors
  when the azimuth is not finite, the elevation is outside 0..=90, the
  kelvin is outside its range, or the gain is outside 0.25..=4. Off
  (`FollowsScheme`, `Sun`) draws byte-identically to before. `SunLight` and
  `SunColour` compare and hash by bits, so `ShadowLight` stays `Eq + Hash`;
  `SunColour` is `#[non_exhaustive]`, `SunLight` is not (build it with
  every field). GPU: the sun is a `FrameLights` row like any other and
  `FrameShadow::light` is its index; the shadow map only needs redrawing
  when the sun or the model changes. CLI: `3d-render --sun-azimuth DEG
  --sun-elevation DEG --sun-kelvin K | --sun-colour from-elevation
  --sun-gain G` (any of them adds the sun, defaults 45°, 45°,
  from-elevation, 1; `--shadow-light sun-negative` sets `negative`); the
  shadows note names it (`cast by a sun aimed at azimuth A°, elevation
  E°, K K[, from its elevation], strength G, added to the lights`).
- **Shadows and ambient occlusion** (`render` feature; the standard
  defines neither, so both are pdfcer's and disclosed). On by default.
  `RenderOptions::shadows: bool` — the key light casts: the scheme's brightest
  light on the viewer's side; when every light is at the camera
  (`Artwork`, `Headlight`), a fixed light above-left that keeps half the
  shade where blocked. `RenderOptions::light_sense: LightSense::{
  TowardsLight (default), Emitted}` — which way a Table 310 direction
  points (the standard does not say; offer it as a setting).
  `RenderOptions::shadow_map_size: u32` (default `DEFAULT_SHADOW_MAP_SIZE`
  2048, clamped 64..=`MAX_SHADOW_MAP_SIZE` 8192): an orthographic depth map
  over the bounding sphere, 3 × 3 filtered. A casting light or lamp on the
  far side of a face from the viewer gives the side seen none of its light,
  at any map size, so a sun does not light a room through a thin ceiling;
  the fixed shadow key is not a light and is unaffected, and `shadows: false`
  keeps two-sided lighting. `RenderOptions::
  shadow_light: ShadowLight::{FollowsScheme (default), Sun { up: UpAxis,
  negative: bool }}` — `Sun` is the same above-left light (dim
  `SHADOW_DIM`) fixed in the model, placed from the iso view about `up`
  (with `negative`, turned 180 degrees about the next axis, X to Y to Z to
  X, so it sits on the minus-`up` side), so shadows stay put as the
  camera orbits and `FrameShadow` need not be redrawn per frame; none when
  unlit. `RenderOptions::
  ambient_occlusion: bool` — screen-space, from the finished depth buffer:
  creases and contacts darken, flat surfaces do not; none when unlit.
  Measured on a 188k-triangle building, 1024×768, all cores: 53 ms plain,
  153 ms shadowed, 224 ms both (Artwork); the shadow map is rebuilt every
  frame when lights are in `LightFrame::Camera`. CLI: `3d-render
  --no-shadows --no-ambient-occlusion --light-sense towards|emitted
  --shadow-light scheme|sun|sun-negative` (the sun takes `--up`).
  Lamp shadows: with `shadows` on, each of a model's own point and spot
  lights also casts, from a six-face cube depth map
  (`RenderOptions::lamp_shadows: bool`, default true;
  `RenderOptions::lamp_shadow_map_size: u32`, texels per face side, default
  `DEFAULT_LAMP_SHADOW_MAP_SIZE` 512, clamped 64..=`MAX_LAMP_SHADOW_MAP_SIZE`
  4096; 3 × 3 filtered, built once per frame across the worker threads).
  CLI: `--no-lamp-shadows --lamp-shadow-map-size N --shadow-map-size N`.
  Lamp reach (speed): `RenderOptions::lamp_cut: LampCut::{Auto (default),
  Threshold(u16), Off}` — each point/spot light stops at the distance where
  it has faded to its share (cut ÷ lamp count) of the cut, so the lamps
  stopped leave at most the cut out of any point (material colours ≤ 1),
  and a fragment skips them unread. `Auto` = `LampCut::AUTO_HUNDREDTHS`
  (50, half an 8-bit level: no pixel changes), set per model from its own
  lamps; `Threshold(h)` = h hundredths of a level (larger: faster on a
  many-lamp model, darker far from the lamps; 0 = `Off`); `Off` = every
  lamp reaches everywhere. `cut.hundredths() -> u16`. Same on CPU and GPU;
  each lamp's distance is `FrameLights::local_reach` (`f32::MAX` = never
  stops). Suits a fast navigation setting beside an exact (`Off` or
  `Auto`) screenshot setting. CLI: `--lamp-cut auto|off|<levels 0-255>`,
  disclosed as `note: lamp reach: …`.
  Lamp cull (always on, exact): each frame leaves out every lamp whose
  reach sphere lies wholly outside the view frustum (perspective: sides and
  near plane; orthographic: sides; a fisheye culls each cube face by its
  own frustum and counts by the whole camera). Such a lamp adds exactly 0
  to every pixel, so the picture is byte-identical; reach is fixed from the
  model's whole lamp count before the cull. Same on CPU and GPU. The GPU
  path culls at `options.width / options.height`: set them to the
  viewport. Counts: `LampStats { in_model, in_view, lit_this_frame,
  would_cast, casting }` (`#[non_exhaustive]`, `Default`; `would_cast` is
  `lit_this_frame` while shadows and lamp shadows are on, else 0, and
  `casting` at most `MAX_LAMP_SHADOWS` of it) from `LampStats::for_model(&camera,
  &options, &model.lights) -> Result<LampStats, RenderError>` (CPU) or
  `FrameLights::lamps` (GPU), equal for the same arguments.
  Lamp tiles (GPU, always on, exact): `FrameLights::tiles: LampTiles {
  tile_size, columns, rows, lists: Vec<Vec<u16>> }` (`#[non_exhaustive]`,
  `Default`, `Eq`) cuts the `options.width × options.height` viewport into
  `LAMP_TILE_SIZE` (16) px tiles, each listing (ascending, as rows of the
  lamp part of `u_lights`) the lamps whose reach sphere may meet it; row 0
  is the viewport's bottom, as `gl_FragCoord`. A fragment visits only its
  tile's lamps in the same order, so the picture is byte-identical to
  visiting every lamp. Upload `tiles.texture() -> FloatTexture` (RGBA32F,
  2,048 wide; texel `t < lists.len()` = `[first, count, 0, 0]`, run entry
  `k` = channel `k % 4` of texel `lists.len() + k / 4`) as `u_lamp_tiles`
  and set `u_tile_size`, `u_tile_columns`, `u_tile_rows`, `u_tile_count`
  (`lists.len()`) and `u_tile_origin` (the viewport's lower-left corner in
  `gl_FragCoord`, usually `(0, 0)`). `tile_size` 0 (no lamps, a fisheye,
  more than 65,535 lamps, an over-size texture, or lists that would not
  halve the average visits) = visit every lamp; `u_tile_size` left 0 does
  the same, so a host that ignores tiles draws the same picture.
  Cheap mode (changes the picture): `RenderOptions::lamp_cost:
  LampCost::{Full (default), NearestPerFrame(u16)}` (`#[non_exhaustive]`).
  `NearestPerFrame(n)` draws only the `n` lamps meeting the view that add
  most at the camera target (brightest channel × fade × cone there; ties
  to model order), kept in model order; 0 draws none. Never chosen
  automatically; a separate setting from `lamp_cut` (which bounds light
  left out) because it can darken by any amount. Disclose it.
  CLI: `--lamp-cost full|nearest:N`, counts disclosed as `note: lighting:
  lamps: N in the model, N reaching the view, N lit this frame`; lamp
  shadow counts as `note: lamp shadows: …; C of W lamps lit this frame
  casting; D more past the limit of 16, …`.
  The CPU raster does not tile: it visits every culled lamp per pixel
  (unchanged).
  Bounce light (decision 224, `render` feature): `RenderOptions::indirect:
  IndirectOptions { bounce, bounce_strength, bounce_sky }`
  (`#[non_exhaustive]`: build from `IndirectOptions::default()` and set
  fields). `bounce: Bounce::{Off, ModelLights (default), EveryLight}` —
  `ModelLights` bounces the lights fixed in the scene (the model's
  directional, point and spot lights, an aimed sun, scheme lights in
  `LightFrame::World`); `EveryLight` adds the headlight and camera-frame
  scheme lights. Ambient lights and emissive never bounce. A model lit only
  from the camera (most CAD files) therefore gets **no bounce by default**.
  `bounce_strength` 0 ..= `MAX_BOUNCE_STRENGTH` (4.0), default 1 (physical);
  `strength()` is the clamped value drawn, 0 when not finite; 0 draws as
  `Off`. `bounce_sky: BounceSky::{Dark (default), Background}` — what a ray
  leaving the model brings back. Built once per `render`/`render_model` call
  as a probe volume (at most 4096 probes, 64 rays, 3 bounces) from the
  unculled lights; results are byte-identical at any `threads`. Off, strength
  0 or no bouncing light draws byte-identical to the direct light alone.
  Bounce only adds light; it fills shadows, so a test pinning direct-light
  shadows sets `bounce: Bounce::Off`. Counts for the disclosure:
  `BounceStats { bouncing, camera_lights }` (`#[non_exhaustive]`, `Default`)
  from `BounceStats::for_model(&camera, &options, &model.lights) ->
  Result<BounceStats, RenderError>`; `bouncing` 0 with `camera_lights` > 0
  means "lit from the camera alone — `EveryLight` would bounce it".
  The GPU draws it from `PreparedModel::frame_bounce` (below). CLI:
  `--bounce off|model-lights|every-light`, `--bounce-strength 0-4`,
  `--bounce-sky dark|background`, disclosed as `note: lighting: bounce: …`.
  Every directional light: `RenderOptions::shadow_casters:
  ShadowCasters::{EveryLight (default), KeyLight}` — under a scheme or a
  model's own lights, each directional light lighting the frame casts its
  own map (the key light's size) and each shadow removes only its own
  light; one caster draws byte-identically to `KeyLight`. Only lights
  0..`MAX_SHADOW_CASTERS` (16, memory-bound) cast, brightest first;
  the rest light without a shadow, counted in `FrameExtraShadows::dropped`
  (disclose it). The fixed fallback light is unchanged. Each map costs
  about one key-map pass (debug build, 800×600: 0.38 s one sun, 1.5 s
  four, 5.5 s sixteen).
  See-through casters: `RenderOptions::shadow_alpha: ShadowAlpha::{
  Transmit (default), Cutout { cutoff: u8 }, OpaqueOnly}` — the drawn alpha
  (paint × texture), on directional maps and lamp cubes alike. `Transmit`:
  a fragment of alpha `a` lets `1 − a` through, layers multiplying (the CPU
  takes the product of every see-through layer between the light and the
  point; the GPU's veil layer keeps the nearest such depth and the product
  of all of them, so a see-through surface behind the receiver can still
  darken it). `Cutout`: casts fully where alpha ≥ `cutoff`
  (`DEFAULT_SHADOW_CUTOFF` 128, glTF's 0.5), nothing below — per texel for
  a cut-out texture. `OpaqueOnly`: the previous behaviour. Wholly opaque
  scenes draw byte-identically under all three. CLI: `--shadow-casters
  every|key --shadow-alpha transmit|cutout|opaque --shadow-cutoff 0..1`
  (default 0.5); `note: shadows:` names the casters, the number left
  without a shadow by the cap, and the alpha rule.
- **Material finish** (PRC `Material` 702, WD 7.5.3,
  `prc__8137__graphics_materials.md` §11; `render` feature for drawing).
  `AssembledModel::finishes: Vec<Option<MaterialFinish>>`, parallel to
  `meshes`: `None` when the mesh's material adds nothing to its colour.
  `MaterialFinish { ambient, specular, emissive: [f64; 3] (0–1),
  shininess: f64 (as stored) }` (`Copy`, `#[non_exhaustive]`;
  `MaterialFinish::new(ambient, specular, shininess)`, `is_specular()`,
  `is_emissive()`). Drawn Blinn-Phong per pixel, every lit scheme, CPU and
  GPU alike: `colour·shade + (ambient − colour)·scheme ambient + emissive +
  specular·Σ light_specular·max(n·h, 0)^e`, clamped. `ambient` replaces
  the diffuse colour under the scheme's ambient light (no change when the
  two are equal, as pdfcer's writer stores them); `emissive` adds unlit
  colour; the highlight takes each light's own `ModelLight::specular`, a
  Table 310 light's colour, or 0.7 grey for the camera light. `None`
  lighting draws no finish; a texture's ambient term is skipped. A mesh
  with no finish, or a black one, draws byte-identical to a build without
  this. The standard does not give shininess's scale:
  `RenderOptions::shininess: ShininessScale::{Auto (default: 0–1 a
  fraction of 128, above 1 the exponent), Exponent, Fraction}` (`Copy`,
  `#[non_exhaustive]`, `exponent(stored)`, `name()`), clamped to 0–128 —
  offer it as a setting. Disclose drawn finishes: `3d-render` prints `note:
  finish: N mesh(es) drawn with the highlight their material stores …, M
  with the light their material gives off`. CLI: `3d-render
  --shininess-scale auto|exponent|fraction`.
- **Wires.** `Tessellation::Wire(WireTessellation { polylines: Vec<Vec<[f64;
  3]>>, colours: Vec<Vec<[u8; 4]>> })` — closing and continuous wires
  resolved [WD 7.8.7]; `colours` is per point, parallel to `polylines`
  (a per-segment colour given to both its points), empty when the wire has
  none. Assembly places each wire as its placement places the meshes:
  `AssembledModel::lines: Vec<ModelLine>` (`AssembledModel::wires` still
  counts tessellations). `ModelLine { points, colours, colour:
  Option<[u8; 4]> (the tree colour), placement: Option<usize> }`;
  `line.colour_at(i, fallback)` = vertex colour, else tree colour, else
  `fallback`. The renderer draws them after the faces and ambient
  occlusion, unlit, depth-tested nearer-or-equal, pulled 0.2% of the
  meshes' bounding radius towards the eye so an edge lying on a face
  shows, colour interpolated perspective-correct, as aliased OpenGL lines
  (`RenderOptions::line_width: u32`, default 1). A wire-only model is still
  refused (`NoTriangles`). CLI: `3d-render --line-width N` (1–16); the
  `rendered` line prints `wires=`.
- **Render modes** (ISO 32000-1 §13.6.4.4 Tables 307, 308).
  `RenderOptions::render_mode: RenderMode` (default Solid, which draws as
  before). `RenderMode { kind: RenderModeKind, aux_colour: [u8; 3] (/AC,
  black), face_colour: FaceColour::{Background (default, /FC /BG), Rgb},
  opacity (/O, 0.5), crease_angle (/CV, 45°), emissive (0.5), edges:
  EdgeSet::{Triangles (default), Creases}, point_size (3 px) }`; `new(kind)`
  and `Default`. `RenderModeKind` (`#[non_exhaustive]`, `ALL`, `as_name()`,
  `from_name`) lists all 15 Table 308 modes; `from_name("Points")` is `None`
  (Table 307's NOTE names a mode Table 308 lacks). What each draws: Solid —
  lit faces; SolidWireframe / TransparentWireframe — faces (opaque, or at
  `opacity`) then mesh edges in `aux_colour`; Transparent — faces at
  `opacity`, multiplying their own alpha, composited source-over (the
  standard's "additive blend" is undefined); BoundingBox — each placement's
  box edges (`AssembledModel::boxes: Vec<NodeBox>`, one per placement that
  drew a visible mesh, or per mesh when placements are not applied;
  `NodeBox { corners: [[f64; 3]; 8], placement }`, `NodeBox::EDGES`);
  TransparentBoundingBox(Outline) — the boxes' faces in `face_colour` at
  `opacity` (plus their edges); Wireframe — edges only; ShadedWireframe —
  edges in their mesh colour, shaded by the viewing angle (`colour ×
  (0.25 + 0.75·|n·v|)`, `n` the vertex normal); HiddenWireframe — faces
  drawn into depth only in the background colour, edges over them;
  Vertices / ShadedVertices — welded vertices as `point_size` squares;
  Illustration — unlit faces in `face_colour` plus silhouette edges;
  SolidOutline — lit faces plus silhouettes; ShadedIllustration —
  SolidOutline with `emissive × unlit colour` added. A silhouette is an
  edge whose two faces differ in facing, or both face the viewer with
  normals `crease_angle` or more apart; an open or non-manifold edge always
  is one. Edges and vertices are welded by exact position. A model's own
  wires show in the face modes, draw in `aux_colour` in Wireframe and
  HiddenWireframe, are hidden in the bounding-box modes, and draw as
  points in the vertex modes. Faces that are unlit in a mode (none,
  Illustration, HiddenWireframe, the box faces) have no lighting, shadows
  or ambient occlusion. **Every mode draws on the CPU and the GPU**;
  wide points beyond the GL point-size range stay CPU-only, and
  ShadedIllustration's emissive term on the GPU is a second
  pass the host draws (`DrawData::emissive`). Reading a view's `/RM`:
  `pdfcer_threed::ThreeDSavedView::render_mode` converts with
  `.into()`. CLI: `3d-render --render-mode auto|solid|solid-wireframe|…|
  shaded-illustration` (`auto`, the default, uses the opening view's `/RM`,
  else solid; an explicit mode keeps the view's AC/FC/O/CV),
  `--mode-edges triangles|creases`, `--point-size N` (1–16), `--emissive
  X` (0–1); it prints `note: render mode: <Name> (<source>); edge and point
  colour #rrggbb, opacity O, crease angle CV`.
- **Interactive frame rate.** `PreparedModel::new(&model)` (re-exported at
  the crate root) does the camera-independent work once (texture opacity)
  and does not borrow the model; `prepared.render(&model, &camera,
  &options)` draws a frame. Keep it beside the model while the viewer is
  open and call `render` per orbit/pan/zoom step. Repainting the model
  between frames (`colours`, `mesh_textures`) needs no new preparation; a
  model whose texture count differs is rescanned for that frame (right,
  only slower).
  `RenderOptions::threads: usize` (default 1; 0 = every core; wasm32 always
  draws on one) splits the image into row bands; the pixels are
  byte-identical at any count (decision 080). Measured on a real CAD
  assembly, all cores: 21 ms at 64x41, 20 ms at 700x450, 40 ms at
  1400x900 (previously 299 / 352 / 617 ms). Build `RenderOptions` with
  `..Default::default()`: it gained fields. CLI: `3d-render --threads N`
  (default 0).
- **GPU drawing (glow / GLES 3.0).** pdfcer-3d stays GPU-free; the host
  makes every GL call. Design and the CPU-to-GL mapping:
  `docs/research/gpu-3d-draw-data-design.md`.
  - Per model/paint change: `prepared.draw_data(&model, &options) ->
    DrawData { vertices: Vec<f32>, draws: Vec<Draw> }`. `VERTEX_FLOATS` (9)
    per vertex, unshared, 3 per triangle: position 3, normal 3, uv 2
    (already in sampling space), flat 1. `Draw { mesh, first, count,
    colour: [f32; 4], texture: Option<usize>, translucent, finish:
    Option<DrawFinish> }`, in draw order: opaque first, then translucent in
    mesh order. `DrawFinish { ambient, specular, emissive: [f32; 3] (0–1),
    exponent: f32 }` (`#[non_exhaustive]`) is the mesh's
    `MaterialFinish` already read through `RenderOptions::shininess`: set
    `u_finished` true and `u_material_ambient`, `u_specular`, `u_emissive`,
    `u_shininess` from it; `None` sets `u_finished` false.
  - Fisheye frames (`G268`): `FrameLens::new(&camera, width, height) ->
    Result<FrameLens, RenderError>` (`#[non_exhaustive]`; `mapping` →
    `u_lens_mapping` (0 equidistant, 1 stereographic, 2 equirectangular), `focal` → `u_lens_focal`, `near` → `u_lens_near`,
    `eye` → `u_eye`, `basis` → `u_right` / `u_up` / `u_forward`,
    `faces: Vec<LensFace>`). Draw each `LensFace { camera, width, height,
    face, axes, scale }` as an ordinary perspective frame (prepass,
    shading, shadows, AO) offscreen at its size into an RGBA8 colour +
    depth target, from its camera's matrices and depth range but with
    `FrameLights` / `FrameShadow` (and the other shadow sets) built from
    the fisheye camera; `FrameAmbientOcclusion` is built from the face's
    camera at the face's size (it refuses a fisheye camera). Then compose
    with `GLSL_ES_300_SCREEN_VERTEX` + `GLSL_ES_300_LENS_RESAMPLE_FRAGMENT`
    once per face, face colour and depth bound as textures, **depth test
    enabled with `depthFunc(ALWAYS)` and depth writes on** — GL writes no
    depth with the test disabled, and without the picture's depth every
    line and point draws over the surfaces in front of it. Then draw
    lines and points straight into the picture (depth `LEQUAL`, the
    planar paths' blending) with `GLSL_ES_300_LENS_LINE_VERTEX` (stride
    and attributes as the wide line, divisor `LENS_LINE_PIECES` = 16,
    `drawArraysInstanced(TRIANGLE_STRIP, 0, 4, segments * 16)`) /
    `GLSL_ES_300_LENS_POINT_VERTEX` (`GL_POINTS`), each with
    `GLSL_ES_300_LINE_FRAGMENT` (`u_depth_range` the fisheye camera's).
    Uniforms are listed on each constant. As everywhere, bind every
    sampler of a program to its own unit: WebGL refuses a draw whose
    `sampler2D` and `sampler2DArray` uniforms share one (unset samplers
    all default to unit 0). Cost: one face of about the picture's size
    within 90° of the axis; otherwise up to six square faces of up to
    (2·max(width, height))² px (cap 4096) plus one resample pass each. AO
    can differ slightly across a face seam. Verified in headless WebGL2
    (SwiftShader) against the CPU path, equidistant and stereographic at
    60–360°, wireframe and vertex modes: mean difference ≤ 0.06 levels.
    Not verified there: shadows, AO, textures and translucency under the
    lens, and the equirectangular panorama (its shader branch mirrors the
    CPU lens; a panorama always draws all six faces and every pixel has a
    ray).
  - Per frame: `camera.view_matrix()` and `camera.projection_matrix(aspect,
    &bounds)` (column-major `[f32; 16]`; `bounds` = `Bounds::of(&model.meshes)`,
    sizing the depth range), and `FrameLights::new(&camera, &options)` for
    the lighting uniforms (`mode.code()`, `ambient`, `count`, `directions`
    with w = 1 meaning "along the line of sight", `colours`, `eye`,
    `forward`, `orthographic`) — or
    `FrameLights::for_model(&camera, &options, &model.lights)` to draw a
    model's own lights under Artwork, which also fills the point/spot
    lights (`local_count` → `u_local_count`, `local_positions`,
    `local_colours`, `local_attenuation`, `local_cones`, `local_reach`),
    only the lamps the frame lights (the cull above): `local_lamps[i]` is
    row `i`'s index among the model's point and spot lights,
    `local_slots[i]` its lamp-shadow slot (`Option<usize>`), `lamps` the
    frame's `LampStats`.
    Both fill
    `specular` and `local_specular`, the lights' highlight colours.
    `FrameLights` is `Clone`, not `Copy`; its light lists are `Vec`s, up to
    `MAX_LIGHTS` (1024) of each kind, with `dropped` counting any past that
    (disclose them). Both shaders read every light from one texture,
    `u_lights` (`highp sampler2D`, `texelFetch`): upload
    `light_table()` as `RGBA32F`, `LIGHT_TABLE_WIDTH` (5) texels wide and
    `light_table_rows()` high, `NEAREST`, no mipmaps, on its own texture
    unit. Rows `0..count` are directional lights (texel 0 direction, 1
    colour, 2 specular); rows `count..count + local_count` are point/spot
    lights (0 position with w = reach, 1 colour with w = shadow slot + 1
    or 0, 2 specular, 3 attenuation
    with w = cone exponent, 4 cone direction with w = cos cut-off or −2),
    ordered so the fragment shader drops a lamp past its reach or outside
    its cone after two fetches. The table layout is the engine's; upload it
    opaquely. There are no per-light uniform arrays (no `u_light_dir`,
    `u_light_colour`, `u_light_specular` or `u_local_*`). Both
    shaders also take `u_mode`, `u_ambient`, `u_count`,
    `u_eye`, `u_forward` (the vertex shader's values), and
    `camera.depth_range(aspect, &bounds) -> [near, far]` for the fragment
    shader's `u_depth_range` (with `u_orthographic`).
  - Depth: the fragment shader writes logarithmic depth
    `log2(w/near)/log2(far/near)` in perspective (orthographic keeps
    `gl_FragCoord.z`), so a 24-bit buffer resolves about
    `w·ln(far/near)/2^24` (micrometres at 5 m) where the matrix's hyperbolic
    depth would give `w²/(near·2^24)` (9 mm at 10 m for a walker's 0.6 mm
    near plane). Assumes a depth buffer of at least 24 bits, cleared to 1.0;
    a 16-bit buffer is 256 times coarser. Writing `gl_FragDepth` disables
    early-Z; the optional depth prepass below restores the saving.
  - Depth prepass (optional, recommended): `GLSL_ES_300_PREPASS_VERTEX` /
    `GLSL_ES_300_PREPASS_FRAGMENT` draw every opaque draw (never a
    translucent draw or a line) into a single-sample `DEPTH_COMPONENT24` or
    `DEPTH_COMPONENT32F` texture the target's pixel size, `NEAREST`, no
    compare mode, cleared to 1.0, `LESS`, depth writes on, no colour, with
    the main pass's `u_view`, `u_projection`, `u_depth_range`,
    `u_orthographic`. Then draw the main pass unchanged with that texture as
    `u_prepass_depth`, `u_prepass = true`, and `u_prepass_spread` 0
    (single-sample) or 1 (multisampled); `u_prepass = false` draws without
    it. The main shader skips lighting for fragments more than 2⁻²⁰ behind
    the prepass depth. Single-sample output is pixel-identical (Bancroft
    plan, 181k triangles, 64 lamps: 9.1 ms → 3.0 ms). With MSAA about 0.25%
    of pixels, all on silhouettes, differ by up to one sample's share
    (4×: 9.8 → 3.6 ms); draw screenshots without the prepass when exact
    edges matter. Full contract in the `gpu_prepass` module doc.
  - `GLSL_ES_300_VERTEX` / `GLSL_ES_300_FRAGMENT`: the reference shader,
    which reproduces the CPU lighting and texture functions;
    `TextureFunction::shader_code()` gives `u_function` and
    `u_blend_colour`. Upload each `Texture::rgba` top row first, with
    `GL_LINEAR` and no mipmaps, and map its `wrap` to `GL_REPEAT`,
    `GL_CLAMP_TO_EDGE` or `GL_MIRRORED_REPEAT`.
  - State: depth test `LESS`, no culling. For opaque draws, depth write on
    and no blending. For translucent draws, depth write off and
    `glBlendFuncSeparate(SRC_ALPHA, ONE_MINUS_SRC_ALPHA, ONE,
    ONE_MINUS_SRC_ALPHA)`.
  - Shadows, per frame: `FrameShadow::new(&camera, &options, &bounds) ->
    Result<Option<FrameShadow>, RenderError>` (`None` when off or unlit);
    `FrameShadow::for_model(&camera, &options, &bounds, &model.lights)`
    with a model's lights, matching `FrameLights::for_model`.
    Allocate a `size`² `DEPTH_COMPONENT32F` texture (`NEAREST`, no compare
    mode); draw every non-translucent draw into it with
    `GLSL_ES_300_SHADOW_VERTEX` / `GLSL_ES_300_SHADOW_FRAGMENT` (`matrix`
    as `u_shadow_matrix`, depth cleared to 1.0, `LESS`, no culling); then
    bind it as the main pass's `u_shadow_map` with `u_shadows` true and
    `light` → `u_shadow_light`, `dim` → `u_shadow_dim`, `size` →
    `u_shadow_size` (float), `to_light`, `normal_offset` → `u_shadow_offset`,
    `bias`. Redraw it when the camera moves if lights are camera-framed,
    else only when the model or options change.
  - Lamp shadows: `FrameLampShadows::for_model(&camera, &options, &bounds,
    &model.lights) -> Result<Option<FrameLampShadows>, RenderError>`
    (`None` when shadows or lamp shadows are off, or there is no point or
    spot light lights the frame). Allocate a `size` × `size` × `layers()`
    `DEPTH_COMPONENT32F` `TEXTURE_2D_ARRAY` (`NEAREST`, no compare mode).
    For each slot `i` < `count` with `far[i]` > 0 and each face 0–5, draw every non-translucent
    draw into layer `6 i + face` with `GLSL_ES_300_LAMP_SHADOW_VERTEX` /
    `GLSL_ES_300_LAMP_SHADOW_FRAGMENT` (`face_matrix(i, face)` →
    `u_lamp_matrix`, `far[i]` → `u_lamp_far`; depth cleared to 1.0, `LESS`,
    no culling). Bind it as the main pass's `u_lamp_shadow_map` with
    `u_lamp_shadows` true, `u_lamp_shadow_size` = `size` (float) and
    `u_lamp_far[16]` = `far`. Up to `MAX_LAMP_SHADOWS` (16: 96 MiB and
    96 layers at 512; WebGL 2 guarantees 256 layers) lamps cast, on both
    paths: among the lamps lit this frame, those scoring highest by
    luminance (Rec. 709 over colour × intensity × gain) over squared
    distance to the camera target, that distance held to at least 1% of
    the eye's; ties to model order; slot 0 the highest. `lamps[slot]` is
    each slot's lamp (index among the model's point and spot lights);
    `would_cast` and `casting` are `LampStats`'; the rest light without a
    shadow, counted in `dropped` = `would_cast − casting` (disclose it).
    The shader finds a lamp's slot in its light-table row
    (`FrameLights::local_slots`), not by its row number. Live view:
    `FrameLampShadows::for_model_after(&camera, &options, &bounds,
    &model.lights, previous: Option<&FrameLampShadows>)` keeps each lamp
    casting in `previous` in its slot while it ranks within the top 16 + 4,
    joiners taking the lowest free slots; then call
    `FrameLights::use_lamp_shadows(&mut self, &shadows)` so the table rows
    name those slots. This can differ from `render_model`'s picture, which
    always chooses afresh (`for_model` is `for_model_after(.., None)` and
    matches `FrameLights::for_model`). A slot empties when its lamp leaves
    the view or the ranking: redraw the faces whenever the
    `FrameLampShadows` value changes (`PartialEq`). 6 MiB per slot at
    512. WebGL 2 run (point
    lamp and spot over a floor and two boxes): GPU vs CPU 0.026 levels mean,
    0.02% of pixels over 8 levels.
  - Further directional casters: `FrameExtraShadows::for_model(&camera,
    &options, &bounds, &model.lights) -> Result<Option<FrameExtraShadows>,
    RenderError>` (`None` when only the key light casts). Allocate a `size`
    × `size` × `layers()` `DEPTH_COMPONENT32F` `TEXTURE_2D_ARRAY` and draw
    layer `e` < `count` exactly as the key map with `matrix(e)` →
    `u_shadow_matrix`. Bind it as `u_shadow_extra_map` with
    `u_shadow_extra` = `count`, `to_light`, `colour` →
    `u_shadow_extra_*[15]`, `lights` → `u_shadow_extra_light[15]` (each
    caster's light, so its map also shades that light's highlights on a
    finished draw), `centre`, `reach` →
    `u_shadow_extra_centre` / `u_shadow_extra_reach`; the lookup reuses
    `u_shadow_size`, `u_shadow_offset`, `u_shadow_bias`. At most
    `MAX_EXTRA_SHADOWS` (15); disclose `dropped`.
  - See-through casters (`shadow_alpha`): after the opaque draws, draw
    each translucent draw into the same depth layer with
    `GLSL_ES_300_SHADOW_ALPHA_VERTEX` / `GLSL_ES_300_SHADOW_ALPHA_FRAGMENT`
    (`u_keep` = `ShadowAlpha::solid_range()`, skipped when `None`; the
    fragment shader takes the main pass's `u_colour`, `u_textured`,
    `u_texture`, `u_function` and discards outside `u_keep`). When
    `veil_range()` is `Some` and a translucent draw exists, also fill, per
    directional layer `l` (0 the key map, `1 + e` extra map `e`), layer `l`
    of `u_shadow_veil` (`DEPTH_COMPONENT32F` array, cleared to 1.0, `LESS`,
    colour writes off; `u_keep` = the veil range) and of
    `u_shadow_transmit` (`R8` array, cleared to 1.0, depth test off, blend
    `ZERO`, `SRC_COLOR`), and set `u_shadow_veiled` true. Lamp cubes do the
    same with `GLSL_ES_300_LAMP_SHADOW_ALPHA_VERTEX` / `_FRAGMENT` into
    `u_lamp_veil` / `u_lamp_transmit`, layer `6 i + face`,
    `u_lamp_veiled` true. Every sampler the main shader declares needs its
    own texture unit, bound even when its feature is off. WebGL 2 run
    (headless Edge, SwiftShader; all five programs compile and link): GPU vs
    CPU 0.009–0.045 levels mean, 0.02–0.13% of pixels over 8 levels, over
    two and three suns, a 40%-alpha card and a cut-out checker.
  - Ambient occlusion, per frame: `FrameAmbientOcclusion::new(&camera,
    &options, &bounds, [w, h]) -> Result<Option<_>, RenderError>`. Render
    the main pass into a colour texture plus a ≥24-bit depth texture
    (`NEAREST`); draw `GLSL_ES_300_SCREEN_VERTEX` (3 vertices, no buffers,
    no depth test) with `GLSL_ES_300_AO_FRAGMENT` into an `RGBA8`/`R8`
    texture, then with `GLSL_ES_300_AO_COMPOSITE_FRAGMENT` (`u_colour`,
    `u_ao`) to the screen. Both bind the main depth as `u_depth` and take
    `size` → `u_ao_size` (ivec2), `orthographic`, `depth_range`,
    `unproject`, `pixels`, `radius` as `u_ao_*`.
  - Bounce light (light reflected off other surfaces), per model + paint +
    lights: `PreparedModel::frame_bounce(&model, &camera, &options) ->
    Result<Option<FrameBounce>, RenderError>`; `None` when the frame adds
    none (bounce off, strength 0, unlit, nothing that bounces). Upload
    `atlas` (`atlas_width` 1,024 × `atlas_height` texels, RGBA32F,
    `NEAREST`, clamp) as `u_bounce_atlas` on its own unit, and set
    `u_bounce` true, `u_bounce_origin` = `origin`, `u_bounce_spacing` =
    `spacing`, `u_bounce_dims` = `dims` (ivec3), `u_bounce_strength` =
    `strength` on the main shader; with `None` set `u_bounce` false (the
    sampler still needs a unit). Rebuild only when the model, paint or
    lights change, or every frame when `follows_camera` is true. For a new
    `Exposure::Fixed` white point, `bounce.scaled(old_white / new_white)
    -> FrameBounce` (`G307`) is the bounce of every light scaled by that
    factor (bounce is linear in its lights): exact under `LampCut::Off`;
    otherwise a factor ≤ 1 may keep light past the new lamp reach (at
    most the cut) and a factor > 1 may lack up to factor × the cut. Draw
    with it at once and rebuild off the frame loop; non-finite or
    negative factor → 0. Building
    traces up to ~800,000 rays: do it off the frame loop with
    `options.threads = 0` (every core; the default is 1). Measured on a
    430,454-triangle model with 84 lamps: 70.6 s on one thread, 10.4 s
    on 20, the same atlas. Until it arrives the frame has no bounce
    light. Under a
    `FrameLens`, build it once from the fisheye camera and use it on every
    face. WebGL 2 run (headless Edge, SwiftShader; lit room, 256²): GPU vs
    CPU 0.075 levels mean, 0.19% of interior pixels over 1 level, max 24 —
    the CPU and GPU sample points differ by 0.01–0.03 px and the bounce is
    steep within ~0.001 units of a wall–floor contact. The shader formula
    itself matches the CPU exactly (tested). Lenses tested (same bounce for
    every lens), not run in WebGL.
  - Bounce built on the GPU instead:
    `PreparedModel::gpu_bounce_build(&model, &camera, &options) ->
    Result<Option<GpuBounceBuild>, RenderError>` packs the same scene
    (BVH, triangles, texture coordinates, texture pictures, lamps, probes)
    as `FloatTexture`s (RGBA32F) and one `ByteTexture` (RGBA8UI 2D array,
    `layers` deep). The host runs `GLSL_ES_300_BOUNCE_TRACE_FRAGMENT` then
    `GLSL_ES_300_BOUNCE_REDUCE_FRAGMENT` (both over
    `GLSL_ES_300_BOUNCE_BUILD_VERTEX`) once per `bounces` (bind `u_glow`
    and `u_glow_count` from `glow`/`glow_count`; 0 for a frame), ping-ponging two
    atlas targets; the last atlas is `u_bounce_atlas`, with every other
    uniform from `GpuBounceBuild::bounce`, nothing read back. The rustdoc
    on `GpuBounceBuild` lists every uniform. `None` where `frame_bounce`
    gives `None`, or past a 4,096 texture side (about 2 million
    triangles): build on the CPU then. Textures are sampled per hit as the
    CPU does; one past 16 picture layers (256 MiB) reflects its centroid
    colour. Measured (WebGL 2, headless Edge) against the CPU f64 build,
    over every probe texel: lit test room (512 triangles, 3,375 probes)
    max |d| 8.8e-7; Bancroft white-ceiling file (430,592 triangles, 3,192
    probes, 84 lamps, 10 picture layers) mean bias +1.07e-4 on a CPU mean
    of 0.2008, 0.035% of texels off by more than 5%, max 0.062, in-use
    flags identical. Time: 1.54 s on an Intel Arc Pro B50 (D3D11) plus
    0.73 s packing, against 10.2 s on 20 CPU threads; SwiftShader 287 s.
    The CPU build stays the oracle and the path for exports and the CLI.
  - Lines: `DrawData::lines: Vec<f32>`, two vertices per segment,
    `LINE_VERTEX_FLOATS` (18) per vertex — position 3, colour RGBA 4 (0–1),
    segment midpoint 3, two face normals 3 + 3, kind 1 (0 always drawn), shaded 1;
    `DrawData::line_bias` → `u_bias`. Draw as `GL_LINES` after the faces
    (and the AO composite) with `GLSL_ES_300_LINE_VERTEX` /
    `GLSL_ES_300_LINE_FRAGMENT` (`u_view`, `u_projection`, `u_eye`,
    `u_forward`, `u_orthographic`, `u_depth_range`, `u_crease_cos` = 1),
    depth `LEQUAL`, source-alpha blending. Any width, including 1:
    `GLSL_ES_300_WIDE_LINE_VERTEX` with the same fragment shader draws one
    instanced quad per segment — bind `lines` per-instance (divisor 1,
    stride 144 bytes: locations 0–6 as above for the first end, 7 second
    end @72, 8 its colour @84, 9 its first normal @112) and
    `drawArraysInstanced(TRIANGLE_STRIP, 0, 4, lines.len() / 36)`; extra
    uniforms `u_line_width` = `DrawData::line_width` (px, ≥ 1) and
    `u_viewport` (px). It covers the CPU frame's pixels (WebGL 2 against
    the CPU, widths 1–5: mean ≤ 0.12 levels, ≤ 0.07% of pixels > 8 off).
    `glLineWidth` above 1 is not portable, so `GL_LINES` is width 1 only.
    Under a render mode the faces come from `draws` as usual (in the box
    modes `Draw::mesh` indexes `AssembledModel::boxes`, and a mode with no
    faces has no draws); set `u_crease_cos` = `DrawData::crease_cos`.
    `DrawData::points: Vec<f32>` (same layout, midpoint = position) draw
    after the lines as `GL_POINTS` with the same shaders, `u_point_size` =
    `DrawData::point_size`. `DrawData::emissive` > 0 (ShadedIllustration
    only): redraw the opaque draws under an unlit `FrameLights` (scheme
    `None`), depth `EQUAL`, `glBlendFunc(GL_CONSTANT_COLOR, GL_ONE)` with
    the blend colour `emissive` in every channel, before the lines.
  - Tested against the CPU path: projection to 1e-5 NDC, and lighting for
    all 12 schemes × both light frames × both projections. Every shader has
    been compiled and run in WebGL 2 (headless Edge, SwiftShader) on a
    188k-triangle building: GPU and CPU differ by under 0.2 levels mean,
    with 0.12–0.32% of pixels (triangle edges) over 8 levels, shadows and
    occlusion on or off.
- `prc.model_tree() -> Result<Vec<ModelNode>, PrcError>`: the model-tree
  panel's rows, depth first (parent before children, children in file
  order), one per product occurrence the roots reach — hidden and
  suppressed subtrees included. `ModelNode` (`#[non_exhaustive]`): `name:
  Option<String>`, `name_from: NameSource::{Occurrence, Prototype, Part,
  Unnamed}` (the fallback order pdfcer applies; PRC names no display name —
  disclose a borrowed name, as `3d-tree` tags it), `parent: Option<usize>`
  (index in the list), `depth`, `file_structure`, `occurrence`, `hidden`
  (own graphics: Show clear or Removed — the stored default, which the
  panel opens on), `suppressed`, `drawn` (false when it or an ancestor is
  hidden or suppressed), `has_part`, `placements: Range<usize>` (the drawn
  placements of the node and its subtree, indexing `placements()` /
  `placements_with(any rule)` — same order). `label() -> String` is the
  name a row is listed under (`name`, or `occurrence F:I`). Toggling a node's visibility
  is a shell matter: drop that range from what you draw. Errors as
  `placements()`; a file storing no assembly tree (`prc.stores_tree()` false:
  a tessellation-only file, outside ISO 14739-1 but still drawn) lists an
  empty tree, not an error. CLI: `pdfcer 3d-tree IN --index N [--json]`.
  Fixture `fixtures/synthetic/prc/named-tree.prc`: parts named directly, by
  prototype and by part, one stored hidden and one suppressed.
- `AssembledModel::mesh_placements: Vec<usize>` (parallel to `meshes`) names
  each mesh's placement; `AssembledModel::tree: Vec<ModelNode>` is the model
  tree read in the same pass under the same `entity_overrides` (an override
  can hide a placement and shift the ranges `model_tree()` would give). Node
  `n` drew mesh `k` iff `n.placements.contains(&mesh_placements[k])`: hide,
  isolate or highlight by that test. A placement can draw no mesh (left out,
  or wire only) or several (one per colour). Both empty when `unplaced` is
  `Some`.
- **Model unit** (`G250`). `AssembledModel::units: Option<ModelUnits>`, also
  `PrcFile::units() -> Result<Option<ModelUnits>, PrcError>`, from the model
  file [ISO 14739-1 WD 7.3.3]. `ModelUnits` (`#[non_exhaustive]`, `Copy`):
  `mm_per_unit: f64` (1.0 = millimetres, 25.4 = inches) and `from_cad_file:
  bool`. `true` means the file says the unit came from the CAD system and is
  fit for measurement ("unit as exported"); `false` means an exporter's
  default ("unit assumed"). `None` when the file stores no model file or the
  unit is not a positive finite number. pdfcer's own PRC writer always
  writes `from_cad_file: true`; a glTF import is metres (`1000.0`). CLI:
  `3d-mesh` prints the unit, since STL and OBJ store none.
- **Showing a stored-hidden part.** `AssembleOptions::stored_visibility:
  StoredVisibility::{Honour (default), DrawAll}` (`Copy`, `Hash`,
  `#[non_exhaustive]`, re-exported at the crate root). `DrawAll` also places
  occurrences stored hidden or suppressed, so their nodes' ranges are no
  longer empty; `ModelNode::drawn` still reports the stored state, so start
  with those nodes' meshes hidden and let the operator show them. Entities
  hidden inside a part (by the part or an entity reference) stay hidden.
  CLI: `3d-render` / `3d-mesh --draw-hidden`.
- `Placement::triangle_colours(&mesh) -> Option<Vec<Option<[f64; 4]>>>`: per
  triangle of that placement's (untransformed) mesh, the colour when faces
  carry their own style (`TESS_Face` line attributes, taking part in the same
  inheritance); `None` = every triangle is `colour`. Draw by splitting the
  mesh into one mesh per distinct colour, as `3d-render` does. Not read yet
  for compressed (`Compressed { mesh: Some(..) }`) meshes.
- `Camera { eye, target, up, projection }`; `Projection::Perspective { fov_y }`
  (degrees) or `Orthographic { height }` (model units). `Camera::fit_meshes`
  frames every vertex as seen along `direction` (about 5% clear on each side
  of the limiting axis), aimed at the middle of the projected model; it errs
  `Camera` when there is no vertex.
  `Projection::Fisheye { fov, mapping: FisheyeMapping }` (`G268`) is a
  curved lens: `fov` is degrees across the picture's **height** (as
  `fov_y`), above 0 and up to 360 for `FisheyeMapping::Equidistant` (r =
  f·θ; pixels past 180° off the axis are the background colour and have
  no ray), below 360 for `Stereographic` (r = 2f·tan(θ/2); always fills
  the frame), exactly 360 for `Equirectangular` (the 360° panorama photo
  viewers open to look around in: pixel (x, y) of a w × h picture looks
  along longitude λ = (x/w − 0.5)·2π, latitude φ = (0.5 − y/h)·π,
  direction [cos φ sin λ, sin φ, cos φ cos λ] in the camera's right, up,
  forward basis; 2:1 recommended, not enforced; every pixel has a ray;
  lines crossing the seam behind the eye are cut there); anything else is
  `RenderError::FisheyeField { mapping }`. `FisheyeMapping` is
  `#[non_exhaustive]`.
  `Projection::Panorama { horizontal, vertical, pitch, mapping:
  PanoramaMapping }` (`G338`) is part of that sphere: longitude
  λ = (x/w − 0.5)·horizontal across, latitude centred on `pitch` (degrees
  above the horizon) spanning `vertical` down. `horizontal` is above 0 and
  at most 360, `vertical` above 0 and at most 180. Under
  `PanoramaMapping::Equirectangular` (default) rows are evenly spaced in
  latitude and a band past a pole is moved back to stop at it (the
  centre clamped to ±(90 − vertical/2)); under `Cylindrical` rows are
  evenly spaced in tan(latitude), so verticals stay straight, and a band
  reaching a pole (|pitch| + vertical/2 ≥ 90) is refused. Anything else
  is `RenderError::PanoramaField { mapping }`. Only the strip is drawn:
  the cube faces no band pixel looks through are skipped, a band within
  90° of the look direction is one planar face, and `MAX_RENDER_PIXELS`
  counts the strip's own `width × height`. Square pixels when
  `width / height = horizontal / vertical` (equirectangular). 360 × 180
  at pitch 0 equirectangular draws pixel for pixel what the
  `Fisheye { 360, Equirectangular }` sphere draws. `FrameLens::new`
  (the GPU lens) accepts only that whole band and errs `Camera` for any
  other; a partial band is drawn by the CPU renderer. `PanoramaMapping`
  and `PanoramaTilt` are `#[non_exhaustive]`.
  `render_model` / `render_coloured` draw it with lights, shadows, AO,
  gloss, lines and points following the lens. `Projection` is not
  `#[non_exhaustive]`: a shell matching it exhaustively must add the arm.
  `camera.depth_range` for a fisheye is the model's distance span around
  the eye; `camera.projection_matrix` errs `Camera` (no matrix is a lens;
  use `FrameLens`). `ThreeDSavedView::from_camera` returns `None` for a
  fisheye (a PDF 3D view's `/P /Subtype` is only `O` or `P`, ISO 32000-1
  Table 305). `Camera::fit(&Bounds, ..)` frames the
  box's eight corners instead (looser in oblique views; cheap for a huge
  model). Move `eye` afterwards to orbit. `Camera::fit_coloured(meshes,
  colours, ..)` and `Bounds::of_coloured(meshes, colours)` take the
  `render_coloured` colours and skip a mesh whose colour has alpha 0 (it is
  not drawn); use them when drawing in model colours
  (`AssembledModel::colours`), as `default_view_camera` and `3d-render` do,
  so a clear distant mesh does not shrink the visible model. `fit_meshes` /
  `of` are the same with no colours.
- `RenderError::Size` past `MAX_RENDER_PIXELS` (64M) or a zero side;
  `RenderError::Camera` for a degenerate or non-finite camera;
  `RenderError::FisheyeField { mapping }` for a fisheye field its mapping
  does not draw; `RenderError::OutsideLens` from `ray_through` outside the
  picture circle;
  `RenderError::LightGain` for a `light_gain` that is not finite or is
  outside 0.25..=4;
  `RenderError::Sun(reason)` for an aimed sun out of range (see Aimed sun);
  `RenderError::TooMuchWork { limit }` when the frame's triangles would
  test more than `MAX_RENDER_PIXEL_TESTS` pixel and texel centres (image
  plus shadow maps, refused before drawing). Non-finite vertices and
  out-of-range indices are skipped, not errors, and do not count toward
  `Bounds::of` or a fit. A fit keeps the eye at least 2^-30 of the target's
  largest coordinate away, so the view direction survives f64 rounding; a
  small model far from the origin is then framed smaller in perspective.
- Inferred content a shell must disclose: a `Compressed { mesh: Some(..) }`
  was rebuilt by pdfcer's reconstruction of an undocumented encoding, and
  `placements()` failing means meshes are drawn unplaced. `pdfcer 3d-render`
  and `3d-mesh` print both notes; copy their wording.
- **Best-fit compressed meshes.** A compressed mesh no exact rebuild fits
  is retried by a deep search that takes the first geometry consuming
  every stored array and normal with every planar face flat; another
  geometry may fit as well (common where a producer quantises an apex
  exactly onto its edge's line, which keeps no trace of its fold).
  `Compressed { best_fit: true, .. }` marks one; `AssembledModel::best_fit:
  usize` counts the placed meshes so rebuilt. **Disclose it** — `3d-render`
  and `3d-mesh` print `note: N of those were rebuilt by a best-fit search:
  the shape uses every stored number, but the file may admit another, so a
  small detail can differ (`--mesh-fit unique` leaves them out)`.
  `AssembleOptions::mesh_fit: MeshFit::{BestFit (default), Unique, Partial,
  Continue}` (`Copy`, `Hash`, `#[non_exhaustive]`, re-exported at the crate
  root) — offer it as a setting; each step up draws everything the one
  below does. `Unique` leaves best-fit meshes out with the reason `only a
  best-fit search rebuilds it, and the strict mesh-fit setting draws unique
  fits only`.
- A `Compressed { mesh: None, not_rebuilt: Some(why), .. }` is left out;
  `why` is a sentence fit to show. The CLI prints one
  `note: N compressed mesh(es) left out: <why>` per distinct reason.
- **Partial compressed meshes.** A mesh no fit rebuilds still carries
  `Compressed { partial: Some(PartialMesh), .. }` when at least a seed
  triangle decoded: `mesh.triangles[..sound]` decoded before the arrays
  stopped fitting, the rest came from a forgiving walk that lets an edge
  carry more than two triangles and stops when the points run out or a
  triangle reaches more than the sound part's diagonal outside its box;
  `total` is the entity's triangle count, `why` the sentence the strict
  rebuild gave; `sound_mesh()` cuts every per-triangle array back to the
  sound prefix. `MeshFit::Partial` draws the sound prefix, `Continue` the
  whole decode; under either the mesh leaves `left_out_parts` and
  `skipped_why` for `AssembledModel::partial: usize`, `partial_triangles:
  (drawn, total)` summed over such meshes, `partial_why: Vec<(String,
  usize)>` and `partial_parts: Vec<String>` (named as `best_fit_parts`
  is). **Disclose it** — the shape past the first inconsistency is a
  reading the file does not confirm. The CLI prints `note: N compressed
  mesh(es) no fit rebuilds are drawn in part (K of T triangles); the file
  does not confirm the shape past where its arrays stopped fitting, so a
  detail can be wrong or missing`, one `note: N of those stopped fitting
  because <why>` per reason, and `note: parts drawn by a partial mesh (K):
  ...`. Fixture: `fixtures/synthetic/prc/partial.prc` (four triangles,
  the fourth on an edge already carrying two; 3 sound, 4 continued).
- **Which parts.** `AssembledModel::left_out_parts` and `best_fit_parts:
  Vec<String>` name the parts drawing a left-out or a best-fit mesh: the
  deepest tree node holding each such placement, by `ModelNode::label()`
  (its name, or `occurrence F:I`), in tree order; a label `N` nodes share
  is listed once as `label xN`. Empty when nothing qualifies or the tree
  cannot be read. Show them beside the counts; the CLI prints
  `note: parts missing a left-out mesh (K): A, B x2` and
  `note: parts drawn by a best-fit mesh (K): ...`.
- CLI: `3d-mesh -o FILE.stl|.obj`, `3d-render -o FILE.png [--view iso|front|..]
  [--up x|y|z] [--eye X,Y,Z] [--target X,Y,Z] [--ortho] [--fov DEG]
  [--lens flat|equidistant|stereographic|equirectangular] [--360]
  [--style-alpha zero-unset|style|multiply] [--texture-origin bottom|top]
  [--texture-wrap-base zero|one] [--texture-pictures structure|header]
  [--mesh-fit best|unique|partial|continue]`; `3d-mesh` also takes
  `--mesh-fit`.
- Test models: `fixtures/synthetic/prc/coloured.prc` — a square defined in one
  file structure, placed at x 0, 2 and 4 from another whose globals hold
  the colours: opaque red, translucent blue (texture over an alpha-0
  material), and uncoloured. `fixtures/synthetic/prc/textured.prc` — a unit
  square carrying a 2x2 raw-RGB picture (red, green / blue, white from the
  top), mapped by stored coordinates.

#### Building a PRC model: `write_prc` and glTF import (`pdfcer-3d`, no feature gate)

`write_prc(&MeshScene) -> Result<PrcWriteReport, PrcWriteError>` writes a
single-file-structure PRC stream for a 3D annotation's `/Subtype /PRC`
stream; layout in `ARCHITECTURE.md` decision 210.

- `MeshScene { nodes, roots, meshes, materials, textures, units_in_mm,
  lights: Vec<ModelLight> }` (`Default`;
  fields public). Nodes form a forest: `SceneNode { name, matrix: Option<[f64;
  16]> (column-major, bottom row 0 0 0 1), mesh, children }`; several roots
  are written under an unnamed root. Each node becomes a named
  `ProductOccurrence` (what a viewer's model tree lists), each mesh a part.
  `ScenePrimitive { positions, normals (empty = writer computes flat
  normals), triangles: Vec<[u32; 3]> (CCW), material, uvs }`. `SceneMaterial {
  name, rgba, texture: Option<usize>, emissive: [f64; 3] }`: `rgba` is
  sRGB-encoded 0–1 with opacity; opacity below 1 writes a transparent
  style, so a see-through material stays see-through. A non-black
  `emissive` (sRGB 0–1; `read_gltf` fills it from `emissiveFactor`) is
  written as the material's emissive colour, through a material style, and
  reads back as `AssembledModel::finishes`; a textured material's primitive
  with no `uvs` draws its base colour without the glow. Specular and
  shininess are not written.
- Textures: `SceneTexture { image (a whole PNG or JPEG file, stored as is),
  wrap: [TextureWrap; 2] (u, v), alpha (the picture's alpha multiplies
  opacity; otherwise colour only) }` (`Default`). A textured material
  multiplies `rgba` by the picture over the primitive's `uvs` (one per
  position; (0, 0) the picture's bottom-left). `uvs` under an untextured
  material are ignored; a textured material over a primitive with no `uvs`
  draws its base colour.
- `PrcWriteReport { prc, triangles, flat_normals, empty_primitives,
  textured }`; disclose the middle two, and `textured` (primitives written
  with a picture) when non-zero. `PrcWriteError` (`#[non_exhaustive]`):
  `Empty`, `BadIndex { what, index }` (including a missing texture or a
  `uvs` count unequal to `positions`), `NotATree(why)` (two parents, a
  parented root, a root listed twice, nesting beyond `MAX_DEPTH` 64 counting
  a root as 1, the depth `PrcFile` reads back), `BadNumber(what)` (including
  a non-finite `emissive`, named `emissive colour`),
  `TooLarge`, `BadTexture { index }` (not a PNG or JPEG whose size reads, or one
  0 pixels wide or high).
- `read_gltf(data, &mut resolve, GltfOptions) -> Result<GltfImport,
  GltfError>` reads a `.gltf` text or `.glb` into a `MeshScene` in metres
  (`units_in_mm` 1000). The engine opens no files: `resolve(uri) ->
  Option<Vec<u8>>` gets each external buffer's and image's percent-decoded
  relative URI;
  refuse absolute paths, `..` and anything with `:`, and read only a file
  whose real path (links followed) is inside the model's folder (the CLI
  does all four, and refuses the whole conversion, naming the resource,
  when a link leads out). `data:` and GLB buffers need no resolver; a
  `data:` payload's `%XX` escapes are resolved before base64 (RFC 2397 §3).
- `GltfOptions` (`#[non_exhaustive]`, `Default`; set fields on a default)
  holds the readings files differ on — offer each as a setting:
  `colours: GltfColours::{Linear (default: glTF's linear base colour
  encoded with the sRGB transfer function, no profile conversion),
  AsStored}`; `up_axis: GltfUpAxis::{ZUp (default: +Y up turned to +Z up
  on the root placements), AsStored}`; `occlusion: GltfOcclusion::{Bake
  (default), Drop}`; `lights: GltfLights::{Exposure (default), Normalise, Stored,
  Drop}`.
- `GltfLights` (`#[non_exhaustive]`) — `KHR_lights_punctual` lights placed
  by their nodes into `MeshScene::lights` (written as PRC 741 with 731-734;). glTF intensities are physical
  (candela, lux) where PRC's are 0-1 colours with attenuation, so the
  scaled modes multiply every light by one factor and add a 20% ambient
  light (glTF has none), both `inferred` lines. `Exposure` meters the
  factor like a camera's automatic exposure: the summed light on up to
  20,000 sampled triangles (inverse square, inside a spot's cone, no
  occlusion or facing), with the area-weighted median of the lit ones put
  at 80%; it suits lamps spread room by room, and falls back to
  `Normalise` with a `notes` line when nothing is lit. `Normalise` lights
  the model's centre to 80% with all lights together, which leaves each of
  many spread lamps dim. In both, a point or spot light counts as no
  nearer than 5% of the diagonal. `Stored` keeps the values: candela as the inverse-square
  attenuation `1 / candela`, lux as a directional intensity, no ambient.
  `Drop` reads none and says how many were left out in `notes`. A glTF
  `range` is not carried (a note). CLI: `3d-convert` / `3d-embed
  --gltf-lights exposure|normalise|stored|drop`, and `--light
  kind[:params][:RRGGBB[:INTENSITY]]` (repeatable; `ambient`,
  `point:X,Y,Z`, `directional:DX,DY,DZ`, `spot:X,Y,Z:DX,DY,DZ:DEGREES`) to
  add lights to a converted model; `3d-embed --lighting auto` names the
  CAD scheme for a converted model only when it has no lights.
- `GltfOcclusion` (`#[non_exhaustive]`) — PRC has no occlusion map
  (glTF 2.0 §3.9.3). `Bake` multiplies `1 + strength × (R − 1)` into the
  base-colour texels in linear light, or into a synthesised texture of the
  base-colour factor when the material has none; the result is a new PNG
  at the larger of the two pictures' sizes. It darkens direct light too
  (glTF's darkens ambient only), so it is an `inferred` line. It is a note,
  not a bake, when the two textures differ in `texCoord`, transform or
  wrap, or the build lacks the `textures` feature. `Drop` leaves it out
  with a note.
- `GltfImport { scene, notes, inferred }`: show every `notes` line (what was
  dropped: a base-colour texture that cannot be drawn (no PNG/JPEG source,
  an unreadable image, no `TEXCOORD_n`), an occlusion map not baked,
  points/lines, skins and morphs at rest pose (a node whose mesh has
  non-empty primitive `targets` counts as morphed), a bad primitive (including an
  accessor holding a NaN or infinity: `accessor N holds a number that is
  not finite`, only that primitive skipped), animations, `COLOR_0` vertex
  colours (counted), a `primitive.material` that does not exist (drawn in
  the default white), nodes naming a mesh that does not exist (counted), a second
  scene, a `scene` index that does not exist (scene 0 is drawn and the note
  names both), a root the scene lists again (counted; each root is drawn and
  turned once), no scene, and one aggregate `materials: …` line counting normal
  maps, metallic-roughness maps and emission, which PRC's diffuse-only
  material cannot carry) and every `inferred` line (an occlusion bake; an
  `alphaMode` MASK material cut out by its texture's alpha, thresholded to
  0/255 against `alphaCutoff` with material alpha set to 1 and texture
  alpha kept; an untextured MASK material drawn wholly opaque or invisible
  against its cutoff). Base-colour textures are carried:
  `KHR_texture_transform` is applied, v is flipped to the bottom-left
  origin, sampler wrap modes kept, and texture alpha used under BLEND and a
  cut MASK. A texture is stored as read unless it is baked; identical
  bakes share one texture.
  Memory ceilings per import, each a `notes` line when hit: 4·10^7
  accessor components over every read (re-reading one accessor pays
  again; the primitive is skipped, `accessor N would pass the import's
  limit of … components read`), 512 MiB of image files over every
  `images` entry (each entry pays for its copy; later textures `dropped:
  the import's limit on image bytes is reached`), and 1 GiB of pictures in
  `scene.textures` (`texture dropped: the import's limit of … bytes of
  scene textures is reached`). The JSON is capped at
  `pdfcer_json::MAX_VALUES` values (an error, below).
  `GltfError` (`#[non_exhaustive]`): `NotGltf(why)` (including
  `asset.minVersion` other than "2.0", glTF 2.0 §3.2), `Json` (its
  `JsonError::kind` is `JsonErrorKind::{Malformed, TooDeep,
  TooManyValues}`),
  `RequiredExtension(name)` (only `KHR_mesh_quantization` and
  `KHR_texture_transform` are honoured),
  `Buffer { index, why }`. One bad primitive is a note, not an error.
- CLI: `3d-convert <model.gltf|.glb> -o out.prc [--gltf-colours
  linear|as-stored] [--gltf-up z|as-stored] [--gltf-occlusion bake|drop]`;
  `3d-embed --model x.glb` converts first and takes the same three flags.
  Both print `note:` / `inferred:` lines — copy that wording.

### 12.3 Optional-content layers

```rust
use pdfcer_core::layers::{read_layers, read_layers_with, list_layers, LayerScan};

let layers = read_layers(&doc);                 // layers.rs (full CatalogAndPages scan)
for l in &layers.layers {                        // Layer — layers.rs
    let name = &l.name;
    let on   = l.visible_by_default;             // — INITIAL /D state only
    let locked = l.locked;                        // — a UI hint, NOT enforced
    let _ = (l.radio_group, l.in_default_config, l.in_order);  //,,
    // Seed a properties window with the values set_layer_properties takes:
    // Option<LayerOutputState> / Option<LayerIntent>, None = a value pdfcer cannot name.
    // print/export are WhenVisible unless a /D /AS entry with the matching
    // /Event and /Category lists the layer (§8.11.4.4).
    let _ = (l.print, l.export, l.intent_kind);
}
let _ = (&layers.order, &layers.radio_groups, &layers.config_name, &layers.diagnostics);
```

`Layers`, `#[non_exhaustive]`. `OrderNode` (the `/D /Order`
tree, for a nested layers panel). `LayerDiagnostics` with
`is_faithful()`. `LayerScan`, `LayerSource`.
`list_layers` is the convenience form. Caps: `MAX_LAYERS`,
`MAX_ORDER_DEPTH`, `MAX_ORDER_NODES`, `MAX_RESOURCE_NODES`.

The visibility algebra lives in `annot`:
`optional_content_default_off(&graph)` — `annot.rs` — is the
**print/export-correct** OFF set. `oc_is_hidden(&graph, ocg, &off_set)` —
`annot.rs`. `oc_object_is_hidden(&graph, &oc_value, &off_set)` takes the
`/OC` value as written (a reference or an in-place membership dictionary);
`is_ocmd(&graph, &dict)`. `apply_view_usage(&graph, …)` — `annot.rs` — refines
that for **on-screen View only**. `MAX_VE_DEPTH` — `annot.rs`.
`pdfcer_model::optional_content::group_id(&graph, id)` follows a reference
chain to the group it names; `oc_value_groups(&graph, &oc_value)` lists every
group an `/OC` value names (`/OCGs` and `/VE`, referenced or in place).
Annotations: `Annotation::oc` is the referenced `/OC`, `oc_in_place` the
in-place membership dictionary; `annot.oc_hidden(&graph, &off)` covers both
and is what a shell should call.

### 12.4 Annotations

```rust
use pdfcer_annot::annot::{page_annotations, page_annotations_with, Annotation, Appearance};
use pdfcer_model::page_tree::pages_in;

for page in &pages_in(&doc)? {
    for a in page_annotations(&doc, page.id) {       // annot.rs
        if let Some(rect) = a.rect {                  // PDF USER SPACE, y-UP, points
            draw_marker(rect);
        }
        let _ = (a.subtype_label(), a.is_widget(), a.contents.as_deref(), a.title.as_deref());
    }
}
```

`Annotation` — `annot.rs`: `id`, `subtype`, `rect: Option<Rect>`,
`flags: AnnotFlags`, `appearance: Appearance`, `is_popup`, `contents`,
`title` (conventionally the author, Table 170), `mod_date` (**raw and
unparsed** — §12.5.2 requires accepting any format), `oc`, `popup`,
`in_reply_to`, `reply_type`, and — **`Pass 255.0`** — the point geometry a
shell draws reshape anchors from: `vertices: Option<Vec<(f64, f64)>>`
(`/Vertices`, Polygon/PolyLine; for a cloud these are the PRE-bulge
vertices), `line: Option<[(f64, f64); 2]>` (`/L`, Line — populated for a ce
dimension too), `ink_list: Option<Vec<Vec<(f64, f64)>>>` (`/InkList`, one
inner vec per stroke; read-only geometry — per-point ink editing is refused
by name). Each is read whenever its key is present regardless of subtype;
absent → `None`, never an empty list.
`border_dash: Option<annot_author::BorderDash>` (`/BS`, §12.5.4 Table 166;
read with `BorderDash::pattern()`) is the dashed-border pattern restyle,
resize, reshape and paste preserve: `/S /D` alone reads as `[3]`, a `/D`
array without `/S` reads as that pattern, any other style is `None`; with no
`/BS`, `/Border`'s fourth element is the dash (Table 164).
`rich_contents: Option<RichText>` is `/RC` (Table 170, §12.7.3.4), the
comment's XHTML rich-text twin of `contents`: `RichText::Inline(String)` for
a text string, `RichText::Stream(ObjId)` for a text stream (§7.9.3). Resolve
either form with `annot::rich_text_in(graph, source, &rich) -> Option<String>`
(decodes the stream's filters, then the text-string encoding).
`default_style: Option<String>` is `/DS`, the CSS default style. Both are
read for every subtype and can disagree with `contents`; they are reported as
the file carries them. `AnnotFlags::locked_contents()` (bit 10,
value **512**) joined `locked()` (bit 8, 128) — two gates, see part 2 §1.15.
**`Pass 155.2` (`pdfcer-gui` request 2026-09-07) added the ORIENTATION**, which
nothing on this struct carried before — so no shell could show an annotation's
angle, type into it, or draw a selection outline that followed the object:

* `appearance_matrix: Option<[f64; 6]>` — the `/Matrix` of the **selected**
  appearance stream (Table 95), **raw**. Raw for `color`'s reason, given back
  to pdfcer by the requester: a shell handed six numbers can tell a rotation
  from a skew and disclose the difference; one handed `Option<f64>` cannot
  separate *"not rotated"* from *"rotated in a way we declined to describe"*.
  §12.5.2 requires `/Rect` upright, so **this is the only place an
  annotation's orientation exists**. `None` when there is no selected normal
  appearance, or the stream's `/Matrix` is absent or malformed — the last two
  collapse deliberately, because Table 95 gives both the identity and that is
  what `pdfcer-render` paints with.
* `appearance_rotation_degrees() -> Option<f64>` — the **effective** angle,
  anticlockwise in `(−180, 180]` — **SIGNED, and pdfcer's other rotation
  reader is not: `WidgetRotation::was`/`::now` are `[0, 360)`.** The two
  differ for a real reason (`/MK /R` is a stored declaration pdfcer
  normalises; this decomposes a matrix through `atan2`, and forcing it
  positive would make a 1° clockwise nudge read as `359`), but a consumer who
  learns one and generalises to the other is wrong about **every clockwise
  angle** — `pdfcer-gui` did exactly that within an hour of this shipping and
  every turned markup reported itself upright, with 3,860 of their in-process
  tests green. Want `[0, 360)`? `θ.rem_euclid(360.0)`, at the boundary where
  the convention changes. pdfcer deliberately ships no second accessor: two
  functions answering *"what angle is this"* is the `R243` shape.
  `Some(0.0)` where the field is `None` but
  there IS an appearance (Table 95's default), so an ordinary unrotated
  annotation reads as `0°` rather than as a blank. `None` for a shear, a
  mirror or a non-uniform scale: **those are not angles**, and a confident
  wrong number here would be seeded into a properties field the operator is
  about to commit. Both this and `EditSession::set_annotation_rotation` go
  through `annot::rotation_degrees([f64; 6])` — **one function, because the
  reader seeds the field the writer commits, and a tolerance's worth of
  disagreement would move the object on an unedited Enter.**

★ **The placement is a `pdfcer-render` function, not a field**:
`pdfcer_render::annot::appearance_placement(&DocumentView, &Annotation) ->
Option<[(f64, f64); 4]>` returns the `/BBox` corners after §12.5.5's full
algorithm, in default user space, in `/BBox` corner order (LL, LR, UR, UL
*of the artwork*, not of the screen). That is where a **selection outline**, a
**rotate grip** and a **hit test** belong; all three are otherwise computed
from `/Rect`, which §12.5.2 forces upright and is therefore wrong on every
turned annotation. `None` for no `/Rect`, no reachable appearance stream, no
readable `/BBox`, or a degenerate transformed box (step (b) singular).
The quad ignores `NoRotate` / `NoZoom` (and a `/Text` annotation's implied
both, §12.5.6.4): they act on the page-to-device transform, which this
function never sees. The renderer keeps such an appearance upright and at
100% size, pivoted on the `/Rect` upper-left corner (§12.5.3); a shell
drawing an outline on a turned page, or at a zoom with `NoZoom`, applies
that same pivot to the quad.

**`/F` IS NOW WRITABLE (2026-09-08).** `AnnotFlags` carried eight read
accessors and no writer — `EditSession::set_annotation_flags` is the other
half. Until it existed an operator could see a markup was hidden and not
un-hide it, and **could not lock anything**, so pdfcer's own Locked gate was
unreachable from pdfcer. ★ Four transform verbs (`move_annotation`,
`resize_annotation`, `rotate_annotation`, `set_annotation_rotation`) **also
ignored the Locked flag until that date**, while `set_markup_style`,
`reshape_annotation` and the deletion guards honoured it — so a Locked markup
could not be recoloured and could be dragged anywhere, which is inverted from
Table 165 bit 8's own words (*"including position and size"*). Both halves
fixed together. `LockedContents` (bit 10) deliberately still does **not**
block a transform: it guards the text.

**Five verbs documented `EditError::DocumentEncrypted` and none enforced it**
until the same date — `rotate_annotation`, `set_annotation_rotation`,
`resize_annotation`, `move_annotation`, `set_markup_note`. They do now, and
the guard is placed **before** subtype routing, so an encrypted document is
named as such rather than being answered with *"use rotate_widget instead"*.

Methods: `is_widget()`, `is_group_subordinate()`,
`effective_reply_type()`, `subtype_label()`,
`appearance_rotation_degrees()`.
`AnnotFlags(pub u32)`, `Appearance`, `ReplyType`.
`page_annotations_with` takes a `MissingAppearanceState` policy.

**`forms::Widget` — the `/MK` colour pair, both directions (2026-09-08).**
`::background` (`/MK` `/BG`) and the NEW `::border_color` (`/MK` `/BC`), each
`Option<MkColor>` with the three-state contract: `None` = key absent,
`Some(MkColor::None)` = Table 189's empty array *stating* no colour,
DeviceCMYK never pre-converted. ★ Until this date **read and write sat on
opposite keys of one dictionary**: pdfcer WROTE `/BC` (hard-coded black, never
settable) and never read it, READ `/BG` and never wrote it, so neither
round-tripped. Write side: `WidgetEdit::{background, border_color}`, now
`Option<MkColorEdit>` so a key can be REMOVED as well as set (`Pass 308.3`),
and `MkColor::to_array()`, the exact inverse of `from_array`. CLI:
`edit-widget --background/--border-color`, taking `none` (the empty array) and
`unset` (remove the key) as different words, plus the same two flags on all
five `add-*` verbs (`Pass 308.1`); `list-fields --widgets` prints both.
★ **RETIRED 2026-09-15.** This paragraph ended:
~~"⚠️ pdfcer's own renderer does not paint `/MK` colours (R43,
named-not-painted) — the value is in the file for viewers that honour it."~~
`Pass 308.0` bakes both colours into the `/AP`, so pdfcer paints them like
anything else and a colour-only edit redraws. R43 still holds in general —
pdfcer does not reconstruct an appearance from `/MK` at DISPLAY time; what
changed is that the appearance BUILDER now takes the colour, per call site, so
a fill is untouched.

**`annot_author::CheckStyle` (2026-09-08).** Six check-box/radio glyphs —
`Check` `Cross` `Star` `Circle` `Square` `Diamond`, default `Check` — with
`mk_caption_char()` / `from_mk_caption_char()` / `parse()` / `as_str()` /
`all()`. The `/MK` `/CA` characters (`4 8 H l n u`) come from Adobe's own
`ZapfDingbats.afm` and the Adobe Glyph List. ★★ pdfcer **draws each as vector
artwork** rather than selecting a ZapfDingbats font as Acrobat does — Acrobat
and Reader have a recurring bug failing to resolve that font, which leaves the
box blank; paths need none. `/MK` `/CA` is written anyway, both for interop
and because pdfcer's own resize recovers the style from it.
`from_mk_caption_char` returns `None` for an unrecognised character rather
than defaulting, because Table 189 constrains `/CA` not at all.
`need_appearances(&graph)` checks `/AcroForm /NeedAppearances`.
`MAX_ANNOTS_PER_PAGE` = 1,000,000.

**Coordinates:** `annot.rs` — *"The `/Rect` in default user space,
normalised per §7.9.5."* y-UP, points, **not flipped**, **not** adjusted for
`crop_box` or `rotate`.

**★★ `Annotation` still has NO `/Dest` and NO `/A` field**, and that is
deliberate — but as of `Pass 222.0` **it no longer means links are
unreachable.** The previous wording of this section said *"clickable
hyperlinks are therefore not available"* and told you to read the raw
dict, map `ObjId`s through `page_slots`, and implement fit-style parsing
yourself. **That is obsolete. Do not do it.** The resolution is now
public and is the same code the bookmarks panel uses.

```rust
use pdfcer_annot::annot::page_link_destinations;
use pdfcer_annot::outline::{Destination, DestinationReader, DestView};

// Built ONCE per document. It flattens both named-destination
// namespaces and the page map — O(document) — so building one per page
// walks the page tree once per page.
let reader = DestinationReader::new(&doc);          // outline.rs

for page in &pages_in(&doc)? {
    let found = page_link_destinations(&doc, page.id, &reader);   // annot.rs
    for link in &found.links {
        // Hit-test on `link.rect`; navigate on `link.destination`.
        if let Destination::Page { page_index, view } = &link.destination {
            go_to(*page_index, view);        // page_index is ALREADY 0-based
        }
    }
    // Links carrying NEITHER /Dest nor /A — clickable, and able to do
    // nothing. Counted, never dropped, so that "no links" and "all the
    // links are broken" stay distinguishable.
    let _ = found.links_without_destination;
}
```

`DestinationReader` — `outline.rs`, with `new`,
`page_tree_error()`, `named_destination_count()`,
`destination(&graph, carrier_dict)`, and
`destination_with_diagnostics` when you want the
`OutlineDiagnostics` the read produced.

`named_destinations(&graph) -> Vec<(Vec<u8>, Option<Destination>)>`
lists every name both §12.3.2.3 namespaces define, after the resolver's
collision merge (the name tree wins), sorted byte-wise, with
`named_destination_count()` entries. Each name is resolved as a link
naming it would be. `None` means the name's defined value is not a
destination; the name is still listed, because `LinkTarget::Named` accepts
it. Build the drop-down for a named link target from this list; show a
name with `String::from_utf8_lossy`, and pass its bytes back unchanged.

`named(&graph, name: &[u8]) -> Option<Destination>` resolves **one** name
exactly as its `named_destinations` entry is resolved, without resolving
the rest. `None` when neither namespace defines the name, or its value is
not a destination. Use it for a `/GoToR` `/D` string (§12.6.4.3): open the
target file, build its reader, look the name up there. Do not synthesise a
`/Dest` carrier for `destination` instead.

`page_link_destinations(&graph, page_id, &reader)` — `annot.rs` →
`PageLinks` (`links: Vec<LinkDestination>`,
`links_without_destination: usize`). `LinkDestination` carries
`annots_index` (the `/Annots` position — **not** its position in
`links`), `id`, `rect`, `destination`.

`Annotation::destination(&graph, &reader)` — `annot.rs` — resolves a
**single** annotation, including a `/Widget` pushbutton's `/A`. It needs
`Annotation::id`, so a dictionary written directly into `/Annots` (legal,
rare) returns `None` indistinguishably from "carries no destination".
`page_link_destinations` has no such blind spot; prefer it whenever
completeness matters.

**★ The five variants are the disclosure, and four of them are not
`None`.** Only `Destination::Page` is navigable. `UnmappedPage` (a target
that is not a page in this tree — the residue of a page delete), `Named`
(a name neither namespace defines), `Remote` (`/GoToR`, another file —
**never** resolved against this document's names, by design) and
`NonNavigation` (`/URI`, `/Launch`, `/JavaScript`, … — *recognised and
disclosed, never executed*) each say something a viewer should tell the
operator. Collapsing them into "no link here" reports a document full of
working links as empty; collapsing them into a page jump lies about where
it goes.

**`Annotation::action_type` is unchanged** and is still the `/S` name
only. That is the right disclosure for an inventory and costs nothing to
read; this is the separate, expensive question of where the action
*points*.

`pageops::references::DestinationResolver` still exists and still answers
a **different** question — "which page object does this reference, for
the delete/extract dangling census" — discarding the view parameters on
the way. Use `DestinationReader` for anything that navigates.
`DestinationResolver` — `pageops/references.rs`, with `new`,
`named_count`, `names_targeting`, `resolve_destination`,
`resolve_target`. Also `census_dangling` → `DanglingReport`
, useful for a document-health panel.

### 12.5 Signatures — census, coverage, and (`Pass 10.1`) integrity verification

```rust
let census = pdfcer_sign::signature::census(&doc);              // signature.rs
let cov = pdfcer_sign::signature::byte_range_coverage(&doc, /* … */);  // signature.rs
// Pass 10.1 — verification. `bytes` is the FILE the graph was loaded from
// (`Document::bytes()`); the digest is over those bytes, not over objects.
let verdicts = pdfcer_sign::signature::verify_all(&doc.view(), doc.bytes());
let one = pdfcer_sign::signature::verify(&doc.view(), doc.bytes(), 0);   // Option<SignatureVerdict>
```

`SignatureCensus`, `SignatureImpact`, `ImpactBasis`,
`SaveMode`, `ByteRangeCoverage`. This tells you what signing
state a document is in and what a save would do to it — enough for a
warning banner.

**`verify_all` / `verify` (`signature_verify.rs`, re-exported from
`signature`).** One `SignatureVerdict` per `/FT /Sig` field with a `/V`, in
`byte_range_coverage`'s order, carrying **three independent facts** that a
shell must keep apart:

| field | type | what it answers |
|---|---|---|
| `integrity` | `Integrity` — `Verified { digest_algorithm, signature_algorithm }` / `DigestMismatch` / `SignatureInvalid` / `Unverifiable { reason }` | are the signed bytes unaltered (digest over `/ByteRange` vs the signed `messageDigest`), and is the signature over the signed attributes genuine against the signer's OWN embedded certificate? `DigestMismatch` = the document was altered; `SignatureInvalid` = the digest matches but the signature/certificate does not; `Unverifiable` names why pdfcer cannot say (a subfilter, algorithm or curve it lacks, a malformed CMS, a missing certificate) and is never either of the others |
| `coverage` | `ByteRangeCoverage` | was anything appended after signing (`covers_to_eof()`) |
| `trust` | `Trust` — `NotChecked` unless anchors are supplied (`Pass 10.3`), then `Trusted`/`Untrusted`/`SignerUnknown` | `verify_all_with_trust` + a trust-anchor pool; chain, constraints and validity dates at the reference clock (below); NOT revocation |
| `revocation` | `Revocation` — `NotChecked` / `Good { checked }` / `Revoked { … }` / `Undetermined { reason }` (`Pass 10.16`) | what RFC 5280 §5 CRLs and RFC 6960 OCSP responses say about the signer's chain at the reference clock (OCSP: `Pass 10.17`); see §12.5c |

Plus claims — `signer_subject`, `signer_issuer`, `cert_not_before`,
`cert_not_after`, `signing_time`, and the dictionary's `name`/`date`/
`reason`/`location` — and `notes` (a SHA-1 digest, non-zero padding, extra
`/ByteRange` gaps, an ETSI signature that does not reach EOF, extra signers).

**`revocation_sources: Vec<RevocationSources>`** — where each embedded
certificate says its revocation status can be fetched (RFC 5280 §4.2.1.13
`cRLDistributionPoints`, §4.2.2.1 `authorityInfoAccess`), signer first, then
the others in CMS order; a certificate naming nothing is omitted.
`signature::RevocationSources` (`#[non_exhaustive]`, read-only) has `subject`, `crl`,
`ocsp`, `ca_issuers` (URI lists, printable ASCII, ≤ 16 each) and
`unreadable` (entries present but not kept — a directory name, a non-ASCII
URI, one past the cap, malformed DER); `is_empty()`. **Nothing is fetched**:
core has no network — these are the URLs a shell would fetch if the operator
asks, then hand back through `SuppliedRevocation` (§12.5c). Render them as the
certificate's statement, never as a revocation result. The CLI prints one
`revocation-source:` line per entry, ending `(stated by the certificate,
NOT fetched)`. The raw per-certificate form is `cms::Certificate::revocation_uris`
(`RevocationUris`, same fields without `subject`).

Implemented: `adbe.pkcs7.detached`, `ETSI.CAdES.detached`, `adbe.pkcs7.sha1`
(the double hash — the inner SHA-1 is pinned by the subfilter), and
`ETSI.RFC3161` document time-stamps (the token's `messageImprint` must be
the byte-range digest; `signing_time` is the TSA's `genTime`); RSA PKCS#1
v1.5 and RSASSA-PSS, ECDSA P-256/P-384; SHA-1/256/384/512.
`adbe.x509.rsa_sha1`, P-521, Brainpool → `Unverifiable` by
name. All workspace code (`asn1`, `cms` in `crates/pdfcer-pkix/src/`;
`crypto::{bignum,rsa,ecdsa,sha1}` in `pdfcer-model`), no third-party dependency; verified against pyHanko-signed fixtures whose expected
verdicts were recorded from pyHanko's own validator first
(`fixtures/synthetic/signature-verify/PROVENANCE.md`).

★ **Disclosure contract.** `Integrity::Verified` must never be rendered as
"valid" or "signed by X". The sentence pdfcer-gui and the CLI share: *"the
bytes under this signature have not been altered and nothing was appended
after it; pdfcer does not check who signed it or whether to trust them."*
The CLI is `verify-signatures`: exit 0 all verified, **12** any failed,
**13** none failed but some unverifiable.

### 12.5a Trust anchors from an installed Acrobat (`Pass 10.2`, `trust_store`)

Until `Pass 10.3`, the `trust` axis was always `NotChecked` for lack of a trust anchor set.
`pdfcer_pkix::trust_store` (source: `crates/pdfcer-pkix/src/`, re-exported with
`trust_chain`) supplies one by reading the AATL + EU-Trusted-List
certificates an installed **Acrobat/Reader** has already downloaded into
`addressbook.acrodata` — a `%PPKLITE-` COS file the existing tokenizer opens
(via `Document::from_cos_bytes`) and whose embedded certs the Pass-10.1 X.509
decoder reads. **This is the anchor POOL only; it does not itself produce a
verdict** (chain-building + revocation + clock are `Pass 10.3`).

```rust
use pdfcer_pkix::trust_store::{self, SourceFilter};

let set = trust_store::load_from_path(path)?;      // or load_from_bytes(Vec<u8>)
let c = set.counts();                               // aatl / eutl / adbe / other / total
for a in set.filter(SourceFilter::Aatl) {           // AATL-only, or Eutl/Adbe/All
    // a.subject, a.issuer, a.serial_hex, a.not_before/after,
    // a.sources (["AATL"], ["EUTL"], …), a.trust_bits (RAW), a.policy_oids, a.der
}
```

**Contract points a consumer must respect (rule 4):**
- **`trust_bits` is RAW and its meaning is provisional.** Adobe does not publish
  the `/Trust` bit constants; surface the integer + `a.sources`, do NOT act on a
  specific bit to grant certify / JavaScript / system-operation trust.
- **`/Source` is the authoritative provenance**, and `SourceFilter` narrows to
  exactly AATL (the operator's "reconstruct-AATL" concern — AATL is a superset
  of Windows-roots ∪ EUTL by construction, so reading Acrobat's own store is the
  only 1:1 route; decision 133).
- **Freshness is Acrobat's, not pdfcer's** — the anchor set is only as current
  as Acrobat's last refresh; disclose the store file's mtime.
- **Locating the file is the SHELL's job** (decision 133): `trust_store` takes a
  path/bytes; the CLI's `trust-store-list` auto-locates
  `%APPDATA%\Adobe\Acrobat\<track>\Security\addressbook.acrodata` and is
  OFF by default (an explicit invocation). `set.undecodable` counts entries whose
  cert did not decode — disclose it rather than imply the store was fully read.
- **Read-only, no network.** Nothing is written; a bad store is a named
  `TrustStoreError`, never a panic (fuzzed).

### 12.5b Evaluating signer trust against the anchors (`Pass 10.3`, `trust_chain`)

`signature::verify_all_with_trust(graph, bytes, anchors: Option<&TrustAnchorSet>)`
turns the anchor pool into a per-signature `Trust` verdict. `None` ⇒ `NotChecked`
(identical to `verify_all`). `Some` ⇒ each signer is chained, **by verifying
each link's signature**, to a trusted anchor:

- `Trust::Trusted { anchor_subject, source, validity_checked }` — the signer
  chains to an anchor, AND RFC 5280 CA/key-usage constraints held.
  `validity_checked` is `true` iff certificate validity dates were checked
  against the reference clock (`false` ⇒ no clock, so expiry was not
  verified). Revocation is the separate `revocation` field (§12.5c).
- **Reference clock:** the CMS `signingTime`, else the dictionary's `/M`
  converted to UTC (ISO 32000-1 §7.9.4; a date with no UT offset gives no
  clock). PAdES forbids `signingTime` (ETSI EN 319 142-1 §6.3), so for
  `ETSI.CAdES.detached` `/M` is usually the clock; a `clock:` note says so
  whenever anchors, CRLs or OCSP responses were used. Both times are the signer's claim.
- `Trust::Untrusted { reason }` — a parsed signer that does NOT chain (incomplete
  chain, untrusted self-signed root, a link whose signature failed, a non-CA
  intermediate, or a certificate outside its validity window at the signing
  time). A valid signature with an untrusted signer is `Integrity::Verified` +
  `Trust::Untrusted` ("valid but untrusted") — the two axes are independent.
- `Trust::SignerUnknown` — the signer certificate could not be parsed.

**★ What `Trusted` DOES and does NOT mean (`Pass 10.5`).** `trust_chain::evaluate(
signer_der, intermediates, anchors, now: Option<&str>)` returns
`ChainVerdict::Trusted { anchor_subject, source, checks: PathChecks }`, where
`PathChecks { validity_checked, constraints_checked, revocation_checked }`
records exactly which checks ran. It verifies: **signature linkage** (every
issuer→subject link), **CA/key-usage constraints** on intermediates
(`basicConstraints` cA TRUE + `keyUsage` not clearing `keyCertSign`;
`constraints_checked` always `true`), and — when `now` is supplied — **validity
dates** (`notBefore ≤ now ≤ notAfter` for every cert, RFC 5280 §4.1.2.5). It
does **not** check **revocation**, so `revocation_checked` is always `false`;
CRL/OCSP checking is `SignatureVerdict::revocation` (§12.5c), a separate axis.
Cert signatures verify for RSA PKCS#1 v1.5, RSASSA-PSS (params from the cert's
`signatureAlgorithm`) and ECDSA; any other scheme is declined (safe direction).
The verdict carries
a note stating precisely what ran; a shell MUST surface it. Every uncertainty
resolves to `Untrusted`, never a false `Trusted`.

**Opt-in and at the operator's risk (decision 133).** Supplying the Acrobat
store is the shell's choice, off by default. The CLI's `verify-signatures
--trust-from-acrobat` loads it and prints the at-own-risk disclosure (reading
Adobe's own downloaded file is a local read; whether relying on it fits the
Adobe Reader licence is the operator's call, resolved by an explicit opt-in, not
a pdfcer legal determination). A persistent opt-in setting exists: `settings::AcrobatTrustStore { Off, AtOwnRisk }` (`Pass 10.4`, default `Off`); the CLI reads it as the default for `--trust-from-acrobat`, and the GUI binds it for its security tab.

### 12.5c Revocation from CRLs and OCSP (`Pass 10.16`, `Pass 10.17`)

```rust
use pdfcer_sign::signature::{verify_all_with_revocation, Revocation, SuppliedRevocation};
let supplied = SuppliedRevocation::new()
    .with_crl(crl_der)        // repeatable; DER CertificateList
    .with_ocsp(ocsp_der);     // repeatable; DER OCSPResponse or bare BasicOCSPResponse
let verdicts = verify_all_with_revocation(&doc.view(), &bytes, anchors, &supplied);
```

`verify_all` and `verify_all_with_trust` are this with nothing supplied (they
still read the document's `/DSS`). Each certificate from the signer up to the
root — or up to a supplied anchor — must be covered, at the reference clock
(§12.5b), by either:
- a **CRL** its issuer signed (RFC 5280 §6.3): complete, not delta or
  indirect, no unsupported critical extension; or
- an **OCSP response** (RFC 6960) answering for exactly this certificate
  (all four CertID fields), signed by the issuer or by a delegated responder
  the issuer issued with `id-kp-OCSPSigning` (§4.2.2.2). A delegate must be
  valid at `producedAt` and either carry `id-pkix-ocsp-nocheck` or be shown
  not revoked by a usable CRL. `unknown`, a non-`successful` status
  (`tryLater`…) and an expired `nextUpdate` are unusable.

Any usable answer saying revoked wins over every good one; otherwise the
newest good answer is reported. Evidence is indexed per kind: the document's
`/DSS /CRLs` and `/DSS /OCSPs` (ETSI EN 319 142-1 §5.4.2.2) first, then the
supplied ones. Issuers are found among the CMS certificates, `/DSS /Certs`,
then the anchors. **pdfcer-core fetches nothing.** Nonces and the DSS `/VRI`
dictionary are not read.

`Revocation` (`#[non_exhaustive]`):
- `NotChecked` — no CRL and no OCSP response in the document or supplied.
- `Good { checked: Vec<RevocationCheck> }` — each non-root certificate:
  `subject`, `kind: RevocationKind` (`Crl`/`Ocsp`, `as_str()` → `"CRL"`/
  `"OCSP"`), `source: RevocationSource` (`Dss`/`Supplied`, `as_str()`),
  `this_update`, `next_update` (UTC ISO; `None` = none stated).
- `Revoked { subject, date, reason, before_signing: Option<bool>, kind, source }`
  — `reason` is the RFC 5280 §5.3.1 name (`"keyCompromise"`…); `before_signing`
  places the revocation against the reference clock (`None` = no clock).
  Revoked-after-signing is still `Revoked`; the shell says which side.
- `Undetermined { reason }` — evidence exists but cannot decide: nothing
  covers a certificate, a signature does not verify, it expired before the
  clock, an issuer is not available, an OCSP responder is not authorised or
  does not know the certificate, a critical extension pdfcer does not support.

Revocation never changes `integrity`. The CLI prints a `revocation:` line
naming `CRL` or `OCSP`, and takes `verify-signatures --crl FILE` and
`--ocsp FILE` (each repeatable; unreadable → exit 3); the exit code stays
integrity's.

### 12.5d Writing revocation evidence — PAdES B-LT (`Pass 10.18`)

The write half of §12.5c: `EditSession::add_validation_material` puts
certificates, CRLs and OCSP responses into `/DSS` so the §12.5c verdict comes
back `RevocationSource::Dss` with nothing supplied. Contract, errors and the
`/P 1` override: `02-editing-and-saving.md` §1, "Embed validation material".
Types: `pdfcer_sign::sign::ltv::{ValidationMaterial, DssReport, MaterialKind}`.

### 12.6 ★ Document metadata — the honest gap

**There is no `Document`-level `/Info` accessor, and no XMP reader at all.**

The only public `/Info` reader is on `EditSession`:

```rust
use pdfcer_core::edit::{EditSession, InfoField};
let session = EditSession::new(doc);                       // edit.rs — takes ownership
let title = session.info_text(InfoField::Title);            // edit.rs -> Option<InfoText>
let raw   = session.info_bytes(InfoField::Title);           // edit.rs
```

`InfoField` — `edit.rs`, `#[non_exhaustive]`: **only** `Title`,
`Author`, `Subject`, `Keywords`. `InfoText` — `edit.rs`:
`{text: String, exact: bool}`.

Three consequences a GUI must plan for:

- **`/Producer` is deliberately excluded** (`edit.rs`, rule R41):
  producer identity is governed by the writer's `ProducerPolicy` and is
  *"the one field whose no-fingerprint rule must not be reachable through a
  general-purpose metadata editor."* To *display* it, read the `/Info`
  dict's `Producer` key by hand through `ObjectGraph`.
- **`/CreationDate` and `/ModDate` are not modelled either** — same place.
- **XMP (`/Metadata`) has no public reader.** Grep finds only a private
  byte-scan in `pdfcer-preflight`'s `claim.rs` (for `pdfaid:part`, PDF/A detection) and a
  scrubber in `redact.rs`. Neither exposes structured metadata.

For a read-only properties dialog, the lowest-friction route is raw:

```rust
use pdfcer_model::graph::ObjectGraph;
use pdfcer_model::object::Object;
use pdfcer_fonts::textstring::decode_text_string;

let producer = doc.trailer_entry(b"Info")
    .map(|o| doc.resolve(o))
    .and_then(Object::as_dict)
    .and_then(|d| d.get(b"Producer"))
    .map(|o| doc.resolve(o))
    .and_then(|o| match o { Object::String(s) => Some(decode_text_string(s).text), _ => None });
```

**UNVERIFIED — whether a `Document`-level metadata accessor is planned.**
Check `docs/ROADMAP.md` before building a large properties panel on the raw
route; if one is coming, its shape will differ from the above.

**Also absent: a page-label decoder.** `/PageLabels` is tracked only as
present/stale (`pageops::references::DanglingReport::page_labels_stale`,
`references.rs`). Nothing turns the number tree into `"iii"` / `"A-1"`
strings. If your page rail shows document page labels rather than ordinals,
you are writing that yourself.

### 12.7 Traps — navigation and metadata

- **★ T-12.1 No `/Dest` or `/A` on `Annotation`** — §12.4. Hyperlinks need
  the `DestinationResolver` route.
- **★ T-12.2 `DestView::FitR` is NOT a `/Rect` and must not be
  normalised.** `outline.rs`: *"Reusing a normalising rectangle
  parser here would silently reorder a destination the producer wrote
  deliberately, so do not assume `left < right` or `bottom < top`."*
- **T-12.3 Bold/italic bit order is reversed from intuition** — italic is
  bit 1, bold is bit 2 (`outline.rs`). Use `is_bold()`/`is_italic()`,
  never raw bit math.
- **★ T-12.4 Attachment encryption is silently invisible.**
  `attachments.rs`: since PDF 1.5 an embedded file *"can be
  encrypted in an otherwise unencrypted document"*, and the intuitive guard
  is *"wrong silently: the `/Filter` chain runs, produces bytes, and those
  bytes are garbage that looks like a successful extraction."* Check
  `AttachmentNotes::may_be_encrypted`. A stream still encrypted (the
  document was opened without its key) is refused: `Attachment::locked` is
  `true` and extraction returns `AttachmentError::Locked`.
- **T-12.5 `extract_attachment`'s `view` must come from the same document
  the listing came from.** `attachments.rs`: a mismatch usually
  errors but *could* silently return another document's bytes at a colliding
  id — *"pdfcer cannot detect the confusion … the obligation is the
  caller's."*
- **T-12.6 `Attachment::kind::PageAnnotation{page_index}` is a snapshot;
  `page_id` is the stable key.** `attachments.rs`. Use `page_id`
  for identity, `page_index` only for display order at read time.
- **T-12.7 `/RF` related files are silently unmodelled** — a known gap, not
  a bug (`attachments.rs`).
- **★ T-12.8 `apply_view_usage` must NEVER be reachable from a print or
  export path.** `annot.rs` quotes §8.11.4.5: printing
  applications *"shall not apply the changes based on usage application
  dictionaries."* `optional_content_default_off` is the complete and correct
  answer for printing. Calling `apply_view_usage` there *"would violate the
  standard rather than merely differ from it."* It is view-only and must be
  re-run on magnification change. An **interactive** viewer's print has its
  own rule in the same clause: `Print`-event usage applies over the current
  states, for the print only (`annot::apply_print_usage`). A batch print, such
  as `pdfcer print`, uses the default state alone.
- **★ T-12.9 `pdfcer_render::LayerVisibility` REPLACES the document's
  default configuration, it does not merge with it.** (`ARCHITECTURE.md`
  §16229-16267.) You compute the **complete** hidden set — start from
  `optional_content_default_off`, apply operator toggles — and hand it in.
  `None` (obey the document) is a **distinct state** from `Some(empty set)`
  (show everything); collapsing them silently reveals document-hidden
  layers. Note also that the operator's layer toggle is **session-only
  state, held nowhere the save path can see it**, and is lost on reopen.
- **T-12.10 `/AllOff` with every member off is VISIBLE** (`annot.rs`) —
  a counter-intuitive OCMD rule, marked `★` in source.
- **T-12.11 An empty configuration `/Intent` array means EVERYTHING is
  visible** (`annot.rs`) — fewer intents means *more*
  visible, not "no filter".
- **T-12.12 `Zoom` usage category is half-open `[min, max)`** — `max` is
  exclusive (`annot.rs`).
- **T-12.13 Usage-application conjunction is global and order-independent
  (OFF dominates), which is the OPPOSITE algebra from `/D /ON`//`/OFF`
  arrays, where order IS load-bearing** (`annot.rs`,
  decision 038). Do not carry logic across that boundary.
- **T-12.14 `Annotation::mod_date` is a raw unparsed string** —
  §12.5.2 requires accepting any format. Parse defensively or display
  verbatim.
- **T-12.15 `Layer::locked` is a UI hint and is not enforced anywhere**
  (`layers.rs`).

### 12.8 Stability

`outline.rs` and `attachments.rs` shipped together (`1862b1f`, `fbddda5`)
and have not been revised since. **`layers.rs` and `annot.rs` are the most
actively-corrected files in this slice** — decisions 037/038, the
2026-08-10 `Design`-intent fix (a real shipped defect where a `Design`-only
group blanked a `View` render), and the `/AS` usage work. Treat the
optional-content visibility semantics as the **least stable part of the
read surface**, and re-verify against `ARCHITECTURE.md`'s dated entries
before building a feature that depends on a specific visibility edge case.
`pageops/references.rs` is moderately active. `pdfcer-settings/src/lib.rs` has only its
initial commit.

---

## 13. Settings

`pdfcer-settings/src/lib.rs` is **application settings persisted to disk**, not
document settings. A GUI shell owns the store and should reuse this rather
than inventing its own.

```rust
use pdfcer_settings::{self as settings, Settings, StoreKind};

let store = settings::resolve_store();              // pdfcer-settings/src/lib.rs
let (cfg, report) = Settings::load(store.clone());   // pdfcer-settings/src/lib.rs
// … mutate cfg …
cfg.save(&store)?;                                   // pdfcer-settings/src/lib.rs
```

`resolve_store() -> StoreLocation` · `store_in(&Path)` ·
`set_store_dir(&Path) -> Result<(), StoreDirError>` ·
`StoreLocation` · `StoreKind` · `Settings` ·
`Settings::load` · `::parse` · `::write_to_string` ·
`::save` · `LoadReport` · `LoadReport::stated` · `::was_stated` · `SettingNote` ·
`SaveError`.

**Host-supplied directory** (`settings/host_dir.rs`): a host that knows
its own data folder (Android: `AndroidApp::internal_data_path`, where
neither location below exists) calls `settings::set_store_dir(&dir)` once
at start-up, before the first `resolve_store` / `Settings::load`. When
`dir` is writable it wins, as `StoreKind::HostSupplied`; when not,
resolution falls through to the order below. The same directory twice is
`Ok`; `StoreDirError::AlreadyResolved { resolved }` if the store was
resolved first (one answer per process), `AlreadySet(dir)` if a different
directory was supplied.

**Store location** (`pdfcer-settings/src/lib.rs`, verified): portable first —
`<directory of the running executable>/userdata/settings.txt`, used when
that directory is writable (`StoreKind::Portable`); otherwise the platform
config dir (`StoreKind::PlatformFallback`); otherwise
`StoreKind::None` with `path: None`. `store_in(&Path)` exists for tests and
a future `--user-data-dir` override. This ordering is what makes the
single-folder portable packaging (`ARCHITECTURE.md` §6) actually portable —
do not reverse it.

The format is a deliberately non-`serde` flat `key = value` grammar, and
parsing is **fail-soft per key, not per document** (`pdfcer-settings/src/lib.rs`):
an unrecognised or malformed line becomes a `SettingNote` in the
`LoadReport` and the rest of the file still loads. Surface the notes; do not
discard them.

`LoadReport::stated` / `::was_stated(key)` name the keys the file actually
set (a value that took, clamped included; not a bad value or unknown key).
Use it to tell "absent, defaulted" from "stated at the default" -- never
re-default or migrate a stated key, and never copy a pdfcer default into the
shell to reconstruct the difference. A file written by `save` states every key.

Several settings exist specifically because the standard is ambiguous and
the operator's standing directive (2026-08-08, R169) is that ambiguity
becomes a user choice rather than a hard-coded default. The full list, with
line numbers re-measured 2026-08-25:

| setting | the silence it fills |
|---|---|
| `CmykIntent` | §8.6.4.4 defines no CMYK-to-screen conversion at all |
| `PageBlendSpaceSource` | `PGB-A1` — where a page's blending space comes from when its group declares none |
| `MeshPatchPadding` | `MSH-A1` — what a type 6/7 mesh-shading PATCH record pads to, when the clause states the rule for a vertex |
| `MaskResample` | `SM-A1` — which filter resamples a size-mismatched `/SMask` |
| `MinifyFilter` | `IM-A1` — how an image drawn smaller than its pixel grid is sampled: `PointSample`, `Smooth` (bilinear) or `AreaAverage` (box-reduce then bilinear; the default) |
| `MagnifyFilter` | how an image drawn LARGER than its pixel grid, without `/Interpolate true`, is sampled (§8.9.5.3 permits either). Not a `Settings` key: chosen per render call — `PointSample` default for display, `Smooth` for a raster that is read (OCR). `FromStr`/`token()` spell `point-sample` / `smooth`; a bad token is `UnknownMagnifyFilter` |
| `CmykJpegPolarity` | `DCT-A1` — how a CMYK JPEG with no `/Decode` is read |
| `UnmappableCode` | what stands in for a character no `/ToUnicode` covers |
| `ActualTextPrecedence` | whether `/ActualText` overrides the glyphs beneath it |
| `MissingAppearanceState` | `AS-A1` — which appearance a widget with no `/AS` shows |
| `QuadPointOrder` | the two orderings real producers write for `/QuadPoints` |
| `XrefEntryEol` | the two-byte end-of-line a classic xref entry uses |
| `TrailingEol` | whether a saved file ends with a newline |
| `FreeTextC` | §12.5.6.6 — whether a FreeText's `/C` is the box fill or the border when there is no `/IC`. Key `free_text_c` (`fill` default, `border`); pass it to `RenderOptions::with_free_text_c` and `EditSession::bake_missing_appearances` so render and bake agree |
| `RichStylePrecedence` | `RT-A6` — whether `/DS` or `/DA` fills a rich-text run's unset font, size or colour. Key `rich_style_precedence` (`rich_style_first` default, `default_appearance_first`); pass it to `EditSession::set_rich_style_precedence` and `WidgetAppearances::with_rich_style_precedence`. `RenderOptions` does not take it yet |

★ **Two of these were missing from this list before 2026-08-25**, and the
shape of the omission is worth more than the correction: the list was written
as prose with inline line numbers, so adding a setting meant editing a
sentence, and `PageBlendSpaceSource` (Pass 122.5) and `MeshPatchPadding`
(Pass 125.0) each landed without one. A table is not merely tidier — a
missing ROW is visible in a way a missing clause in a run-on sentence is not.

`max_image_memory: Option<u64>` (bytes; `None` = derive from the machine)
and `max_image_pixels: Option<u64>` (`None` = off) are the decision-227
limits; the settings file writes them as `auto`/`off` or a figure. Parse and
show them with `parse_image_memory` (`auto`, `default`, or a byte size in the
`parse_byte_size` vocabulary) / `format_image_memory`, and `parse_pixel_cap`
(`off`, `default`, or digits with optional `_`/`,` separators; error
`PixelCapError { value }`) / `format_pixel_cap`, all `pub` in
`pdfcer_settings`. Feed them to `pdfcer_host::decode_limits`.

Two of these (`UnmappableCode`, `ActualTextPrecedence`) are consumed
directly by `ExtractOptions` (§8.2), and `CmykJpegPolarity` by
`image_codec::decode_image_view_with` (§11.2). The four RENDER-radius ones
(`PageBlendSpaceSource`, `MeshPatchPadding`, `MaskResample`, `MinifyFilter`)
reach the pixels through `pdfcer_render::RenderOptions`' `with_*` builders and
its `policy()` projection, never through a global.

**★ Do not confuse `settings::Settings` with document metadata.** This is
operator configuration — theme, ambiguity-resolution defaults — and has
nothing to do with a PDF's `/Info` dict or XMP. For those, see §12.6.

**UNVERIFIED — the exact `Settings` field list** (the struct spans
`pdfcer-settings/src/lib.rs`). Read it before wiring a preferences dialog; the
enums above are the interesting part, but there are plain scalar fields too.

---

## 14. The traps that cost the most

Ranked by how expensive they are to find from the outside.

1. **★ Tolerance is page space, everywhere, unchecked (T-10.1).** Hit-test
   and snap radii in screen pixels compile, run, and feel *almost* right —
   they just drift with zoom. Nothing in core catches it.
2. **★ `find_text` treats `#` and `?` as wildcards; `find_text_with` +
   `TextSearchOptions::default()` does not (§8.5).** This already shipped a
   real defect in pdfcer's own Find bar. Use `find_text_with`.
3. **★ Base view vs session view (§5.2).** `&doc.view()` and
   `&session.view()` are both valid arguments to the same function and one
   of them silently shows the pre-edit document. *"Not a crash … the
   content parses fine and shows the wrong document."*
4. **`contents_unresolved > 0` and `pages_unreadable > 0` are silent data
   loss unless you surface them** (§6.2, §8.1).
5. **`Dict::get` collapses null, `Dict::len` does not** (§4.2).
6. **`ExtractedGlyph::text_len` is not 1** (T-8.1) and **artifact runs are
   always present in `runs`** (T-8.3).
7. **`FsType::permission() == None` is not "permissive"** (T-9.1), and
   **`EmbeddingPermission` is a value, not a bitmask** (T-9.2).
8. **A recovered document cannot be saved incrementally — check
   `loaded_via_recovery()` before enabling the control** (§3.6).
9. **`None` is not the empty password** (T-3.1), and
   **`PasswordRequiresNormalisation` is not "wrong password"** (T-3.2).
10. **Permissions are advisory; enforcing one silently breaks project
    rule 4** (§3.5).
11. **`Operation::operator_name` returns `None` for inline images**
    (T-7.1) — a very easy `.unwrap()` panic.
12. **Hit-test text per run, not per object bbox** (T-10.4) — the CAD-sheet
    regression.
13. **★ Never apply an "Adobe CMYK inversion" to a JPEG (T-11.5, rule R29),
    and get CCITT `BlackIs1` the right way round (T-11.2)** — both produce
    images that look *deliberate* rather than broken, so neither shows up as
    a bug report.
14. **`apply_view_usage` on a print path violates §8.11.4.5 (T-12.8)**, and
    **`LayerVisibility` replaces rather than merges (T-12.9)** — where
    `None` and `Some(empty)` mean different things.
15. **Attachment encryption (T-12.4)** — check `may_be_encrypted`; a
    still-encrypted stream reports `Attachment::locked` and extraction
    returns `AttachmentError::Locked`.
16. **Annotations carry no `/Dest`/`/A` (T-12.1)**, and **there is no XMP,
    `/Producer` or page-label reader (§12.6)**. Discover these before you
    scope a viewer, not during it.

---

## 15. Stability summary

| Subsystem | Verdict | Basis |
|---|---|---|
| `object`, `span` | **Settled** | initial commit + one additive fix |
| `graph`, `view` | **Settled** | one deliberate change each (`Send + Sync`; decision 018) |
| `page_tree` | **Settled** | two commits |
| `lexer`, `objstm`, `linearization`, `textstring`, `fontdata` | **Frozen** | initial commit only |
| `parser`, `recover` | Settled | two robustness fixes |
| `xref` | Settled | encryption + writer-fidelity work |
| `content` | Settled post-migration | decision 018 changed the signature |
| `crypto` | **Active** | `/R` 5 + AES-256 landed 2026-08-12; `/R` 6 unsupported |
| `text_extract` (`mod`, `font`, `page`) | **Active, additive** | `#[non_exhaustive]` + builder pattern is explicitly there to absorb growth |
| `fontinfo` | **Active** | touched 2026-08-11 |
| `vector::{geometry, centerline}` | Settled | ≤3 commits |
| `vector::snap` | Young but untouched | one commit, whole design |
| `vector::hit` | **Evolving** | tracks the text sub-model |
| `vector::decompose` | **Highest churn** | Pass 30/32 text additions ongoing |
| `vector::linepick` | **Newest** | 2026-08-12; shape may still move |
| `filters` | **Frozen** | initial import only |
| `function` | Young, untouched | landed as one unit (`9e70247`), not iterated |
| `color` | Recent | calibrated CMYK table is a rewrite (`edf7c02`), not legacy |
| `image_codec` | **Active** | most-touched of the four (`fbcb946`, `6d63d81`) |
| `outline`, `attachments` | Settled | shipped together, unrevised since |
| `layers`, `annot` | **Least stable read surface** | decisions 037/038, the `Design`-intent fix, `/AS` usage work — re-verify visibility edge cases |
| `pageops::references` | Moderately active | |
| `settings` | **Frozen** | initial commit only |

Two structural protections make this less alarming than it reads: nearly
every public enum and options struct is `#[non_exhaustive]`, and the crate
follows a builder pattern for options — so the expected direction of change
is **additive**, and a wildcard match arm plus `..Default::default()` will
carry you across most of it.

**Where I do not know:** this crate has never been released and has no
downstream consumers outside this repository (`CLAUDE.md` rule 8), so
"stability" here means *observed churn*, not *a compatibility promise*. No
semver guarantee exists. Pin a commit.

---

## 16. What this document does not cover

- **Mutation of any kind** — `edit`, `EditSession`, `pageops` writes,
  `vector::edit`, `text_edit`, `annot_author`, `forms_author`,
  `font_embed*`, `image_import`, `redact`. → **`02-editing-and-saving.md`**
- **Saving** — `writer`, `Document::save_incremental` (`document.rs`),
  `Document::save_full` (`document.rs`), the round-trip and
  forced-full-rewrite rules (`ARCHITECTURE.md` §5). → **part 2**
- **ce dimensions** (`dimension/`, `dimension::style`,
  `dimension::tolerance`) — the dimension objects **pdfcer authors**, as
  distinct from **pdf dimensions**, which are CAD-exported page content
  pdfcer reads and must not silently alter (`CLAUDE.md` rule 15).
  → **part 2**
- **Forms, OCR, printing, signing, export** (`forms`, `fdf`, `formcsv`,
  `form_script`, `ocr`, `pdfcer-print`, `signature` verification beyond the
  census, `export::dxf`). → **`03-capabilities.md`**
- **Rasterization** — `pdfcer-render` is a separate crate.
  `pdfcer_core` emits a draw-op stream and *"never pixels"* (`lib.rs`).
  Its `RenderOptions`, `LayerVisibility`, `RenderCancel`, `Diagnostics` and
  the bundled Base-14 substitute faces are part 3.
