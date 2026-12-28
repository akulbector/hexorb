//! What the mending bench does with two pack slots: the first holds the
//! gear to change and the second holds a piece of the same kind, its
//! material, or gear whose boon moves to the first. The bench also names
//! single items. The checks for reach and experience are in `game::mending`.
use super::*;

/// The longest name an item carries, in printable ASCII characters.
pub const ITEM_NAME_MAX: usize = 20;
// The length is a literal because a named constant here makes rustc crash.
pub type ItemName = crate::mobs::Label<20>;
const _: () = assert!(ITEM_NAME_MAX == 20);

/// Joining two pieces adds this many hundredths of the full durability.
const JOIN_BONUS: u32 = 5;
/// One unit of material restores this fraction of the full durability.
const PATCH_SHARE: u16 = 4;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Work {
    /// two pieces of the same kind become one
    Join,
    /// material restores durability, `used` units at a time
    Patch,
    /// the second piece's boon goes to the first
    Move,
}

/// What the bench would make from two stacks, and what it costs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Plan {
    pub work: Work,
    pub result: Stack,
    /// units of the second stack used up
    pub used: u16,
    /// experience levels spent
    pub levels: u32,
}

/// Tools, weapons and armour: single items that wear out.
pub fn mendable(item: Item) -> bool {
    let d = item.def();
    d.durability > 0 && d.max_stack == 1
}

/// Items that can carry a typed name: those that never stack, so a name
/// is never merged away.
pub fn nameable(item: Item) -> bool {
    item != NOTHING && item.def().max_stack == 1
}

/// The name typed as `text`: empty when `text` is blank, None when it is
/// too long or not printable ASCII.
pub fn item_name(text: &str) -> Option<ItemName> {
    if text.trim().is_empty() { Some(ItemName::default()) } else { ItemName::new(text) }
}

/// The material that repairs `item`: the ingredient its recipe uses most,
/// leaving out sticks and the item itself. None for gear with no recipe.
pub fn material(item: Item) -> Option<Item> {
    if item.def().fireproof && mendable(item) {
        return Some(EMBERSTEEL_BAR);
    }
    let r = RECIPES.iter().find(|r| r.output.0 == item && r.station.is_none())?;
    let mut best: Option<(Item, u32)> = None;
    for (i, n) in r.inputs().filter(|&(i, _)| i != STICK && i != item) {
        if best.is_none_or(|(_, m)| n > m) {
            best = Some((i, n));
        }
    }
    best.map(|(i, _)| i)
}

/// What the bench makes from `a` (the gear to change) and `b`, or None
/// when the two do not go together or the work would change nothing.
pub fn plan(a: Stack, b: Stack) -> Option<Plan> {
    if !mendable(a.item) {
        return None;
    }
    let max = a.max_durability();
    if b.item == a.item {
        if a.durability >= max {
            return None;
        }
        let bonus = (u32::from(max) * JOIN_BONUS).div_ceil(100);
        let durability = (u32::from(a.durability) + u32::from(b.durability) + bonus).min(u32::from(max)) as u16;
        let mark = a.mark.or(b.mark);
        let name = if a.name.is_empty() { b.name } else { a.name };
        return Some(Plan { work: Work::Join, result: Stack { durability, mark, name, ..a }, used: 1, levels: 0 });
    }
    if material(a.item) == Some(b.item) {
        if a.durability >= max {
            return None;
        }
        let share = max.div_ceil(PATCH_SHARE);
        let used = (max - a.durability).div_ceil(share).min(b.count);
        let durability = (u32::from(a.durability) + u32::from(used) * u32::from(share)).min(u32::from(max)) as u16;
        return Some(Plan { work: Work::Patch, result: Stack { durability, ..a }, used, levels: 0 });
    }
    let mark = b.mark.filter(|m| a.mark.is_none() && mendable(b.item) && m.boon.fits(a.item))?;
    Some(Plan { work: Work::Move, result: Stack { mark: Some(mark), ..a }, used: 0, levels: mark.cost() })
}

impl Inventory {
    /// The plan for pack slots `a` and `b`, if both hold something.
    pub fn bench_plan(&self, a: usize, b: usize) -> Option<Plan> {
        if a == b { return None; }
        plan(self.slot(a)?, self.slot(b)?)
    }

    /// Does the work of `plan` on slots `a` and `b`.
    pub fn apply_plan(&mut self, a: usize, b: usize, plan: &Plan) {
        self.slots[a] = Some(plan.result);
        let second = &mut self.slots[b];
        match plan.work {
            Work::Join => *second = None,
            Work::Patch => {
                if let Some(st) = second {
                    st.count -= plan.used;
                    if st.count == 0 { *second = None; }
                }
            }
            Work::Move => if let Some(st) = second { st.mark = None; },
        }
    }

    /// Gives the single item in `slot` the name `name`; an empty name
    /// takes its name away. False if the slot holds nothing that can be
    /// named.
    pub fn name_slot(&mut self, slot: usize, name: ItemName) -> bool {
        let Some(Some(st)) = self.slots.get_mut(slot) else { return false };
        if !nameable(st.item) { return false; }
        st.name = name;
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::net::{R, W};
    use boon::{Boon, Mark};

    fn worn(item: Item, durability: u16) -> Stack {
        Stack::with_durability(item, 1, durability).unwrap()
    }

    #[test]
    fn two_worn_tools_join_into_one_with_a_small_bonus() {
        let max = IRON_PICK.def().durability;
        let mut a = worn(IRON_PICK, 40);
        a.mark = Some(Mark { boon: Boon::Cut, rank: 1 });
        let mut b = worn(IRON_PICK, 30);
        b.mark = Some(Mark { boon: Boon::Vein, rank: 2 });
        let p = plan(a, b).unwrap();
        assert_eq!(p.work, Work::Join);
        assert_eq!(p.result.durability, 70 + (max * 5).div_ceil(100));
        assert_eq!(p.result.mark, a.mark, "the first piece keeps its boon");
        assert_eq!(plan(worn(IRON_PICK, max - 1), worn(IRON_PICK, max)).unwrap().result.durability, max);
        assert!(plan(worn(IRON_PICK, max), b).is_none(), "nothing to gain");
        assert!(plan(a, worn(IRON_AXE, 30)).is_none());
        let mut inv = Inventory::new();
        inv.add_stack(a);
        inv.add_stack(b);
        let p = inv.bench_plan(0, 1).unwrap();
        inv.apply_plan(0, 1, &p);
        assert_eq!((inv.slot(0), inv.slot(1)), (Some(p.result), None));
        assert_eq!(plan(worn(IRON_HELM, 3), worn(IRON_HELM, 5)).unwrap().result.durability, 8 + (IRON_HELM.def().durability * 5).div_ceil(100));
    }

    #[test]
    fn material_repairs_a_quarter_a_unit_and_others_are_refused() {
        assert_eq!(material(IRON_PICK), Some(IRON_BAR));
        assert_eq!(material(WOOD_PICK), Some(PLANKS));
        assert_eq!(material(WOOD_SHOVEL), Some(PLANKS));
        assert_eq!(material(IRON_CUIRASS), Some(IRON_BAR));
        assert_eq!(material(SHIELD), Some(PLANKS));
        let max = IRON_PICK.def().durability;
        let share = max.div_ceil(4);
        let mut inv = Inventory::new();
        inv.add_stack(worn(IRON_PICK, 1));
        inv.add(IRON_BAR, 2);
        inv.add(COPPER_BAR, 5);
        assert!(inv.bench_plan(0, 2).is_none(), "copper does not mend iron");
        let p = inv.bench_plan(0, 1).unwrap();
        assert_eq!((p.work, p.used, p.result.durability), (Work::Patch, 2, 1 + 2 * share));
        inv.apply_plan(0, 1, &p);
        assert_eq!(inv.count(IRON_BAR), 0);
        inv.add(IRON_BAR, 9);
        let p = inv.bench_plan(0, 1).unwrap();
        assert_eq!((p.used, p.result.durability), (2, max), "only what is needed is used");
        inv.apply_plan(0, 1, &p);
        assert_eq!(inv.count(IRON_BAR), 7);
        assert!(inv.bench_plan(0, 1).is_none(), "a whole pick needs no bars");
    }

    #[test]
    fn a_boon_moves_only_to_gear_that_can_carry_it() {
        let mut sword = worn(IRON_SWORD, 50);
        sword.mark = Some(Mark { boon: Boon::Edge, rank: 2 });
        let p = plan(worn(GLIMMER_SWORD, 9), sword).unwrap();
        assert_eq!((p.work, p.levels, p.result.mark), (Work::Move, 3, sword.mark));
        assert!(plan(worn(IRON_PICK, 9), sword).is_none(), "a pick cannot carry Edge");
        let mut marked = worn(GLIMMER_SWORD, 9);
        marked.mark = Some(Mark { boon: Boon::Tempo, rank: 1 });
        assert!(plan(marked, sword).is_none(), "the target already has a boon");
        let mut inv = Inventory::new();
        inv.add_stack(worn(GLIMMER_SWORD, 9));
        inv.add_stack(sword);
        let p = inv.bench_plan(0, 1).unwrap();
        inv.apply_plan(0, 1, &p);
        assert_eq!(inv.slot(0).unwrap().mark, sword.mark);
        assert_eq!(inv.slot(1).unwrap().mark, None);
        assert_eq!(inv.slot(1).unwrap().durability, 50);
    }

    #[test]
    fn names_are_limited_and_travel_with_the_stack() {
        let mut inv = Inventory::new();
        inv.add_stack(worn(IRON_PICK, 30));
        inv.add(STONE, 5);
        let name = |s: &str| item_name(s).unwrap();
        assert!(!inv.name_slot(1, name("Rock")), "stacking items take no name");
        assert!(item_name(&"x".repeat(ITEM_NAME_MAX + 1)).is_none());
        assert!(item_name("Caf\u{e9}").is_none());
        assert!(inv.name_slot(0, name(&"y".repeat(ITEM_NAME_MAX))));
        assert!(inv.name_slot(0, name(" Old Faithful ")));
        let mut st = inv.slot(0).unwrap();
        assert_eq!(st.name.as_str(), "Old Faithful");
        st.mark = Some(Mark { boon: Boon::Cut, rank: 3 });
        let mut w = W::default();
        st.write(&mut w);
        assert_eq!(Stack::read(&mut R::new(&w.0)), Ok(Some(st)));
        for n in 0..w.0.len() {
            assert!(Stack::read(&mut R::new(&w.0[..n])).is_err());
        }
        let mut stone = W::default();
        let mut bad = inv.slot(1).unwrap();
        bad.name = st.name;
        bad.write(&mut stone);
        assert!(Stack::read(&mut R::new(&stone.0)).is_err(), "a named stack of stone is refused");
        assert!(inv.name_slot(0, name("  ")));
        assert!(inv.slot(0).unwrap().name.is_empty());
    }
}
