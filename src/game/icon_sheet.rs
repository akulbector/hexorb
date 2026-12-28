//! `--icon-sheet`: every inventory picture drawn as the inventory draws
//! it, six times larger, on the inventory's cell colour. Writes
//! `icon_sheet.png` (all pictures with their index), `icon_sheet.txt`
//! (index and item name) and one `icon_sheet/NNN.png` per item, so a
//! person can be shown a single picture without its name. Drawing is done
//! on the CPU from the same HUD triangles the game sends to the GPU, so no
//! window or GPU is needed.

use super::*;

/// Side of one enlarged picture: 16 pixels, six times larger.
const ICON: f32 = 96.0;
const SINGLE: f32 = 64.;
const PAD: f32 = 8.0;
const COLUMNS: usize = 12;
/// The background of an inventory cell.
const CELL: [f32; 4] = [0.09, 0.15, 0.22, 1.0];

/// RGBA pixels of the triangles in `hud`, blended in order.
fn rasterize(hud: &Hud) -> Vec<u8> {
    let (w, h) = (hud.w as usize, hud.h as usize);
    let mut rgba = vec![0u8; w * h * 4];
    let to_px = |p: [f32; 2]| [(p[0] + 1.0) * 0.5 * hud.w, (1.0 - p[1]) * 0.5 * hud.h];
    for tri in hud.v.chunks_exact(3) {
        let [a, b, c] = [tri[0].pos, tri[1].pos, tri[2].pos].map(to_px);
        let area = (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0]);
        if area.abs() < 1e-6 {
            continue;
        }
        let edge = |p: [f32; 2], q: [f32; 2], x: f32, y: f32| ((q[0] - p[0]) * (y - p[1]) - (q[1] - p[1]) * (x - p[0])) / area;
        let lo = |i: usize| a[i].min(b[i]).min(c[i]).floor().max(0.0) as usize;
        let hi = |i: usize, n: usize| (a[i].max(b[i]).max(c[i]).ceil() as usize).min(n);
        let colour = tri[0].color;
        for y in lo(1)..hi(1, h) {
            for x in lo(0)..hi(0, w) {
                // a little off the pixel centre, so a centre on the edge two triangles
                // share is drawn once
                let (px, py) = (x as f32 + 0.501, y as f32 + 0.502);
                if edge(a, b, px, py) >= 0.0 && edge(b, c, px, py) >= 0.0 && edge(c, a, px, py) >= 0.0 {
                    blend(&mut rgba[(y * w + x) * 4..][..4], colour);
                }
            }
        }
    }
    rgba
}

fn blend(dst: &mut [u8], c: [f32; 4]) {
    for i in 0..3 {
        let old = dst[i] as f32 / 255.0;
        dst[i] = ((old + (c[i] - old) * c[3]).clamp(0.0, 1.0) * 255.0).round() as u8;
    }
    dst[3] = 255;
}

/// One picture on its cell, with its top left corner at (x, y).
fn draw_cell(hud: &mut Hud, x: f32, y: f32, item: Item) {
    hud.rect(x, y, x + ICON + 2.0 * PAD, y + ICON + 2.0 * PAD, CELL);
    Game::draw_item_icon(hud, x + PAD, y + PAD, ICON, item);
}

fn write(path: &str, hud: &Hud) -> Result<(), String> {
    crate::render::write_png(path, hud.w as u32, hud.h as u32, &rasterize(hud))
}

/// Writes the sheet, its index and the single pictures into the current folder.
pub(crate) fn write_all() -> Result<(), String> {
    let items: Vec<Item> = (1..craft::ITEMS.len()).map(|i| Item(i as u16)).collect();
    let cell = ICON + 2.0 * PAD;
    let (step_x, step_y) = (cell + PAD, cell + 26.0);
    let rows = items.len().div_ceil(COLUMNS);
    let mut sheet = Hud::from_buf(Vec::new(), COLUMNS as f32 * step_x + PAD, rows as f32 * step_y + PAD);
    sheet.rect(0.0, 0.0, sheet.w, sheet.h, [0.02, 0.045, 0.08, 1.0]);
    std::fs::create_dir_all("icon_sheet").map_err(|e| e.to_string())?;
    let mut index = String::new();
    for (n, &item) in items.iter().enumerate() {
        let (x, y) = (PAD + (n % COLUMNS) as f32 * step_x, PAD + (n / COLUMNS) as f32 * step_y);
        draw_cell(&mut sheet, x, y, item);
        let label = format!("{:03}", item.0);
        sheet.text(x + (cell - Hud::text_width(&label, 2.0)) * 0.5, y + cell + 5.0, &label, 2.0, [0.85, 0.88, 0.92, 1.0]);
        let mut single = Hud::from_buf(Vec::new(), SINGLE, SINGLE);
        single.rect(0., 0., SINGLE, SINGLE, CELL);
        Game::draw_item_icon(&mut single, 0., 0., SINGLE, item);
        write(&format!("icon_sheet/{label}.png"), &single)?;
        index.push_str(&format!("{label} {}\n", item.name()));
    }
    for kind in crate::effects::ALL {
        let mut single = Hud::from_buf(Vec::new(), SINGLE, SINGLE);
        Game::effect_symbol(&mut single, 0., 0., SINGLE, kind);
        write(&format!("icon_sheet/e{:02}.png", kind as u8), &single)?;
    }
    write("icon_sheet.png", &sheet)?;
    std::fs::write("icon_sheet.txt", index).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rasterized_rectangles_cover_their_pixels_and_blend() {
        let mut hud = Hud::from_buf(Vec::new(), 8.0, 4.0);
        hud.rect(0.0, 0.0, 4.0, 4.0, [1.0, 0.0, 0.0, 1.0]);
        hud.rect(0.0, 0.0, 2.0, 2.0, [0.0, 0.0, 1.0, 0.5]);
        let px = rasterize(&hud);
        let at = |x: usize, y: usize| &px[(y * 8 + x) * 4..][..4];
        assert_eq!(at(3, 3), [255, 0, 0, 255]);
        assert_eq!(at(1, 1), [128, 0, 128, 255]);
        assert_eq!(at(5, 1), [0, 0, 0, 0]);
    }
}
