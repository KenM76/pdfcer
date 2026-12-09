//! The near-parallel tolerance shared by line classification and the
//! settings store. `pdfcer-vector` re-exports it at `lines::ParallelPolicy`.

/// How close to parallel counts as parallel.
///
/// # Why this is a policy and not a constant
///
/// The threshold is **not defined by anything**. SolidWorks' documented
/// behaviour is that two angled lines produce an angular dimension, and the
/// corpus search for an epsilon, a snap rule or a near-parallel threshold
/// found nothing — the catalog records it as unverified and recommends asking
/// an experienced operator, because a long-time user knows from feel whether
/// a 0.05° pair should give an angle or a distance.
///
/// pdfcer's standing rule for exactly this situation (R169) is that a choice
/// no standard makes is a SETTING, not a hard-coded number. So the value is
/// carried in, defaulted somewhere an operator can change, and never buried
/// in the geometry code.
///
/// The default of half a degree is a judgement, and is documented as one:
/// CAD-exported geometry is usually exact, so a pair that is a hair off
/// parallel is far more likely to be a rounding artefact of the exporter than
/// a deliberate 0.3° taper. An operator dimensioning a genuine shallow taper
/// can lower it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ParallelPolicy {
    /// Below this angle between the two lines, they count as parallel.
    ///
    /// Carried from `Settings::parallel_epsilon_degrees`, never read from a
    /// literal at a call site.
    pub epsilon_degrees: f64,
    /// **The operator said these two lines are parallel — believe them.**
    ///
    /// When `true`, `classify_two_lines` (`pdfcer-vector`) does not consult
    /// [`Self::epsilon_degrees`] at all and reports a parallel relation
    /// whatever the measured angle is.
    ///
    /// # Why an explicit override exists at all
    ///
    /// Requested by the operator directly (2026-08-12): *"When making or
    /// editing a dimension of this type, there should be a checkbox option to
    /// treat the two lines as parallel."*
    ///
    /// It matters because the automatic reading is a GUESS, and a global
    /// threshold cannot be right for every pair in every drawing. Two edges
    /// that are nominally parallel can arrive 0.8° apart from an exporter's
    /// rounding, or from a scan, or because the original drawing was slightly
    /// off — and the operator, looking at the part, knows which. Without an
    /// override the only remedy would be to change a global setting to author
    /// one dimension and change it back, which is how a setting becomes a
    /// thing people fight.
    ///
    /// This is the "fuzzy, never sneaky" side of project rule 4 working in
    /// the operator's favour: pdfcer's inference is visible and rejectable,
    /// and rejecting it does not mean undoing anything else.
    ///
    /// # What it does NOT do
    ///
    /// It does not move the lines and it does not fake the measurement. The
    /// distance reported is still the real perpendicular distance measured at
    /// the pick point; for lines that genuinely diverge, that distance is
    /// simply the one at the place the operator pointed. A caller that wants
    /// to disclose "these are 0.8° from parallel" still can, because the
    /// measured angle is available from `measured_angle_degrees` (`pdfcer-vector`).
    pub force_parallel: bool,
}

impl Default for ParallelPolicy {
    fn default() -> Self {
        Self {
            epsilon_degrees: 0.5,
            force_parallel: false,
        }
    }
}

impl ParallelPolicy {
    /// Build a policy from the operator's stored setting.
    ///
    /// The one conversion point between `Settings` and the geometry, so a
    /// caller cannot accidentally pass a literal where the operator's own
    /// value belongs.
    #[must_use]
    pub const fn from_setting(epsilon_degrees: f64) -> Self {
        Self {
            epsilon_degrees,
            force_parallel: false,
        }
    }

    /// The same policy with the operator's "treat as parallel" box ticked.
    #[must_use]
    pub const fn forcing_parallel(self) -> Self {
        Self {
            force_parallel: true,
            ..self
        }
    }
}
