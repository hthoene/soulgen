//! The compact form of a finished plan: only the nodes that hold something (rivers, lakes and the
//! sea nodes rivers end at) are kept, found through one bit per lattice node. Most of a
//! continent is dry land or sea, so a plan shrinks to a fraction of its lattice and the plans
//! of every continent a world start asks for fit in memory at once.

use super::{Kind, Node, Plan, to_i32_usize};

/// Which of 32 consecutive lattice nodes are kept, and how many are before them.
#[derive(Debug, Clone, Copy)]
pub(super) struct Marks {
    bits: u32,
    before: u32,
}

impl Marks {
    /// The position among the kept nodes of the node at `bit`, if it is kept.
    fn slot(self, bit: usize) -> Option<usize> {
        let below = self.bits & ((1 << bit) - 1);
        (self.bits >> bit & 1 == 1).then_some((self.before + below.count_ones()) as usize)
    }
}

impl Plan {
    /// Drops the nodes holding nothing: dry land and open sea that no river's course moved.
    pub(super) fn pack(&mut self) {
        let kept = |node: &Node, shift: &[i8; 2]| {
            matches!(node.kind, Kind::River | Kind::Lake) || *shift != [0; 2]
        };
        let mut marks = Vec::with_capacity(self.nodes.len().div_ceil(32));
        let (mut nodes, mut shifts) = (Vec::new(), Vec::new());
        for (some, moved) in self.nodes.chunks(32).zip(self.shifts.chunks(32)) {
            let before = u32::try_from(nodes.len()).unwrap_or(u32::MAX);
            let mut bits = 0;
            for (bit, (node, shift)) in some.iter().zip(moved).enumerate() {
                if kept(node, shift) {
                    bits |= 1 << bit;
                    nodes.push(*node);
                    shifts.push(*shift);
                }
            }
            marks.push(Marks { bits, before });
        }
        self.marks = marks.into_boxed_slice();
        self.nodes = nodes.into_boxed_slice();
        self.shifts = shifts.into_boxed_slice();
    }

    /// Where node `k` lies in `nodes` and `shifts`: at `k` until the plan is packed, then
    /// `None` for the nodes dropped.
    pub(super) fn slot(&self, k: usize) -> Option<usize> {
        if self.marks.is_empty() {
            return Some(k);
        }
        self.marks.get(k / 32)?.slot(k % 32)
    }

    /// The nodes kept of row `j` of the packed plan from column `i0` to `i1` (clamped to the
    /// plan), with their columns.
    pub(in crate::hydrology) fn row(
        &self,
        j: i32,
        i0: i32,
        i1: i32,
    ) -> impl Iterator<Item = (i32, Node)> {
        let row = usize::try_from(j).ok().filter(|&j| j < self.depth);
        let clamp = |i: i32| usize::try_from(i).unwrap_or(0).min(self.width);
        let first = row.unwrap_or(0) * self.width;
        let (start, end) = match row {
            Some(_) => (first + clamp(i0), first + clamp(i1.saturating_add(1))),
            None => (0, 0),
        };
        let words = if start < end {
            start / 32..end.div_ceil(32)
        } else {
            0..0
        };
        words.flat_map(move |word| {
            let marks = self.marks.get(word).copied();
            let marks = marks.unwrap_or(Marks { bits: 0, before: 0 });
            let base = word * 32;
            let from = start.saturating_sub(base);
            let upto = (end - base).min(32);
            let mut left = marks.bits & (u32::MAX << from) & (u32::MAX >> (32 - upto));
            std::iter::from_fn(move || {
                let bit = (left != 0).then(|| left.trailing_zeros() as usize)?;
                left &= left - 1;
                let node = self.nodes.get(marks.slot(bit)?)?;
                Some((to_i32_usize(base + bit - first), *node))
            })
        })
    }
}
