mod coarse;
mod combat;
mod craft;
mod defs;
mod game;
mod menu;
mod mesh;
mod mobs;
mod net;
mod noise;
mod planet;
mod player;
mod render;
mod settings;
mod sound;
mod text;
mod world;

fn main() {
    if let Err(e) = defs::check_tables() {
        eprintln!("Error in the block or item tables: {e}");
        std::process::exit(1);
    }
    game::run();
}
