//! A field widget's `/CA` drawn into its appearance streams (request G360).
//!
//! ISO 32000-1 Table 170: a reader does not apply `/CA` over an appearance
//! stream. `edit_widget`'s opacity is therefore drawn into every stream the
//! widget's `/AP` names, so the default render
//! (`AnnotationOpacity::AppearanceStreamOnly`), the saved file and a flatten
//! all show the fade, in every state of a check box or radio button.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use pdfcer_core::edit::{EditSession, OpacityAppearance};
use pdfcer_forms::verbs::author_spec::{NewCheckBox, NewPushButton, NewRadioButton, NewTextField};
use pdfcer_forms::verbs::widget_edit_types::WidgetEdit;
use pdfcer_model::document::Document;
use pdfcer_model::page_tree::Rect;
use pdfcer_model::writer::SaveOptions;
use pdfcer_render::{RenderOptions, render_page_view, render_page_with};

/// A white 100 x 100 page whose lower half is mid grey.
fn session() -> EditSession {
    let content = "0.5 g 0 0 100 50 re f";
    let bodies = [
        "<< /Type /Catalog /Pages 2 0 R >>".to_owned(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_owned(),
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 100 100] /Resources << >> \
         /Contents 4 0 R >>"
            .to_owned(),
        format!(
            "<< /Length {} >>\nstream\n{content}\nendstream",
            content.len()
        ),
    ];
    let mut buf = b"%PDF-1.7\n%\xE2\xE3\xCF\xD3\n".to_vec();
    let mut offsets = Vec::new();
    for (i, body) in bodies.iter().enumerate() {
        offsets.push(buf.len());
        buf.extend_from_slice(format!("{} 0 obj\n{body}\nendobj\n", i + 1).as_bytes());
    }
    let xref_at = buf.len();
    let size = bodies.len() + 1;
    buf.extend_from_slice(format!("xref\n0 {size}\n0000000000 65535 f \n").as_bytes());
    for off in &offsets {
        buf.extend_from_slice(format!("{off:010} 00000 n \n").as_bytes());
    }
    buf.extend_from_slice(
        format!("trailer\n<< /Size {size} /Root 1 0 R >>\nstartxref\n{xref_at}\n%%EOF\n")
            .as_bytes(),
    );
    EditSession::new(Document::from_bytes(buf).unwrap())
}

const BOX: Rect = Rect {
    llx: 20.0,
    lly: 20.0,
    urx: 80.0,
    ury: 80.0,
};

#[derive(Clone, Copy, Debug)]
enum Kind {
    Text,
    Check,
    Radio,
    Push,
}

const KINDS: [Kind; 4] = [Kind::Text, Kind::Check, Kind::Radio, Kind::Push];

fn add(s: &mut EditSession, kind: Kind) {
    let mut f = s.forms_mut();
    match kind {
        Kind::Text => f
            .add_text_field(
                &NewTextField::new(0, "F", BOX)
                    .with_value("MW")
                    .declining_tooltip(),
            )
            .map(drop),
        Kind::Check => f
            .add_check_box(&NewCheckBox::new(0, "F", BOX).declining_tooltip())
            .map(drop),
        Kind::Radio => f
            .add_radio_button(&NewRadioButton::new(0, "F", BOX, "A").declining_tooltip())
            .map(drop),
        Kind::Push => f
            .add_push_button(&NewPushButton::new(0, "F", BOX, "Go").declining_tooltip())
            .map(drop),
    }
    .unwrap();
}

/// Turn the check box or radio button on.
fn turn_on(s: &mut EditSession, kind: Kind) {
    let state = match kind {
        Kind::Check => "Yes",
        Kind::Radio => "A",
        _ => return,
    };
    s.forms_mut().set_button_state("F", state).unwrap();
}

fn fade(s: &mut EditSession, alpha: f64) -> Option<OpacityAppearance> {
    s.forms_mut()
        .edit_widget("F", 0, &WidgetEdit::new().with_opacity(alpha))
        .unwrap()
        .opacity_appearance
}

fn shown(s: &EditSession) -> Vec<u8> {
    let page = s.pages().unwrap()[0].clone();
    render_page_view(&s.view(), &page, 2.0)
        .unwrap()
        .pixmap
        .data()
        .to_vec()
}

fn reopened(s: &EditSession) -> Vec<u8> {
    let bytes = s.to_incremental_bytes(&SaveOptions::identity()).unwrap().0;
    let doc = Document::from_bytes(bytes).unwrap();
    let pages = pdfcer_model::page_tree::pages(&doc).unwrap();
    render_page_with(&doc, &pages[0], 2.0, &RenderOptions::default())
        .unwrap()
        .pixmap
        .data()
        .to_vec()
}

fn max_diff(a: &[u8], b: &[u8]) -> u8 {
    assert_eq!(a.len(), b.len());
    a.iter().zip(b).map(|(x, y)| x.abs_diff(*y)).max().unwrap()
}

fn composite(under: &[u8], over: &[u8], alpha: f64) -> Vec<u8> {
    under
        .iter()
        .zip(over)
        .map(|(u, o)| (f64::from(*u) * (1.0 - alpha) + f64::from(*o) * alpha).round() as u8)
        .collect()
}

/// `got` is `opaque` composited once at `alpha` over the bare page.
fn faded_once(name: &str, got: &[u8], opaque: &[u8], alpha: f64) {
    let bare = shown(&session());
    assert!(
        max_diff(&bare, opaque) > 60,
        "{name}: the opaque look paints"
    );
    let off = max_diff(got, &composite(&bare, opaque, alpha));
    assert!(off <= 3, "{name}: painted once at {alpha}, off by {off}");
    assert!(max_diff(got, opaque) > 20, "{name}: must not be opaque");
}

/// Every kind fades at 0.5 in the default render, the saved file agrees, and
/// a check box or radio faded while off is faded once turned on.
#[test]
fn every_field_kind_fades_in_the_default_render() {
    for kind in KINDS {
        for on in [false, true] {
            if on && matches!(kind, Kind::Text | Kind::Push) {
                continue;
            }
            let name = format!("{kind:?} on={on}");
            let mut opaque = session();
            add(&mut opaque, kind);
            let mut half = session();
            add(&mut half, kind);
            assert_eq!(
                fade(&mut half, 0.5),
                Some(OpacityAppearance::Drawn),
                "{name}"
            );
            if on {
                turn_on(&mut opaque, kind);
                turn_on(&mut half, kind);
            }
            let got = shown(&half);
            faded_once(&name, &got, &shown(&opaque), 0.5);
            assert_eq!(got, reopened(&half), "{name}: save and reopen");
        }
    }
}

/// Opacity 1 paints exactly as the field did before any fade, and the same
/// opacity twice is the same picture as once.
#[test]
fn back_to_one_is_the_original_and_twice_is_once() {
    for kind in KINDS {
        let mut s = session();
        add(&mut s, kind);
        turn_on(&mut s, kind);
        let before = shown(&s);
        fade(&mut s, 0.5);
        let once = shown(&s);
        assert!(max_diff(&once, &before) > 20, "{kind:?}: faded at all");
        fade(&mut s, 0.5);
        assert_eq!(shown(&s), once, "{kind:?}: twice is once");
        assert_eq!(fade(&mut s, 1.0), Some(OpacityAppearance::Drawn));
        assert_eq!(shown(&s), before, "{kind:?}: 1.0 is the original");
        assert_eq!(reopened(&s), before, "{kind:?}: and saves so");
    }
}

/// Undo takes the fade out of the pixels, redo puts it back.
#[test]
fn undo_and_redo_restore_the_drawn_fade() {
    for kind in KINDS {
        let mut s = session();
        add(&mut s, kind);
        let opaque = shown(&s);
        fade(&mut s, 0.5);
        let half = shown(&s);
        assert!(max_diff(&half, &opaque) > 20, "{kind:?}: faded at all");
        s.history_mut().undo();
        assert_eq!(shown(&s), opaque, "{kind:?}: undo");
        s.history_mut().redo();
        assert_eq!(shown(&s), half, "{kind:?}: redo");
    }
}

/// A fill regenerates a text field's appearance; the fade survives it.
#[test]
fn a_fill_keeps_the_fade() {
    let mut opaque = session();
    add(&mut opaque, Kind::Text);
    opaque.forms_mut().fill_text_field("F", "Hi").unwrap();
    let mut half = session();
    add(&mut half, Kind::Text);
    fade(&mut half, 0.5);
    half.forms_mut().fill_text_field("F", "Hi").unwrap();
    faded_once("fill", &shown(&half), &shown(&opaque), 0.5);
}

/// Flattening a faded field paints it faded.
#[test]
fn a_flatten_paints_the_fade() {
    for kind in KINDS {
        let mut s = session();
        add(&mut s, kind);
        let opaque = shown(&s);
        fade(&mut s, 0.5);
        let got = shown(&s);
        assert!(max_diff(&got, &opaque) > 20, "{kind:?}: faded at all");
        s.forms_mut().flatten_fields(None).unwrap();
        let off = max_diff(&got, &shown(&s));
        assert!(off <= 1, "{kind:?}: flatten off by {off}");
    }
}
