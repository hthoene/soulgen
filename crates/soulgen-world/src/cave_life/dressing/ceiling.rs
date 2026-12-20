//! Ceilings of the pocket dressing: root ceilings, hanging gardens, dripstone tufts along
//! cracks, glow lichen and cobwebs.

use soulgen_core::tree::Layer;

use super::{
    Area, Buffers, COBWEB, CRACK, Column, DRIPSTONE, DRY, DRY_HUMIDITY, Dressing, GARDEN, LICHEN,
    LICHEN_PATCH, LONGEST_CURTAIN, LUSH, ROLL, ROOT_DEPTH, ROOTS, SHARES, TUFT, TUFT_PAIR, Taken,
    above, int, push,
};
use crate::flora::shape::f;

impl Dressing {
    /// Dresses the ceiling over the air `bottom..=top`, standing a stalagmite on the floor if
    /// `floor_free`; returns what the run holds then.
    pub(super) fn ceiling(
        &self,
        area: &Area<'_>,
        c: &Column,
        [bottom, top]: [i32; 2],
        [look, floor_free]: [u8; 2],
        b: &mut Buffers,
    ) -> Taken {
        let (x, z) = (c.x, c.z);
        let at = [x, top + 1, z];
        let height = top - bottom + 1;
        let mut taken = Taken {
            stand: bottom - 1,
            hang: top + 1,
        };
        if let Some(hang) = self.roots(c, at, height, look, b) {
            taken.hang = hang;
            return taken;
        }
        if look == LUSH
            && let Some(hang) = self.garden(at, height, b)
        {
            taken.hang = hang;
            return taken;
        }
        let roll = self.roll(at, ROLL);
        let crack = look == DRIPSTONE && self.noise(CRACK, at, [15.0, 9.0]).abs() < 0.05;
        let share = c.drip
            * if look == DRIPSTONE {
                SHARES.dripstone_tufts
            } else {
                SHARES.tufts
            };
        let tuft = self.noise(TUFT, at, [10.0, 7.0]) > above(share * c.rich) && roll < 0.45;
        if (crack || tuft) && height >= 3 {
            let longest = if crack { 4 } else { 3 };
            let len = 1 + int(roll * 7.0) % longest.min(height - 2);
            if crack {
                push(b, at, self.blocks.dripstone, Layer::Rock);
            }
            self.drip(b, [x, top, z], len, 0);
            taken.hang = top - len + 1;
            let pair = self.roll(at, ROLL ^ 1);
            let room = height - len - 1;
            if floor_free == 1 && height <= TUFT_PAIR && room >= 1 && pair < 0.5 {
                let up = 1 + int(pair * 4.0) % room.min(2);
                self.drip(b, [x, bottom, z], up, 1);
                taken.stand = bottom + up - 1;
            }
            return taken;
        }
        let speckle = (1.0 + self.noise(LICHEN_PATCH, at, [14.0, 9.0])).max(0.0);
        let chance = LICHEN * c.rich * (0.6 + 0.6 * c.wet.max(0.0)) * speckle;
        if self.roll(at, ROLL ^ 2) < chance {
            push(b, [x, top, z], self.blocks.lichen[0], Layer::Decor);
            taken.hang = top;
        } else if (c.wet < DRY_HUMIDITY || look == DRY)
            && self.roll(at, ROLL ^ 3) < COBWEB * c.rich
            && self.corner(area, [x, top, z])
        {
            push(b, [x, top, z], self.blocks.cobweb, Layer::Decor);
            taken.hang = top;
        }
        taken
    }

    /// A root ceiling at `at` under a forest: rooted dirt and hanging roots. Returns the
    /// lowest block it hangs down to.
    fn roots(
        &self,
        c: &Column,
        at: [i32; 3],
        height: i32,
        look: u8,
        b: &mut Buffers,
    ) -> Option<i32> {
        let depth = c.ground - at[1];
        if !self.roots || !c.forest || look == DRY || depth > ROOT_DEPTH {
            return None;
        }
        let near = 1.0 - f(depth) / f(ROOT_DEPTH);
        if self.noise(ROOTS, at, [7.0, 5.0]) <= 0.15 - 0.3 * near {
            return None;
        }
        push(b, at, self.blocks.rooted_dirt, Layer::Root);
        if height >= 2 && self.roll(at, ROLL) < 0.6 {
            push(
                b,
                [at[0], at[1] - 1, at[2]],
                self.blocks.hanging_roots,
                Layer::Decor,
            );
            return Some(at[1] - 1);
        }
        Some(at[1])
    }

    /// A hanging garden on a lush cave's ceiling at `at`: moss, curtains of cave vines and
    /// spore blossoms. Returns the lowest block it hangs down to.
    fn garden(&self, at: [i32; 3], height: i32, b: &mut Buffers) -> Option<i32> {
        if self.noise(GARDEN, at, [9.0, 6.0]) <= 0.15 {
            return None;
        }
        let [x, y, z] = at;
        push(b, at, self.blocks.moss, Layer::Rock);
        let roll = self.roll(at, ROLL);
        if roll < 0.3 && height >= 4 {
            let len = 1 + int(self.roll(at, ROLL ^ 4) * 64.0) % (height - 3).min(LONGEST_CURTAIN);
            let berries = usize::from(self.roll(at, ROLL ^ 5) < 0.4);
            let vines = self.blocks.vines[berries];
            for d in 1..=len {
                let part = vines[usize::from(d == len)];
                push(b, [x, y - d, z], part, Layer::Decor);
            }
            return Some(y - len);
        }
        if roll < 0.36 {
            push(b, [x, y - 1, z], self.blocks.spore_blossom, Layer::Decor);
            return Some(y - 1);
        }
        Some(y)
    }

    /// Pointed dripstone `len` blocks long from `at`, hanging down (`direction` 0) or standing
    /// up (1): its base at `at`, its tip at the far end.
    fn drip(&self, b: &mut Buffers, [x, y, z]: [i32; 3], len: i32, direction: usize) {
        let Some(drips) = self.blocks.drips.get(direction) else {
            return;
        };
        let step = if direction == 0 { -1 } else { 1 };
        for i in 0..len {
            let thickness = match len - 1 - i {
                0 => 0,
                1 => 1,
                _ if i == 0 => 3,
                _ => 2,
            };
            push(b, [x, y + i * step, z], drips[thickness], Layer::Decor);
        }
    }
}
