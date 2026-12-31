//! What several parses share (a [`ParseMeter`], a value budget), and the
//! per-value guards of [`Parser::parse_value`].

use std::cell::Cell;

use super::{MAX_NESTING_DEPTH, ParseError, ParseErrorKind, ParseMeter, Parser};

impl<'a> Parser<'a> {
    /// Share `meter` with this parse (builder form).
    #[must_use]
    pub(crate) const fn with_meter(mut self, meter: &'a ParseMeter) -> Self {
        self.meter = Some(meter);
        self
    }

    /// Count every value this parse builds against `nodes`, which several
    /// parses may share; at zero the parse fails with
    /// [`ParseErrorKind::BudgetSpent`] before building more.
    #[must_use]
    pub(crate) const fn with_node_budget(mut self, nodes: &'a Cell<usize>) -> Self {
        self.nodes = Some(nodes);
        self
    }

    /// Refuse a value nested deeper than [`MAX_NESTING_DEPTH`], or one past
    /// the budget.
    pub(super) fn admit_value(&self, depth: usize) -> Result<(), ParseError> {
        if depth > MAX_NESTING_DEPTH {
            return Err(ParseError::new(
                self.offset(),
                ParseErrorKind::DepthExceeded,
            ));
        }
        if let Some(nodes) = self.nodes {
            let Some(left) = nodes.get().checked_sub(1) else {
                return Err(ParseError::new(self.offset(), ParseErrorKind::BudgetSpent));
            };
            nodes.set(left);
        }
        Ok(())
    }
}

#[cfg(test)]
#[allow(clippy::expect_used)] // a panic fails the test
mod tests {
    use super::*;

    #[test]
    fn a_shared_budget_stops_the_parse_that_spends_it() {
        let nodes = Cell::new(4);
        let parse = |src: &[u8]| Parser::at(src, 0).with_node_budget(&nodes).parse_object();
        assert!(parse(b"[1 2]").is_ok(), "the array and its two items");
        let err = parse(b"[1 2]").expect_err("two left, three wanted");
        assert_eq!(err.kind, ParseErrorKind::BudgetSpent);
        assert_eq!(nodes.get(), 0);
    }

    #[test]
    fn no_budget_means_no_count() {
        let many = format!("[{}]", "<<>>".repeat(10_000));
        assert!(Parser::at(many.as_bytes(), 0).parse_object().is_ok());
    }
}
