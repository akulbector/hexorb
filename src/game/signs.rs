use super::*;
use crate::net::Msg;

impl Game {
    pub(super) fn edit_sign(&mut self, (t,k): (u32,i32)) {
        self.open_chat();
        let cell = self.realm.world.cell_index(t,k);
        self.chat.sign = Some(cell);
        self.chat.entry = Some(self.realm.world.signs.get(&cell).cloned().unwrap_or_default());
    }

    pub(super) fn type_sign(&mut self, key: KeyCode, text: &str) {
        let (Some(cell), Some(line)) = (self.chat.sign, &mut self.chat.entry) else { return };
        match key {
            KeyCode::Escape => {}
            KeyCode::Backspace => { line.pop(); return; }
            KeyCode::Tab => {
                if line.split('\n').count() < 4 { line.push('\n'); }
                return;
            }
            KeyCode::Enter | KeyCode::NumpadEnter => {
                let line = std::mem::take(line);
                self.write_sign(None, cell, line);
            }
            _ => {
                for c in text.chars() {
                    line.push(c);
                    if !world::valid_sign(line) { line.pop(); }
                }
                return;
            }
        }
        self.chat.sign = None;
        self.chat.entry = None;
    }

    pub(super) fn write_sign(&mut self, sender: Option<u16>, cell: world::Cell, line: String) {
        let w = &mut self.realm.world;
        if !w.is_cell(cell) || w.voxel_at(cell).block() != world::SIGN || !world::valid_sign(&line) { return; }
        let body = match (&mut self.role, sender) {
            (Role::Guest(g), None) => return g.conn.send(&Msg::Sign(cell, line)),
            (Role::Host(h), Some(id)) => h.clients.iter().find(|c| c.id == id).and_then(|c| c.body.as_ref()),
            (_, None) => Some(&self.player.body),
            _ => None,
        };
        if body.is_some_and(|b| storage::in_reach(w,b,w.cell_of(cell),7.)) { w.set_sign(cell,line); }
    }
}

pub(super) fn panel(hud: &mut Hud, line: &str) {
    let (x,y,s) = (hud.w/2.,hud.h/2.,hud.scale);
    hud.rect(x-148.*s,y-80.*s,x+148.*s,y+80.*s,[0.93,0.72,0.44,1.]);
    for (i,row) in format!("{line}_").split('\n').enumerate() {
        hud.text(x-Hud::text_width(row,3.*s)/2.,y+(i as f32 * 34.-61.)*s,row,3.*s,[0.13,0.07,0.03,1.]);
    }
}
