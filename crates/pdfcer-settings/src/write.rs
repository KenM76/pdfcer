//! Writing the settings file back out, and saving it to the store.

use super::*;

impl Settings {
    /// Render the settings as the file's text, with explanatory comments.
    ///
    /// The comments are not decoration: this file is meant to be opened in
    /// a text editor, and a bare `cmyk_intent = calibrated` tells an
    /// operator nothing about what the alternatives are or what flipping it
    /// would change. Every key therefore carries its legal values.
    #[must_use]
    pub fn write_to_string(&self) -> String {
        let mut out = String::new();
        out.push_str(
            "# pdfcer settings\n\
             #\n\
             # Plain text, one `key = value` per line. Lines starting with # are\n\
             # comments. An unknown key is ignored and reported, not deleted, and a\n\
             # value pdfcer cannot read falls back to the default for that key alone —\n\
             # one bad line never discards the rest of the file.\n\
             #\n\
             # KEEP THIS FOLDER when you update pdfcer. Updating means replacing the\n\
             # program files, and everything in this folder is yours, not the\n\
             # program's.\n\n",
        );
        out.push_str(
            "# What to do when a page operation splits a preseparated page set —\n\
             # a print-ready file where one logical page is several page objects,\n\
             # one per printing plate (ISO 32000-1 section 14.11.4).\n\
             #   repair  = keep the surviving plates and update them (default)\n\
             #   discard = keep the pages, forget they were separations\n\
             #   refuse  = decline the operation instead\n",
        );
        let _ = writeln!(
            out,
            "separations = {}\n",
            match self.separations {
                SeparationPolicy::Repair => "repair",
                SeparationPolicy::Discard => "discard",
                SeparationPolicy::Refuse => "refuse",
            }
        );

        out.push_str(
            "# How CMYK colour is converted for display. The PDF standard defines no\n\
             # conversion at all (section 8.6.4.4), so this is a choice, not a fact.\n\
             #   calibrated    = match how Acrobat and most viewers render it (default).\n\
             #                   Solid black ink shows as a very dark warm grey, not\n\
             #                   pure black, because that is what those viewers do.\n\
             #   neutral_black = pure black ink renders true black. Right for CAD and\n\
             #                   line drawings, where every line is stroked in pure K.\n\
             #                   Only pure black differs; every mixed colour is still\n\
             #                   the calibrated one.\n",
        );
        let _ = writeln!(
            out,
            "cmyk_intent = {}\n",
            match self.cmyk_intent {
                CmykIntent::Calibrated => "calibrated",
                CmykIntent::NeutralBlack => "neutral_black",
            }
        );

        out.push_str(
            "# What pdfcer does when you make text BOLD or ITALIC and the real\n\
             # face may not be there.\n\
             #\n\
             # Bold is not a switch in a PDF -- it is a different typeface. So\n\
             # pdfcer looks for a real bold face first and thickens the letters\n\
             # only if it cannot find one. That ladder is the same whatever you\n\
             # set here; this only decides what pdfcer DOES about having had to\n\
             # fall back.\n\
             #   auto   = just do it, and say afterwards which it used (default).\n\
             #            You are never asked and never stopped.\n\
             #   warn   = the same, but say so loudly when the weight was faked\n\
             #            rather than real. For work where a fake bold in the\n\
             #            output is worth noticing as it happens.\n\
             #   refuse = if you specifically ask to fake it and a real face was\n\
             #            available, stop and name that face instead. Strict, and\n\
             #            what pdfcer did before this was a choice.\n\
             #\n\
             # Naming a font yourself, or forcing the fake one, always works and\n\
             # is not affected by this.\n",
        );
        let _ = writeln!(
            out,
            "style_policy = {}\n",
            style_policy_token(self.style_policy)
        );

        out.push_str(
            "# acrobat_trust_store: off (default) or at_own_risk.\n\
             # at_own_risk reads an installed Acrobat/Reader's downloaded AATL and\n\
             # EU-Trusted-List trust store to evaluate signature trust -- a local\n\
             # read of Adobe's own file, AT YOUR OWN RISK (whether relying on it\n\
             # fits the Adobe Reader licence is your call, not pdfcer's).\n",
        );
        let _ = writeln!(
            out,
            "acrobat_trust_store = {}\n",
            acrobat_trust_store_token(self.acrobat_trust_store)
        );

        out.push_str(
            "# How much memory pdfcer may use to blend a page in PRINT COLOURS.\n\
             #\n\
             # A page that declares a CMYK blending space is blended in ink rather\n\
             # than on screen, which needs 20 bytes per pixel — so the memory grows\n\
             # with the SQUARE of the zoom. Above this ceiling pdfcer blends on screen\n\
             # instead, says so, and the colours become approximate. That is why the\n\
             # same page can look slightly different at different zoom levels.\n\
             #\n\
             # Raise it to keep exact colours further in. It costs memory, and about\n\
             # 50% more time on the pages it applies to. There is NO UPPER LIMIT —\n\
             # it is your machine and your call. A value your machine cannot supply\n\
             # is not a crash: pdfcer falls back and tells you.\n\
             #   default = pdfcer's built-in ceiling\n\
             #   256mib, 1gib, 2gb, 268435456 = all accepted; mb and mib both mean\n\
             #                                  1,048,576 bytes here\n\
             #   0       = never blend in print colours at all\n\
             # Rough guide, whole A4 page: 256mib reaches about 518% zoom, 1gib\n\
             # about 1035%, 4gib about the largest page pdfcer will raster at all.\n\
             # A page with layered transparency can need up to about FOUR TIMES\n\
             # this at once, because each layer is given a buffer of its own.\n",
        );
        let _ = writeln!(
            out,
            "max_cmyk_buffer_bytes = {}\n",
            format_byte_size(self.max_cmyk_buffer_bytes)
        );

        out.push_str(
            "# How much memory one image may use while it is decoded and drawn.\n\
             # An image predicted to need more is left out, and pdfcer says how\n\
             # much it needed. Raise it to draw that image; lower it to keep\n\
             # pdfcer from using that much of the machine.\n\
             #   auto = half of this machine's memory (the default)\n\
             #   8gib, 512mb, 1073741824 = a fixed amount\n",
        );
        let _ = writeln!(
            out,
            "max_image_memory = {}\n",
            format_image_memory(self.max_image_memory)
        );
        out.push_str(
            "# Strict mode: refuse any image with more pixels than this, even when\n\
             # memory would allow it.\n\
             #   off = no pixel limit (the default)\n\
             #   100000000 = refuse images over 100 million pixels\n",
        );
        let _ = writeln!(
            out,
            "max_image_pixels = {}\n",
            format_pixel_cap(self.max_image_pixels)
        );
        self.write_render_groups(&mut out);

        out.push_str(
            "# How far apart two glyphs must be, as a multiple of the font size,\n\
             # before extracted text gets a space between them. Raise it if\n\
             # extraction is splitting words; lower it if it is running them\n\
             # together. Accepted range 0.01 to 5.0.\n",
        );
        let _ = writeln!(out, "word_gap_ratio = {}\n", self.word_gap_ratio);
        out.push_str(
            "# true: measure that gap from each page instead (the valley between\n\
             # letter gaps and word gaps), using word_gap_ratio only on a page\n\
             # where no valley shows. true or false.\n",
        );
        let _ = writeln!(out, "word_gap_auto = {}\n", self.word_gap_auto);

        out.push_str(
            "# When you dimension between two lines, how many degrees apart they may\n\
             # be and still be treated as parallel (giving a distance) rather than\n\
             # as an angle. Nothing in any standard fixes this, so it is yours to\n\
             # set: exported CAD geometry is usually exact, so a small value avoids\n\
             # calling a rounding artefact a taper. 0 means exactly parallel only.\n\
             # You can always force the parallel reading on one dimension without\n\
             # changing this. Accepted range 0 to 45.\n",
        );
        let _ = writeln!(
            out,
            "parallel_epsilon_degrees = {}\n",
            self.parallel_epsilon_degrees
        );

        out.push_str(
            "# When a picture carries a separate transparency image at a different\n\
             # size, this decides how that transparency is stretched to fit. The PDF\n\
             # standard fixes where the two line up and says nothing about how to\n\
             # stretch (section 8.9.6.3).\n\
             #   nearest     = take the single nearest transparency pixel (default).\n\
             #                 Keeps hard cut-out edges perfectly sharp and can never\n\
             #                 invent a half-transparent pixel that was not there.\n\
             #                 Can look stair-stepped.\n\
             #   box_average = average every transparency pixel the picture pixel\n\
             #                 covers. Best when the transparency is FINER than the\n\
             #                 picture, where `nearest` throws most of it away.\n\
             #   bilinear    = blend smoothly between transparency pixels. Best for a\n\
             #                 soft photographic fade supplied coarser than the\n\
             #                 picture; softens hard cut-out edges, which is usually\n\
             #                 not wanted.\n",
        );
        let _ = writeln!(
            out,
            "mask_resample = {}\n",
            mask_resample_token(self.mask_resample)
        );

        out.push_str(
            "# Where a page's BLENDING COLOUR SPACE comes from when the page group\n\
             # does not declare one. This decides whether OVERPRINT can work at all.\n\
             #\n\
             # ISO 32000-1 is determinate here -- the device's native space, which\n\
             # for pdfcer means sRGB -- and in sRGB overprint is not merely\n\
             # approximated, it is UNREPRESENTABLE. ISO 32000-2's Annex P allows the\n\
             # output intent to supply the space instead, but says so informatively\n\
             # and without ranking the two, so this is a genuine choice rather than a\n\
             # right answer and a wrong one.\n\
             #\n\
             #   device_native                 ISO 32000-1 to the letter. Reproduces\n\
             #                                 pdfcer's output before this setting\n\
             #                                 existed. Overprint renders degenerately.\n\
             #   output_intent_if_subtractive  Use the output intent's space when it is\n\
             #                                 a four-or-more-colorant one. A PDF/X\n\
             #                                 print file then renders the way a\n\
             #                                 print-oriented viewer renders it. An RGB\n\
             #                                 or grey output intent changes nothing.\n\
             #   output_intent_always          Annex P read literally: any output\n\
             #                                 intent supplies the space.\n\
             #\n\
             # Whichever is chosen, the space pdfcer actually used and WHERE IT CAME\n\
             # FROM are reported on `pdfcer render-page`'s metrics line. Nothing is\n\
             # drawn on the page.\n",
        );
        let _ = writeln!(
            out,
            "page_blend_space_source = {}\n",
            page_blend_space_source_token(self.page_blend_space_source)
        );

        out.push_str(
            "# Black point compensation (ISO 18619) for ICC colour conversions the\n\
             # document leaves open: no /UseBlackPtComp, or /Default (ISO 32000-2\n\
             # 8.6.5.9 leaves those to the processor). true maps the source's black\n\
             # to the destination's, as print workflows and Acrobat do; false converts\n\
             # colorimetrically. A file's /ON or /OFF always wins, and absolute\n\
             # colorimetric never compensates.\n",
        );
        let _ = writeln!(
            out,
            "black_point_compensation = {}\n",
            self.black_point_compensation
        );

        out.push_str(
            "# When a page composites in ink, an ICCBased CMYK colour keeps its own\n\
             # numbers as the ink (true) instead of converting to the output intent\n\
             # (false, colorimetric). A print-shop policy: 100 % magenta stays 100 %.\n",
        );
        let _ = writeln!(
            out,
            "preserve_calibrated_cmyk = {}\n",
            self.preserve_calibrated_cmyk
        );

        out.push_str(
            "# Which colour spaces get OPM 1's zero-tint rule under overprint.\n\
             # ISO 32000-1 8.6.7 scopes that rule to a DeviceCMYK source, and its one\n\
             # escape hatch points at 8.6.5.7, which covers CIE-BASED spaces only. So a\n\
             # DeviceGray fill overprinting a spot backdrop either knocks it out (the\n\
             # literal reading) or preserves it (converting grey to K-only CMYK first,\n\
             # then applying the rule). That is a DIVERGENCE, not a spec ambiguity:\n\
             # 11.7.4.5 Table 149 puts a DeviceGray source in the process-space row.\n\
             #\n\
             #   device_cmyk_only   DEFAULT (since v0.25.0). 8.6.7 to the letter: only a\n\
             #                      DeviceCMYK source skips its zero tints. Matches the\n\
             #                      reference render on every patch of the print-\n\
             #                      conformance suite now that pdfcer keeps spot inks on\n\
             #                      their own plane, so a grey over a spot still\n\
             #                      preserves it under this value.\n\
             #   grey_as_k_only     The default up to v0.24.0. Treats DeviceGray as the\n\
             #                      K-only CMYK it converts to, so its zero C, M and Y\n\
             #                      preserve a PROCESS backdrop where the standard and\n\
             #                      the reference replace it.\n\
             #   all_process_spaces also DeviceRGB and CalRGB. Principled but\n\
             #                      unmeasured -- no corpus patch exercises it\n\
             #\n\
             # A sampled image is never upgraded under any value: Table 149 already\n\
             # excludes a CMYK image from the direct-CMYK row, and a grey image is that\n\
             # case's analogue.\n",
        );
        let _ = writeln!(
            out,
            "overprint_zero_tint_scope = {}\n",
            self.overprint_zero_tint_scope.as_str()
        );

        out.push_str("# Which OUTPUT DEVICE a spot colorant is rendered for -- spec fork OP-A7.\n");
        out.push_str(
            "# ISO 32000-1 8.6.6.4 REQUIRES substituting a Separation's alternate colour\n",
        );
        out.push_str(
            "# space when the device has no colorant of that name, which a screen never\n",
        );
        out.push_str("# does. ISO 32000-2 10.8.3 PERMITS simulating a device that does. Both\n");
        out.push_str("# conform, and they differ: a white object overprinting a spot backdrop\n");
        out.push_str("# knocks it out under the first and preserves it under the second.\n");
        out.push_str("#\n");
        out.push_str("#   simulate_separations          the default -- keep the ink on its own\n"); // string-gap-exempt: a two-column layout in the settings file itself, aligning each option token with its description; the run of spaces IS the column
        out.push_str("#                                 plate; 8.6.6.4 NOTE 7 and 10.8.3 both\n"); // string-gap-exempt: a two-column layout in the settings file itself, aligning each option token with its description; the run of spaces IS the column
        out.push_str("#                                 rank this better under overprint\n"); // string-gap-exempt: a two-column layout in the settings file itself, aligning each option token with its description; the run of spaces IS the column
        out.push_str("#   alternate_space_substitution  render for the actual composite device,\n"); // string-gap-exempt: a two-column layout in the settings file itself, aligning each option token with its description; the run of spaces IS the column
        out.push_str("#                                 reproducing what a screen viewer shows\n"); // string-gap-exempt: a two-column layout in the settings file itself, aligning each option token with its description; the run of spaces IS the column
        out.push_str("#\n");
        out.push_str(
            "# Measured on the print-conformance corpus: the default trips 9 trap marks\n",
        );
        out.push_str(
            "# across the four spot patches, the alternative 16 -- those traps exist to\n",
        );
        out.push_str("# catch a composite renderer, so the corpus expects the default.\n");
        let _ = writeln!(
            out,
            "spot_colorant_device_model = {}\n",
            self.spot_colorant_device_model.as_str()
        );

        out.push_str(
            "# How a mesh shading PATCH record (shading types 6 and 7) is padded.\n\
             # ISO 32000-1 states that rule for a VERTEX, and a patch has no vertices;\n\
             # the patch clauses point back at it without saying what its unit becomes.\n\
             # ISO 32000-2 repeats the sentence word for word, so this is permanently\n\
             # ambiguous rather than merely unresearched.\n\
             #   per_record  pad each patch record to a whole byte (the default)\n\
             #   none        read the patch stream as one continuous bit string\n\
             #\n\
             # It changes nothing unless a file's BitsPerFlag/BitsPerCoordinate/\n\
             # BitsPerComponent make a record a non-multiple of 8 bits. Every mesh\n\
             # measured so far is byte aligned either way.\n",
        );
        let _ = writeln!(
            out,
            "mesh_patch_padding = {}\n",
            mesh_patch_padding_token(self.mesh_patch_padding)
        );

        out.push_str(
            "# Which look the window uses. The application's own colours and spacing\n\
             # ONLY -- it never changes a document, and nothing here is written into\n\
             # a PDF you save.\n\
             #   quiet = muted greys, one accent, tight spacing (the default)\n\
             #   airy  = lighter, roomier, softer edges\n\
             #   dark  = a dark window against a light page, as CAD tools do it\n\
             # An unrecognised name is reported when pdfcer starts and the default is\n\
             # used for that run; the name you wrote is kept, not overwritten.\n",
        );
        let _ = writeln!(out, "theme = {}\n", self.theme);

        out.push_str(
            "# How a picture is drawn when it is shown SMALLER than its own pixel\n\
             # grid. The standard only describes smoothing for making a picture\n\
             # bigger and never mentions making one smaller (section 8.9.5.3), so\n\
             # this direction is pdfcer's choice.\n\
             #   point_sample = take one pixel per dot on screen. Exact, and what the\n\
             #                  document's own smoothing switch literally asks for;\n\
             #                  thin lines can shimmer or vanish when the picture is\n\
             #                  shrunk a lot.\n\
             #   smooth       = blend the 2x2 nearest pixels. Softer, but thin lines\n\
             #                  break up once a picture is shrunk to a third or less.\n\
             #   area_average = average every pixel each dot on screen covers\n\
             #                  (default). Keeps thin lines in shrunk scans and\n\
             #                  drawings, as Acrobat does.\n",
        );
        let _ = writeln!(out, "image_minify = {}\n", minify_token(self.image_minify));

        out.push_str(
            "# How to read a four-ink (CMYK) JPEG that does not say which way round\n\
             # its ink values are stored. No document anywhere defines this; some\n\
             # 1990s Photoshop output stores the values back-to-front and says so\n\
             # nowhere. Getting it wrong turns the picture into a photographic\n\
             # negative, so the mistake is at least obvious.\n\
             #   never_invert    = take the values as stored (default). What every\n\
             #                     other major PDF reader does; a document can still\n\
             #                     declare inverted storage the proper way, and pdfcer\n\
             #                     honours that.\n\
             #   invert_on_app14 = flip the values when the file carries an Adobe\n\
             #                     marker and declares nothing. Only for a library of\n\
             #                     old Photoshop CMYK JPEGs that really are stored\n\
             #                     back-to-front.\n",
        );
        let _ = writeln!(
            out,
            "cmyk_jpeg_polarity = {}\n",
            cmyk_jpeg_polarity_token(self.cmyk_jpeg_polarity)
        );

        out.push_str(
            "# What copied or searched text shows for a character pdfcer cannot read\n\
             # at all — a font that carries no way back to real characters. The\n\
             # standard names no stand-in (section 9.10.2). CHANGING THIS CHANGES\n\
             # WHICH TEXT A SEARCH OR A TEXT-BASED REDACTION MATCHES.\n\
             #   replacement_char = the standard black-diamond question mark, one per\n\
             #                      unreadable character (default). Keeps the text the\n\
             #                      same length and is unmistakably a failure.\n\
             #   question_mark    = a plain ? instead. Survives being pasted anywhere,\n\
             #                      but is indistinguishable from a real ? in the\n\
             #                      document.\n\
             #   omit             = show nothing. The text gets shorter with no sign\n\
             #                      in the text that anything was lost, and a line\n\
             #                      whose characters are ALL unreadable disappears\n\
             #                      from the results entirely. pdfcer still counts\n\
             #                      every such character whichever setting you use.\n",
        );
        let _ = writeln!(
            out,
            "unmappable_code = {}\n",
            unmappable_token(self.unmappable_code)
        );

        out.push_str(
            "# Some documents attach a \"what this really says\" note to a piece of\n\
             # text — for a ligature, a logo, or an abbreviation. This decides\n\
             # whether that note replaces what is drawn on the page. The standard\n\
             # says one thing in section 14.9.4 and something else in a note to\n\
             # section 14.8, so both readings are defensible.\n\
             #   always      = the note wins wherever it appears (default).\n\
             #   tagged_only = the note wins only inside properly tagged content, and\n\
             #                 the drawn characters win everywhere else. Use it when a\n\
             #                 producer scatters bad notes outside its tagging.\n\
             #   glyphs      = the drawn characters always win; the note is reported\n\
             #                 but never substituted. Use it when you need what the\n\
             #                 page actually shows. Text whose ONLY real identity was\n\
             #                 in the note becomes unreadable.\n",
        );
        let _ = writeln!(
            out,
            "actual_text = {}\n",
            actual_text_token(self.actual_text)
        );

        out.push_str(
            "# What to show for a stamp, checkbox or other marked-up item that\n\
             # supplies several alternative appearances but forgets to say which one\n\
             # is current. Such a file is malformed and the standard states no\n\
             # recovery (section 12.5.5). pdfcer never repairs the file; it only\n\
             # decides what to put on screen, and counts every occurrence.\n\
             #   paint_nothing    = show nothing, and report it (default). The honest\n\
             #                      answer: pdfcer will not pick one for you.\n\
             #   first_entry      = show the first alternative the file lists.\n\
             #   off_else_nothing = show the \"off\" alternative if there is one,\n\
             #                      otherwise nothing. The checkbox-shaped guess.\n",
        );
        let _ = writeln!(out, "missing_as = {}\n", missing_as_token(self.missing_as));

        out.push_str(
            "# What a text box's colour paints when the file stores no appearance\n\
             # for it and no interior colour (section 12.5.6.6 does not say).\n\
             #   fill   = the colour fills the box, as Acrobat reads it (default)\n\
             #   border = the colour draws the outline, as pdfcer writes its own\n\
             #            text boxes\n\
             # Used both on screen and when appearances are stored in the file.\n",
        );
        let _ = writeln!(
            out,
            "free_text_c = {}\n",
            free_text_c_token(self.free_text_c)
        );

        out.push_str(
            "# A rich-text form field's style string and its default appearance can\n\
             # both set the font, size and colour of text that sets none itself;\n\
             # the standard does not say which wins.\n\
             #   rich_style_first         = the style string wins (default)\n\
             #   default_appearance_first = the default appearance wins\n",
        );
        let _ = writeln!(
            out,
            "rich_style_precedence = {}\n",
            rich_style_precedence_token(self.rich_style_precedence)
        );

        out.push_str(
            "# Two invisible bookkeeping bytes at the end of every line of a saved\n\
             # file's index table. The standard permits exactly these three and no\n\
             # others (section 7.5.4). Nothing on screen changes; only the saved\n\
             # bytes do.\n\
             #\n\
             # The default keeps whatever form the file you opened already used,\n\
             # so saving a document pdfcer did not otherwise change does not\n\
             # rewrite two bytes in every line of its index for no reason.\n\
             #   match_source = keep the form the file already uses (default);\n\
             #                  space_lf for a file that has none\n\
             #   space_lf     = always space then line-feed\n\
             #   space_cr     = always space then carriage-return\n\
             #   cr_lf        = always carriage-return then line-feed\n",
        );
        let _ = writeln!(
            out,
            "xref_entry_eol = {}\n",
            xref_entry_eol_token(self.xref_entry_eol)
        );

        out.push_str(
            "# Corner order for the /QuadPoints array pdfcer writes on highlight,\n\
             # underline, strike-out, squiggly and redaction annotations.\n\
             #\n\
             # The standard describes a counterclockwise walk; Acrobat, PDFBox and\n\
             # pdf.js all emit and expect reading order instead. pdfcer bakes a full\n\
             # appearance, so this never affects how pdfcer itself draws the mark --\n\
             # only how another tool reads the geometry back. The wrong order there\n\
             # describes a bow-tie instead of a rectangle.\n\
             #   reading_order    = upper-left, upper-right, lower-left, lower-right\n\
             #                      (default). What the readers most files are opened\n\
             #                      in expect.\n\
             #   counterclockwise = upper-left, upper-right, lower-right, lower-left.\n\
             #                      The letter of the standard, for output going to a\n\
             #                      conformance checker.\n",
        );
        let _ = writeln!(
            out,
            "quad_point_order = {}\n",
            quad_point_order_token(self.quad_point_order)
        );

        out.push_str(
            "# A page can declare that its annotations are tabbed through in widget\n\
             # order (/Tabs /W): the form fields first, in the order the page lists\n\
             # them, then everything else. PDF 2.0 says two different things about\n\
             # that second group -- its table says they follow in the same list\n\
             # order, its prose says they follow in row order -- and nobody has\n\
             # filed an erratum. pdfcer says which reading it used either way.\n\
             #   array_order = the table's reading (default). Keeps /W a pure\n\
             #                 list-order value, which is what it was added for.\n\
             #   row_order   = the prose's reading. Sorts the tail by position.\n",
        );
        let _ = writeln!(
            out,
            "widget_tab_tail = {}\n",
            widget_tab_tail_token(self.widget_tab_tail)
        );

        out.push_str(
            "# How far apart, in points, two annotations' leading edges may be and\n\
             # still count as the same row (or column) on a page that declares row\n\
             # or column tab order. The standard says rows exist and never says how\n\
             # to find them, so this number is pdfcer's -- it is disclosed with\n\
             # every order pdfcer reports. Small is the safer direction: form\n\
             # authoring tools align a row's fields exactly, and a generous value\n\
             # merges two close rows into one.\n",
        );
        let _ = writeln!(out, "tab_row_tolerance = {}\n", self.tab_row_tolerance);
        out.push_str(
            "# Whether a saved file ends with a line break after its final end-of-file\n\
             # marker. The standard requires every line to be terminated AND says the\n\
             # last line contains only the marker; both readings are legitimate.\n\
             #   lf   = end with a line break (default). Always safe.\n\
             #   none = end at the last character of the marker.\n",
        );
        let _ = writeln!(
            out,
            "trailing_eol = {}\n",
            trailing_eol_token(self.trailing_eol)
        );
        out.push_str(
            "# How an edited stream that the source file compressed is saved.\n\
             #   keep_source_filter = compress it again (default). Keeps the file small.\n\
             #   as_authored        = write it uncompressed, readable in a text editor.\n",
        );
        let _ = writeln!(
            out,
            "edited_stream_compression = {}",
            edited_stream_compression_token(self.edited_stream_compression)
        );

        out
    }

    /// The render-limit and raster-choice blocks of the file.
    fn write_render_groups(&self, out: &mut String) {
        self.render_limits.write(out);
        self.raster_choices.write(out);
    }

    /// Write the settings to `location`, creating the directory if needed.
    ///
    /// # Errors
    ///
    /// [`SaveError`] — there is no writable home, the directory could not
    /// be created, or the write itself failed. Unlike loading, saving
    /// *does* fail loudly: the operator asked for something to be
    /// remembered and is owed the truth if it was not.
    pub fn save(&self, location: &StoreLocation) -> Result<(), SaveError> {
        let Some(path) = location.path.as_ref() else {
            return Err(SaveError::NoWritableLocation);
        };
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|error| SaveError::Io {
                path: parent.to_path_buf(),
                reason: error.to_string(),
            })?;
        }
        std::fs::write(path, self.write_to_string()).map_err(|error| SaveError::Io {
            path: path.clone(),
            reason: error.to_string(),
        })
    }
}

/// Why settings could not be written.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum SaveError {
    /// Neither the portable location nor the platform fallback is usable.
    #[error(
        "no writable location for settings: the program folder is not writable and no \
         platform configuration directory could be determined"
    )]
    NoWritableLocation,
    /// The filesystem refused.
    #[error("could not write settings to {path}: {reason}")]
    Io {
        /// What was being written.
        path: PathBuf,
        /// The operating system's reason.
        reason: String,
    },
}
