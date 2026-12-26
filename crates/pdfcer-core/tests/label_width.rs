//! A header, footer or Bates line wider than the room its position has on a
//! page is refused before anything is written, naming the first such page;
//! one that fits stamps. Fixtures are built inline (rule 7).

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use pdfcer_core::edit::{CommandKind, EditError, EditSession};
use pdfcer_model::document::Document;
use pdfcer_pagemarks::bates::{BatesError, BatesNumbering, BatesPosition, BatesStamp};
use pdfcer_pagemarks::running_text::{
    RunningText, RunningTextAlign, RunningTextError, RunningTextKind,
};

/// A document of blank pages, one per `(width, height, rotate)`.
fn pages(sizes: &[(u32, u32, u32)]) -> EditSession {
    let kids: Vec<String> = (0..sizes.len()).map(|i| format!("{} 0 R", i + 3)).collect();
    let mut bodies = vec![
        "<< /Type /Catalog /Pages 2 0 R >>".to_owned(),
        format!(
            "<< /Type /Pages /Kids [{}] /Count {} >>",
            kids.join(" "),
            sizes.len()
        ),
    ];
    for (w, h, r) in sizes {
        bodies.push(format!(
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {w} {h}] /Rotate {r} >>"
        ));
    }
    let mut buf = b"%PDF-1.7\n".to_vec();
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
    EditSession::new(Document::from_bytes(buf).expect("fixture loads"))
}

/// 40 characters, 200 pt wide in 10 pt Helvetica (`x` is 500/1000).
const FORTY: &str = "xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx";

const ALIGNS: [RunningTextAlign; 3] = [
    RunningTextAlign::Left,
    RunningTextAlign::Center,
    RunningTextAlign::Right,
];

fn footer(text: &str, align: RunningTextAlign) -> RunningText {
    let mut t = RunningText::new(RunningTextKind::Footer, text);
    t.align = align;
    t
}

/// A 36-character label: 34 `x` plus 6 digits, about 203 pt at 10 pt.
fn bates(position: BatesPosition) -> BatesStamp {
    let mut s = BatesStamp::new(BatesNumbering::new(&FORTY[..34], 6, ""));
    s.position = position;
    s
}

fn too_wide_page(e: &EditError) -> usize {
    match e {
        EditError::RunningText(RunningTextError::TooWide { page, .. })
        | EditError::Bates(BatesError::TooWide { page, .. }) => *page,
        other => panic!("expected TooWide, got {other:?}"),
    }
}

#[test]
fn a_footer_wider_than_a_narrow_page_is_refused_at_every_alignment() {
    for align in ALIGNS {
        let mut s = pages(&[(120, 300, 0)]);
        let e = s
            .page_ops_mut()
            .stamp_running_text(&footer(FORTY, align))
            .unwrap_err();
        assert_eq!(too_wide_page(&e), 1, "{align:?}");
        let room = if align == RunningTextAlign::Center {
            "120"
        } else {
            "84"
        };
        let EditError::RunningText(inner) = &e else {
            panic!("{e:?}");
        };
        assert_eq!(
            *inner,
            RunningTextError::TooWide {
                page: 1,
                line: FORTY.to_owned(),
                width: "200".to_owned(),
                room: room.to_owned(),
            }
        );
        assert!(e.to_string().contains("page 1"), "{e}");
        assert_eq!(
            s.revision().undo_kind(),
            None,
            "{align:?} committed something"
        );
    }
}

#[test]
fn the_same_footer_on_a_letter_page_stamps() {
    for align in ALIGNS {
        let mut s = pages(&[(612, 792, 0)]);
        s.page_ops_mut()
            .stamp_running_text(&footer(FORTY, align))
            .expect("fits");
        assert_eq!(
            s.revision().undo_kind(),
            Some(CommandKind::StampRunningText)
        );
    }
}

#[test]
fn the_first_page_that_overflows_is_named_with_its_filled_line() {
    let mut s = pages(&[(612, 792, 0), (120, 300, 0)]);
    let line = format!("{FORTY} {{page}}");
    let e = s
        .page_ops_mut()
        .stamp_running_text(&footer(&line, RunningTextAlign::Center))
        .unwrap_err();
    assert_eq!(too_wide_page(&e), 2);
    let EditError::RunningText(RunningTextError::TooWide { line, .. }) = &e else {
        panic!("{e:?}");
    };
    assert_eq!(*line, format!("{FORTY} 2"));
    assert_eq!(s.revision().undo_kind(), None);
}

#[test]
fn a_rotated_page_is_measured_across_its_displayed_width() {
    // 300 wide in user space, 120 wide as displayed.
    let mut s = pages(&[(300, 120, 90)]);
    let e = s
        .page_ops_mut()
        .stamp_running_text(&footer(FORTY, RunningTextAlign::Center))
        .unwrap_err();
    assert_eq!(too_wide_page(&e), 1);
    assert_eq!(s.revision().undo_kind(), None);
}

#[test]
fn bates_labels_get_the_same_checks() {
    let positions = [
        BatesPosition::BottomLeft,
        BatesPosition::BottomCenter,
        BatesPosition::BottomRight,
    ];
    for position in positions {
        let mut s = pages(&[(120, 300, 0)]);
        let e = s
            .page_ops_mut()
            .stamp_bates(&bates(position), 1)
            .unwrap_err();
        assert_eq!(too_wide_page(&e), 1, "{position:?}");
        assert!(e.to_string().contains("page 1"), "{e}");
        assert_eq!(s.revision().undo_kind(), None);

        let mut wide = pages(&[(612, 792, 0)]);
        wide.page_ops_mut()
            .stamp_bates(&bates(position), 1)
            .expect("fits");
        assert_eq!(wide.revision().undo_kind(), Some(CommandKind::StampBates));
    }

    let mut two = pages(&[(612, 792, 0), (120, 300, 0)]);
    let e = two
        .page_ops_mut()
        .stamp_bates(&bates(BatesPosition::BottomCenter), 1)
        .unwrap_err();
    assert_eq!(too_wide_page(&e), 2);
    let EditError::Bates(BatesError::TooWide { label, .. }) = &e else {
        panic!("{e:?}");
    };
    assert_eq!(*label, format!("{}000002", &FORTY[..34]));
    assert_eq!(two.revision().undo_kind(), None);

    let mut rotated = pages(&[(300, 120, 90)]);
    let e = rotated
        .page_ops_mut()
        .stamp_bates(&bates(BatesPosition::TopCenter), 1)
        .unwrap_err();
    assert_eq!(too_wide_page(&e), 1);
    assert_eq!(rotated.revision().undo_kind(), None);
}
