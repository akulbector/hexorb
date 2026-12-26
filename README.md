# Hexorb

A first-person block sandbox on a small round planet, written in Rust. The planet is tiled with hexagon columns and exactly 12 pentagon columns, so every block is a hexagonal or pentagonal prism and gravity points to the centre. You can walk all the way around it, dig, build, craft, and play with other people on the same local network.

![The planet from orbit](docs/orbit.png)
![On the ground](docs/ground.png)
![Another player in a LAN game](docs/multiplayer.png)
![Lava meeting water](docs/lava.png)

## Run it

You need [Rust](https://rustup.rs) 1.88 or newer.

```sh
git clone https://github.com/akulbector/hexorb.git
cd hexorb
cargo run --release
```

The first build downloads the dependencies and takes a few minutes. On Linux, install the packages in [UBUNTU.md](UBUNTU.md) first.

The start screen offers **Single player**, **Host LAN** and **Join LAN**.

## Controls

| Key | Action |
|---|---|
| H | Controls and LAN details. H or Esc closes help. The world keeps running. |
| F3 | Toggle coordinates, frame time, mode flags and entity counts |
| Click | Capture the mouse |
| Esc | Free the mouse; Esc again saves and quits |
| Mouse | Look |
| W A S D | Move |
| Space | Jump (one-block ledges need a jump), swim up, climb out of water onto a bank (hold forward too), or rise when flying |
| Shift | Descend when flying |
| Ctrl or R | Sprint |
| Hold left mouse | Dig. Cracks spread over the block, and a bar under the crosshair shows progress |
| Left click | Hit a creature |
| Right mouse | Place the selected block, put on the selected armour, open a Furnace or use a Bed |
| Hold right mouse | Draw a sling and let go to throw a stone, or raise a sword to guard |
| 1–9 or wheel | Select a hotbar slot |
| Q / Shift+Q | Toss one held item / the entire stack |
| E | Inventory and crafting (focus on slots; click/Enter pick/swap, RMB/X split, 1–9 quick-swap, Tab switch pane) |
| C | Crafting grid. Tab cycles slots, grid and recipe book. Arrows or WASD move the selection. |
| F | Fly mode |
| O | Orbit view of the whole planet |
| M | Mute |
| Hold T | Speed up time (single player and host) |
| P | Save |

### Crafting by picture

Click a stack and then a hex to place one item. Right-click a hex to clear it. With the keyboard, use Tab between panes, Enter to pick, place or take, and X to clear. The seven cells accept any rotation of a pattern. Mixtures such as planks and sticks work in any arrangement. Take the result beside the grid to spend the ingredients. A red result border means the inventory is full. Closing releases unused items to their original stacks.

The strip above the grid shows available and previously made results. Click an icon or scroll and hit Enter to fill its pattern. Dim icons show missing materials. Discoveries are local to the player name in `hexorb_book_<name>.txt`. A furnace uses six stone around an empty centre. Right-click the placed furnace for ore above the flame, plank fuel below and the result on the right.

## What is in the game

- **A round world.** 256,002 columns, 128 layers deep, about 835 blocks around. Walking straight brings you back to where you started in about three minutes.
- **Terrain.** Eight climate-driven biomes from poles to equator (Polar Cap, Boreal Pines, Hex Meadow, Mire Fen, Sun Dunes, Ochre Scrub, Crag Highlands, and luminous Prism Reach) with blended borders, oceans and beaches, five tree shapes, instant-break ground plants (tall grass that drops wild seeds, flowers, reeds, thornbushes, frost tufts, prism sprouts), connected caves with chambers, hillside entrances and underground water/lava pools, and five ore veins (Pitchcoal, Copper, Iron, Glimmer, and deep Corestone).
- **Digging, tools and building.** Blocks take time to dig according to tool class (pick, axe, shovel) and tier (wood, stone, copper, iron, glimmer, corestone). Hard blocks and ores require a minimum tool tier to drop items. Tools and swords wear out with use and break at zero durability.
- **Ground items.** Walk near mined blocks and creature loot to collect them. Excess stays on the ground, even when digging with a full inventory (a brief notice appears once). Items sink in water, burn in lava and expire after five minutes.
- **Inventory and crafting.** A 36-slot inventory (9 hotbar slots plus 3 storage rows) and four armour slots, with per-item stack limits, splitting and swapping, durability bars, 54 recipes in a fixed-order strip, and a Furnace block for smelting copper and iron ore into bars (planks, peat, or pitchcoal as fuel).
- **Combat.** Four tiers of swords with swing cooldowns, knockback and durability; bare-hand and tool damage also come from the item table. A swing made while falling onto a target does half as much again. After a hit, players and creatures cannot be hurt again for a moment. Creatures raise their arms or swell before they strike, so you can step back. A sling (leather and wool) throws sling stones (two stone make four); hold the right button longer to throw farther and harder. Stones fall in an arc, stop at walls and hit creatures, and other players only when the host allows player hits. Armour for the head, body, legs and feet comes in leather, iron and glimmer. Put it on with the right button or in the four slots right of the inventory. Each piece takes a share of every hit from a creature, burst, stone or player (up to 80% for a full glimmer set) and wears a little with each hit; falls and lava go straight through. Other players see what you wear. Holding the right button with a sword raises it: hits from in front do 60% less damage and push less. There is no shield, so no slot is spent on one. Health comes back slowly after a few seconds without fighting.
- **Water and lava.** Both flow. Lava burns, and turns to stone where it meets water.
- **Creatures.** Creatures spawn according to biome. Mossbacks, cows, sheep, pigs and chickens graze by day, Frosthares inhabit cold biomes, Dunestriders roam arid lands, and passive creatures run when hit. Gloomstalkers come out at night and in caves and attack. Mirehulks are slow and tough, walk in groups of two or three and hit hard after a long swing; in daylight they root where they stand and dry out. They drop peat. Shardblooms sit silent in the dark looking like mossy mounds; when you come close they rattle and swell for over a second, then burst and hurt everyone nearby. Hit one while it swells, or run, and the burst does not reach you. A burst breaks a few soft blocks the world made, never ones a player placed. Their shards make lamps. Cinderstilts stalk on long legs and keep their distance; their throat glows and swells, then they spit a slow ember in an arc. Step aside or hide behind a wall, or hit one while its throat swells. Their cinders make cinder shot, which a sling throws harder than stone. Hostile creatures do not appear during the first day of a new world, within 8 blocks of a lamp or within 24 blocks of a spawn point, and each player has their own limit on how many are around them. Creatures far from every player are removed. A bed (three wool on three planks) becomes your spawn point when you use it; at night you lie down, and once every player is in bed the night passes.
- **Day and night**, with sound synthesized in code (no audio files) and textures drawn in the shader (no image files).
- **Saving.** The world, generator version, creatures, ground items, stones in flight and your position, view direction, selected hotbar slot, health, inventory, armour and spawn point are saved to `planet_save.bin` in the folder you start the game from. Versions 1–3 load; older generator saves keep your inventory and state, drop outdated terrain edits, and move you to a safe spawn. Older v3 readers skip optional sections.

## Playing on a LAN

Both computers must be on the same local network and run the same version of the game.

1. One player picks **Host LAN**. Open **H** for the address and player list.
2. The other picks **Join LAN** and chooses the game from the list. If the list stays empty, type the host's address.

Or from the command line:

```sh
cargo run --release -- --host --name Alice
cargo run --release -- --join 192.168.1.20 --name Bob
```

- The host runs the world: block edits, water and lava, creatures, item drops, pickups and the time of day. Each player keeps their own position, health and inventory.
- The host saves every player by name, so rejoining with the same name restores your position and items.
- Up to 8 players. Players cannot hurt each other unless the host starts with `--pvp`.
- The game uses TCP port 47800 for play and UDP port 47801 for finding games. On macOS, allow the prompt that asks whether hexorb may accept incoming connections. On Linux, open those ports if a firewall is on (see [UBUNTU.md](UBUNTU.md)).
- This is for a trusted home network. There are no accounts and no encryption, and it does not work over the internet.

## Testing

```sh
cargo test                        # 124 tests
cargo run -- --smoke-test         # scripted single-player run, no window, saves screenshots, exits
cargo run -- --smoke-test-net     # a host and a guest on this machine over loopback, no window
```

Both smoke runs check UI text bounds at 1280×720 and 800×600. The single-player smoke run saves front, side and three-quarter figure views, slope views and a crowd of 40 creatures with 100 loose stacks. After those it fights on a meadow with a sling and iron armour, times 40 creatures with 20 projectiles, checks that flying projectiles save and load, saves wind-up views of the three night creatures, the player in each armour tier, each projectile in flight, midnight visibility views of each hostile creature at 6 blocks, noon views and frame times for all eight biomes, an orbit climate-band shot, and a lit cave interior with exposed ore. The loopback run also checks pickup by a guest, and that the host sees a guest's armour and takes the stone from a guest's sling throw.

Setting `HEXORB_MUTE=1` starts the game muted.

## Status

- Developed and played on macOS (Apple Silicon).
- Builds and passes its tests on x86-64 Linux, but has not yet been played in a window on a Linux desktop.
- LAN play has been tested with two copies on one machine, not yet between two computers.
- Lava does not light nearby blocks. The host still trusts each guest's position.

## How it was made

The code was written by AI coding agents (Claude, Gemini and GPT models) directed by the repository owner, starting from three independent prototypes.

## Stack

Rust 2024 with [wgpu](https://wgpu.rs) 31, winit 0.30, glam, cpal 0.18, bytemuck, pollster and png. Noise, terrain, meshing, physics, networking and saving are written in this repository with no game engine.

Blocks, creatures, items and recipes are rows in the tables in `src/defs/`; the comment at the top of `src/defs/mod.rs` says how to add one.
