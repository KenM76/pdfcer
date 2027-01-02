//! Compiles versions of each source block, one per distinct entry state
//! (value types, known constants, facts from earlier tests), so a test whose
//! outcome an earlier test already decided costs nothing when run.

use std::collections::HashMap;

use crate::code::{Block, Term};
use crate::emit::{Shape, emit};
use crate::expr::{Expr, Exprs, Fact, Id, NONE, flip};
use crate::kop::Ty;
use crate::lower::{End, SrcBlock};
use crate::typing::Body;

/// Versions of one source block that may carry constants and facts. Past
/// this, a further entry state is served by the version that assumes nothing
/// but the types, and past twice this by handing lanes to the interpreter:
/// compile work stays proportional to the program.
const VERSIONS: usize = 8;
/// Facts carried into a block; the oldest are dropped first.
const FACTS: usize = 8;
/// Size limit of one fact when rewritten for the next block.
const FACT_NODES: u32 = 64;

/// What a version assumes of one entry stack slot besides its type.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Known {
    Nothing,
    Const(u64),
    /// A constant that differs between the paths arriving here.
    Varies,
}

type Slots = Vec<(Ty, Known)>;

#[derive(Clone, PartialEq, Eq, Hash)]
struct Key {
    src: u32,
    slots: Slots,
    /// Sorted.
    facts: Vec<Fact>,
}

struct Version {
    src: u32,
    slots: Slots,
    /// Oldest first.
    facts: Vec<Fact>,
}

/// The versions compiled so far and those still to compile.
pub(crate) struct Spec<'s> {
    src: &'s [SrcBlock],
    outputs: usize,
    exprs: Exprs,
    versions: Vec<Version>,
    index: HashMap<Key, u32>,
    by_src: Vec<Vec<u32>>,
    todo: Vec<u32>,
    /// Indexed like `versions`; a version not yet compiled is a bail block.
    pub blocks: Vec<Block>,
    /// The source block of each entry of `blocks`.
    pub origin: Vec<u32>,
    pub temps: u16,
}

fn key_of(v: &Version) -> Key {
    let mut facts = v.facts.clone();
    facts.sort_unstable();
    Key {
        src: v.src,
        slots: v.slots.clone(),
        facts,
    }
}

impl<'s> Spec<'s> {
    /// An empty specialisation of `src`, whose exit leaves `outputs` operands.
    pub(crate) fn new(src: &'s [SrcBlock], outputs: usize) -> Self {
        Self {
            src,
            outputs,
            exprs: Exprs::default(),
            versions: Vec::new(),
            index: HashMap::new(),
            by_src: vec![Vec::new(); src.len()],
            todo: Vec::new(),
            blocks: Vec::new(),
            origin: Vec::new(),
            temps: 0,
        }
    }

    /// Compile everything reachable from the entry block with `inputs` real
    /// operands on the stack.
    pub(crate) fn run(&mut self, inputs: usize) {
        let slots = vec![(Ty::Real, Known::Nothing); inputs];
        let (src, facts) = (0, Vec::new());
        self.add(Version { src, slots, facts });
        while let Some(v) = self.todo.pop() {
            let block = self.compile(v).unwrap_or_else(Block::bail);
            if let Some(slot) = usize::try_from(v).ok().and_then(|i| self.blocks.get_mut(i)) {
                *slot = block;
            }
        }
    }

    fn add(&mut self, v: Version) -> u32 {
        let id = u32::try_from(self.blocks.len()).unwrap_or(u32::MAX);
        self.index.insert(key_of(&v), id);
        if let Some(list) = usize::try_from(v.src)
            .ok()
            .and_then(|i| self.by_src.get_mut(i))
        {
            list.push(id);
        }
        self.origin.push(v.src);
        self.versions.push(v);
        self.blocks.push(Block::bail());
        self.todo.push(id);
        id
    }

    fn bail_block(&mut self, src: u32) -> u32 {
        let id = u32::try_from(self.blocks.len()).unwrap_or(u32::MAX);
        self.origin.push(src);
        self.blocks.push(Block::bail());
        // Keeps `versions` indexed like `blocks`; never looked up or compiled.
        let (slots, facts) = (Vec::new(), Vec::new());
        self.versions.push(Version { src, slots, facts });
        id
    }

    /// The version of `want.src` serving entry state `want`: that state
    /// itself, or one that assumes less.
    fn version(&mut self, want: Version) -> u32 {
        if let Some(&id) = self.index.get(&key_of(&want)) {
            return id;
        }
        let siblings = usize::try_from(want.src)
            .ok()
            .and_then(|i| self.by_src.get(i));
        let siblings = siblings.cloned().unwrap_or_default();
        let want = self.widen(want, &siblings);
        if let Some(&id) = self.index.get(&key_of(&want)) {
            return id;
        }
        if siblings.len() < VERSIONS {
            return self.add(want);
        }
        let slots = want
            .slots
            .iter()
            .map(|&(ty, _)| (ty, Known::Nothing))
            .collect();
        let (src, facts) = (want.src, Vec::new());
        let plain = Version { src, slots, facts };
        if let Some(&id) = self.index.get(&key_of(&plain)) {
            return id;
        }
        if siblings.len() < VERSIONS.saturating_mul(2) {
            return self.add(plain);
        }
        self.bail_block(want.src)
    }

    /// `want` with each constant that a sibling of the same facts holds
    /// differently, or already treats as varying, marked as varying: a
    /// counter then shares one version instead of one per value.
    fn widen(&self, mut want: Version, siblings: &[u32]) -> Version {
        let mut sorted = want.facts.clone();
        sorted.sort_unstable();
        for &s in siblings {
            let Some(other) = usize::try_from(s).ok().and_then(|i| self.versions.get(i)) else {
                continue;
            };
            let mut theirs = other.facts.clone();
            theirs.sort_unstable();
            if theirs != sorted || other.slots.len() != want.slots.len() {
                continue;
            }
            let pairs = || want.slots.iter().zip(&other.slots);
            let fits = pairs()
                .all(|(a, b)| a == b || (a.0 == b.0 && is_const(a.1) && b.1 != Known::Nothing));
            if fits && pairs().any(|(a, b)| a != b) {
                let merged = pairs().map(|(a, b)| if a == b { *a } else { (a.0, Known::Varies) });
                want.slots = merged.collect();
                return want;
            }
        }
        want
    }

    fn entry_ids(&mut self, slots: &Slots) -> Vec<Id> {
        let ids = slots
            .iter()
            .enumerate()
            .map(|(j, &(ty, known))| match known {
                Known::Const(bits) => self.exprs.intern(Expr::Const(bits, ty)),
                _ => self
                    .exprs
                    .intern(Expr::Slot(u8::try_from(j).unwrap_or(u8::MAX), ty)),
            });
        ids.collect()
    }

    /// `None` when the interpreter rejects the block for every input, or the
    /// block cannot be expressed: its lanes go back to the interpreter.
    fn compile(&mut self, v: u32) -> Option<Block> {
        let version = usize::try_from(v).ok().and_then(|i| self.versions.get(i))?;
        let (src_id, slots, facts) = (version.src, version.slots.clone(), version.facts.clone());
        let src = usize::try_from(src_id).ok().and_then(|i| self.src.get(i))?;
        let entry = self.entry_ids(&slots);
        let mut body = Body::new(&mut self.exprs, &entry, &facts);
        for &step in &src.steps {
            body.step(step).ok()?;
        }
        let cond = match src.end {
            End::Branch { .. } => Some(body.pop().ok()?),
            _ => None,
        };
        let (post, order) = (
            std::mem::take(&mut body.stack),
            std::mem::take(&mut body.order),
        );
        let here = Here {
            slots: &slots,
            entry: &entry,
            post: &post,
            facts: &facts,
        };
        let (term, cond) = match (src.end, cond) {
            (End::Exit, _) => {
                let numbers = post.iter().all(|&id| self.exprs.ty(id) != Ty::Bool);
                (post.len() == self.outputs && numbers).then_some((Term::Exit, None))?
            }
            (End::Jump(t), _) => (Term::Jump(self.successor(t, &here, None)), None),
            (End::Branch { then, other }, Some(c)) => self.branch(&here, c, then, other)?,
            (End::Branch { .. }, None) => return None,
        };
        let shape = Shape {
            entry: &entry,
            order: &order,
            post: &post,
            cond,
        };
        let out = emit(&self.exprs, &shape);
        self.temps = self.temps.max(out.temps);
        let term = match term {
            Term::Branch { then, other, .. } => Term::Branch {
                cond: out.cond,
                then,
                other,
            },
            t => t,
        };
        let weight = out
            .insts
            .iter()
            .fold(1u32, |w, i| w.saturating_add(i.op.weight()));
        let checked = out.insts.iter().any(|i| i.op.fallible());
        let depth = u16::try_from(slots.len()).ok()?;
        Some(Block {
            insts: out.insts,
            term,
            depth,
            weight,
            checked,
        })
    }

    fn branch(
        &mut self,
        here: &Here<'_>,
        c: Id,
        then: u32,
        other: u32,
    ) -> Option<(Term, Option<Id>)> {
        if self.exprs.ty(c) != Ty::Bool {
            return None;
        }
        if let Some(v) = self.exprs.value(c) {
            let taken = if v != 0.0 { then } else { other };
            return Some((Term::Jump(self.successor(taken, here, None)), None));
        }
        let then = self.successor(then, here, Some((c, true)));
        let other = self.successor(other, here, Some((c, false)));
        Some((
            Term::Branch {
                cond: 0,
                then,
                other,
            },
            Some(c),
        ))
    }

    /// The version of source block `src` entered from the end state `here`,
    /// having learned that `test.0` is `test.1`.
    fn successor(&mut self, src: u32, here: &Here<'_>, test: Option<(Id, bool)>) -> u32 {
        let mut slot_of: HashMap<Id, u8> = HashMap::new();
        let mut slots = Slots::with_capacity(here.post.len());
        for (j, &id) in here.post.iter().enumerate() {
            let ty = self.exprs.ty(id);
            let kept = here.entry.get(j) == Some(&id);
            let known = match (self.exprs.get(id), here.slots.get(j)) {
                (Expr::Const(bits, _), _) => Known::Const(bits),
                (_, Some(&(_, Known::Varies))) if kept => Known::Varies,
                _ => Known::Nothing,
            };
            if !matches!(known, Known::Const(_)) {
                slot_of
                    .entry(id)
                    .or_insert(u8::try_from(j).unwrap_or(u8::MAX));
            }
            slots.push((ty, known));
        }
        let mut facts = here.facts.to_vec();
        if let Some((c, truth)) = test {
            self.exprs.learn(c, truth, &mut facts);
        }
        let mut moved = Vec::new();
        for (a, b, mask) in facts {
            if let Some(f) = self.rebase(a, b, mask, &slot_of)
                && !moved.contains(&f)
            {
                moved.push(f);
            }
        }
        let extra = moved.len().saturating_sub(FACTS);
        moved.drain(..extra);
        self.version(Version {
            src,
            slots,
            facts: moved,
        })
    }

    fn rebase(&mut self, a: Id, b: Id, mask: u8, slot_of: &HashMap<Id, u8>) -> Option<Fact> {
        let mut budget = FACT_NODES;
        let a = self.exprs.rebase(a, slot_of, &mut budget)?;
        if b == NONE {
            return self.exprs.value(a).is_none().then_some((a, NONE, mask));
        }
        let b = self.exprs.rebase(b, slot_of, &mut budget)?;
        let constant = self.exprs.value(a).is_some() && self.exprs.value(b).is_some();
        if constant || a == b {
            return None;
        }
        Some(if a > b {
            (b, a, flip(mask))
        } else {
            (a, b, mask)
        })
    }
}

fn is_const(k: Known) -> bool {
    matches!(k, Known::Const(_))
}

/// The state at the end of the block being compiled.
struct Here<'a> {
    slots: &'a Slots,
    entry: &'a [Id],
    post: &'a [Id],
    facts: &'a [Fact],
}
