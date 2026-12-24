//! `EditSession::{unembed,embed}_{preview,fonts}`: guard, plan, empty-plan
//! refusal, command, commit.
//!
//! Generic over [`FontSubHost`] so the refusal and the error type stay with
//! the session, which sits above this crate.

use pdfcer_fonts::fontinfo::inventory;
use pdfcer_session::apply::{self, SessionHost};

use crate::font_embed_missing::{self, EmbedPlan, EmbedRequest};
use crate::font_unembed::{self, UnembedPlan, UnembedRequest};
use crate::verbs::{embed_command, unembed_command};

/// Why a font verb stopped short of committing, apart from the host's own
/// refusal.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FontVerbError {
    /// The plan has no target; `blocked` fonts were refused by the plan.
    NothingToUnembed {
        /// Fonts the plan names as blocked.
        blocked: usize,
    },
    /// The plan has no target; `blocked` fonts were refused by the plan.
    NothingToEmbed {
        /// Fonts the plan names as blocked.
        blocked: usize,
    },
    /// The object-number space ran out while allocating a font program.
    NumbersExhausted,
}

/// What these verbs need of the edit session.
pub trait FontSubHost: SessionHost {
    /// The session's error type.
    type Error;

    /// Why a document-wide font rewrite is not allowed on this document
    /// (encryption, certification), if it is not.
    fn font_rewrite_refusal(&self) -> Option<Self::Error>;

    /// The session's error for `error`.
    fn font_verb_error(error: FontVerbError) -> Self::Error;
}

/// What un-embedding would do, writing nothing.
#[must_use]
pub fn unembed_preview<H: SessionHost + ?Sized>(
    host: &H,
    request: &UnembedRequest,
) -> UnembedPlan {
    let view = host.core().view();
    let fonts = inventory(&view);
    font_unembed::plan(&view, &fonts, request)
}

/// What embedding the missing fonts would do, writing nothing.
#[must_use]
pub fn embed_preview<H: SessionHost + ?Sized>(host: &H, request: &EmbedRequest) -> EmbedPlan {
    let view = host.core().view();
    let fonts = inventory(&view);
    font_embed_missing::plan(&view, &fonts, request)
}

/// Un-embed the fonts `request` selects as one undoable command.
///
/// # Errors
///
/// The host's refusal, or [`FontVerbError::NothingToUnembed`] when the plan
/// has no target.
pub fn unembed_fonts<H: FontSubHost + ?Sized>(
    host: &mut H,
    request: &UnembedRequest,
) -> Result<UnembedPlan, H::Error> {
    if let Some(refusal) = host.font_rewrite_refusal() {
        return Err(refusal);
    }
    let plan = unembed_preview(host, request);
    if plan.targets.is_empty() {
        return Err(H::font_verb_error(FontVerbError::NothingToUnembed {
            blocked: plan.blocked.len(),
        }));
    }
    let command = unembed_command(host.core(), &plan);
    apply::commit(host, command);
    Ok(plan)
}

/// Embed the missing fonts `request` selects as one undoable command.
///
/// # Errors
///
/// The host's refusal, [`FontVerbError::NothingToEmbed`] when the plan has no
/// target, or [`FontVerbError::NumbersExhausted`].
pub fn embed_fonts<H: FontSubHost + ?Sized>(
    host: &mut H,
    request: &EmbedRequest,
) -> Result<EmbedPlan, H::Error> {
    if let Some(refusal) = host.font_rewrite_refusal() {
        return Err(refusal);
    }
    let plan = embed_preview(host, request);
    if plan.targets.is_empty() {
        return Err(H::font_verb_error(FontVerbError::NothingToEmbed {
            blocked: plan.blocked.len(),
        }));
    }
    let command = embed_command(host.core_mut(), request, &plan)
        .map_err(|_| H::font_verb_error(FontVerbError::NumbersExhausted))?;
    apply::commit(host, command);
    Ok(plan)
}
