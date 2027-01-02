//! Flattens the program tree into straight-line source blocks joined by
//! branches, numbered in source order (so every jump goes forward).

use crate::{Node, Operator, Value};

/// One straight-line item.
#[derive(Clone, Copy)]
pub(crate) enum Step {
    Push(Value),
    Op(Operator),
}

/// How a source block ends. `If` and `IfElse` pop the condition first.
#[derive(Clone, Copy)]
pub(crate) enum End {
    Exit,
    Jump(u32),
    Branch { then: u32, other: u32 },
}

pub(crate) struct SrcBlock {
    pub steps: Vec<Step>,
    pub end: End,
}

/// What to do when the node list on top of the work stack runs out.
enum After<'a> {
    Done,
    /// The `then` body of an `if` that branched from block `.0`.
    Then(u32),
    /// The `then` body of an `ifelse`; `.1` is the `else` body still to do.
    ThenElse(u32, &'a [Node]),
    /// The `else` body; `.0` is the last block of the `then` body.
    Else(u32),
}

struct Frame<'a> {
    nodes: std::slice::Iter<'a, Node>,
    after: After<'a>,
}

fn open(blocks: &mut Vec<SrcBlock>) -> u32 {
    let id = u32::try_from(blocks.len()).unwrap_or(u32::MAX);
    blocks.push(SrcBlock {
        steps: Vec::new(),
        end: End::Exit,
    });
    id
}

fn set_end(blocks: &mut [SrcBlock], at: u32, end: End) {
    if let Some(b) = usize::try_from(at).ok().and_then(|i| blocks.get_mut(i)) {
        b.end = end;
    }
}

fn set_other(blocks: &mut [SrcBlock], at: u32, other: u32) {
    if let Some(b) = usize::try_from(at).ok().and_then(|i| blocks.get_mut(i))
        && let End::Branch { then, .. } = b.end
    {
        b.end = End::Branch { then, other };
    }
}

/// The source blocks of `code`; block 0 is the entry.
pub(crate) fn lower(code: &[Node]) -> Vec<SrcBlock> {
    let mut blocks = Vec::new();
    let mut cur = open(&mut blocks);
    let mut stack = vec![Frame {
        nodes: code.iter(),
        after: After::Done,
    }];
    while let Some(frame) = stack.last_mut() {
        match frame.nodes.next() {
            Some(Node::Push(v)) => push_step(&mut blocks, cur, Step::Push(*v)),
            Some(Node::Op(op)) => push_step(&mut blocks, cur, Step::Op(*op)),
            Some(Node::If(body)) => {
                let then = open(&mut blocks);
                set_end(&mut blocks, cur, End::Branch { then, other: then });
                let (nodes, after) = (body.iter(), After::Then(cur));
                stack.push(Frame { nodes, after });
                cur = then;
            }
            Some(Node::IfElse(body, other)) => {
                let then = open(&mut blocks);
                set_end(&mut blocks, cur, End::Branch { then, other: then });
                let (nodes, after) = (body.iter(), After::ThenElse(cur, other));
                stack.push(Frame { nodes, after });
                cur = then;
            }
            None => {
                let Some(done) = stack.pop() else { break };
                cur = close(&mut blocks, &mut stack, cur, done.after);
            }
        }
    }
    blocks
}

fn push_step(blocks: &mut [SrcBlock], cur: u32, step: Step) {
    if let Some(b) = usize::try_from(cur).ok().and_then(|i| blocks.get_mut(i)) {
        b.steps.push(step);
    }
}

/// Finish a body whose last block is `cur`; returns the block to continue in.
fn close<'a>(
    blocks: &mut Vec<SrcBlock>,
    stack: &mut Vec<Frame<'a>>,
    cur: u32,
    after: After<'a>,
) -> u32 {
    match after {
        After::Done => cur,
        After::Then(branch) => {
            let next = open(blocks);
            set_end(blocks, cur, End::Jump(next));
            set_other(blocks, branch, next);
            next
        }
        After::ThenElse(branch, other) => {
            let start = open(blocks);
            set_other(blocks, branch, start);
            let (nodes, after) = (other.iter(), After::Else(cur));
            stack.push(Frame { nodes, after });
            start
        }
        After::Else(then_last) => {
            let next = open(blocks);
            set_end(blocks, then_last, End::Jump(next));
            set_end(blocks, cur, End::Jump(next));
            next
        }
    }
}
