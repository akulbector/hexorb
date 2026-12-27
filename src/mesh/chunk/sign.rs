use super::*;

// States 1..6 point at the supporting wall. States 7..12 face the
// player who planted the post on the ground.
pub(super) fn emit(c: &CellMeshCtx<'_>, state: u8, out: &mut Vec<Vertex>) {
    let start = out.len();
    let up = c.world.grid.center(c.t);
    let s = c.rt - c.rb;
    let wall = (1..=6).contains(&state);
    let i = state.saturating_sub(1) as usize % 6 % c.n;
    let edge = (c.cs[i] + c.cs[(i+1)%c.n]).normalize();
    let normal = (edge-up).reject_from_normalized(up).normalize_or_zero();
    let front = if wall { -normal } else { normal };
    let right = up.cross(front);
    let mut mid = up*(c.rb+0.68*s);
    if wall {
        mid += (edge-up)*c.rb*0.86;
    } else {
        push_cube(out, up*(c.rb+0.24*s), [right*0.05*s,up*0.24*s,front*0.05*s], crate::world::LOG.material());
    }
    push_cube(out, mid, [right*0.49*s,up*0.27*s,front*0.04*s], c.m);
    let cell = c.world.cell_index(c.t,c.k);
    if let Some(text) = c.world.signs.get(&cell) {
        let lines = text.split('\n').count();
        for (i,line) in text.split('\n').enumerate() {
            let px = (0.88/(6*line.len().max(1)) as f32).min(0.45/(9*lines) as f32).min(0.038)*s;
            let top = mid + front*0.044*s + up*((lines as f32*0.5-i as f32)*9.-1.)*px;
            for (j,ch) in line.chars().enumerate() {
                let origin = top + right*((j as f32-line.len() as f32*0.5)*6.+0.5)*px;
                letter(out,ch,origin,right*px,up*px,front,crate::world::BASALT.material());
            }
        }
    }
    let light = c.own_light();
    for v in &mut out[start..] { v.light = light; }
}
