//! Ingredients stay reserved in the backing inventory until a result is
//! taken. Closing, taking damage or disconnecting can never strand a stack,
//! even when every inventory slot is full.
use super::*;
use craft::{HOTBAR_SLOTS, INV_SLOTS, SLOTS, STORAGE_ROWS};

/// The grid column of the armour slots, right of the storage.
const ARMOUR_COLUMN: usize = HOTBAR_SLOTS;
mod draw;
use draw::{inv_layout, store_layout};
pub(super) use draw::{count, icon};

pub(super) struct OpenStore {
    pub cell: crate::net::StoreKey,
    pub slots: Vec<Option<craft::Stack>>,
    /// Unified slot cursor: 0..SLOTS player, SLOTS..SLOTS + slots.len() container.
    pub cursor: usize,
}

impl OpenStore {
    pub fn new(cell: crate::net::StoreKey, slots: Vec<Option<craft::Stack>>) -> Self {
        let cursor = if slots.is_empty() { 0 } else { SLOTS };
        Self { cell, slots, cursor }
    }
    pub fn rows(&self) -> usize {
        self.slots.len().div_ceil(HOTBAR_SLOTS).max(1)
    }
    pub fn slot(&self, idx: usize) -> Option<craft::Stack> {
        self.slots.get(idx).copied().flatten()
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum InvFocus {
    Craft,
    Slots,
    Book,
}
use InvFocus::*;

pub(super) struct InvUi {
    pub reader: Option<books::Reader>,
    pub guide: Option<super::guide::GuideView>,
    pub palette: palette::Palette,
    pub bench: Option<world::Cell>,
    pub mending: Option<mending::Mending>,
    pub upgrade: Option<upgrade::Upgrade>,
    pub beacon: Option<world::Cell>,
    pub beacon_effect: u8,
    pub deal:Option<barter::Deal>,
    pub store: Option<OpenStore>,
    /// seconds left of the look of a trade that went through
    pub deal_flash: f32,
    /// the goods of a trade asked for, how many the player held before,
    /// and seconds left to wait for them
    pub deal_watch: Option<(craft::Item, u32, f32)>,
    pub focus: InvFocus,
    pub slot_cursor: usize,
    pub held: Option<(usize, bool)>,
    pub cells: craft::Cells,
    pub station: Option<world::Block>,
    cursor: usize,
    book: usize,
    ghost: Option<usize>,
}

impl InvUi {
    pub fn new() -> Self {
        Self { reader: None, guide: None, bench: None, mending: None, upgrade: None, beacon: None, beacon_effect: 0, palette: Default::default(), deal:None, store: None, deal_flash: 0.0, deal_watch: None, focus: Slots, slot_cursor: 0, held: None, cells: craft::EMPTY, station: None, cursor: 0, book: 0, ghost: None }
    }
    /// Show new contents for the open container at `cell`, if that is the
    /// one open. A picked container slot whose stack changed (another
    /// player took it) is let go. False when another container is open.
    pub fn refresh_store(&mut self, cell: crate::net::StoreKey, slots: &[Option<craft::Stack>]) -> bool {
        let Some(open) = &mut self.store else { return false };
        if open.cell != cell {
            return false;
        }
        if let Some((held, _)) = self.held
            && let Some(box_slot) = held.checked_sub(SLOTS)
            && open.slots.get(box_slot) != slots.get(box_slot)
        {
            self.held = None;
        }
        open.slots = slots.to_vec();
        if open.cursor >= SLOTS + open.slots.len() {
            open.cursor = 0;
        }
        true
    }
    pub fn clear(&mut self) {
        self.reader = None;
        self.guide = None;
        self.palette.open = false;
        self.bench = None;
        self.mending = None;
        self.upgrade = None;
        self.beacon = None;
        self.deal=None;
        self.store = None;
        self.deal_flash = 0.0;
        self.deal_watch = None;
        self.held = None;
        self.cells = craft::EMPTY;
        self.ghost = None;
        self.station = None;
        self.cursor = 0;
        self.book = 0;
    }
    fn count(&self) -> usize {
        if self.station.is_some() { 2 } else { 7 }
    }
    fn result(&self) -> Option<usize> {
        craft::matching(self.cells, self.station)
    }
}

impl Game {
    pub(super) fn open_inventory(&mut self, focus: InvFocus) {
        self.craft_open = true;
        self.inv_ui.clear();
        self.inv_ui.focus = focus;
        self.inv_ui.palette.open = self.creative && focus == Slots;
        self.inv_ui.slot_cursor = self.hotbar;
    }

    fn book(&self) -> Vec<usize> {
        RECIPES
            .iter()
            .enumerate()
            .filter_map(|(i, r)| (r.station == self.inv_ui.station).then_some(i))
            .collect()
    }
    pub(super) fn reconcile_grid(&mut self) {
        let mut free = self.inv.clone();
        for item in &mut self.inv_ui.cells {
            if *item != NOTHING && !free.remove(*item, 1) {
                *item = NOTHING;
            }
        }
        if self.inv_ui.held.is_some_and(|(src, _)| free.slot(src).is_none()) {
            self.inv_ui.held = None;
        }
    }

    fn available(&self) -> Inventory {
        let mut free = self.inv.clone();
        for item in self.inv_ui.cells {
            if item != NOTHING {
                free.remove(item, 1);
            }
        }
        free
    }
    /// The empty cells of the chosen pattern that `free` cannot fill.
    fn missing_cells(&self, free: &Inventory) -> craft::Cells {
        let mut missing = craft::EMPTY;
        let Some(id) = self.inv_ui.ghost else { return missing };
        let pattern = RECIPES[id].cells;
        for k in 0..pattern.len() {
            let item = pattern[k];
            if item == NOTHING || self.inv_ui.cells[k] != NOTHING {
                continue;
            }
            let earlier = (0..k).filter(|&j| pattern[j] == item && self.inv_ui.cells[j] == NOTHING).count() as u32;
            if free.count(item) <= earlier {
                missing[k] = item;
            }
        }
        missing
    }
    pub(super) fn choose_pattern(&mut self, id: usize) {
        let r = &RECIPES[id];
        self.inv_ui.held = None;
        self.inv_ui.ghost = Some(id);
        self.inv_ui.cells = if self.inv.can_craft_with(r, |_| true) { r.cells } else { craft::EMPTY };
        self.inv_ui.focus = Craft;
        self.inv_ui.cursor = if self.inv_ui.result().is_some() { self.inv_ui.count() } else { 0 };
    }

    fn activate_cell(&mut self, clear: bool) {
        let k = self.inv_ui.cursor;
        if k == self.inv_ui.count() {
            if clear {
                return;
            }
            if let Some(id) = self.inv_ui.result()
                && self.craft(id)
            {
                self.inv_ui.held = None;
                self.inv_ui.cells = craft::EMPTY;
                self.inv_ui.ghost = Some(id);
            }
            return;
        }
        if let Some((slot, _)) = self.inv_ui.held.filter(|_| !clear) {
            if let Some(stack) = self.available().slot(slot) {
                self.inv_ui.cells[k] = stack.item;
                self.inv_ui.held = None;
            }
        } else {
            self.inv_ui.cells[k] = NOTHING;
            self.inv_ui.held = None;
        }
    }

    fn activate(&mut self, right: bool) {
        match self.inv_ui.focus {
            Slots => self.inv_activate_slot(self.inv_ui.slot_cursor, right),
            Craft => self.activate_cell(right),
            Book => {
                if let Some(&id) = self.book().get(self.inv_ui.book) {
                    self.choose_pattern(id);
                }
            }
        }
    }

    fn point(&mut self, x: f32, y: f32) -> bool {
        let lay = inv_layout(self.screen.0, self.screen.1);
        if let Some(slot) = lay.slot_at(x, y) {
            self.inv_ui.focus = Slots;
            self.inv_ui.slot_cursor = slot;
        } else if let Some(k) = lay.cell_at(x, y, self.inv_ui.count()) {
            self.inv_ui.focus = Craft;
            self.inv_ui.cursor = k;
        } else if let Some(k) = lay.book_at(x, y, self.book().len()) {
            self.inv_ui.focus = Book;
            self.inv_ui.book = k;
        } else {
            return false;
        }
        true
    }
    pub(super) fn inv_hover(&mut self, x: f32, y: f32) {
        if self.inv_ui.bench.is_some() || self.inv_ui.mending.is_some() || self.inv_ui.upgrade.is_some() || self.inv_ui.beacon.is_some() { return; }
        if let Some(open) = &mut self.inv_ui.store {
            let lay = store_layout(self.screen.0, self.screen.1, open.rows());
            if let Some(slot) = lay.slot_at(x, y, open.slots.len()) {
                open.cursor = slot;
            }
            return;
        }
        if !self.inv_ui.palette.open && self.inv_ui.deal.is_none(){self.point(x, y);}
    }
    pub(super) fn inv_click(&mut self, x: f32, y: f32, right: bool) {
        if self.inv_ui.reader.is_some() { return self.book_click(x, y); }
        if self.inv_ui.guide.is_some() { return self.guide_click(x, y); }
        if let Some(cell) = self.inv_ui.bench { return self.bench_click(cell,x,y); }
        if self.inv_ui.mending.is_some() { return self.mending_click(x, y); }
        if self.inv_ui.upgrade.is_some() { return self.upgrade_click(x, y); }
        if let Some(cell) = self.inv_ui.beacon { return self.beacon_click(cell, x, y); }
        if self.inv_ui.store.is_some() {
            let quick = !right && (self.keys.contains(&KeyCode::ShiftLeft) || self.keys.contains(&KeyCode::ShiftRight));
            self.store_click(x, y, right, quick);
            return;
        }
        if self.inv_ui.palette.open { self.palette_click(x, y); return; }
        if self.inv_ui.deal.is_some(){self.barter_click(x,y,right);return}
        if self.point(x, y) {
            self.activate(right);
        } else {
            self.inv_ui.held = None;
        }
    }
    pub(super) fn inv_scroll(&mut self, delta: f32) {
        if self.inv_ui.bench.is_some() || self.inv_ui.mending.is_some() || self.inv_ui.upgrade.is_some() || self.inv_ui.beacon.is_some() { return; }
        if self.inv_ui.store.is_some() { return; }
        if self.inv_ui.palette.open { self.inv_ui.palette.scroll(delta); return; }
        if self.inv_ui.deal.is_some(){return}
        let n = self.book().len();
        if n > 0 {
            let old = if self.inv_ui.focus == Book { self.inv_ui.book as i32 } else { 0 };
            self.inv_ui.book = (old - delta.signum() as i32).rem_euclid(n as i32) as usize;
            self.inv_ui.focus = Book;
        }
    }

    pub(super) fn inv_key(&mut self, code: KeyCode) -> bool {
        use KeyCode::*;
        if self.inv_ui.store.is_some() {
            return self.store_key(code);
        }
        if (self.inv_ui.bench.is_some() || self.inv_ui.mending.is_some() || self.inv_ui.upgrade.is_some() || self.inv_ui.beacon.is_some()) && !matches!(code, KeyC | KeyE | Escape) { return false; }
        if self.inv_ui.palette.open && !matches!(code, KeyC | KeyE | Escape) {
            if let Some(i) = digit_to_hotbar(code) { self.hotbar = i; }
            return false;
        }
        if self.inv_ui.deal.is_some() && !matches!(code,KeyC|KeyE|Escape){return true}
        match code {
            KeyC | KeyE | Escape => {
                self.close_craft();
                return true;
            }
            Tab => {
                self.inv_ui.focus = match self.inv_ui.focus {
                    Slots => Craft,
                    Craft if self.inv_ui.held.is_none() && !self.book().is_empty() => Book,
                    _ => Slots,
                };
            }
            Enter | Space | NumpadEnter | KeyX => self.activate(code == KeyX),
            ArrowUp | KeyW | ArrowLeft | KeyA | ArrowDown | KeyS | ArrowRight | KeyD => {
                let prev = matches!(code, ArrowUp | KeyW | ArrowLeft | KeyA);
                let step = if prev { -1 } else { 1 };
                let cycle = |i: usize, n: usize| (i as i32 + step).rem_euclid(n as i32) as usize;
                match self.inv_ui.focus {
                    Slots => {
                        let (row, col) = grid_of_slot(self.inv_ui.slot_cursor);
                        self.inv_ui.slot_cursor = if matches!(code, ArrowUp | KeyW | ArrowDown | KeyS) {
                            slot_of_grid(cycle(row, STORAGE_ROWS + 1 + usize::from(col == ARMOUR_COLUMN)), col)
                        } else {
                            slot_of_grid(row.min(STORAGE_ROWS), cycle(col, ARMOUR_COLUMN + 1))
                        };
                    }
                    Craft => self.inv_ui.cursor = cycle(self.inv_ui.cursor, self.inv_ui.count() + 1),
                    Book => self.inv_scroll(-step as f32),
                }
            }
            _ => {
                if let Some(hb) = digit_to_hotbar(code)
                    && self.inv_ui.focus == Slots
                {
                    self.inv_ui.held = None;
                    self.inv_swap(self.inv_ui.slot_cursor, hb);
                }
            }
        }
        false
    }
    fn store_slot_stack(&self, slot: usize) -> Option<craft::Stack> {
        if slot < SLOTS {
            self.inv.slot(slot)
        } else {
            self.inv_ui.store.as_ref().and_then(|s| s.slot(slot - SLOTS))
        }
    }

    fn store_activate(&mut self, slot: usize, split_click: bool, quick: bool) {
        use crate::net::StoreOp;
        if quick {
            self.inv_ui.held = None;
            self.store_op(StoreOp::QuickMove { slot: slot as u8 });
            return;
        }
        match self.inv_ui.held {
            None => {
                if let Some(st) = self.store_slot_stack(slot) {
                    if !split_click {
                        self.inv_ui.held = Some((slot, false));
                    } else if st.count >= 2 && st.item.def().max_stack > 1 && !(INV_SLOTS..SLOTS).contains(&slot) {
                        self.inv_ui.held = Some((slot, true));
                    }
                }
            }
            Some((src, split_held)) => {
                self.inv_ui.held = None;
                if src == slot {
                    return;
                }
                let op = if split_held || split_click {
                    StoreOp::Split { from: src as u8, to: slot as u8 }
                } else {
                    StoreOp::MoveOrSwap { from: src as u8, to: slot as u8 }
                };
                self.store_op(op);
            }
        }
    }

    pub(super) fn store_click(&mut self, x: f32, y: f32, right: bool, quick: bool) {
        let Some((rows, cap)) = self.inv_ui.store.as_ref().map(|s| (s.rows(), s.slots.len())) else { return };
        let lay = store_layout(self.screen.0, self.screen.1, rows);
        if let Some(slot) = lay.slot_at(x, y, cap) {
            if let Some(open) = &mut self.inv_ui.store {
                open.cursor = slot;
            }
            self.store_activate(slot, right, quick);
        } else {
            self.inv_ui.held = None;
        }
    }

    fn store_key(&mut self, code: KeyCode) -> bool {
        use KeyCode::*;
        match code {
            KeyC | KeyE | Escape => {
                self.close_craft();
                return true;
            }
            Enter | Space | NumpadEnter | KeyX | KeyF => {
                let Some(slot) = self.inv_ui.store.as_ref().map(|s| s.cursor) else { return false };
                let shift = self.keys.contains(&ShiftLeft) || self.keys.contains(&ShiftRight);
                self.store_activate(slot, code == KeyX, code == KeyF || (shift && code != KeyX));
            }
            ArrowUp | KeyW | ArrowLeft | KeyA | ArrowDown | KeyS | ArrowRight | KeyD => {
                let Some(open) = &mut self.inv_ui.store else { return false };
                let box_rows = open.rows();
                let total_rows = box_rows + STORAGE_ROWS + 1;
                let (row, col) = store_grid_of_slot(open.cursor, box_rows);
                let step = if matches!(code, ArrowUp | KeyW | ArrowLeft | KeyA) { -1i32 } else { 1 };
                let (nr, nc) = if matches!(code, ArrowUp | KeyW | ArrowDown | KeyS) {
                    ((row as i32 + step).rem_euclid(total_rows as i32) as usize, col)
                } else {
                    (row, (col as i32 + step).rem_euclid(HOTBAR_SLOTS as i32) as usize)
                };
                open.cursor = store_slot_of_grid(nr, nc, box_rows);
            }
            _ => {
                if let Some(hb) = digit_to_hotbar(code)
                    && let Some(slot) = self.inv_ui.store.as_ref().map(|s| s.cursor)
                {
                    self.inv_ui.held = None;
                    if slot != hb {
                        self.store_op(crate::net::StoreOp::MoveOrSwap { from: slot as u8, to: hb as u8 });
                    }
                }
            }
        }
        false
    }

    pub(super) fn inv_swap(&mut self, a: usize, b: usize) -> bool {
        let ok = self.inv.swap(a, b);
        if ok {
            self.send_inv_action(crate::net::InvAction::Swap { a: a as u8, b: b as u8 });
        }
        ok
    }

    pub(super) fn inv_move_or_swap(&mut self, from: usize, to: usize) -> bool {
        let ok = self.inv.move_or_swap(from, to);
        if ok {
            self.send_inv_action(crate::net::InvAction::MoveOrSwap { from: from as u8, to: to as u8 });
        }
        ok
    }

    pub(super) fn inv_split(&mut self, from: usize, to: usize) -> bool {
        let ok = self.inv.split(from, to);
        if ok {
            self.send_inv_action(crate::net::InvAction::Split { from: from as u8, to: to as u8 });
        }
        ok
    }

    pub(super) fn inv_activate_slot(&mut self, slot: usize, split_click: bool) {
        match self.inv_ui.held {
            None => {
                if let Some(st) = self.available().slot(slot) {
                    if !split_click {
                        self.inv_ui.held = Some((slot, false));
                    } else if st.count >= 2 && st.item.def().max_stack > 1 {
                        self.inv_ui.held = Some((slot, true));
                    }
                }
            }
            Some((src, split_held)) => {
                self.inv_ui.held = None;
                if src == slot {
                    return;
                }
                if split_held || split_click {
                    self.inv_split(src, slot);
                } else {
                    self.inv_move_or_swap(src, slot);
                }
            }
        }
    }
}
/// Grid row (0..=3, storage top then hotbar bottom) and column (0..9, then
/// the armour column) -> slot index.
pub(super) fn slot_of_grid(row: usize, col: usize) -> usize {
    if col == ARMOUR_COLUMN {
        INV_SLOTS + row
    } else if row < STORAGE_ROWS {
        HOTBAR_SLOTS + row * HOTBAR_SLOTS + col
    } else {
        col
    }
}

/// Slot index -> grid (row, col), with storage rows 0..3 above hotbar row 3
/// and the armour slots top to bottom in the last column.
pub(super) fn grid_of_slot(slot: usize) -> (usize, usize) {
    if slot >= INV_SLOTS {
        (slot - INV_SLOTS, ARMOUR_COLUMN)
    } else if slot < HOTBAR_SLOTS {
        (STORAGE_ROWS, slot)
    } else {
        let s = slot - HOTBAR_SLOTS;
        (s / HOTBAR_SLOTS, s % HOTBAR_SLOTS)
    }
}

pub(super) fn store_grid_of_slot(slot: usize, box_rows: usize) -> (usize, usize) {
    if slot >= SLOTS {
        let s = slot - SLOTS;
        (s / HOTBAR_SLOTS, s % HOTBAR_SLOTS)
    } else {
        let (r, c) = grid_of_slot(slot);
        (box_rows + r, c.min(HOTBAR_SLOTS - 1))
    }
}

pub(super) fn store_slot_of_grid(row: usize, col: usize, box_rows: usize) -> usize {
    if row < box_rows {
        SLOTS + row * HOTBAR_SLOTS + col
    } else {
        slot_of_grid(row - box_rows, col)
    }
}

pub(super) fn digit_to_hotbar(code: KeyCode) -> Option<usize> {
    match code {
        KeyCode::Digit1 => Some(0),
        KeyCode::Digit2 => Some(1),
        KeyCode::Digit3 => Some(2),
        KeyCode::Digit4 => Some(3),
        KeyCode::Digit5 => Some(4),
        KeyCode::Digit6 => Some(5),
        KeyCode::Digit7 => Some(6),
        KeyCode::Digit8 => Some(7),
        KeyCode::Digit9 => Some(8),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grid_slot_mapping_is_bijective() {
        let mut seen = [false; SLOTS];
        for row in 0..=STORAGE_ROWS {
            for col in 0..=ARMOUR_COLUMN {
                let idx = slot_of_grid(row, col);
                assert_eq!(grid_of_slot(idx), (row, col));
                assert!(!seen[idx]);
                seen[idx] = true;
            }
        }
        assert_eq!(grid_of_slot(craft::OFF_HAND), (4, ARMOUR_COLUMN));
        seen[slot_of_grid(4, ARMOUR_COLUMN)] = true;
        assert!(seen.iter().all(|&v| v));
    }

    #[test]
    fn keyboard_and_mouse_move_split_and_swap_stacks() {
        let world = World::flat(Grid::new(crate::planet::PlanetSpec::default_size()), 40);
        let mut g = Game::new(world, GameOpts { smoke: true });
        g.inv.add(craft::STONE, 12);
        g.inv.add(craft::DIRT, 5);
        g.open_inventory(InvFocus::Slots);
        // cursor starts at hotbar slot 0 (12 stone): keyboard split to slot 10 (storage)
        assert!(!g.inv_key(KeyCode::KeyX)); // pick half of slot 0
        assert_eq!(g.inv_ui.held, Some((0, true)));
        assert!(!g.inv_key(KeyCode::ArrowDown)); // wraps from row 3 -> row 0 (slot 9)
        assert!(!g.inv_key(KeyCode::ArrowRight)); // slot 10
        assert_eq!(g.inv_ui.slot_cursor, 10);
        assert!(!g.inv_key(KeyCode::Enter)); // drops 6 stone into slot 10
        assert_eq!(g.inv.slot(0), craft::Stack::new(craft::STONE, 6));
        assert_eq!(g.inv.slot(10), craft::Stack::new(craft::STONE, 6));
        // quick-swap slot 10 with hotbar slot 2 (key Digit3)
        assert!(!g.inv_key(KeyCode::Digit3));
        assert_eq!(g.inv.slot(2), craft::Stack::new(craft::STONE, 6));
        assert_eq!(g.inv.slot(10), None);
        // mouse click slot 0 then slot 2 merges 6 + 6 = 12 stone
        let lay = inv_layout(g.screen.0, g.screen.1);
        let (ax0, ay0, ax1, ay1) = lay.slot_rect(0);
        let (bx0, by0, bx1, by1) = lay.slot_rect(2);
        g.inv_click((ax0 + ax1) * 0.5, (ay0 + ay1) * 0.5, false);
        g.inv_click((bx0 + bx1) * 0.5, (by0 + by1) * 0.5, false);
        assert_eq!(g.inv.slot(0), None);
        assert_eq!(g.inv.slot(2), craft::Stack::new(craft::STONE, 12));
        // Tab switches to crafting, Esc closes
        assert!(!g.inv_key(KeyCode::Tab));
        assert_eq!(g.inv_ui.focus, InvFocus::Craft);
        assert!(g.inv_key(KeyCode::Escape));
        assert!(!g.craft_open);
    }
    fn game() -> Game {
        Game::new(World::flat(Grid::new(crate::planet::PlanetSpec::default_size()), 40), GameOpts { smoke: true })
    }

    #[test]
    fn inventory_screen_fits_every_window() {
        for w in (640..=3840).step_by(37).chain([800, 706, 1280]) {
            for h in [480, 600, 720, 881, 1080, 1440, 2160] {
                let (w, h) = (w as f32, h as f32);
                let lay = inv_layout(w, h);
                for n in [2, 7] {
                    for k in 0..=n {
                        let (x, y, r) = lay.cell(k, n);
                        assert_eq!(lay.cell_at(x, y, n), Some(k));
                        assert!(x > r && y > r && x + r < lay.slot_rect(0).0 && y + r < h);
                        assert!(lay.book_at(x, y, RECIPES.len()).is_none());
                    }
                }
                for i in 0..INV_SLOTS {
                    let (l, t, r, b) = lay.slot_rect(i);
                    assert!(l > 0. && r < w && t > 0. && b < h);
                    assert_eq!(lay.slot_at((l + r) / 2., (t + b) / 2.), Some(i));
                    for j in 0..i {
                        let (x, y, u, v) = lay.slot_rect(j);
                        assert!(r <= x || u <= l || b <= y || v <= t);
                    }
                }
            }
        }
    }
    #[test]
    fn keyboard_reservations_return_on_close_and_result_consumes_once() {
        let mut g = game();
        g.inv.add(craft::LOG, 2);
        let before = g.inv.clone();
        g.open_inventory(Slots);
        for key in [KeyCode::Enter, KeyCode::Tab, KeyCode::Enter] {
            g.inv_key(key);
        }
        assert_eq!(g.available().count(craft::LOG), 1);
        assert_eq!(g.inv_ui.result(), Some(0));
        g.inv_key(KeyCode::Escape);
        assert_eq!(g.inv_ui.cells, craft::EMPTY);
        assert_eq!(g.available(), before);
        g.open_inventory(Craft);
        g.inv_key(KeyCode::Tab);
        assert_eq!(g.inv_ui.focus, Book);
        g.inv_key(KeyCode::Enter);
        assert_eq!(g.inv_ui.result(), Some(0));
        g.inv_key(KeyCode::Enter);
        g.inv_key(KeyCode::Enter);
        assert_eq!(g.inv.count(craft::LOG), 1);
        assert_eq!(g.inv.count(craft::PLANKS), 4);
        g.inv.remove(craft::LOG, 1);
        g.close_craft();
        g.open_inventory(Craft);
        assert!(g.book().contains(&0));
        g.choose_pattern(0);
        assert_eq!(g.inv_ui.ghost, Some(0));
        assert_eq!(g.inv_ui.cells, craft::EMPTY);
    }
    #[test]
    fn a_pattern_marks_only_the_cells_the_player_cannot_fill() {
        let mut g = game();
        g.inv.add(craft::PLANKS, 2);
        g.inv.add(craft::STICK, 1);
        g.open_inventory(Craft);
        let pick = RECIPES.iter().position(|r| r.output.0 == craft::WOOD_PICK).unwrap();
        g.choose_pattern(pick);
        let missing = g.missing_cells(&g.available());
        let count = |item| missing.iter().filter(|&&m| m == item).count();
        assert_eq!((count(craft::PLANKS), count(craft::STICK)), (1, 1));
        g.inv.add(craft::PLANKS, 1);
        g.inv.add(craft::STICK, 1);
        assert_eq!(g.missing_cells(&g.available()), craft::EMPTY);
    }
    #[test]
    fn mouse_places_a_rotated_pick_and_takes_it() {
        let mut g = game();
        g.inv.add(craft::PLANKS, 4);
        g.inv.add(craft::STICK, 3);
        g.open_inventory(Slots);
        let mut cells = RECIPES[2].cells;
        cells[1..].rotate_left(2);
        let lay = inv_layout(g.screen.0, g.screen.1);
        for (k, item) in cells.into_iter().enumerate() {
            if item == NOTHING {
                continue;
            }
            let (l, t, r, b) = lay.slot_rect(if item == craft::PLANKS { 0 } else { 1 });
            g.inv_click((l + r) / 2., (t + b) / 2., false);
            let (x, y, _) = lay.cell(k, 7);
            g.inv_click(x, y, false);
        }
        assert_eq!(g.inv_ui.result(), Some(2));
        let (x, y, _) = lay.cell(7, 7);
        g.inv_click(x, y, false);
        assert_eq!(g.inv.count(craft::WOOD_PICK), 1);
        assert_eq!(g.inv.count(craft::PLANKS), 1);
        assert_eq!(g.inv.count(craft::STICK), 1);
        assert_eq!(g.inv_ui.cells, craft::EMPTY);
    }
    #[test]
    fn furnace_and_full_inventory_preserve_inputs_until_take() {
        let mut g = game();
        let t = g.player.body.tile;
        let k = 41;
        g.player.body.y = 41.01;
        assert!(g.realm.world.set_raw(t, k, world::FURNACE));
        g.target = Some(((t, k), None));
        g.pending_place = true;
        g.place_block();
        assert_eq!(g.inv_ui.count(), 2);
        g.inv.add(craft::RAW_IRON, 2);
        g.inv.add(craft::PLANKS, 2);
        g.inv.add(craft::STONE, 10000);
        let before = g.inv.clone();
        g.choose_pattern(16);
        g.inv_key(KeyCode::Enter);
        assert_eq!(g.inv, before);
        assert_eq!(g.inv_ui.result(), Some(16));
        g.inv.remove(craft::STONE, 64);
        g.inv_key(KeyCode::Enter);
        assert_eq!(g.inv.count(craft::RAW_IRON), 1);
        assert_eq!(g.inv.count(craft::PLANKS), 1);
        assert_eq!(g.inv.count(craft::IRON_BAR), 1);
    }

    #[test]
    fn recipe_strip_keeps_fixed_table_order_as_ingredients_change() {
        let mut g = game();
        let lay = inv_layout(1280., 720.);
        g.open_inventory(Craft);
        let initial = g.book();
        let expected: Vec<usize> = RECIPES.iter().enumerate().filter(|(_, r)| r.station.is_none()).map(|(i, _)| i).collect();
        assert_eq!(initial, expected);
        let positions: Vec<_> = (0..initial.len()).map(|k| lay.book_slot(k, initial.len())).collect();

        // Add ingredients, craft, and spend them; strip order and slot coordinates never move.
        g.inv.add(craft::LOG, 4);
        g.inv.add(craft::STONE, 6);
        assert_eq!(g.book(), initial);
        assert!(g.craft(0)); // planks
        assert!(g.craft(1)); // sticks
        assert_eq!(g.book(), initial);
        let after: Vec<_> = (0..g.book().len()).map(|k| lay.book_slot(k, g.book().len())).collect();
        assert_eq!(after, positions);
        // Every slot is clickable and distinct.
        for (k, &(x, y, _)) in positions.iter().enumerate() {
            assert_eq!(lay.book_at(x, y, initial.len()), Some(k));
        }
        // Furnace strip also stays fixed in table order.
        g.inv_ui.station = Some(world::FURNACE);
        let kiln: Vec<usize> = RECIPES.iter().enumerate().filter(|(_, r)| r.station == Some(world::FURNACE)).map(|(i, _)| i).collect();
        assert_eq!(g.book(), kiln);
    }

    #[test]
    fn container_screen_fits_every_window_and_quick_moves() {
        for rows in [2usize, 4] {
            let cap = rows * HOTBAR_SLOTS;
            for w in [640, 706, 800, 1280, 1920] {
                for h in [480, 600, 720, 881, 1080] {
                    let lay = store_layout(w as f32, h as f32, rows);
                    let slots: Vec<usize> = (0..INV_SLOTS).chain(SLOTS..SLOTS + cap).collect();
                    let rects: Vec<(usize, (f32, f32, f32, f32))> = slots.into_iter().map(|i| (i, lay.slot_rect(i))).collect();
                    for (idx, &(i, (l, t, r, b))) in rects.iter().enumerate() {
                        assert!(l > 0. && r < w as f32 && t > 0. && b < h as f32, "slot {i} out of {w}x{h}");
                        assert_eq!(lay.slot_at((l + r) * 0.5, (t + b) * 0.5, cap), Some(i));
                        for &(_, (x, y, u, v)) in &rects[..idx] {
                            assert!(r <= x || u <= l || b <= y || v <= t, "overlap at {w}x{h}");
                        }
                    }
                }
            }
        }
        let mut g = game();
        let t = g.player.body.tile;
        g.player.body.y = 41.01;
        g.realm.world.set_edit(t, 40, world::CRATE);
        g.inv.add(craft::PLANKS, 16);
        g.open_storage((t, 40));
        let lay = store_layout(g.screen.0, g.screen.1, 2);
        let (l, top, r, b) = lay.slot_rect(0);
        g.store_click((l + r) * 0.5, (top + b) * 0.5, false, true);
        assert_eq!(g.inv.count(craft::PLANKS), 0);
        assert_eq!(g.realm.storage.slots_at((t, 40), 18)[0], craft::Stack::new(craft::PLANKS, 16));
    }
}
