//! The undo transaction every claim-bearing conversion (PDF/A, PDF/X) runs
//! in: the steps as one group, the claim as another, both folded into one
//! entry when the claim may stay, both taken back when it may not.

use crate::{PdfaVerdict, PdfxVerdict};
use pdfcer_session::apply::{self, SessionHost};
use pdfcer_session::fold;
use pdfcer_session::kind::CommandKind;

/// The overall answer a conversion's claim is settled on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClaimVerdict {
    /// An error-severity requirement still fails.
    Fails,
    /// Nothing failed, but something was not checked or needs a person.
    Unconfirmed,
    /// Every requirement was checked and passed.
    Conforms,
}

impl From<PdfaVerdict> for ClaimVerdict {
    fn from(v: PdfaVerdict) -> Self {
        match v {
            PdfaVerdict::Fails => Self::Fails,
            PdfaVerdict::Unconfirmed => Self::Unconfirmed,
            PdfaVerdict::Conforms => Self::Conforms,
        }
    }
}

impl From<PdfxVerdict> for ClaimVerdict {
    fn from(v: PdfxVerdict) -> Self {
        match v {
            PdfxVerdict::Fails => Self::Fails,
            PdfxVerdict::Unconfirmed => Self::Unconfirmed,
            PdfxVerdict::Conforms => Self::Conforms,
        }
    }
}

/// A session that can fold the commands a closure commits into one undo
/// entry.
pub trait UndoGroupHost: SessionHost + Sized {
    /// Run `f` so every command it commits folds into one undo entry of
    /// `kind`; nothing committed leaves the stack unchanged.
    fn grouped<R>(&mut self, kind: CommandKind, f: impl FnOnce(&mut Self) -> R) -> R;
    /// The serial of the newest undo entry, `0` when there is none.
    fn undo_top_serial(&self) -> u64;
}

/// Which of a conversion's two undo groups committed anything.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Staged {
    /// The steps committed at least one command.
    pub stepped: bool,
    /// The claim committed at least one command.
    pub claimed: bool,
}

/// Run `steps`, then `claim`, each as its own undo group of `kind`, both
/// reporting into `report`.
///
/// # Errors
///
/// Whatever `steps` or `claim` return; the entries either committed are
/// taken back first, so nothing is changed.
pub fn run_conversion<H: UndoGroupHost, R, E>(
    host: &mut H,
    kind: CommandKind,
    report: &mut R,
    steps: impl FnOnce(&mut H, &mut R) -> Result<(), E>,
    claim: impl FnOnce(&mut H, &mut R) -> Result<(), E>,
) -> Result<Staged, E> {
    let start = host.undo_top_serial();
    let ran = host.grouped(kind, |h| steps(h, report));
    let stepped = host.undo_top_serial() != start;
    if let Err(e) = ran {
        if stepped {
            apply::revert_last(host);
        }
        return Err(e);
    }
    let before_claim = host.undo_top_serial();
    let written = host.grouped(kind, |h| claim(h, report));
    let claimed = host.undo_top_serial() != before_claim;
    if let Err(e) = written {
        for _ in 0..usize::from(claimed).saturating_add(usize::from(stepped)) {
            apply::revert_last(host);
        }
        return Err(e);
    }
    Ok(Staged { stepped, claimed })
}

/// What decides whether a conversion's claim may stay.
#[derive(Debug, Clone, Copy)]
pub struct Settlement<'a> {
    /// The validation verdict on the converted document.
    pub verdict: ClaimVerdict,
    /// The claim in prose, such as `PDF/A-2b`.
    pub claim: &'a str,
    /// An unconfirmed verdict refuses the claim.
    pub require_conforms: bool,
    /// Keep the steps when the claim is refused.
    pub keep_partial: bool,
    /// How many error-severity findings remain.
    pub failed: usize,
}

/// How a settlement ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Settled {
    /// The claim is in the document.
    pub claimed: bool,
    /// The claim was refused and the steps were kept without it.
    pub kept_partial: bool,
}

/// Keep the claim when the verdict allows it, folding the conversion into
/// one undo entry of `kind`; otherwise take it, and the steps unless asked
/// to keep them, back. Every outcome is disclosed.
pub fn settle_claim<H: SessionHost + ?Sized>(
    host: &mut H,
    kind: CommandKind,
    settlement: &Settlement<'_>,
    staged: Staged,
    disclosures: &mut Vec<String>,
) -> Settled {
    let Staged { stepped, claimed } = staged;
    let accept = match settlement.verdict {
        ClaimVerdict::Conforms => true,
        ClaimVerdict::Unconfirmed => !settlement.require_conforms,
        ClaimVerdict::Fails => false,
    };
    let claim = settlement.claim;
    if accept {
        let entries = usize::from(stepped).saturating_add(usize::from(claimed));
        fold::coalesce_top(&mut host.core_mut().undo, entries, kind);
        if settlement.verdict == ClaimVerdict::Unconfirmed {
            disclosures.push(format!(
                "The {claim} claim was written on an unconfirmed validation: nothing \
                 failed, but some requirements were not checked or need a person."
            ));
        }
        return Settled {
            claimed,
            kept_partial: false,
        };
    }
    if claimed {
        apply::revert_last(host);
    }
    let reason = if settlement.verdict == ClaimVerdict::Fails {
        format!("{} requirement(s) still fail", settlement.failed)
    } else {
        "the validation was not confirmed and a confirmed result was required".to_owned()
    };
    disclosures.push(format!("The {claim} claim was NOT written: {reason}."));
    let mut settled = Settled::default();
    if stepped && settlement.keep_partial {
        settled.kept_partial = true;
        disclosures
            .push("The conversion steps were kept without the claim (one undo entry).".to_owned());
    } else if stepped {
        apply::revert_last(host);
        disclosures
            .push("Every conversion step was taken back; the document is unchanged.".to_owned());
    }
    settled
}
