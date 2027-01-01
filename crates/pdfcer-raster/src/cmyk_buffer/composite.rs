//! Painting into the buffer: solid, image, overprint, mask and child-buffer composites.

use super::*;

impl CmykBuffer {
    /// Composite a **solid colorant** through a coverage mask — the
    /// workhorse, and the operation every native CMYK paint is made of.
    ///
    /// `coverage` is a page-sized [`Mask`] rasterised by the *same*
    /// `tiny_skia` call a normal paint would have used, so an edge painted
    /// through this path has identical geometry to one painted through the
    /// sRGB path. `region` is `(x0, y0, x1, y1)` with the upper bounds
    /// exclusive, in device pixels, and exists so a small fill does not
    /// walk the page — the same convention
    /// `pdfcer_render::overprint::composite` uses.
    ///
    /// # The arithmetic, and where it is not
    ///
    /// Per pixel: `α_s = alpha × coverage/255`, then §11.4.4's element
    /// formula via [`composite_element_cmyk`]. **Coverage multiplies alpha
    /// and never the colorant value** — that is what makes anti-aliasing
    /// compose correctly with a subtractive blend, and getting it backwards
    /// produces edges that are the right shape and the wrong colour.
    ///
    /// # Returns
    ///
    /// The number of pixels whose stored alpha or colorants changed, for
    /// the caller's own disclosure counters. Zero is a legitimate answer
    /// (a fully clipped paint) and is not an error.
    pub fn composite_mask(
        &mut self,
        coverage: &Mask,
        region: (u32, u32, u32, u32),
        colour: [Chan; 4],
        spots: [Chan; crate::compositor::MAX_SPOTS],
        alpha: Chan,
        blend: Blend,
    ) -> u32 {
        // `R236` EXEMPTION — this and the SEVEN sibling `debug_assert`s in
        // this file are NOT untrusted-derived, so none of them owes a
        // `cargo-fuzz` target. Stated once here; the other sites point back.
        //
        // THE NUMBER IS EIGHT AND IT IS CHECKABLE BY COMMAND, because the
        // first draft of this sentence said "eight siblings" — nine total —
        // and no reading of the file made that true. Caught by a reader, not
        // by a gate, and it was the THIRD figure to go wrong in `R236`'s first
        // eleven days. So:
        //
        //   grep -cE 'debug_assert(_eq|_ne)?!' crates/pdfcer-render/src/cmyk_buffer.rs
        //   => 8 invocations: this one + 7 siblings.
        //
        // A bare `grep -c debug_assert` answers something much larger and is
        // the wrong instrument, because most of its hits are lines of THIS
        // COMMENT. **No figure for it is quoted here on purpose** — the first
        // draft did quote one, and correcting the sentence above changed it,
        // which is the whole point stated as an accident.
        //
        // That is the joke `R236` keeps playing on itself. The audit that
        // graded this file called it "the clean case" for grep inflation, and
        // the commit saying so is what made it dirty: the exemption the rule
        // DEMANDS is prose about assertions, so **satisfying the rule inflates
        // the grep the rule's census is taken with.** The denominator degrades
        // monotonically in the direction of compliance.
        //
        // ⇒ Count invocations, never mentions:
        // `grep -cE 'debug_assert(_eq|_ne)?!'`.
        //
        // The audit graded TEN, which is what the file held before this Pass;
        // two of those were the `into_knockout` pair, now a real runtime
        // refusal rather than an assertion. Of the eight that remain: four
        // exempt on the reasoning below, four vacuous. 4 + 4 = 8.
        //
        // The rule asks a `debug_assert` postcondition over state derived from
        // untrusted input to owe a fuzz target *or a written exemption at the
        // site*. This is the exemption, and the argument is the same one
        // `writer/content.rs:649` makes for its own:
        //
        // **The operand is allocated by the caller from THIS BUFFER'S own
        // `width()`/`height()`**, never from an image dictionary, a `/MediaBox`
        // or any other document-supplied number. A page's size is
        // document-derived, certainly — but it is read ONCE and handed to both
        // sides, so the two quantities compared here are one pdfcer number
        // against itself, not two derivations a hostile file could drive apart.
        // There is no input that makes them differ.
        //
        // What the guard is actually for is a **future call site** that
        // allocates at the *image's* dimensions instead of the canvas's —
        // exactly the mistake `cmyk_paint.rs`'s `Brush::Image` arm already
        // refuses by name. That is a caller-convention tripwire, which is what
        // a `debug_assert` is the right tool for.
        //
        // Audited 2026-08-31, all ten assertions in this file: four exempt on
        // this reasoning, six vacuous (their operand is obtainable ONLY from
        // the receiver, via `take_child` / `child_from_backdrop` /
        // `finish_knockout`, so a sabotage of the plumbing moves both sides
        // together). None open. The audit also established that no existing
        // fuzz target reaches this module at all: every item here is
        // `pub(crate)`, and the three targets that link `pdfcer-render` stop at
        // a leaf parser — `mesh_shading` calls `mesh::parse` and never paints.
        // Linking is not reaching.
        //
        // And both axes are checked now. Six of these guards compared WIDTH
        // ONLY while their message claimed a shared device grid, so a
        // same-width, short-height operand passed and then indexed off the end.
        // Corrected in the same audit.
        debug_assert_eq!(
            (coverage.width(), coverage.height()),
            (self.width, self.height),
            "coverage mask and colorant buffer must share a device grid"
        );
        let cov = coverage.data();
        let (x0, y0, x1, y1) = region;
        let x1 = x1.min(self.width);
        let y1 = y1.min(self.height);
        let alpha = alpha.clamp(0.0, 1.0);
        mark_dirty(self, (x0, y0, x1, y1));
        let mut changed = 0_u32;
        for y in y0..y1 {
            for x in x0..x1 {
                let idx = y.saturating_mul(self.width).saturating_add(x) as usize;
                let c = Chan::from(cov.get(idx).copied().unwrap_or(0)) / 255.0;
                if c <= 0.0 {
                    continue;
                }
                // COVERAGE IS SHAPE; COVERAGE TIMES OPACITY IS ALPHA.
                // §11.4's `α = f × q`, and the two are handed on
                // separately because §11.4.8 reads `f_s` alone. Collapsing
                // them here would make every knockout group behave as if
                // its elements were opaque — correct on most artwork and
                // wrong exactly where the clause exists.
                let source = PixelCmyk {
                    c: colour,
                    // Indices here are plane indices in THIS buffer's
                    // roster, resolved by the caller through
                    // `spot_index`. Entries past the roster stay 0.0,
                    // which is "no ink" and is the correct value for a
                    // colorant this page has not named.
                    s: spots,
                    a: alpha * c,
                };
                if self.composite_at(idx, source, c, blend) {
                    changed = changed.saturating_add(1);
                }
            }
        }
        changed
    }

    /// Composite an **sRGB pixmap** into this buffer — the bridge.
    ///
    /// # Why a bridge exists at all
    ///
    /// Narrowed 2026-08-26. What follows was written at `Pass 97.1e`, when
    /// it was true of EVERY image; it is now true only of the ones with no
    /// ink to keep. A `DeviceCMYK` image — including one behind an
    /// `/Indexed` palette — goes through [`Self::composite_cmyk_image`]
    /// instead, immediately above, and crosses nothing.
    ///
    /// Images arrive at a canvas as decoded sRGB texels (`DecodedImage`
    /// holds a `Pixmap`), and shadings evaluate their colour ramp to sRGB
    /// before the pixel loop. Neither can hand this buffer authored
    /// colorants at `Pass 97.1e`, so their source colour is converted with
    /// [`Self::ink_for_srgb`] on the way in: the inverse of the table this
    /// buffer displays through (decision 202).
    ///
    /// That is §11.6.6's required "convert the source to the group's
    /// space"; it is not a claim that the result is what a press would
    /// print. Every pixel that takes this path is counted
    /// ([`CmykBuffer::bridged_pixels`]) precisely so the approximation is
    /// disclosed rather than assumed away.
    ///
    /// # Parameters
    ///
    /// `src` must share this buffer's device grid. `region` is
    /// `(x0, y0, x1, y1)`, upper bounds exclusive. `alpha` scales the
    /// source's own alpha, exactly as a constant `/ca` would.
    ///
    /// # Returns
    ///
    /// The number of pixels changed.
    pub fn composite_srgb(
        &mut self,
        src: &Pixmap,
        region: (u32, u32, u32, u32),
        alpha: Chan,
        blend: Blend,
    ) -> u32 {
        self.composite_srgb_with(src, region, alpha, blend, SpotSource::Paint)
    }

    /// [`Self::composite_srgb`] with an explicit [`SpotSource`] — the form
    /// a process-space image painted under `/OP true` needs, where the
    /// process channels composite normally and the spot planes are left to
    /// the backdrop (Table 149, *"any process colour space × spot
    /// colorant"*, `OP true` ⇒ `c_b`).
    pub fn composite_srgb_with(
        &mut self,
        src: &Pixmap,
        region: (u32, u32, u32, u32),
        alpha: Chan,
        blend: Blend,
        spot_source: SpotSource,
    ) -> u32 {
        debug_assert_eq!(
            (src.width(), src.height()),
            (self.width, self.height),
            "bridged pixmap and colorant buffer must share a device grid"
        );
        let (x0, y0, x1, y1) = region;
        let x1 = x1.min(self.width);
        let y1 = y1.min(self.height);
        let alpha = alpha.clamp(0.0, 1.0);
        mark_dirty(self, (x0, y0, x1, y1));
        let pixels = src.pixels();
        let mut changed = 0_u32;
        for y in y0..y1 {
            for x in x0..x1 {
                let idx = y.saturating_mul(self.width).saturating_add(x) as usize;
                let Some(&px) = pixels.get(idx) else {
                    continue;
                };
                let a = Chan::from(px.alpha()) / 255.0;
                if a <= 0.0 {
                    continue;
                }
                // Un-premultiply before converting: the conversion is
                // defined on colour, and a premultiplied triple is colour
                // scaled by an alpha that the compositing formula is about
                // to apply again.
                let r = Chan::from(px.red()) / 255.0 / a;
                let g = Chan::from(px.green()) / 255.0 / a;
                let b = Chan::from(px.blue()) / 255.0 / a;
                let source = PixelCmyk {
                    c: self.ink_for_srgb(r, g, b),
                    s: [0.0; crate::compositor::MAX_SPOTS],
                    a: a * alpha,
                };
                // An image's own alpha is SHAPE, not opacity: §11.6.4.2
                // makes an image's `/SMask` an object-shape input unless
                // `/AIS` says otherwise. So `f_s = a` and `q_s` is the
                // constant alpha, which is the same split
                // `Canvas::fill_image`'s knockout arm already makes.
                if self.composite_at_with(idx, source, a, blend, spot_source) {
                    changed = changed.saturating_add(1);
                }
                self.bridged = self.bridged.saturating_add(1);
            }
        }
        changed
    }

    /// Composite a `DeviceCMYK` image's **authored ink**, with no conversion
    /// in either direction.
    ///
    /// # Why this exists beside [`Self::composite_srgb`]
    ///
    /// `composite_srgb` takes a rasterised sRGB pixmap and converts every
    /// pixel back to ink with [`Self::ink_for_srgb`]. For an image that was *authored*
    /// in RGB that is the only information there is, and the bridge is
    /// honest. For an image authored in `DeviceCMYK` it is a **round trip**,
    /// and the return leg cannot recover the authored ink.
    ///
    /// NO BETTER INVERSE WOULD FIX IT. `CMYK → sRGB` is **many-to-one**
    /// — a rich black and a flat K black can land on the same screen colour —
    /// so the mapping is not injective and has no inverse to improve. The
    /// only way to keep the ink is never to leave it.
    ///
    /// Measured on a print-conformance patch built to catch this: the same
    /// red, drawn once as a path and once as a `DeviceCMYK` image, arrived at
    /// `(238, 29, 35)` and `(225, 63, 50)`.
    ///
    /// # The two planes
    ///
    /// `cmy` and `k` are the image rasterised **twice through the identical
    /// transform**, carrying `C,M,Y` and `K,K,K` respectively, both
    /// premultiplied by the image's own alpha. Rasterising rather than
    /// sampling is deliberate: it reuses `tiny_skia`'s interpolation and edge
    /// coverage, so the ink lands on exactly the pixels the sRGB path would
    /// have covered. A hand-rolled inverse-transform sampler would be a
    /// second implementation of the resampling and would disagree at every
    /// edge.
    ///
    /// Alpha is read from `cmy`; `k` carries the same alpha by construction
    /// and is used only for its colour.
    ///
    /// # The spot planes (`Pass 238.0`)
    ///
    /// `spots` pairs a **plane index** (from [`Self::spot_index`]) with a
    /// tint pixmap packed exactly as `k` is — the tint replicated across
    /// RGB, premultiplied by the same alpha. Each pixel's tint lands in
    /// `PixelCmyk::s[plane]`. A caller passes these ONLY when every spot the
    /// image names got a plane and `cmy`/`k` carry the **authored** process
    /// tints rather than the flattened ink — the all-or-nothing rule the
    /// fill path enforces, because the flattened ink already contains the
    /// spots and depositing on top of it would double them.
    ///
    /// `spot_source` governs the planes the image does NOT name: painted at
    /// zero (a knockout) or preserved — see [`SpotSource`].
    ///
    /// Eight parameters, allowed: an image's ink arrives as three kinds of
    /// plane plus a policy, and bundling them into a struct would be a
    /// struct built for exactly one call site.
    #[allow(clippy::too_many_arguments)]
    pub fn composite_cmyk_image(
        &mut self,
        cmy: &Pixmap,
        k: &Pixmap,
        spots: &[(usize, &Pixmap)],
        region: (u32, u32, u32, u32),
        alpha: Chan,
        blend: Blend,
        spot_source: SpotSource,
    ) -> u32 {
        debug_assert_eq!(
            (cmy.width(), cmy.height()),
            (self.width, self.height),
            "ink plane and colorant buffer must share a device grid"
        );
        let (x0, y0, x1, y1) = region;
        let x1 = x1.min(self.width);
        let y1 = y1.min(self.height);
        let alpha = alpha.clamp(0.0, 1.0);
        mark_dirty(self, (x0, y0, x1, y1));
        let cmy_px = cmy.pixels();
        let k_px = k.pixels();
        let mut changed = 0_u32;
        for y in y0..y1 {
            for x in x0..x1 {
                let idx = y.saturating_mul(self.width).saturating_add(x) as usize;
                let (Some(cm), Some(kk)) = (cmy_px.get(idx), k_px.get(idx)) else {
                    continue;
                };
                let a = Chan::from(cm.alpha()) / 255.0;
                if a <= 0.0 {
                    continue;
                }
                // Un-premultiply by the same alpha both planes were
                // multiplied by, exactly as the sRGB path does.
                let un = |v: u8| Chan::from(v) / 255.0 / a;
                let mut s_planes = [0.0; crate::compositor::MAX_SPOTS];
                for (plane, tint) in spots {
                    if let (Some(slot), Some(px)) =
                        (s_planes.get_mut(*plane), tint.pixels().get(idx))
                    {
                        *slot = un(px.red());
                    }
                }
                let source = PixelCmyk {
                    c: [un(cm.red()), un(cm.green()), un(cm.blue()), un(kk.red())],
                    s: s_planes,
                    a: a * alpha,
                };
                // An image's own alpha is SHAPE, not opacity (§11.6.4.2), so
                // `f_s = a` and the constant alpha is `q_s` — the same split
                // `composite_srgb` makes, kept identical on purpose so the
                // two paths differ ONLY in where the colour came from.
                if self.composite_at_with(idx, source, a, blend, spot_source) {
                    changed = changed.saturating_add(1);
                }
                // Deliberately NOT counted as `bridged`: nothing was
                // converted. That counter answers "how much of this page
                // lost its ink identity", and adding these would make the
                // fix look like the defect.
                self.native_images_pixels = self.native_images_pixels.saturating_add(1);
            }
        }
        changed
    }

    /// **Table 149's `CompatibleOverprint`** — §11.7.4.3 — composited
    /// natively, with no colour-space round trip.
    ///
    /// # What this deletes, and it is the reason overprint was listed as
    /// approximate for pdfcer's entire life
    ///
    /// `pdfcer_render::overprint::composite` does the same job against an sRGB
    /// pixmap, and to do it at all it must, **per pixel**: un-premultiply,
    /// `rgb_to_cmyk` the backdrop, apply the four rules, `cmyk_to_rgb` the
    /// result, re-premultiply. Its own documentation concedes the problem —
    /// *"the backdrop's component split is reconstructed from the composite
    /// rather than remembered"*. Here the backdrop's component split **is**
    /// remembered, because the planes are the backdrop. The four
    /// [`ComponentRule`](pdfcer_ink::overprint::ComponentRule)s are the same
    /// code, transcribed from Table 149 cell by cell and tested; only their
    /// input improves.
    ///
    /// # And a convention that becomes correct rather than merely tolerable
    ///
    /// `overprint::composite` treats a fully transparent backdrop pixel as
    /// **white paper**, `(1, 1, 1)` — a deliberate deviation from the rest
    /// of this crate, which since `Pass 97.0a` refuses that convention
    /// because §11.4.7 composites the medium in once at the end.
    ///
    /// In a subtractive buffer the tension disappears. A transparent pixel
    /// holds `[0, 0, 0, 0]` — **no ink** — and no ink *is* white paper.
    /// The two readings coincide, so this function needs no special case
    /// and no deviation: it reads the planes and Table 149 gets the answer
    /// it was written for. That is a small thing arithmetically and a large
    /// one to be able to stop explaining.
    ///
    /// # Alpha, and why overprint raises it
    ///
    /// Overprint **adds ink**; it does not make the sheet more
    /// transparent. So alpha rises toward full by the same `t = coverage ×
    /// alpha` that mixes the colorants, exactly as the sRGB implementation
    /// does — the two must agree, because a document can contain both an
    /// overprinted and a non-overprinted copy of the same mark.
    ///
    /// # Returns
    ///
    /// The number of pixels changed.
    /// §11.7.4.3's composite where the source colour **differs per pixel** —
    /// the shading twin of [`CmykBuffer::composite_overprint`].
    ///
    /// # Why this exists beside its solid-colour sibling
    ///
    /// [`CmykBuffer::composite_overprint`] takes one `source: [Chan; 4]`,
    /// because a filled path has one colour. The entire point of a shading is
    /// that every pixel has a different one, so the source arrives as a
    /// callback returning the pixel's authored colorants and its coverage.
    ///
    /// **`rules` are still computed once by the caller, not per pixel**, and
    /// that is correct rather than an optimisation: for a
    /// `SourceKind::SeparationOrDeviceN` — the case a shading reaches — Table
    /// 149's selection depends only on **which colorants the space names**,
    /// never on their tints. (It *is* tint-dependent for
    /// `DeviceCmykDirect` under `/OPM 1`, which is why that source kind must
    /// not be routed here without revisiting this.)
    ///
    /// # What overprint does here, in one sentence
    ///
    /// A `/DeviceN [/Cyan /Magenta]` shading names two of the four process
    /// colorants, so under overprint `C` and `M` take the source while `Y`
    /// and `K` keep the backdrop — which is how a cyan-to-magenta gradient
    /// over an orange ground comes out green rather than blue.
    pub fn composite_overprint_varying(
        &mut self,
        region: (u32, u32, u32, u32),
        rules: [pdfcer_ink::overprint::ComponentRule; 4],
        alpha: Chan,
        mut source_at: impl FnMut(u32, u32) -> Option<([Chan; 4], Chan)>,
    ) -> u32 {
        self.composite_overprint_varying_spots(region, rules, alpha, |x, y| {
            source_at(x, y).map(|(c, a)| (c, [None; crate::compositor::MAX_SPOTS], a))
        })
    }

    /// [`Self::composite_overprint_varying`] for a source that also states
    /// **spot** tints per pixel (`Pass 238.0`) — a `Separation`/`DeviceN`
    /// image whose colorants got planes.
    ///
    /// The spot half follows [`Self::composite_overprint`] exactly: `Some`
    /// where the source stated a tint for that plane, `None` where it did
    /// not and the backdrop therefore stands (Table 149, *"not named in
    /// source space"* ⇒ `c_b`). A caller with no spot planes passes all
    /// `None`, which is what the four-channel wrapper does.
    pub fn composite_overprint_varying_spots(
        &mut self,
        region: (u32, u32, u32, u32),
        rules: [pdfcer_ink::overprint::ComponentRule; 4],
        alpha: Chan,
        mut source_at: impl FnMut(
            u32,
            u32,
        ) -> Option<(
            [Chan; 4],
            [Option<Chan>; crate::compositor::MAX_SPOTS],
            Chan,
        )>,
    ) -> u32 {
        let (x0, y0, x1, y1) = region;
        let x1 = x1.min(self.width);
        let y1 = y1.min(self.height);
        if x0 >= x1 || y0 >= y1 {
            return 0;
        }
        let alpha = alpha.clamp(0.0, 1.0);
        mark_dirty(self, (x0, y0, x1, y1));
        let mut changed = 0_u32;
        for y in y0..y1 {
            for x in x0..x1 {
                let Some((source, spots, coverage)) = source_at(x, y) else {
                    continue;
                };
                let a = alpha * coverage.clamp(0.0, 1.0);
                if a <= 0.0 {
                    continue;
                }
                let idx = y.saturating_mul(self.width).saturating_add(x) as usize;
                let shape = coverage.clamp(0.0, 1.0);
                if let Some(moved) =
                    self.overprint_in_knockout(idx, rules, (source, spots), shape, alpha)
                {
                    changed = changed.saturating_add(u32::from(moved));
                    continue;
                }
                let before = self.pixel(idx);
                let mut out = before;
                for (((o, &b), &s), rule) in
                    out.c.iter_mut().zip(&before.c).zip(&source).zip(&rules)
                {
                    // Table 149 per colorant, then §11.4.4's ordinary
                    // source-over weighting on the value the rule selected.
                    // The rule decides WHICH tint competes; alpha decides how
                    // much of it lands. Collapsing the two would make a
                    // `Backdrop` component fade toward zero as alpha fell,
                    // which is the opposite of preserving it.
                    let target = rule.apply(b, s);
                    *o = if before.a >= 1.0 {
                        target.mul_add(a, b * (1.0 - a))
                    } else {
                        pdfcer_ink::pixel::composite_partial(
                            b,
                            before.a,
                            target,
                            rule.apply(0.0, s),
                            a,
                        )
                    };
                }
                // The spot planes the source named take its tint at the same
                // weighting; the rest keep the backdrop — `out` started as
                // `before`, so leaving a slot alone IS preserving it, and over
                // a backdrop that is not opaque it is weighted the same way.
                for (slot, stated) in out.s.iter_mut().zip(spots.iter()) {
                    match *stated {
                        Some(tint) if before.a >= 1.0 => *slot = a.mul_add(tint - *slot, *slot),
                        Some(tint) => {
                            *slot =
                                pdfcer_ink::pixel::composite_partial(*slot, before.a, tint, tint, a)
                        }
                        None if before.a < 1.0 => {
                            *slot = pdfcer_ink::pixel::composite_partial(
                                *slot, before.a, *slot, 0.0, a,
                            );
                        }
                        None => {}
                    }
                }
                out.a = a.mul_add(1.0 - before.a, before.a);
                self.set_pixel(idx, out);
                if out != before {
                    changed = changed.saturating_add(1);
                }
            }
        }
        changed
    }

    /// Overprint a paint into `region` (`x0, y0, x1, y1`, clamped to the
    /// buffer) with per-component `rules` (ISO 32000-1 §8.6.7 Table 149):
    /// process tints `source`, spot tints `spots` (`None` keeps the
    /// backdrop's plane), scaled by `coverage` (sized to the buffer) times
    /// `alpha`. Returns how many pixels changed.
    pub fn composite_overprint(
        &mut self,
        coverage: &Mask,
        region: (u32, u32, u32, u32),
        rules: [pdfcer_ink::overprint::ComponentRule; 4],
        source: [Chan; 4],
        spots: [Option<Chan>; crate::compositor::MAX_SPOTS],
        alpha: Chan,
    ) -> u32 {
        debug_assert_eq!(
            (coverage.width(), coverage.height()),
            (self.width, self.height)
        );
        let cov = coverage.data();
        let (x0, y0, x1, y1) = region;
        let x1 = x1.min(self.width);
        let y1 = y1.min(self.height);
        let alpha = alpha.clamp(0.0, 1.0);
        mark_dirty(self, (x0, y0, x1, y1));
        let mut changed = 0_u32;
        for y in y0..y1 {
            for x in x0..x1 {
                let idx = y.saturating_mul(self.width).saturating_add(x) as usize;
                let c = Chan::from(cov.get(idx).copied().unwrap_or(0)) / 255.0;
                if c <= 0.0 {
                    continue;
                }
                if let Some(moved) =
                    self.overprint_in_knockout(idx, rules, (source, spots), c, alpha)
                {
                    changed = changed.saturating_add(u32::from(moved));
                    continue;
                }
                let t = c * alpha;
                let before = self.pixel(idx);
                // Table 149's spot rule: §11.7.3 has every object paint every
                // spot plane, at 0.0 where it states no tint; under `OP true`
                // that 0.0 is replaced by the backdrop, so `None` keeps it.
                let after = pdfcer_ink::pixel::overprint_pixel(before, rules, source, spots, t);
                if after != before {
                    changed = changed.saturating_add(1);
                }
                self.set_pixel(idx, after);
            }
        }
        changed
    }

    /// This buffer's conversion intent, so a child buffer can be built to
    /// match its parent.
    ///
    /// Two buffers in one page that converted differently would produce a
    /// seam at every group boundary — see [`CmykBuffer::intent`]'s field
    /// documentation for why that is the failure mode worth designing
    /// against.
    pub const fn intent(&self) -> pdfcer_color::color::CmykIntent {
        self.intent
    }

    /// The ink an additive (sRGB) colour deposits in this buffer: the inverse
    /// of the table this buffer displays through, so a colour round-trips
    /// (decision 202). Not `overprint::rgb_to_cmyk`, whose max-GCR black is
    /// the inverse of the naive formula and turns a grey into pure K.
    pub fn ink_for_srgb(&self, r: f32, g: f32, b: f32) -> [f32; 4] {
        pdfcer_color::color::srgb_to_cmyk_fast(self.intent, r, g, b)
    }

    /// The ceiling this buffer was allocated under, so a child buffer is
    /// built under the same one.
    ///
    /// Already resolved, so a caller passes it straight back in as
    /// `Some(parent.max_bytes())` and never re-decides what "unset" means.
    /// See the field's documentation for why a child under a different
    /// ceiling would be a defect rather than a saving.
    pub const fn max_bytes(&self) -> usize {
        self.max_bytes
    }

    /// Multiply this buffer's alpha by a soft mask — §11.4.5.
    ///
    /// The subtractive twin of `canvas::apply_mask`, and it is **simpler**
    /// rather than merely different: `tiny_skia`'s storage is
    /// premultiplied, so the additive version has to scale the colour and
    /// the alpha together to leave the un-premultiplied colour unchanged.
    /// This buffer stores un-premultiplied colour, so scaling the alpha
    /// *is* the whole operation and the colorants are untouched by
    /// construction — which is what "the mask changes how much of the
    /// group you see, not what colour it is" means arithmetically.
    ///
    /// §11.6.4.1's `/AIS` split applies here exactly as it does there: the
    /// mask value is the *opacity* under the default `/AIS false`, so it
    /// scales `α_s` and leaves shape alone. `/AIS true` is not yet
    /// distinguished, in either implementation.
    pub fn apply_mask(&mut self, mask: &Mask) {
        // Only where something was painted: masking transparency leaves it
        // transparent, so the rest of the page is a scan of zeroes.
        let Some((x0, y0, x1, y1)) = dirty_region(self) else {
            return;
        };
        let data = mask.data();
        for y in y0..y1 {
            let row = y.saturating_mul(self.width) as usize;
            for x in x0 as usize..x1 as usize {
                let i = row.saturating_add(x);
                let (Some(&m8), Some(a)) = (data.get(i), self.alpha.get_mut(i)) else {
                    continue;
                };
                if m8 == u8::MAX || *a <= 0.0 {
                    continue;
                }
                *a *= Chan::from(m8) / 255.0;
            }
        }
    }

    /// Map every plane of `child`'s roster onto a plane of this buffer's,
    /// BY COLORANT NAME, allocating here on first sight (`Pass 239.0`).
    ///
    /// # Why a merge cannot copy spot planes by index
    ///
    /// A child buffer starts with the roster it was given — empty for an
    /// isolated group, the parent's at that moment for a knockout or
    /// non-isolated one — and allocates further planes in the order ITS
    /// content names colorants. The parent allocates in the order the page
    /// names them. So plane 0 of a child can be a colorant the parent holds
    /// at plane 2, or does not hold at all. Merging by index would put the
    /// child's ink in the wrong colorant, or — through `set_pixel`'s
    /// surplus-dropping zip — nowhere, silently. Before this existed every
    /// spot painted inside a transparency group on an ink page took one of
    /// those two routes.
    ///
    /// A child colorant the parent cannot give a plane (roster cap, byte
    /// ceiling) maps to `None`: its ink is dropped at the merge and counted
    /// in `spots_flattened`, the same refusal counter every other route
    /// increments, so the loss is disclosed rather than silent.
    pub(super) fn spot_map_from(&mut self, child: &Self) -> Vec<Option<usize>> {
        child
            .spots
            .iter()
            .map(|plane| self.spot_index(&plane.colorant, || plane.lut.clone()))
            .collect()
    }

    /// Composite a child buffer's **result** into this one as a single
    /// object — §11.4.5.
    ///
    /// # Why this exists rather than reusing the sRGB bridge
    ///
    /// Because the bridge is a **round trip**, and a round trip through a
    /// group is what makes a group's contents a different colour from
    /// identical contents painted outside it. That is not a subtle
    /// artefact on the suite transparency patches — it is precisely the
    /// mechanism the trap X detects, since the X is drawn inside the group
    /// and its surround outside it, authored to match only if both survive
    /// to the same value.
    ///
    /// With a child buffer of the same type there is no conversion at all:
    /// the group's colorants are the group's colorants, `alpha` scales its
    /// result per §11.4.5, and [`composite_element_cmyk`] applies §11.4.4's
    /// formula in the space both buffers already share.
    ///
    /// # What this does NOT do
    ///
    /// It does not perform §11.4.4's **backdrop removal**, because a child
    /// built by [`CmykBuffer::new`] starts transparent — `α_0 = 0` — which
    /// is §11.4.5's isolated case, where the correction is identically
    /// zero. A non-isolated CMYK group would need the removal and is not
    /// yet implemented; see `Canvas::group`'s `Cmyk` arm, where the
    /// approximation is named and counted.
    ///
    /// # Returns
    ///
    /// The number of pixels changed.
    pub fn composite_buffer(&mut self, child: &Self, alpha: Chan, blend: Blend) -> u32 {
        debug_assert_eq!(child.width, self.width);
        debug_assert_eq!(child.height, self.height);
        let alpha = alpha.clamp(0.0, 1.0);
        let map = self.spot_map_from(child);
        // ONLY WHERE THE CHILD WAS ACTUALLY PAINTED. A group's result is
        // transparent everywhere else by construction, and
        // `composite_element_cmyk` of a transparent source is the identity
        // -- so the rest of the page was being read, tested and skipped,
        // once per group. See the `dirty` field for the measurement.
        let Some((x0, y0, x1, y1)) = dirty_region(child) else {
            return 0;
        };
        mark_dirty(self, (x0, y0, x1, y1));
        let mut changed = 0_u32;
        for y in y0..y1 {
            for x in x0..x1 {
                let idx = y.saturating_mul(self.width).saturating_add(x) as usize;
                let mut source = child.pixel(idx);
                if source.a <= 0.0 {
                    continue;
                }
                source.s = remap_spots(source.s, &map);
                // A group's result has shape too, and it is the group's own
                // `f_g` rather than its alpha. `alpha` here is §11.4.5's outer
                // constant opacity, which scales `α` and leaves shape alone —
                // so the shape handed on is the child's UNSCALED alpha, which
                // for a child built by `CmykBuffer::new` is `f_g` exactly
                // (nothing has scaled it yet).
                let shape = source.a;
                source.a *= alpha;
                if self.composite_at(idx, source, shape, blend) {
                    changed = changed.saturating_add(1);
                }
            }
        }
        changed
    }
}

/// Widen the dirty rectangle to include `region`.
///
/// Called by every composite entry point rather than by
/// [`CmykBuffer::set_pixel`], deliberately: a per-pixel widen would cost a
/// branch and two comparisons in the innermost loop of the renderer,
/// to compute something the caller already knows as a rectangle.
pub(super) fn mark_dirty(buf: &mut CmykBuffer, region: (u32, u32, u32, u32)) {
    let (x0, y0, x1, y1) = region;
    if x0 >= x1 || y0 >= y1 {
        return;
    }
    buf.dirty = Some(match buf.dirty {
        None => (x0, y0, x1, y1),
        Some((ax0, ay0, ax1, ay1)) => (ax0.min(x0), ay0.min(y0), ax1.max(x1), ay1.max(y1)),
    });
}

/// The rectangle worth scanning: what has been written, clamped to the
/// buffer. `None` means nothing has been written.
pub(super) fn dirty_region(buf: &CmykBuffer) -> Option<(u32, u32, u32, u32)> {
    let (x0, y0, x1, y1) = buf.dirty?;
    let r = (x0, y0, x1.min(buf.width), y1.min(buf.height));
    (r.0 < r.2 && r.1 < r.3).then_some(r)
}
