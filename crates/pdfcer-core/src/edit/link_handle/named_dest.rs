//! Adding a named destination to the catalog's `/Dests` name tree.

use super::LinksMut;
use crate::edit::*;

impl LinksMut<'_> {
    /// Define a **named destination** in the catalog's `/Names` `/Dests`
    /// name tree (§12.3.2.3, §7.9.6), creating the tree if absent. One undo
    /// entry.
    ///
    /// A named destination is a level of indirection: a bookmark, link or
    /// action refers to the *name*, and the name resolves to an explicit
    /// `[page /Fit …]` array. That is what lets a document's internal links
    /// survive page reordering — the name moves with the destination, and
    /// nothing that points at it has to be rewritten.
    ///
    /// # Keys are BYTES, deliberately, and not `&str`
    ///
    /// §7.9.6 imposes **no character encoding** on name-tree keys at this
    /// level: *"any encoding of the keys may be used as long as it is
    /// self-consistent."* Real keys are UTF-16BE-with-BOM, PDFDocEncoded, a
    /// legacy platform encoding, or opaque. Taking `&str` would force a
    /// lossy round trip through UTF-8 and destroy pdfcer's ability to match a
    /// key byte-for-byte against one already in the file — so a caller with
    /// ASCII passes `b"chapter1"` or `s.as_bytes()`, and a caller carrying a
    /// key read out of another document passes it through untouched.
    ///
    /// # Which namespace, and why only one
    ///
    /// §12.3.2.3 defines **two**: the PDF 1.1 catalog `/Dests` *dictionary*
    /// (keys are name objects) and the PDF 1.2 `/Names` → `/Dests` *name
    /// tree* (keys are strings). pdfcer's reader searches both, because
    /// real files put keys in the wrong one and a type-strict resolver fails
    /// on documents other readers open.
    ///
    /// The **writer** authors only the name tree. Adding to the PDF 1.1
    /// dictionary would put new content in a form deprecated since 1996, and
    /// — the operative reason — the two namespaces have **no defined
    /// precedence**, so a document with the same key in both is one pdfcer's
    /// own reader already reports as an anomaly through
    /// `cross_namespace_resolutions`. Writing into the legacy dictionary
    /// would be pdfcer manufacturing that anomaly.
    ///
    /// So a collision is checked against **both** namespaces and refused,
    /// even though only one is written to.
    ///
    /// # The tree pdfcer writes
    ///
    /// A **single root node** carrying `Names` only — legal per Table 36
    /// (*"present in the root node if and only if `Kids` is not present"*),
    /// and the shape every reader handles.
    ///
    /// No `/Limits` is written. Table 36 scopes that key to *"intermediate
    /// and leaf nodes"*, and the spec digest's `NT-A1` lists **a root with
    /// `Limits`** among the malformed shapes readers have to tolerate.
    /// Writing one would be emitting a shape pdfcer's own reader classifies
    /// as an anomaly.
    ///
    /// Entries are re-sorted on every insert. §7.9.6 requires keys *"sorted
    /// in lexical order"*, byte-by-byte, *"shorter keys shall appear before
    /// longer ones beginning with the same byte sequence"* — which is
    /// exactly `[u8]`'s own `Ord`, so the sort needs no comparator and
    /// cannot drift from the spec's rule.
    ///
    /// # Errors
    ///
    /// - [`EditError::NamedDestinationTaken`] — the key already resolves, in
    ///   either namespace.
    /// - [`EditError::FieldNameEmpty`] — an empty key. §7.9.6 does not forbid
    ///   one, but a destination nothing can name is a destination nothing can
    ///   reach.
    /// - [`EditError::UnsupportedDestination`] — as
    ///   [`OutlineItemsMut::add_outline_item`]; only explicit page destinations are
    ///   authored, and a named destination that resolved to *another* named
    ///   destination would be a chain the spec does not define.
    /// - [`EditError::NameTreeUnsupported`] — the existing `/Dests` tree has
    ///   `/Kids`. pdfcer reads a multi-node tree and will not restructure one:
    ///   inserting correctly means splitting a leaf and fixing every
    ///   ancestor's `/Limits`, and doing it wrong yields a tree whose lookups
    ///   silently miss. Refused rather than attempted.
    /// - The encryption and certification guards.
    pub fn add_named_destination(
        &mut self,
        name: &[u8],
        destination: crate::outline::Destination,
    ) -> Result<(), EditError> {
        let this = &mut *self.session;
        if crate::encryption_gate::forbids(&this.core.base, &[PermissionBit::ModifyContents]) {
            return Err(EditError::DocumentEncrypted);
        }
        this.check_certification()?;
        if name.is_empty() {
            return Err(EditError::FieldNameEmpty);
        }

        // Resolve and refuse before allocating, so a refusal leaves the
        // session untouched — same order as `add_outline_item`.
        let crate::outline::Destination::Page { page_index, view } = &destination else {
            return Err(EditError::UnsupportedDestination {
                kind: destination_kind(&destination),
            });
        };
        let slots = this.page_slots().map_err(|_| EditError::PageOutOfRange {
            index: *page_index,
            count: 0,
        })?;
        let slot = slots.get(*page_index).ok_or(EditError::PageOutOfRange {
            index: *page_index,
            count: slots.len(),
        })?;
        let array =
            dest_array(slot.id, view).map_err(|kind| EditError::UnsupportedDestination { kind })?;

        // Both namespaces, because the reader searches both.
        if crate::pageops::references::DestinationResolver::new(&this.graph())
            .lookup(name)
            .is_some()
        {
            return Err(EditError::NamedDestinationTaken {
                name: String::from_utf8_lossy(name).into_owned(),
            });
        }

        let catalog_id = this.graph().catalog_id().ok_or(EditError::NotADictionary {
            id: ObjId::new(0, 0),
            key: "Root",
        })?;
        let Some(Object::Dict(catalog)) = this.value(catalog_id).cloned() else {
            return Err(EditError::NotADictionary {
                id: catalog_id,
                key: "Root",
            });
        };

        let names_dict = this.deref_dict(catalog.get(b"Names")).unwrap_or_default();
        let existing = names_dict.get(b"Dests").cloned();
        let mut entries: Vec<(Vec<u8>, Object)> = Vec::new();
        if let Some(obj) = &existing {
            let node = this
                .deref_dict(Some(obj))
                .ok_or(EditError::NameTreeUnsupported)?;
            if node.contains_key(b"Kids") {
                return Err(EditError::NameTreeUnsupported);
            }
            if let Some(Object::Array(arr)) = this.deref_value(node.get(b"Names")) {
                // Pairs per §7.9.6; `chunks_exact` drops a trailing orphan key, as the
                // digest (`NT-N2`) recommends.
                for pair in arr.as_chunks::<2>().0 {
                    if let [Object::String(k), value] = pair {
                        entries.push((k.clone(), value.clone()));
                    }
                }
            }
        }

        entries.push((name.to_vec(), Object::Array(array)));
        // `[u8]`'s own Ord IS §7.9.6's rule — unsigned byte comparison with
        // shorter-prefix-first. A hand-written comparator here could only
        // diverge from it.
        entries.sort_by(|a, b| a.0.cmp(&b.0));

        let mut flat = Vec::with_capacity(entries.len() * 2);
        for (key, value) in entries {
            flat.push(Object::String(key));
            flat.push(value);
        }
        let mut tree_node = Dict::new();
        tree_node.insert(Name::from(b"Names"), Object::Array(flat));

        // Written back the way it was found — an indirect node stays
        // indirect, an inline one stays inline. Rule 3: never restructure a
        // document to suit pdfcer's preference.
        let mut objects = Vec::new();
        let mut new_names = names_dict.clone();
        if let Some(Object::Reference(node_id)) = existing {
            objects.push(ObjectWrite {
                id: node_id,
                before: this.core.state.get(&node_id).cloned(),
                after: Some(Object::Dict(tree_node)),
            });
        } else {
            new_names.insert(Name::from(b"Dests"), Object::Dict(tree_node));
        }
        let mut new_catalog = catalog;
        new_catalog.insert(Name::from(b"Names"), Object::Dict(new_names));
        objects.push(ObjectWrite {
            id: catalog_id,
            before: this.core.state.get(&catalog_id).cloned(),
            after: Some(Object::Dict(new_catalog)),
        });

        this.commit(Command {
            kind: CommandKind::AddNamedDestination,
            objects,
            removals: Vec::new(),
            trailer: None,
        });
        Ok(())
    }
}
