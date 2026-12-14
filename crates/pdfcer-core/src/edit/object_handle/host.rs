//! The session facts the object verbs in `pdfcer_vector::verbs` need that
//! live in core: the page-model memo and the content splice.

use crate::edit::EditSession;
use pdfcer_model::content::{ContentError, ContentStream};
use pdfcer_model::object::{Dict, ObjId};
use pdfcer_model::page_tree::Page;
use pdfcer_session::history::Command;
use pdfcer_session::kind::CommandKind;
use pdfcer_text_edit::verbs::splice::{self, SpliceError as S};
use pdfcer_vector::PageObjects;
use pdfcer_vector::verbs::ObjectEditError as O;
use pdfcer_vector::verbs::host::ObjectHost;
use std::sync::Arc;

impl ObjectHost for EditSession {
    fn page_content_and_objects(
        &mut self,
        page: &Page,
    ) -> Result<(Arc<ContentStream>, Arc<PageObjects>), ContentError> {
        self.page_content_and_objects_memo(page)
    }

    fn page_edit_command(
        &mut self,
        kind: CommandKind,
        content_id: ObjId,
        page: &Page,
        content: Vec<u8>,
        disclosures: &mut Vec<String>,
    ) -> Result<Command, O> {
        splice::text_edit_command(
            &mut self.core,
            kind,
            content_id,
            page,
            content,
            Vec::new(),
            disclosures,
        )
        .map(|(command, _)| command)
        .map_err(|e| match e {
            S::PageTree(e) => O::PageTree(e),
            S::ObjectNumbersExhausted => O::ObjectNumbersExhausted,
            S::NotADictionary { id, key } => O::NotADictionary { id, key },
        })
    }

    fn form_edit_command(
        &mut self,
        kind: CommandKind,
        form_id: ObjId,
        form_dict: &Dict,
        content: Vec<u8>,
    ) -> Command {
        splice::form_edit_command(&mut self.core, kind, form_id, form_dict, content)
    }
}
