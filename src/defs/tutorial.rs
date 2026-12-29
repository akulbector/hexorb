//! The first-day tutorial: a chain of steps shown one at a time in a small
//! corner panel (`game::tutorial`), and one-time hints for things a player
//! meets for the first time. Each step and hint keeps its id, because the
//! ids are saved per player and sent to LAN guests. Add a step or a hint
//! as one row with the next free id.
use super::blocks::{self, Block, ToolClass};
use super::creatures::Kind;
use super::goals;
use super::items::{self, Item};
use super::sprites::{signs, Sprite};

/// A key or mouse button drawn as a key cap beside a step's line.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cap {
    /// a keyboard key with this label
    Key(&'static str),
    /// the mouse with its left button lit
    Left,
    /// the mouse with its right button lit
    Right,
    /// the mouse with an arrow, for looking around
    Look,
}

/// The picture of a step or hint.
#[derive(Clone, Copy, Debug)]
pub enum Picture {
    Item(Item),
    Sign(Sprite),
}

/// Blocks a step or hint looks for near the player.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BlockMatch {
    Is(Block),
    /// any tree trunk, which drops logs
    Log,
    /// stone with air beside or above it, so it can be dug
    StoneFace,
    /// any bed, plain or dyed
    Bed,
}

impl BlockMatch {
    /// Whether block `b` at a cell with open air next to it (`open`) matches.
    pub fn matches(self, b: Block, open: bool) -> bool {
        match self {
            Self::Is(want) => b == want,
            Self::Log => b.def().drop == Some(items::LOG),
            Self::StoneFace => b == blocks::STONE && open,
            Self::Bed => b.def().bed,
        }
    }
}

/// Creatures a step or hint looks for near the player.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MobMatch {
    Kind(Kind),
    /// a Hexfolk court resident
    Resident,
    /// any creature that drops this item
    Drops(Item),
    /// any creature this item is collected from by hand
    Gives(Item),
}

impl MobMatch {
    pub fn matches(self, k: Kind) -> bool {
        let d = k.def();
        match self {
            Self::Kind(want) => k == want,
            Self::Resident => d.behaviour == super::creatures::Behaviour::Resident,
            Self::Drops(item) => d.drops.iter().any(|&(i, _, _)| i == item),
            Self::Gives(item) => d.farm.as_ref().is_some_and(|f| f.collect.is_some_and(|(_, got)| got == item)),
        }
    }
}

/// What completes a step. Every check is about the player's own state, so
/// it works the same for a host and a LAN guest.
#[derive(Clone, Copy, Debug)]
pub enum Done {
    /// walked a few blocks and turned the view
    Moved,
    /// carrying any of these items
    Has(&'static [Item]),
    /// carrying a tool of this class of at least this tier
    Tool(ToolClass, u8),
    /// carrying raw food that a furnace cooks
    RawFood,
    /// carrying food that came out of a furnace
    CookedFood,
    /// a matching block stands near the player
    Near(BlockMatch),
    /// food went up
    Ate,
    /// lay down in a bed
    Slept,
    /// sowed seeds on tilled soil
    Sowed,
    /// standing where the sky cannot reach
    Sheltered,
    /// earned this goal
    Goal(u8),
}

/// When a step can be done. A step that cannot be done yet is passed over
/// and comes back later.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ready {
    Always,
    /// food is low enough to eat
    Hungry,
}

/// What the world marker points at when the player is stuck.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Point {
    Nothing,
    Block(BlockMatch),
    Mob(MobMatch),
}

/// Which chain a step belongs to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Chain {
    /// from spawn to sleeping through the first night (Survival only)
    FirstDay,
    /// a few steps that point outward once the first day is done
    Outward,
}

#[derive(Clone, Copy, Debug)]
pub struct Step {
    pub id: u8,
    pub chain: Chain,
    /// at most six words
    pub text: &'static str,
    pub picture: Picture,
    pub keys: &'static [Cap],
    /// the result of the recipe the panel shows
    pub recipe: Option<Item>,
    pub done: Done,
    pub ready: Ready,
    pub point: Point,
}

const fn step(id: u8, chain: Chain, text: &'static str, picture: Picture, keys: &'static [Cap], done: Done) -> Step {
    Step { id, chain, text, picture, keys, recipe: None, done, ready: Ready::Always, point: Point::Nothing }
}

const fn craft(id: u8, text: &'static str, item: Item, done: Done) -> Step {
    Step { recipe: Some(item), ..step(id, Chain::FirstDay, text, Picture::Item(item), CRAFT_KEY, done) }
}

const fn pointing(s: Step, point: Point) -> Step {
    Step { point, ..s }
}

const CRAFT_KEY: &[Cap] = &[Cap::Key("C")];
const DIG: &[Cap] = &[Cap::Left];
const USE: &[Cap] = &[Cap::Right];
const FIRST: Chain = Chain::FirstDay;
const OUT: Chain = Chain::Outward;
const fn item(i: Item) -> Picture {
    Picture::Item(i)
}

pub const MOVE: u8 = 0;
pub const SLEEP: u8 = 17;
pub const SHELTER: u8 = 16;

pub const STEPS: [Step; 21] = [
    step(MOVE, FIRST, "Look around and walk", Picture::Sign(signs::GO), &[Cap::Look, Cap::Key("W"), Cap::Key("A"), Cap::Key("S"), Cap::Key("D")], Done::Moved),
    pointing(step(1, FIRST, "Punch a tree for logs", item(items::LOG), DIG, Done::Has(&[items::LOG])), Point::Block(BlockMatch::Log)),
    craft(2, "Craft logs into planks", items::PLANKS, Done::Has(&[items::PLANKS])),
    craft(3, "Craft planks into sticks", items::STICK, Done::Has(&[items::STICK])),
    craft(4, "Craft a wood pick", items::WOOD_PICK, Done::Tool(ToolClass::Pick, 1)),
    pointing(step(5, FIRST, "Dig stone with the pick", item(items::STONE), DIG, Done::Has(&[items::STONE])), Point::Block(BlockMatch::StoneFace)),
    craft(6, "Craft a stone pick", items::STONE_PICK, Done::Tool(ToolClass::Pick, 2)),
    pointing(step(7, FIRST, "Dig pitchcoal for fuel", item(items::PITCHCOAL), DIG, Done::Has(&[items::PITCHCOAL])), Point::Block(BlockMatch::Is(blocks::COAL_ORE))),
    craft(8, "Craft pitch torches", items::PITCH_TORCH, Done::Has(&[items::PITCH_TORCH])),
    craft(9, "Craft a furnace from stone", items::FURNACE, Done::Has(&[items::FURNACE])),
    step(10, FIRST, "Place the furnace", item(items::FURNACE), USE, Done::Near(BlockMatch::Is(blocks::FURNACE))),
    pointing(step(11, FIRST, "Hunt an animal for meat", item(items::RAW_MEAT), DIG, Done::RawFood), Point::Mob(MobMatch::Drops(items::RAW_MEAT))),
    pointing(Step { recipe: Some(items::ROAST), ..step(12, FIRST, "Cook it in the furnace", item(items::ROAST), USE, Done::CookedFood) }, Point::Block(BlockMatch::Is(blocks::FURNACE))),
    Step { ready: Ready::Hungry, ..step(13, FIRST, "Hold the right button to eat", item(items::ROAST), USE, Done::Ate) },
    pointing(step(14, FIRST, "Take wool from a sheep", item(items::WOOL), USE, Done::Has(&[items::WOOL])), Point::Mob(MobMatch::Gives(items::WOOL))),
    craft(15, "Craft a bed", items::BED, Done::Has(&[items::BED])),
    step(SHELTER, FIRST, "Build a shelter before dark", item(items::PLANKS), &[Cap::Left, Cap::Right], Done::Sheltered),
    pointing(step(SLEEP, FIRST, "Place the bed, sleep at night", item(items::BED), USE, Done::Slept), Point::Block(BlockMatch::Bed)),
    pointing(step(18, OUT, "Find a court and trade", item(items::CALL_CORD_SPINNER), USE, Done::Goal(goals::COURT_TRADE)), Point::Mob(MobMatch::Resident)),
    Step { recipe: Some(items::WOOD_HOE), ..step(19, OUT, "Hoe soil and sow seeds", item(items::SEEDS), USE, Done::Sowed) },
    step(20, OUT, "Light a well and step in", item(items::DELVING_BELL), USE, Done::Goal(goals::ENTER_CINDERDEEP)),
];

/// What the panel shows at dusk while the player has no shelter and no bed.
pub const NIGHT: Step = step(255, FIRST, "Dig in or wall up", item(items::PITCH_TORCH), &[Cap::Left, Cap::Right], Done::Sheltered);

pub const ALL_STEPS: u32 = (1u32 << STEPS.len()) - 1;

/// What makes a one-time hint appear.
#[derive(Clone, Copy, Debug)]
pub enum Trigger {
    /// a matching creature is within a few blocks
    NearMob(MobMatch),
    /// a matching block is within a few blocks
    NearBlock(BlockMatch),
    /// one of these items is in the main hand
    Holding(&'static [Item]),
    /// either of the above
    NearOrHolding(BlockMatch, &'static [Item]),
    /// a raft floats within a few blocks, or one is in the main hand
    Raft,
    /// a cart is within a few blocks, or one is in the main hand
    Cart,
    /// the main hand holds something the off hand can take, and the off hand is empty
    OffHand,
}

#[derive(Clone, Copy, Debug)]
pub struct Hint {
    pub id: u8,
    pub when: Trigger,
    pub picture: Picture,
    /// at most six words
    pub text: &'static str,
    pub keys: &'static [Cap],
}

const fn hint(id: u8, when: Trigger, picture: Item, text: &'static str, keys: &'static [Cap]) -> Hint {
    Hint { id, when, picture: Picture::Item(picture), text, keys }
}

const CHARTS: &[Item] = &[items::CHART, items::WIDE_CHART, items::FAR_CHART];

pub const RESIDENT: u8 = 0;
pub const GUIDE: u8 = 15;

pub const HINTS: [Hint; 16] = [
    hint(RESIDENT, Trigger::NearMob(MobMatch::Resident), items::CALL_CORD_SPINNER, "Right-click a resident to trade", USE),
    hint(1, Trigger::NearOrHolding(BlockMatch::Is(blocks::WELLSTONE), &[items::WELLSTONE]), items::WELLSTONE, "Wall a hole, then ring bell", USE),
    hint(2, Trigger::Holding(&[items::RAID_BANNER]), items::RAID_BANNER, "Raiders come if carried to court", &[]),
    hint(3, Trigger::NearOrHolding(BlockMatch::Is(blocks::QUAKESTONE), &[items::QUAKESTONE]), items::QUAKESTONE, "Ring with cinder bricks, add banner", USE),
    hint(4, Trigger::NearBlock(BlockMatch::Is(blocks::HEART_ALTAR)), items::HEARTKEY, "Set a heartkey here to fight", USE),
    hint(5, Trigger::NearOrHolding(BlockMatch::Is(blocks::STEEPER), &[items::STEEPER]), items::STEEPER, "Brew tonics from water flasks", USE),
    hint(6, Trigger::NearOrHolding(BlockMatch::Is(blocks::FACET_BENCH), &[items::FACET_BENCH]), items::FACET_BENCH, "Spend grit and levels on boons", USE),
    hint(7, Trigger::NearOrHolding(BlockMatch::Is(blocks::MENDING_BENCH), &[items::MENDING_BENCH]), items::MENDING_BENCH, "Mend gear or move its boon", USE),
    hint(8, Trigger::NearOrHolding(BlockMatch::Is(blocks::TEMPER_BENCH), &[items::TEMPER_BENCH]), items::TEMPER_BENCH, "Forge top gear with embersteel bar", USE),
    hint(9, Trigger::Raft, items::RAFT, "Right-click water to launch it", USE),
    hint(10, Trigger::NearMob(MobMatch::Kind(Kind::Horse)), items::CALL_HORSE, "Ride to tame, then add saddle", USE),
    hint(11, Trigger::Cart, items::RIDE_CART, "Place on a rail, then board", USE),
    hint(12, Trigger::Holding(&[items::SAILWING]), items::SAILWING, "Wear it, hold Space while falling", &[Cap::Right, Cap::Key("Space")]),
    hint(13, Trigger::Holding(CHARTS), items::CHART, "Hold it to see the land", &[]),
    hint(14, Trigger::OffHand, items::SHIELD, "Move it to the off hand", &[Cap::Key("Z")]),
    hint(GUIDE, Trigger::Holding(&[items::GUIDE_BOOK]), items::GUIDE_BOOK, "Open the guide at any time", &[Cap::Key("F1")]),
];

pub const ALL_HINTS: u64 = (1u64 << HINTS.len()) - 1;

/// At most this many words on one panel line.
pub const MAX_WORDS: usize = 6;

pub fn check() -> Result<(), String> {
    for (i, s) in STEPS.iter().enumerate() {
        ensure!(s.id as usize == i, "tutorial step {i} id mismatch");
        ensure!(s.text.split_whitespace().count() <= MAX_WORDS, "tutorial step {i} is too long");
        if let Some(r) = s.recipe {
            ensure!(super::recipes::RECIPES.iter().any(|x| x.output.0 == r), "tutorial step {i} has no recipe");
        }
    }
    ensure!(STEPS.len() <= 32, "too many tutorial steps");
    for (i, h) in HINTS.iter().enumerate() {
        ensure!(h.id as usize == i, "hint {i} id mismatch");
        ensure!(h.text.split_whitespace().count() <= MAX_WORDS, "hint {i} is too long");
    }
    ensure!(HINTS.len() <= 64, "too many hints");
    ensure!(NIGHT.text.split_whitespace().count() <= MAX_WORDS, "night line is too long");
    Ok(())
}
