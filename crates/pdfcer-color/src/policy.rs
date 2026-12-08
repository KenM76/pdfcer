//! Rendering-policy choices the standard leaves open in colour: the
//! overprint zero-tint scope, the spot-colorant device model and the page
//! blending-space source. `pdfcer-core` re-exports them in `settings`.

/// Which colour spaces get `OPM 1`'s zero-tint rule under overprint
/// (`Pass 143.0`) — turned into a setting per the standing practice rather
/// than decided silently.
///
/// # WHAT THIS IS, CORRECTED 2026-08-29 (`Pass 174.5`): IT IS A
/// DIVERGENCE UNDER ISO 32000-1, NOT A TWO-READINGS SILENCE
///
/// This block, and this type's own first line, said *"a genuine spec
/// ambiguity"* and *"there is no sentence resolving it either way"*. Audited
/// against the spec corpus by `pdfcer-spec-librarian` and **that is wrong for
/// ISO 32000-1, on three independent grounds** (register `OP-A5`):
///
/// 1. **§8.6.7's very next sentence excludes it in terms.** *"It shall not
///    apply … to any colours that are the result of a computation, such as
///    those in a shading pattern **or conversions from some other colour
///    space**."* A `DeviceGray` → `DeviceCMYK` map is precisely that, and
///    §10.3.3 even specifies the arithmetic as a `shall`.
/// 2. **Tables 148/149 row 2 enumerate the case and give it `OPM 0`
///    behaviour.** Source space *"Any process colour space (including other
///    cases of `DeviceCMYK`)"* × process colorant × `OP true, OPM 1` =
///    **"Paint source"**, identical to the `OPM 0` column. The standard did
///    not omit non-`DeviceCMYK` process spaces; it tabulated them.
/// 3. §8.6.7's escape hatch points at §8.6.5.7, **"Implicit Conversion of
///    CIE-Based Colour Spaces"** — CIE-based and nothing else. (This third
///    point is the only one the previous wording had, and alone it does read
///    like a silence.)
///
/// **ISO 32000-2 DELETES TWO OF THE THREE**, so the question is
/// **edition-gated**: 2.0 replaces the computed-colour sentence with a bare
/// *"images or shadings"*, and drops the opaque-model table entirely. Under
/// 2.0 this is much closer to a real silence. Under 1.7 it is not.
///
/// ⇒ **[`Self::GreyAsKOnly`], the shipped default, is a deliberate
/// divergence from ISO 32000-1**, and it must be *described* as a divergence.
///
/// It diverges toward Acrobat over a spot backdrop and away from it over
/// process components (see [`Self::GreyAsKOnly`]): Acrobat has a spot plane and
/// pdfcer does not, so neither value matches it everywhere.
///
/// # AND A TEST-DESIGN CONSEQUENCE THAT ALREADY COST A MEASUREMENT
///
/// Tables 148/149 also say: *"Any process colour space"* × **spot colorant**
/// × `OP true` = `c_b` — **"do not paint"** — in **both** the `OPM 0` and
/// `OPM 1` columns. So a grey fill over a **spot** backdrop preserves that
/// backdrop under **all three** of these settings and under **either**
/// reading.
///
/// **A grey-over-spot patch therefore cannot discriminate this setting at
/// all.** `Pass 174.2` ran exactly that ablation on the conformance corpus,
/// got bit-identical ink from all three values, and reported it as evidence
/// the setting was not the cause. The conclusion was right and the
/// *inference* was weaker than it looked: the result was forced by the table
/// and would have been identical on a correct implementation and a broken
/// one. **The discriminating case is grey over PROCESS components.**
/// Recorded as `OP-N3` in the spec register so nobody re-runs it.
///
/// # What the difference looks like on paper
///
/// A 50 % `DeviceGray` fill overprinting a spot backdrop. Under
/// [`Self::DeviceCmykOnly`] the grey paints all four components and **knocks
/// the spot out**; under [`Self::GreyAsKOnly`] its zero C, M and Y preserve
/// the backdrop and only K is laid down. Measured against Acrobat on the
/// print-conformance suite, **over a SPOT backdrop**: 84,120,34 (Acrobat, and
/// this setting's default) versus 127,127,127 (the literal reading).
///
/// Over PROCESS components the opposite holds (Acrobat 255,255,255, this
/// default 142,198,63).
///
/// **This example is about what PDFCER does, not about what the standard
/// requires**, and the difference is the section above. Tables 148/149 put
/// *"any process colour space" × spot colorant × `OP true`* at `c_b` under
/// **both** overprint modes — so a *conforming* engine preserves that spot
/// backdrop whichever way this setting is read. The reason pdfcer's two
/// settings differ here at all is that pdfcer **flattens a spot into C, M and
/// Y**, so there is no spot colorant for that table row to protect and the
/// paint meets the process-colorant row instead. The observable difference
/// is real; its cause is pdfcer's representation, and it will change when the
/// n-colorant buffer lands.
///
/// # Why no colour conversion is needed to implement it
///
/// The renderer already resolves a `DeviceGray` paint to CMYK before the
/// overprint rules see it — `overprint::rgb_to_cmyk` on equal RGB yields
/// `[0, 0, 0, 1-g]`, i.e. K-only, exactly. **Only the CLASSIFICATION
/// changes.** The spot backdrop's ink is likewise already in the four CMYK
/// planes by paint time (a `Separation` paint goes through its tint transform
/// into them), so *"preserve the spot backdrop"* is expressible with the
/// four-component rules alone: **this needs no new colorant plane and is not
/// blocked on the n-channel compositor.**
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[non_exhaustive]
pub enum OverprintZeroTintScope {
    /// §8.6.7 to the letter: only a **direct `DeviceCMYK`** source gets
    /// `OPM 1`'s zero-tint rule. A `DeviceGray` or `DeviceRGB` paint with
    /// `/OP true` changes nothing about which components it writes.
    ///
    /// **Strictly conforming, and THE SHIPPED DEFAULT since `Pass 244.0`
    /// (2026-09-03).** It was the non-default from `Pass 143.0` to
    /// `Pass 243.0` for the sequencing reason [`Self::GreyAsKOnly`] records
    /// at length: flipping it before pdfcer had a per-spot-colorant plane
    /// traded one wrong cell for another. The plane landed in `Pass 238.0`/
    /// `239.0`, and with it in place this reading was re-measured on the
    /// print-conformance sweep: **0 FAIL / 43 pass of 51**, against
    /// 2 FAIL / 41 pass under [`Self::GreyAsKOnly`] — the two failures being
    /// exactly the two grey-over-process cells whose reference render this
    /// reading matches (`255,255,255` both). Three patches change a pixel
    /// under the flip: those two, and a font-support page whose grey text
    /// rows move TOWARD the reference. Nothing else moves.
    ///
    /// The sentence this paragraph replaces said "it knocks a spot backdrop
    /// out where Acrobat preserves it" — true only while pdfcer flattened
    /// spots into C/M/Y. With a spot plane, a grey over a spot backdrop is
    /// Table 149's "any process space × spot colorant × OP true = c_b" under
    /// EVERY value of this setting (`OP-N3`), so the spot survives here too.
    #[default]
    DeviceCmykOnly,
    /// Additionally treat a **`DeviceGray`** source as the K-only
    /// `DeviceCMYK` it converts to, so its zero C, M and Y preserve the
    /// backdrop.
    ///
    /// **The shipped default from `Pass 143.0` to `Pass 243.0`; NOT the
    /// default since `Pass 244.0`** — see [`Self::DeviceCmykOnly`] for the
    /// measurement that moved it. Kept as a selectable value: it is what
    /// every pdfcer release up to v0.24.0 rendered, and the setting exists
    /// precisely so a reading is chosen rather than hard-coded. The paragraphs
    /// below are the record of WHY it was the default and why that reasoning
    /// ran out; they are kept legible rather than rewritten.
    ///
    /// This was "the shipped default, and this is a print-conformance axis
    /// whose measurement instrument is authored to press behaviour — so the
    /// default is determined by what the instrument is for, not by a
    /// preference."
    ///
    /// # THE SENTENCE THAT USED TO END THAT PARAGRAPH IS FALSE
    ///
    /// It read: *"Acrobat does this; the suite is scored against Acrobat."*
    /// It is quoted rather than deleted because it is the entire stated
    /// justification for this being the default, and it was never checked
    /// against the one geometry that can check it.
    ///
    /// Over a **spot** backdrop — the only shape pdfcer had a fixture for —
    /// both readings produce a defensible picture and neither identifies what
    /// the reference engine does. The discriminating case is grey over
    /// **process** components, which this project's own note `OP-N3` had
    /// already named as the missing measurement.
    ///
    /// Measured 2026-09-01 on a conformance patch of exactly that shape (a
    /// `1 g` mark under `/OP true /OPM 1` over a `0.5 0 1 0 k` backdrop):
    ///
    /// | | result |
    /// |---|---|
    /// | this default | `142,198,63` — backdrop preserved |
    /// | [`Self::DeviceCmykOnly`] | `255,255,255` — backdrop replaced |
    /// | **Acrobat** | **`255,255,255`** |
    ///
    /// So the **literal** reading is the one that matches Acrobat, and this
    /// default does not. `1 g` converts to `0 0 0 0` under any profile, so
    /// "convert then apply OPM 1" cannot account for the difference — the row
    /// assignment can, and ISO 32000-1 §11.7.4.5 Table 149 places a
    /// `DeviceGray` source in row 2 (*"any process colour space"*, `c_s` in
    /// all three columns), not in row 1, whose scope note says `DeviceCMYK`.
    ///
    /// # Why the default was nevertheless UNCHANGED until `Pass 244.0`
    ///
    /// (Historical: the condition named below — the per-spot-colorant plane
    /// — was met in `Pass 238.0`/`239.0`, and the flip followed once it was
    /// re-measured.) A sequencing decision, not an endorsement. Flipping it alone was
    /// trap-neutral across the conformance corpus: it corrects one cell and
    /// breaks another that passes today only through a **compensating
    /// error** — pdfcer flattens a spot colorant into C/M/Y for want of a spot
    /// plane, and this wrong row assignment then happens to preserve exactly
    /// those planes. Two cells swap between near-zero and ~50 mean error
    /// while the page aggregate barely moves, which is precisely the shape a
    /// whole-page metric cannot see.
    ///
    /// The honest fix is the literal row assignment **together with** the
    /// per-spot-colorant plane. Changing this default before that plane
    /// exists would trade one wrong cell for another and call it progress.
    ///
    /// Scoped to `DeviceGray` and no wider **because that is the extent of
    /// what was measured**: of the suite's 16 `Separation`-plus-`/OP true`
    /// patches, **none** carries a `DeviceRGB` fill, so extending the rule to
    /// RGB here would be an unmeasured behavioural change riding along with
    /// a measured one. [`Self::AllProcessSpaces`] is where that lives, opt-in.
    GreyAsKOnly,
    /// Treat **every** process space as the `DeviceCMYK` it converts to —
    /// `DeviceRGB` and `CalRGB` as well as `DeviceGray`.
    ///
    /// The most principled reading of *convert-then-`OPM`*: if the argument
    /// works for grey it works for any space that resolves to CMYK tints.
    /// **Not the default, because it is unmeasured.** A `DeviceRGB` source
    /// generally produces non-zero C, M and Y, so this changes little in
    /// practice — but *"changes little"* is a prediction, and the suite
    /// contains no patch that would falsify it.
    ///
    /// The specific hazard, stated so it is not discovered later: pdfcer's
    /// RGB→CMYK is a **naive** conversion, so a pure red `(1, 0, 0)` becomes
    /// `C = 0` and would preserve a cyan backdrop under this setting. Whether
    /// Acrobat agrees is not known here and was not measurable with the
    /// patches available.
    AllProcessSpaces,
}

impl OverprintZeroTintScope {
    /// Parse a settings-file / command-line token, or `None` if unknown.
    ///
    /// ONE VOCABULARY, TWO READERS. The settings parser and
    /// `pdfcer render-page --overprint-zero-tint-scope` both come here, so
    /// a token the file accepts and a token the flag accepts cannot diverge.
    /// The alternative — a `match` in each — is two spellings of one enum,
    /// and the second one is always the one that goes stale.
    ///
    /// ```
    /// use pdfcer_color::policy::OverprintZeroTintScope as Scope;
    /// assert_eq!(Scope::parse("grey_as_k_only"), Some(Scope::GreyAsKOnly));
    /// assert_eq!(Scope::parse("device_cmyk_only"), Some(Scope::DeviceCmykOnly));
    /// assert_eq!(Scope::parse("nonsense"), None);
    /// ```
    #[must_use]
    pub fn parse(token: &str) -> Option<Self> {
        match token {
            "device_cmyk_only" => Some(Self::DeviceCmykOnly),
            "grey_as_k_only" => Some(Self::GreyAsKOnly),
            "all_process_spaces" => Some(Self::AllProcessSpaces),
            _ => None,
        }
    }

    /// The settings-file token for this value — the exact inverse of
    /// [`Self::parse`].
    ///
    /// ```
    /// use pdfcer_color::policy::OverprintZeroTintScope as Scope;
    /// for s in [Scope::DeviceCmykOnly, Scope::GreyAsKOnly, Scope::AllProcessSpaces] {
    ///     assert_eq!(Scope::parse(s.as_str()), Some(s), "round trip");
    /// }
    /// ```
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::DeviceCmykOnly => "device_cmyk_only",
            Self::GreyAsKOnly => "grey_as_k_only",
            Self::AllProcessSpaces => "all_process_spaces",
        }
    }
}

/// Which **output-device model** pdfcer renders a spot colorant against
/// (`OP-A7`).
///
/// # This is a real fork in the standard, not a quality knob
///
/// ISO 32000-1 **§8.6.6.4** contains a `shall` that fires the moment a
/// `Separation` colour space is *set*, long before any overprint rule is
/// consulted:
///
/// > the conforming reader **shall determine whether the device has an
/// > available colorant** corresponding to the name of the requested space
/// > … **if it does not**, it *"shall arrange for subsequent painting
/// > operations to be performed in an alternate colour space."*
///
/// A screen has no `PANTONE 265 C` plate. Read literally, that clause says
/// a composite device must substitute the alternate space — after which the
/// ink is ordinary process colour and **overprint can no longer preserve
/// it, because there is no longer a spot colorant on the page to preserve.**
///
/// ISO 32000-**2** §10.8.3 then defines *separation simulation*: render as
/// if for a **simulated** device that does have the colorant. That is a
/// `may`, and it is 2.0-only — ISO 32000-1 has no such concept at all.
///
/// ⇒ **Both answers are conformant, and they render differently.** A white
/// object overprinting a spot backdrop knocks it out under one and preserves
/// it under the other. That is why this is a setting: the standard does not
/// choose, so pdfcer must not pretend it did.
///
/// # Why the default is [`Self::SimulateSeparations`]
///
/// Because §8.6.6.4's own **NOTE 7** says the alternate-space path *"does
/// not necessarily reflect the interactions between an object and its
/// backdrop when overprinting is enabled"* and points at separation
/// simulation as *"an alternative method to yield better results when
/// overprinting is involved"* — and §10.8.2's worked example (cyan then
/// yellow, overprinting) shows the two paths giving *"dramatically different
/// colours"*, with the composite one wrong.
///
/// **Stated honestly, because the asymmetry is real:** the default has
/// **no ISO 32000-1 basis whatsoever**. It is the recommended branch of an
/// *optional* 2.0 feature. "On the recommended branch" is a weaker claim
/// than "the conforming one", and an earlier decision record made the
/// stronger one before this clause was found.
///
/// # The consequence for any test that uses another engine as an oracle
///
/// A viewer in composite mode ([`Self::AlternateSpaceSubstitution`]) and one
/// simulating separations produce **different, both-correct** pixels for the
/// same file. So an expected-colour fixture for a spot-overprint cell
/// encodes an unstated assumption about which model the oracle was in, and
/// will fail correct code the moment that oracle's preference changes.
/// Expected values for such cells belong **per device model**.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[non_exhaustive]
pub enum SpotColorantDeviceModel {
    /// Render for a **simulated device that has the colorant** — ISO
    /// 32000-2 §10.8.3. The spot keeps its own ink plane, and overprint
    /// preserves it.
    ///
    /// **The default.** See the type's docs for why, and for the honest
    /// caveat that this branch is 2.0-only and optional.
    #[default]
    SimulateSeparations,
    /// Render for the **actual composite device**, which has no such
    /// colorant — ISO 32000-1 §8.6.6.4's `shall`. The `Separation` is
    /// converted through its tint transform at the moment its space is set,
    /// and from then on it is ordinary process ink.
    ///
    /// **Choose this to reproduce a composite viewer's output**, including
    /// Adobe Acrobat's default view. Overprint is still honoured in full —
    /// it simply has no spot colorant left to act on, which is exactly why
    /// a white object knocks the ink out under this model and preserves it
    /// under the other.
    ///
    /// Conformant under **both** editions, unlike the default.
    AlternateSpaceSubstitution,
}

impl SpotColorantDeviceModel {
    /// Parse a settings-file / command-line token, or `None` if unknown.
    ///
    /// One vocabulary, two readers — the settings parser and the CLI flag
    /// both come here, so a token the file accepts and a token the flag
    /// accepts cannot diverge. Same argument
    /// [`OverprintZeroTintScope::parse`] makes.
    ///
    /// ```
    /// use pdfcer_color::policy::SpotColorantDeviceModel as Model;
    /// assert_eq!(Model::parse("simulate_separations"), Some(Model::SimulateSeparations));
    /// assert_eq!(
    ///     Model::parse("alternate_space_substitution"),
    ///     Some(Model::AlternateSpaceSubstitution)
    /// );
    /// assert_eq!(Model::parse("nonsense"), None);
    /// ```
    #[must_use]
    pub fn parse(token: &str) -> Option<Self> {
        match token {
            "simulate_separations" => Some(Self::SimulateSeparations),
            "alternate_space_substitution" => Some(Self::AlternateSpaceSubstitution),
            _ => None,
        }
    }

    /// The settings-file token for this value — the exact inverse of
    /// [`Self::parse`].
    ///
    /// ```
    /// use pdfcer_color::policy::SpotColorantDeviceModel as Model;
    /// for m in [Model::SimulateSeparations, Model::AlternateSpaceSubstitution] {
    ///     assert_eq!(Model::parse(m.as_str()), Some(m), "round trip");
    /// }
    /// ```
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::SimulateSeparations => "simulate_separations",
            Self::AlternateSpaceSubstitution => "alternate_space_substitution",
        }
    }
}

/// Where a page's blending colour space comes from when the page group
/// does **not** declare one (spec ambiguity `PGB-A1`).
///
/// # The silence being filled, and why it is edition-dependent
///
/// **ISO 32000-1 is determinate, and it is determinate AGAINST consulting
/// the output intent.** §11.4.7 and §11.6.3 each state it independently:
/// *"If not otherwise specified, the page group's colour space **shall**
/// be inherited from the native colour space of the output device."*
/// `shall`, no hedge. And `/OutputIntent` is **absent from the 1.7
/// transparency model entirely** — the spec corpus records this as a
/// *measured* negative (`PGB-N1`), not an unfound one: a proximity scan of
/// every "output intent" line in the 756-page source against
/// `blend`/`composit`/`transparen` returns exactly one hit, §8.6.5.5's ICC
/// sentence, inspected and excluded. §14.11.5's *"informational purposes
/// only … free to disregard"* survives verbatim into 2.0.
///
/// **ISO 32000-2 opens it, and only informatively.** §11.4.7 inherits from
/// the *"actual, **assumed or simulated**"* output device and says a
/// processor **can** choose which; **Annex P is informative** and offers
/// *"from the output device, **or** from the output intent"* with **no
/// ranking, no condition and no precedence**; §11.4.7 NOTE 3 names PDF/X-4's
/// output intent as the *"implied default page blending colour space"*. The
/// only body-text rung is §10.8.3(a), a **`should`**, and it selects a
/// *colourant set* rather than a blending space.
///
/// ⇒ Two conformant PDF 2.0 processors render the same file in two
/// different blending spaces and both cite Annex P. That is what makes this
/// a setting rather than a bug: there is no reading of the standard under
/// which one of these answers is simply wrong.
///
/// # What turns on it
///
/// Overprint. §8.6.7 *prescribes* the additive branch — *"source colours
/// **shall** be converted to the device's native colour space, and **all
/// components participate in the conversion, whatever their values**"* — so
/// `Self::DeviceNative` is **conforming but degenerate**, never
/// "unspecified".
///
/// And the degeneracy is **structural, not approximate**. §11.7.4.3's
/// second bullet makes `B(c_b, c_s)` equal `c_s` for every component
/// *"specified in the current colour space"*; in sRGB every source colour
/// has already been converted to all three components, so every component
/// is specified and `B = c_s` **everywhere**. Overprint is therefore not
/// merely unsimulated in an additive space — it is **unrepresentable**, and
/// no amount of compositing work recovers it. Only an n-colorant buffer
/// does. This is worth knowing before anyone attempts a cheaper fix.
///
/// Measured on the print-conformance suite: **24 of its 51 patches request
/// overprint and receive no colorant buffer** under `Self::DeviceNative`,
/// and those 24 contain every remaining failure in the suite.
///
/// # Disclosure
///
/// Whichever source is used, the resulting blending space and **its
/// provenance** are reported off-canvas — `pdfcer` prints them on the
/// metrics line, and nothing is drawn on the page (project rule 4). An
/// inferred blending space is exactly the kind of invisible inference that
/// rule exists for: it changes every colour on the page and leaves no mark
/// saying so.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[non_exhaustive]
pub enum PageBlendSpaceSource {
    /// ISO 32000-1 §11.4.7 / §11.6.3 to the letter: the device's native
    /// space, which for pdfcer's `RGBA8` pixmap is additive.
    ///
    /// **Strictly conforming under PDF 1.7, and it renders overprint
    /// degenerately** (see the type docs). Choose this to reproduce
    /// pdfcer's pre-`Pass 122.5` output, or when the question is *"what does
    /// ISO 32000-1 literally require?"*
    DeviceNative,
    /// Consult the output intent **only when its destination profile is
    /// subtractive** (a four-or-more-colorant device class); otherwise fall
    /// back to the device's native space.
    ///
    /// **The shipped default.** Chosen on the operator's standing criterion
    /// for these — *"default it to your best guess as to what would be
    /// normally expected"* — and what is normally expected of a PDF/X print
    /// file is that it renders the way a print-oriented viewer renders it,
    /// with overprint working.
    ///
    /// The conditional is what keeps it safe: an RGB or greyscale output
    /// intent cannot drag a page into a subtractive space, so the only
    /// files this moves are ones that already declare themselves to be
    /// destined for ink.
    #[default]
    OutputIntentIfSubtractive,
    /// Consult the output intent whenever there is one, whatever its
    /// colour class.
    ///
    /// The most literal reading of Annex P's unranked *"or from the output
    /// intent"*. Kept because Annex P genuinely says this and a reader
    /// implementing it directly would land here — but not the default: an
    /// RGB output intent switching a page's blending space is a larger
    /// behavioural change than the evidence supports.
    OutputIntentAlways,
}

impl PageBlendSpaceSource {
    /// The settings-file token, stable across releases.
    #[must_use]
    pub const fn settings_token(self) -> &'static str {
        match self {
            Self::DeviceNative => "device_native",
            Self::OutputIntentIfSubtractive => "output_intent_if_subtractive",
            Self::OutputIntentAlways => "output_intent_always",
        }
    }
}
