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

The start screen offers **Single player**, **Host LAN**, **Join LAN**, **Settings** and **Quit**. Single player opens the list of saved worlds with their size and when they were last played; from there you can play, rename or delete a world (after a confirmation), or make a new one with a name, a mode (Survival or Creative), a size and a seed (blank for a random one). Host LAN plays the world you played last. `--world NAME` plays the world called NAME and creates it if it does not exist, with `--mode survival|creative` (new worlds only), `--size SIZE`, `--seed N`, `--view-distance Near|Medium|Far|Horizon`, `--preset Default|Fast`, `--shadows Off|Low|High`, `--water Simple|Full`, `--clouds On|Off`, `--particles Off|Low|Full`, `--view-bob On|Off`, and `--fov 60..100` if given.

## Controls

| Key | Action |
|---|---|
| H | Controls and LAN details. H or Esc closes help. The world keeps running. |
| F3 | Toggle coordinates, frame time, mode flags and entity counts |
| Click | Capture the mouse |
| Esc | Pause menu (pauses solo play) |
| Mouse | Look |
| W A S D | Move |
| Space | Jump (one-block ledges need a jump), swim up, climb ladders and ropes, climb out of water onto a bank (hold forward too), or rise when flying |
| Shift | Descend when flying or climbing |
| Double-tap W or hold Left Ctrl or R with W | Sprint on land, in water or in flight. Survival needs more than 70 food. |
| Hold left mouse | Dig. Cracks spread over the block, and a bar under the crosshair shows progress |
| Left click | Hit a creature |
| Right mouse | Place the selected block, put on the selected armour, open a Furnace or storage container, or use a Bed. Also till, sow, fertilize, feed, collect milk or wool, use a gate, cycle a Tune box or transfer a liquid source. On a creature: feed or tame it, seat or stand a companion, dye its collar, use a name tag, lead or saddle, or get on a horse with anything else in hand |
| Hold right mouse | Eat, guard with a shield or sword, or draw a bow, sling or fishing line and release to shoot, throw or cast |
| Z | Swap the selected stack with the off hand |
| Shift + right mouse on your horse | Open saddlebags. With an empty hand, take off empty bags first, then the saddle |
| W / S, Space, Shift while riding | Ride forward or back the way you look / hold up to a second and let go to jump / get off |
| 1–9 or wheel | Select a hotbar slot |
| Q / Shift+Q | Toss one held item / the entire stack |
| G | Switch between Survival and Creative in solo play or as LAN host |
| J / K / L / N | Creative surface sky, dawn / noon / dusk / midnight |
| Y / U / I | Creative surface weather, clear / rain / snow |
| E | Creative palette or Survival inventory and crafting (focus on slots; click/Enter pick/swap, RMB/X split, 1–9 quick-swap, Tab switch pane) |
| C | Crafting grid. Tab cycles slots, grid and recipe book. Arrows or WASD move the selection. |
| F | Fly mode, up to layer 430 on Small and Standard planets and about 2,100 blocks up on Large and Huge ones |
| O | Orbit view of the whole planet |
| V | Settings (preset, view distance, shadows, water, clouds, particles, view bob, FOV, and Master/Music/Ambience/Effects volumes) |
| M | Mute |
| T / hold Tab | Chat (Enter sends, Esc cancels) / players and health |
| Tab / Enter / Esc on a sign | Next line / save / cancel. Three planks and a stick make a sign. Place or right-click it to edit four lines of 12 characters. |
| Hold B | Speed up time (single player and host) |
| P | Save |

### Creative

Choose Creative in New world or run `cargo run -- --world Workshop --mode creative` with a new name. The world list shows a turquoise cluster for Creative and a red heart for Survival. Existing saves keep their mode. Older saves start in Survival. G changes the saved mode for everyone. Only the host controls mode and sky on LAN. Returning to Survival turns flight off and keeps the inventory, so land first.

Open E and choose a picture tab for blocks and materials, tools and weapons, armour, food, farming, creatures, Hexfolk or Cinderdeep. Hover to read a name. Scroll or click the small hexagons below the grid for more pages. Click a hotbar slot or use 1–9, then click an item to **replace the selected stack**. Use C for ordinary inventory and crafting. Right-click armour to wear it.

Fly with F. Each left click removes one block without loot. Placing blocks leaves the stack intact. Tools keep their durability, hostiles ignore you, and health, air and food cannot drain. Right-click open ground with a callstone to summon its creature. The limit is 128 active creatures per realm for callstone placement. Summoned Hexfolk offer practice trades at starting prices in Creative. Visit a village for persistent stock, reputation and the crown. Special block items and callstones work only in Creative.

J, K, L and N set the time of day and nothing else. Crops and saplings grow on their own schedule: about every five seconds of play each one may grow a stage, more often on wet soil and in its home biome. Setting the clock or holding B does not make them grow faster; compost does.

Set midnight before summoning light-sensitive creatures. Switch with G to fight or mine placed ores for drops. Directly placing a well light or hearth block only supplies the block. Use a bell on a wellstone ring to travel and find the original hearth with a wayglass to kindle it.

### Crafting by picture

Click a stack and then a hex to place one item. Right-click a hex to clear it. With the keyboard, use Tab between panes, Enter to pick, place or take, and X to clear. The seven cells accept any rotation of a pattern. Mixtures such as planks and sticks work in any arrangement. Take the result beside the grid to spend the ingredients. A red result border means the inventory is full. Closing releases unused items to their original stacks.

The strip above the grid shows available and previously made results. Click an icon or scroll and hit Enter to fill its pattern. Dim icons show missing materials, and in the pattern a red cell marks each item you lack. Discoveries are local to the player name in `hexorb_book_<name>.txt`. A furnace uses six stone around an empty centre. Right-click the placed furnace for ore or food above the flame, fuel below and the result on the right.

### Tonics

Three glass make three flasks. Right-click water to fill one. Two copper bars, two bricks and a cinder make a Steeper. Its cinder bed stays hot. Open it with the right button, pick a picture and take the result to start a 2.5 second batch. Stay nearby and keep the ingredients in the pack until the batch finishes.

| Add to a water flask | Tonic | Effect |
| --- | --- | --- |
| Skybell | Stride | 22% faster |
| Pool pod | Leap | 22% more jump speed |
| Rose bulb | Renewal | Recover half a health point per second |
| Shard stalk | Coolskin | Half damage from lava and vents |
| Blue fin | Gills | Breathe underwater |
| Glimmer | Dusk sight | Light nearby terrain |
| Feather | Drift | Fall at most five layers per second |
| Cinder | Force | 30% more melee damage |
| Shard | Shell | 25% less damage from attacks |

Add ash to Renewal, Stride or Force to make Venom (lose half a point per second), Drag (28% slower) or Frailty (30% less melee damage). A dose lasts 40 seconds. Add a seam crystal for 90 seconds or star grit for twice the strength for 20 seconds. Strong Gills restores air faster. Hold the right button for 0.86 seconds to drink and keep the glass. Add pitchcoal to any dose to make a burst flask. Hold the right button to aim and release to throw. A burst reaches players and creatures within 3.25 blocks.

### Books

Three reed paper and one leather make a book. Pitchcoal and ash make two black dye. Combine a feather and black dye for an ink quill. Right-click a held book with a quill in the pack to write. Each of the three pages holds three lines of 18 characters. Enter starts a line. Turn pages with Next and Prev. Done or Escape keeps a draft. Choose Sign, type a title and choose Sign again to seal the book. A signed book can only be read. Combine it with a blank book to keep the original and make a copy.

Three planks and two blank books make a bookshelf with nine book slots. Two planks, two sticks and one copper bar make a reading stand. Open the stand like a crate and put one book in its slot. Everyone looking at the stand can read it. Take returns it to the pack. Six short accounts can turn up in Watchcairns and Hollow Vaults.

### First harvest

1. Gather wild seeds from tall grass or frost tufts. Make a hoe with sticks in the centre and south cells and matching material in the north and northeast cells. Use planks, stone, copper bars, iron bars, glimmer or corestone.
2. Right-click clear soil with the hoe. Water within two columns and one layer darkens the furrow. Empty dry furrows return to dirt after a minute. Hard landings crush plants.
3. Sow wild seeds for amber sheaves. Mix wild seeds with skybell for rose bulbs, reeds for pool pods or sunpetal for ember pears. Pods need wet soil. Crops grow faster near water and in their home biome. They need light: open sky above, or a lamp, torch or lantern close by. Two leaves, dirt and seeds make leaf compost for faster growth.
4. Dig a full-height plant to collect produce and seed. Earlier stages return the seed. Plant saplings from tree crowns on clear soil where they get light. Grass spreads to lit dirt beside it and turns back to dirt under a block.
5. Hold the right button to eat. Sprinting, swimming, fighting and digging cost extra food. Starvation drains health down to three. Cook meat, grain, bulbs or pears in a furnace with a log, planks, peat or Pitchcoal. Combine a bulb, pod and pear for salad, or a loaf, roast and pod for a wrap.

### Animals and water

Hold amber sheaves for cows, pool pods for sheep, rose bulbs for pigs or wild seeds for chickens. Lead them into a pen and close the gate with the right button. Feed two nearby adults within 25 seconds. Parents wait 100 seconds before breeding again. Young grow up in 150 seconds. Use a copper bucket on a cow for milk. Right-click a sheep with an empty hand for wool. It regrows after 18 seconds grazing on grass.

Make a bucket with three copper bars and a stick. Use it on a water or lava source, then aim at a block to pour. Swim forward along your view, hold Space to rise and keep moving forward to climb a bank. When the bubbles run out you take damage until you surface. Five planks around a stick craft a Hex raft: right-click water to launch it, right-click the raft to board (two seats), steer with WASD (faster than swimming), leave with Shift or Space, and left-click to break it back into an item. A fishing line takes a stick, wool, a feather and a copper bar. Cast into water and stay nearby for a few seconds. The float brings back a fish from that biome.

### Companions and mounts

Dogs live in Hex Meadow, Boreal Pines and Crag Highlands, and cats in Ochre Scrub, Mire Fen and Hex Meadow. Feed a dog raw meat or a cat a reed dart (a fish) to tame it: each feeding tames a dog one time in three and a cat a little less often. Three rising pink hearts show success and one grey puff shows refusal, even with particles off. A tame animal follows you, sits or stands when you right-click it with an empty hand or a block, heals when fed, and appears beside you if it falls more than 20 blocks behind while you are on the ground. Right-click it with a dye to change its collar colour. A dog fights whatever hit you or whatever you hit. A cat keeps Shardblooms at least nine blocks away. A companion belongs to one player and, if it is standing within 24 blocks, goes with you through a delving well.

A name tag (leather, a copper bar and wool) opens a short text entry when used on any creature; the name of up to 12 characters shows over the creature you look at. A lead (two climb ropes and leather make two) ties any creature that is not hostile to you. It walks freely within six blocks, is pulled back beyond that, and the lead snaps and is lost past twelve. Right-click a fence post while leading to tie the creature there, and right-click the creature to take the lead back. Tame, named and led creatures never disappear.

Horses roam Hex Meadow, Ochre Scrub and Crag Highlands. Right-click one with an empty hand to get on. A wild horse bolts and, after a second or two, throws you or gives in and becomes yours; each throw makes the next ride likelier to tame it. A tame horse needs a saddle (three leather and two iron bars) before it goes anywhere. It then runs at 8 blocks a second the way you look, steps up a block without jumping, swims slowly and jumps two and a half to nearly four blocks high if you hold Space for a second before letting go. Each horse is up to a tenth faster or slower and a better or worse jumper than others. While you ride, its health replaces your food row. Only the owner rides a tame horse.

An Amber sheaf heals your horse by five health. Combine two leather and a Hex crate for saddlebags. Right-click to fit them to your tame horse. Shift-click with the right button to open the nine slots. Use an empty hand to remove empty bags, then the saddle. The pack saves under the horse’s ID in `storage.bin` (HEXS0004, also reads versions 1–3). It follows the horse through a well and spills its contents when the horse dies.

### Hexfolk courts

Right-click a bed or a sleeping resident to set your spawn. From dusk to dawn the resident steps aside so you can sleep. Hostile creatures within eight blocks prevent sleep in Survival. A bed taken by another player leaves your spawn unchanged. The count shows how many surface players are asleep. When everyone on the surface sleeps, morning comes. Move to wake up.

Look for six stepped roofs around a lamp. Each house has a bed and a workshop. Right-click a folding door to open or close it. Right-click an awake adult Hexfolk within reach to barter. Pick a request across the top, then left-click your pile to add one or right-click it to remove one. The number below shows how many you own. A green smile means you can take the item on the right. Click it to exchange. Escape closes the panel.

Cord spinners trade loop lines, seed pressers make sun cakes, sky focusers cut star picks, mist curers pack mist rolls, bloom dyers sew petal caps and hearth binders make fork axes. Each accepts a work material, local fish or bread. The dots under the result show remaining stock. Scarcity raises demand. Hungry courts accept less bread and food supports a child if a spare bed remains.

The bottom marker shows your standing. Trade, feed the court or kill a nearby attacker at night to improve it. Harming residents, taking food bins or damaging buildings can lead to refusal. The glimmer request stays available to repair trust. Three pairs of glimmer raise a glowing crown that doubles the lamp’s damage and extends its reach. Each pair earns a lantern.

The host saves courts, discovered courts (`known_courts`) and personal standing in world folders (version 8, also reads versions 6 and 7). Unloaded residents wait with their region. On return they resume from saved positions and choose duties for the current daylight and weather. Each court raises a tall banner spire visible across distant terrain, and once you come within sight of a court it is marked in gold on your wayglass and synced on LAN.

### Delving wells

A well leads down to Cinderdeep and back. Build a ring of six wellstone (five round a pentagon tile) on the tiles round one open tile with solid ground under it. Wellstone is two stone, a corestone and a glimmer, which makes two. Rare ruined wells on the surface, paved in brick, still have four of their six stones. Once a court's crown is raised, its glimmer request turns into a delving bell for two corestone. Hold the bell and right-click the ring or the ground in its middle: the bell is used up and the middle fills with glowing light. A ring with a gap says how many stones it needs. Step into the light to sink through it. Rings close in over the screen, and after about two seconds you stand in a lit well in the other realm, which is built on dry, level ground the first time anyone goes through. After that each of the two wells leads to the other. Breaking a ring stone puts the well out; a new bell lights it again and it keeps its partner. In a LAN game guests light and use wells too, and players can be in different realms at once; a guest who left from Cinderdeep comes back there. A wayglass (seam crystal, glass and a shard stalk) shows a mark at the top of the screen while held, left or right of centre as the nearest well in the loaded land lies.

### Signals

Signal parts open doors from a distance, switch lamps, and make traps, timers and simple logic. A copper bar makes eight signal wire. Wire lies on top of a column and carries a signal up to 12 columns, one weaker for each column; it climbs onto a block one layer up or drops one layer down unless a block is over it, and lit wire glows. A lever (stick and stone) stays on or off, a push button (stone) is on for half a second, a pressure plate (planks and stone) is on while a player, creature or dropped item is on it, and a light sensor (glass, copper and stone) is on by day; right-click it to make it a night sensor. A signal torch (copper and a stick) is on unless the side it was placed from is on, so it turns a signal around. A repeater (copper between two stone) passes a signal one way at full strength; right-click it to set its delay to one of four steps from a fifteenth of a second to about a quarter. A torch whose signal comes back to it through a repeater makes a clock. Doors, gates and hatches open when their signal comes on and shut when it goes. A signal lamp (lamp and copper) lights. A pusher (copper, planks and stone) pushes up to 12 blocks one cell and a puller (pusher and wool) also pulls the first one back. A dropper (copper in a ring of stone) holds nine items and throws one out each time it is powered. Pressed buttons and plates sink and turn red. An arrow points to the repeater output. A chime (iron, copper and a stick) flashes and shows a note as it rings. Right-click it to change its note. A Tune box (two planks, a copper bar and glimmer) plays one of the five world music pieces within 32 blocks, raising floating notes while active; right-click it to cycle pieces or stop, or feed it a rising signal edge to toggle playback on and off. When you place them, a repeater faces away from you and a pusher or dropper faces where you look. All of them are in the Signals tab of the creative palette. On a LAN the host runs the signals; guests use levers and see the result. Signals in land that is not loaded wait until it loads again, and each realm saves its waiting signals in `signals.bin`.

## What is in the game

- **A round world.** The Standard planet has 256,002 columns, 128 layers deep, and is about 835 blocks around. Walking straight brings you back to where you started in about three minutes. `--size Small` makes a planet about 209 blocks around, `--size Large` about 3,350 and `--size Huge` about 13,400. Blocks, terrain, caves and ores are the same size on every planet. Small and Standard planets are kept in memory whole. On Large and Huge planets the game generates the land within about 190 blocks of you as you move, draws distant land out to the horizon and the whole planet from orbit with multi-level coarse terrain and atmospheric haze, and drops full-detail land you have left far behind; your changes there are kept and rough towers or pits show in the distance. LAN games work at every size, with coarse terrain built locally from the seed.
- **Terrain.** Eight climate-driven biomes from poles to equator (Polar Cap, Boreal Pines, Hex Meadow, Mire Fen, Sun Dunes, Ochre Scrub, Crag Highlands, and luminous Prism Reach) with blended borders, oceans and beaches, five tree shapes, instant-break ground plants (tall grass that drops wild seeds, flowers, reeds, thornbushes, frost tufts, prism sprouts), connected caves with chambers, hillside entrances and underground water/lava pools, and five ore veins (Pitchcoal, Copper, Iron, Glimmer, and deep Corestone).
- **Places to find.** Worlds created with generator version 7 or later (older saves keep their original terrain unchanged) scatter five discoverable structures across the surface and cave layers, keeping clear of courts, ruined wells and each other: **Drift Mines** (three reachable crates from generator 9 onward, timber-propped branching tunnels with exposed depth-appropriate ore veins, crates and heightened hostile spawning), **Hollow Vaults** (buried basalt-and-brick chambers holding two crates and a dark **Creature nest** block that spawns one fixed hostile kind while a player is near in the dark until broken or lit), **Saltwrecks** (on the sea floor or sandy beaches beside water; from generator version 9 a low hull with an open hold, a leaning mast and one or two crates, while versions 7 and 8 keep their older hulls), **Watchcairns** (stone watchtowers on high ground with a climbable rope shaft, top crate and lantern beacon), and **Sun Spires** (stepped sandstone-and-prism shrines in the Sun Dunes). Crates roll weighted loot (food, tools, bars, seeds, star grit, signal parts and rarely booned gear) deterministically from the world seed and position the first time they are opened or broken, then stay empty (`HEXS0004`). Above-ground courts, towers, spires and shallow wrecks show gold, blue, rose and tan marks respectively across far coarse terrain, and courts you have sighted appear as gold marks on the wayglass.
- **Digging, tools and building.** Blocks take time to dig according to tool class (pick, axe, shovel) and tier (wood, stone, copper, iron, glimmer, corestone). Hard blocks and ores require a minimum tool tier to drop items; while you dig one with a weaker tool, a red-framed picture of the weakest tool that works appears beside the progress bar. Tools and swords wear out with use and break at zero durability. Pitchcoal and a stick make four pitch torches, which stand on the floor or hang on the wall you aim at and fall when that block goes. A lantern is a torch, glass and an iron bar. Sand cooked in the furnace makes glass, and glass with planks makes two framed windows. Five sticks make three Hex ladders that mount on any hexagon or pentagon wall face; three wool make four Climb ropes that hang downward from ceilings or cliff lips (right-click a rope with rope to extend it downward). Hold Space (or look up and move forward) to climb, Shift to descend, and release to hold on. Planks, stone and brick also craft into half-height slabs (three in a line make six; place on upper or lower halves, or combine two into a double slab) and two-tier hex steps (four in a wedge make four) that you walk smoothly up without jumping. Four planks around a stick make two Hex hatches that lie flush over ladder shafts and fold open with a right-click. Two sticks with wool on top make two Marker posts; colour them with Gold, Sky, Rose, Mint or Ember dyes (from flowers and crops) to show matching coloured marks on your wayglass within 250 blocks without any words.
- **Facet bench.** Combine three cinder rocks, two glimmer and an iron bar. One seam crystal and one glimmer make four star grit. Right-click the bench, click gear and choose a picture. The bench draws grit from the pack. Green costs are affordable. One permanent boon costs one grit and 2, 3 or 4 levels for ranks 1, 2 or 3. Offers depend on the realm seed and item kind.
- **Boons per rank.** Draw raises bow draw speed 15%. Brace saves one point of shield wear per block. Cut raises dig speed 28%. Vein adds one ore drop. Edge adds 1.5 damage. Push adds 2 knockback. Tempo raises swing rate 16%. Shell divides damage after armour by 1 + 0.08 times total Shell rank. Air extends breath by 25%. Mend restores the first damaged marked piece by one durability per three experience points per rank, rounded up, counting up to 24 points per pickup.
- **Experience.** Ore gives 3 points, furnace work 2, hostile creatures 7, breeding 5, fishing 4 and trade 6. Glowing motes follow the closest player within eight blocks. Each level costs 24 points. Death leaves half the points on the ground rounded down. Collected points save per player in HEXW0010, and motes still on the ground save with the realm.
- **Ground items.** Walk near mined blocks and creature loot to collect them. Excess stays on the ground, even when digging with a full inventory (a brief notice appears once). Items sink in water, burn in lava and expire after five minutes.
- **Inventory and crafting.** A 36-slot inventory (9 hotbar slots plus 3 storage rows) plus four armour slots and an off-hand slot, with per-item stack limits, splitting and swapping, durability bars, 149 recipes in a fixed-order strip, a Furnace block for smelting copper and iron ore into bars (planks, peat, or pitchcoal as fuel), and placeable storage containers: a wooden Hex crate (18 slots, six planks in a ring) and an Iron coffer (36 slots, a crate with three iron bars). Right-click a container to open it above your pack; click, right-click to split, or Shift-click (or F) to quick-move stacks. Contents save per realm, sync live across LAN viewers, and drop when broken. Hexfolk court storehouses hold a stocked crate.
- **Bow.** Combine three sticks and a Climb rope. A stick, stone and feather make four arrows. Add a Cinder or Glimmer to four arrows to tip all four. Hold right mouse for up to 1.1 seconds to increase range and damage. A full draw launches at 36 blocks per second. Plain arrows deal nine damage. Cinder arrows deal seven and burn for one more each second for three seconds unless water puts the fire out. Glimmer arrows deal eight and light the impact for 20 seconds. Up to eight impacts cast light at once, without changing creature spawning. Walk up to a stuck arrow within 90 seconds to recover it. A bow lasts 220 shots.
- **Off hand.** The slot above your armour holds a shield, a Pitch torch for light, a chart (Waychart, Wide chart or Far chart) or a stack of arrows to use first. Four planks and an iron bar make a shield. Hold right mouse with your main hand free to guard. A raised shield cuts frontal damage by 85%, stops arrows completely and limits walking speed to 45%. Each block costs four of its 320 durability.
- **Held charts (maps).** Three reeds craft three Reed paper; three Reed paper and a Wayglass make a **Waychart** (±48 blocks), ringed with six Reed paper for a **Wide chart** (±128 blocks) or **Far chart** (±320 blocks), and combined with one Reed paper to copy an explored chart. Held in either hand, a chart uses an Azimuthal Equidistant projection tangent to where it was first opened, fills in explored far-terrain colours with northwest slope shading, and overlays live marks for your directional arrow, other LAN players, known Hexfolk courts, dyed marker posts and your bed. Charts save with the world and sync live on LAN.
- **Combat.** Six sword materials with swing cooldowns, knockback and durability; bare-hand and tool damage also come from the item table. A swing made while falling onto a target does half as much again. After a hit, players and creatures cannot be hurt again for a moment. Creatures raise their arms or swell before they strike, so you can step back. A sling (leather and wool) throws sling stones (two stone make four); hold the right button longer to throw farther and harder. Stones fall in an arc, stop at walls and hit creatures, and other players only when the host allows player hits. Armour for the head, body, legs and feet comes in leather, iron and glimmer. Put it on with the right button or in the four slots right of the inventory. Each piece takes a share of every hit from a creature, burst, stone or player (up to 80% for a full glimmer set) and wears a little with each hit; falls and lava go straight through. Other players see what you wear. Holding the right button with a sword raises it: hits from in front do 60% less damage and push less. Health comes back slowly after a few seconds without fighting if at least seven food icons are full.
- **Water and lava.** Both flow. Full water adds animated waves, depth-based colour absorption, shoreline foam, shallow caustics, Fresnel sky reflection and matching underwater fog; lava has slow glowing crust movement. Overlapping water, glass and windows are depth-sorted back-to-front.
- **Sky, clouds, weather and shadows.** Cascaded, texel-snapped sun and moon shadows cover nearby terrain and creatures while far terrain uses slope shading. The sky has dawn and dusk gradients, a moon with lunar phases, turning stars, two drifting spherical cloud layers (visible from the ground, above the deck and as a shell from orbit), and biome-driven rain and snow that stop under roofs and stay synchronized in LAN play.
- **Light, tone mapping, particles and held items.** Every cell holds sky light and block light from 0 to 15. Sky light falls straight down open columns and spreads sideways, one level less per block; leaves and water dim it and glass does not. Lamps, lanterns, lava and pitch torches give clear warm pools of light at night while moonlight keeps the surface readable, and tone mapping prevents noon colours from washing out. A table-driven instanced particle system handles digging chips, block breaks, footsteps, splashes, combat hits, Shardbloom bursts, lava/torch embers, crop growth, eating crumbs, pickups, rain and snow. Your arm and held item appear in first person with swing, guard, eat and sling-draw animations (and remote players hold their selected item), alongside a targeted block outline, sprint FOV, view bob and edge damage flash.
- **Creatures.** Creatures spawn according to biome. Mossbacks, cows, sheep, pigs and chickens graze by day, Frosthares inhabit cold biomes, Dunestriders roam arid lands, and passive creatures run when hit. Gloomstalkers come out at night and in caves and attack. Mirehulks are slow and tough, walk in groups of two or three and hit hard after a long swing; in daylight they root where they stand and dry out. They drop peat. Shardblooms sit silent in the dark looking like mossy mounds; when you come close they rattle and swell for over a second, then burst and hurt everyone nearby. Hit one while it swells, or run, and the burst does not reach you. A burst breaks a few soft blocks the world made, never ones a player placed. Their shards make lamps. Cinderstilts stalk on long legs and keep their distance; their throat glows and swells, then they spit a slow ember in an arc. Step aside or hide behind a wall, or hit one while its throat swells. Their cinders make cinder shot, which a sling throws harder than stone. Hostile creatures do not appear during the first day of a new world, where the light at their feet is above 7 (near a lamp or torch, or under open sky by day) or within 24 blocks of a spawn point, and each player has their own limit on how many are around them. Distant creatures disappear unless kept through feeding, breeding, milking or shearing, or unless they are tame, named or on a lead. Dogs, cats and horses are described under Companions and mounts. A bed (three wool on three planks) on the surface becomes your spawn point when you use it, and dying anywhere, Cinderdeep included, brings you back to it; at night you lie down, and once every player is in bed the night passes.
- **Cinderdeep.** A second, smaller world inside the planet, under a rock vault lit by glowing seams. There is no day, night or weather there; the light is a steady warm glow, with drifting ash and a low rumble. It has four biomes: Ember Flats with lava pools and ember moss, Shard Grove with tall glowing crystal stalks, Ash Dunes with ash reeds, and Vent Ridges, whose scald vents hurt anyone who stands on them. Seam ore and heartstone (found only under the ridges) are mined there. Cinder rock and ash make cinder bricks, seam crystal makes seam lamps, and heartstone makes a pick and a sword stronger than corestone and a body mantle stronger than glimmer. Ash reeds sometimes give cinder pearls, and a wayglass is made from seam crystal, glass and a shard stalk. Four creatures live there. Ashwaders graze in herds on the dunes and flats. Slag rams on the ridges leave you alone until you hit one; then it and the rams near it chase you for a while and butt hard, and they sometimes drop heartstone. Shy shardshells in the Shard Grove keep away unless you hold a cinder pearl; they come to it, and right-clicking one with the pearl gives two glimmer. Cindermites hunt anyone they see. Somewhere in Cinderdeep stands the ember hearth on a brick floor, with three braziers twelve tiles from it; a wayglass held in Cinderdeep points to it. A cinder lights a brazier for twenty seconds. When all three burn at once the hearth is kindled for good, and from then on no hostile creature appears within 24 blocks of a lit well on the surface. One player can run between the braziers in time; with two or three it is easy. Each realm keeps its own land and creatures and saves in its own folder inside the world. Delving wells lead there (see below).
- **Heart gates and Hollowheart.** Cinderdeep holds three sealed heart gates: paved disks with three empty sockets round an open centre. Hold a heartkey and right-click a socket to set it; the key stays there. When all three sockets of one gate hold keys, the gate opens for good, its centre fills with gate light, and on LAN it opens for everyone. A heartkey is a heartstone, a seam crystal, a cinder pearl, a hearth ember, a glimmer and a delving bell, so it needs the kindled hearth (right-click the lit hearth with a cinder to get a hearth ember) and a raised court crown. A heartseeker (a wayglass and a hearth ember) points to the nearest gate while held in Cinderdeep. Step into the gate light to reach **Hollowheart**, a hollow at the heart of the core whose ground curves up all round you towards the Heartlight in the middle. It has three biomes: Glow Lawns of lumen moss and lantern bulbs, Chime Spires with tall chimestone needles, and Glass Flats of veilglass, where skyquill ore shows through. Skyquill is found nowhere else. Veilbacks are pale six-legged grazers with a lilac sail; they drop veil silk. Hushhounds are eyeless hunters whose plates spread and ring before they lunge; they drop chimestone and sometimes a skyquill. Chalkstone makes chalk bricks and a skyquill with chimestone makes two quill lamps. Worlds made before generator 10 get the gates too: they stand a third of the way across three faces away from the ember hearth, and blocks a player changed there stay as they were.
- **The Heartkeeper.** In the middle of Hollowheart a walled brick keep holds the heart altar and three tether stones. The keeper, a floating gem with one eye inside folding plates, wakes when someone steps onto the keep's floor. Each attack has its own warning. Before a volley its core glows and whines: hit the bright core with a sling stone to break it off and stun the keeper, shoot arrows into the open core, or hold up a shield to send a shard back into it. Before a slam it rises over a mark on the floor; step off the mark, and after the slam it is stuck low and open to blows. From the second stage it sinks low and pulses three times before a ring runs out along the floor; jump over it. Its plates turn blows aside unless the core is open. Swords hurt most but reach it only when it is low. Right-click a glowing tether stone to drag it down and stun it; the stone recharges after a while. It sheds two plates at each third of its health and attacks faster. It has half as much health again for each player after the first. If nobody stays on the floor for ten seconds it heals and rests. Dying sends you to your bed as usual.
- **Rewards.** Every win gives a large lump of experience, skyquill and veil silk. The first win also gives the keeper's crown (a trophy block), a sailwing, and a homeward light on the keep's floor that leads back to the surface like a well. Each player on the keep at their first win sees a short ending once; any key skips it. Set a heartkey in the altar to wake the keeper again. The **sailwing** is worn in the body slot. Hold Space while falling to glide: the fall slows to a gentle sink and you move forward, faster and steeper when you look down. Each second of gliding wears one point; a worn-out sailwing stops gliding but stays, and two veil silk and a skyquill mend it.
- **Music, ambience and sound**, all synthesized in code (no audio files) and textures drawn in the shader (no image files). Eight original music pieces play: calm ones for the main menu, surface day, surface night, underground, Cinderdeep, Hexfolk courts and Hollowheart, and a driving one during the Heartkeeper fight. The ending's music fades in over the ending, with long quiet stretches between pieces and smooth non-overlapping fades when you move between moods. Place-aware ambience layers wind on high ground and the polar cap, shore waves, daytime wooded birds, night insects, cave drips and rumble, Cinderdeep hiss and crackle, and rain/snow through a smooth peak limiter, with separate saved Master, Music, Ambience and Effects sliders in **V** and on the start screen.
- **Saving.** Each world is a folder under `worlds/` in the folder you start the game from. It holds the world's name, size, seed and generator version, one file for each group of 16 regions you changed, the players (position, view direction, selected hotbar slot, health, food, air, inventory, armour, off hand and spawn point) and the creatures, ground items, projectiles and arrow impacts, including those in land that is not loaded. A save writes only the region files that changed. An old `planet_save.bin` (formats 1–7) loads as a Standard world called First planet; its first save makes it a folder and renames the old file to `planet_save.bin.converted`. Saves from much older generators keep your inventory and state, drop outdated terrain edits, and move you to a safe spawn.

## Playing on a LAN

Both computers must be on the same local network and run the same version of the game.

1. One player picks **Host LAN**. Open **H** for the address and player list.
2. The other picks **Join LAN** and chooses the game from the list. If the list stays empty, type the host's address.

Or from the command line:

```sh
cargo run --release -- --host --name Alice
cargo run --release -- --join 192.168.1.20 --name Bob
```

- Creative solo players and hosts can use `/time day|night`, `/weather clear|rain|snow`, `/seed` and `/tp NAME` (same realm). Chat accepts 100 printable ASCII characters per line, one line per half second.
- The host runs the world: block edits, water and lava, weather, creatures, item drops, pickups and the time of day. Each player reports movement and held item. The host checks inventories, farming actions and eating, and tracks food and air. The network protocol is version 29. Light is not sent: each computer works it out from the blocks.
- The guest generates the host's world itself from its size and seed, then asks the host about each region it holds. The host sends the changes in that region, or the whole region if the guest generated it differently, and from then on only changes in regions the guest holds. The host keeps the land around every player loaded.
- The host saves every player by name, so rejoining with the same name restores your position and items.
- Up to 8 players. Players cannot hurt each other unless the host starts with `--pvp`.
- The game uses TCP port 47800 for play and UDP port 47801 for finding games. On macOS, allow the prompt that asks whether hexorb may accept incoming connections. On Linux, open those ports if a firewall is on (see [UBUNTU.md](UBUNTU.md)).
- This is for a trusted home network. There are no accounts and no encryption, and it does not work over the internet.

## Testing

```sh
cargo test                        # 483 tests
cargo run -- --smoke-test         # scripted single-player run, no window, saves screenshots, exits
cargo run -- --smoke-test-net     # a host and a guest on this machine over loopback; the guest ends in Cinderdeep; no window
cargo run -- --smoke-realm        # light a well, go down to Cinderdeep, visit each biome, walk, kindle the hearth, come back up, then save there, reload and die; then open a heart gate, visit Hollowheart's biomes and creatures, beat the Heartkeeper, watch the ending, glide, go home, save and reload (core_*.png); no window
cargo run -- --smoke-test --size Small  # small planet checks
cargo run -- --smoke-test --size Huge   # short run on another size: distance gallery, fast flight, climb to orbit
cargo run -- --icon-sheet         # writes icon_sheet.png (every inventory icon at 6x, numbered), icon_sheet.txt (number and name) and icon_sheet/NNN.png; no window
cargo run -- --render-audio DIR   # renders one WAV per music piece and per ambience layer into DIR without playing audio
```

The Standard run includes clicking through the palette at 800×600, placing stone without spending it and summoning a Mossback. It saves `creative_*.png`. Both smoke runs check UI text bounds at 1280×720 and 800×600. The single-player smoke run saves front, side and three-quarter figure views, slope views and a crowd of 40 creatures with 100 loose stacks. After those it fights on a meadow with a sling and iron armour, times 40 creatures with 20 projectiles, checks that flying projectiles save and load, saves wind-up views of the three night creatures, the player in each armour tier, each projectile in flight, midnight visibility views of each hostile creature at 6 blocks, noon views and frame times for all eight biomes, an orbit climate-band shot, and a lit cave interior with exposed ore. The final gallery times a 20 by 20 field with 40 animals and shows all crop stages, a pen, underwater air and a swim toward shore. Then come light views: a cave hall lit by one lamp, a sealed room without and with a lamp, a house by day with a window and a wall torch, a forest floor at noon and a lantern post at dusk and at midnight. After that the rendering gallery checks noon (default and fast presets with 60-frame ground timings), dawn, dusk, midnight, a night lamp pool, shore and underwater water, overlapping glass and windows over water, clouds from ground/above/orbit, rain (with roof shelter) and snow, every particle effect, first-person held-item poses (including an explored held Wide chart in `render_held_map.png`), and the settings overlay at 1280×720 and 800×600. Last, it flips two signal circuits at dusk, saves `smoke_signal_before.png` and `smoke_signal_after.png`, and shoots each generated structure (`smoke_place_*.png`) plus a court from afar with its banner spire and wayglass mark (`smoke_place_court_far.png`), riders on saddled horses (`smoke_ride.png`) and a player with a collared dog and a named cat (`smoke_companions.png`). The gallery also shows the drawn bow, off-hand slot, signal inputs, beacons and seated riders. The Huge run shoots the near-to-far handover at noon, dusk and midnight. The loopback run also checks host-timed eating, pickup by a guest, and that the host sees a guest's armour and takes the stone from a guest's sling throw.

Setting `HEXORB_MUTE=1` starts the game muted.

## Status

- Developed and played on macOS (Apple Silicon).
- Builds and passes its tests on x86-64 Linux, but has not yet been played in a window on a Linux desktop.
- LAN play has been tested with two copies on one machine, not yet between two computers.
- The host still trusts each guest's position.

## How it was made

The code was written by AI coding agents (Claude, Gemini and GPT models) directed by the repository owner, starting from three independent prototypes.

## Stack

Rust 2024 with [wgpu](https://wgpu.rs) 31, winit 0.30, glam, cpal 0.18, bytemuck, pollster and png. Noise, terrain, meshing, physics, networking and saving are written in this repository with no game engine.

Blocks, creatures, items and recipes are rows in the tables in `src/defs/`; the comment at the top of `src/defs/mod.rs` says how to add one.
