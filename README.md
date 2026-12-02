# AI SLOP - CLANKER CODE

# BTF

A very old game I started but never finished, now restarting as a 3D Rust
proof of concept (Bevy 0.18). Inspiration images live in `inspiration/`.

You are one small person aboard a light freighter. Walk the decks, sit at the
helm, fly with Newtonian physics, then get up and wander while the ship keeps
coasting through space. Tone: dark, industrial hard sci-fi, with something
ancient out there that should not exist.

The original 2D C++ prototype lives in `legacy/`.

## Screenshots

| | |
|---|---|
| ![The green sphere's beam cutting across a freighter](docs/screenshots/green_sphere.jpg) | ![Approaching Cinder, the volcanic world, its atmosphere glowing at the limb](docs/screenshots/volcanic_world.jpg) |
| *The green sphere opens fire* | *Cinder from orbit* |
| ![The ring station, with the gas giant and asteroid field behind](docs/screenshots/station.jpg) | ![Flight suit, strike pilot, light armour, marine](docs/screenshots/outfits.jpg) |
| *The orbital station* | *Outfits (O): flight suit, strike pilot, light armour, marine* |

## Run

```sh
cargo run --release      # first build takes a few minutes
```

Click the window to capture the mouse, `Esc` to release it.

## Controls

On foot

| Key | Action |
| --- | --- |
| WASD / mouse | walk / look |
| Shift | run |
| Space / Ctrl / R | jump / crouch (hold) / combat roll |
| V | toggle third person (RMB drag orbits the camera) |
| F | take a helm seat, use a ladder, pick something up, or trade at a bazaar counter |
| 1–5 | hands / pistol / scanner / carbine / relic (once found) |
| LMB | fire, or hold to scan what's under the crosshair |
| Q | use a medkit |
| L | helmet lamp |
| B | body type (male / female / androgynous) |
| K | roll a whole new look: build, skin, hair, and species (human, Tessari, Vorr or this game's unknown species) |
| J | helmet on / off (it's always on in vacuum) |
| I | the outfitter: mix and match outfit, helmet, armour, boots and colours (arrow keys) |
| O | next outfit: spacer, flight suit, strike pilot, void pilot, EVA engineer, salvager, light / heavy armour, marine, hazmat, SWAT, scout, deckhand |
| H | toggle help |

At the helm (freighter, fighter, or the station's ops room)

| Key | Action |
| --- | --- |
| Mouse | move the aim cursor; the ship turns toward it, faster the further out it is. It stays put until you move it back (C recentres). |
| W / S | main drive / retro thrusters |
| A / D, Space / Ctrl | lateral / vertical thrusters |
| Q / E | roll |
| LMB | freighter: chin cannons; fighter: articulated autocannons (lock onto whatever is under the crosshair); station: gun batteries, where you look |
| B | freighter: drop a bomb from the keel bay; station: fire the spinal mass driver (4 s recharge) |
| X (hold) | auto-brake, using only the thrusters the ship has |
| Tab | inertial dampers (off = pure Newtonian) |
| G | dock / land (slowly, inside a port's zone) / release |
| V | chase camera |
| F | leave the helm (the ship keeps coasting, attitude held) |

Anywhere: **M** cycles minimap range, **F11** toggles fullscreen, **F10** toggles frame pacing, **Esc** releases the mouse.

Frame pacing (F10, off by default): when the game can't hold 60 fps it holds
an even 30 instead (the HUD says PACED), which some find steadier on a 60 Hz
screen. It lifts by itself once the machine can do 60.

## Physics

Translation is Newtonian: no drag, no speed limit. Velocity only changes when
a thruster fires. Each hull has its own thruster layout (`Thrusters` in
`src/ship.rs`); set `retro: 0.0` and the ship has to flip around and burn its
main drive to slow down, and the dampers and auto-brake can't help either.
Rotation is gyro-stabilised: turns ramp up and down, and the spin stops when
you let go.

## Things to find

The minimap (top right) shows everything; your global X/Y/Z and sector are
under it.

- **The fighter** rides on your freighter's spine. Climb the ladder in the
  corridor, take the seat, G to release. It docks back on the freighter, and
  can land or dock anywhere the freighter can.
- **The station**: fly into the lit hangar mouth slowly and press G, then
  walk out of the starboard airlock in the crew hold. There's a concourse, ops
  (whose helm moves the whole station, very slowly), crew quarters, a mess
  hall, a medlab, hydroponics, labs, engineering and a cargo hold.
- **Gate Alpha / Gate Beta**: fly through one, come out of the other ~45 km away.
- **The jungle moon**: land anywhere (G, low and slow). At the main site the
  crashed lander *Meridian* (board her, loot the armoury, fly her out) is
  under siege by razorbacks, and giant serpents hunt anyone on foot.
- **The derelict**: dock at the survey collar and go inside. Bring a light.
- **The bazaar**: through the door on the west side of the station concourse.
  Tessari, Vorr, Ixil, humans and the odd floating Bloom. You start with 750
  credits. Buy a carbine, medkits, a vest, implants, a better lamp or boot jets,
  and sell glyph-stones (or the relic, if you can bear to).
- **Wildlife**: besides razorbacks and serpents, the moon has grazer herds,
  skitterers and gliders. Predators hunt them, and each other.
- **The Halved Ship** and **the Green Sphere**: a liner cut in two, ~7 km from
  the start. The sphere burns any ship that comes within 3.5 km, yours
  included, and patrol cutters engage it. It can be destroyed (6000 hp), and
  it comes back eventually.
- **Docking collars**: every ship's airlock runs out through its hull in a short
  pressure tube ending in a docking ring with an outer door. Ships dock ring to
  ring, and both ships' doors open only while they're mated.
- **Boarding**: every ship can be boarded. Come alongside the starboard side
  (it holds position for you) and dock (G). Crews have jobs: pilot,
  navigator, engineer, gunner, cook, passengers. Sit in a bridge's captain's
  chair (F) and the ship is yours to fly. The green sphere can be boarded too.
- **Wrecks**: ships cut in half drift as two walkable halves; the half that
  kept the airlock can be docked with. Your helmet goes on: there's no air.
- **Consequences**: hurt anyone on the station and security hunts you down.
  Shoot ships and the patrols turn on you (stray rounds while everyone is
  fighting the sphere are forgiven). Both cool off if you stop.
- **Dying**: the camera pulls away from your body, with what killed you.
  The green sphere's beam cuts ships clean in two, yours included.
- **The green sphere**: kill it, board it, and sit at the helm in its central
  chamber: it's yours to fly, and its beam fires where it faces (hold LMB; a
  long burst cuts a ship in two). `BTF_BOARD=sphere BTF_COMMANDEER=1` tests it.
- **Caverns**: some cave mouths on the planets lead down (F) into caverns:
  chambers, tunnels, glowing growths, an underground lake. Bring a light.
- **Other worlds**: Rime (ice), Cinder (volcanic), Ochre (ringed desert), plus
  hauler, patrol and courier traffic on the lanes. Each world has a set piece
  in daylight, marked on the minimap:
  - **The Glass City** (Rime): crystal domes and spires half under the ice,
    something enormous asleep under the great dome, and an abandoned
    expedition camp.
  - **The Iron Colossus** (Cinder): a three-legged war machine frozen
    mid-stride over a lava lake, and the ore hauler it brought down.
  - **The Sky Harbour** (Ochre): ruined towers with landing discs, a ring
    gate in the sand, and a saucer nose-down in a dune.
- **Walking the worlds**: the ground is laid in cells (one per 170 m of
  surface) as you come down or walk on, so it's continuous everywhere.

## Layout

- `src/ship.rs`: deck builder, the freighter, thrusters and flight physics
- `src/player.rs`: walking (and crossing between decks), helm input, cameras, the character
- `src/station.rs`: station, hangar, walkable deck, docking
- `src/gate.rs`: jump gates
- `src/world.rs`: sun, gas giant, asteroid field and its dust
- `src/fighter.rs`: the fighter and its laser arms
- `src/moon.rs`, `src/colony.rs`, `src/trex.rs`, `src/snake.rs`: the jungle moon, the lander, razorbacks and serpents
- `src/derelict.rs`: the derelict and its dead
- `src/humanoid.rs`: the lofted, jointed human body
- `src/gear.rs`: laser pistol, scanner, flashlight
- `src/combat.rs`, `src/docking.rs`, `src/map.rs`: health/damage, docking, minimap
- `src/textures.rs`: all textures are procedural (no art assets yet)
- `src/hud.rs`: HUD
- `src/debug.rs`: `BTF_SHOTS=<dir> cargo run` takes a scripted screenshot tour and exits

## Aliens

Every alien is the same rigged human body, modded when the game starts
(`src/alien.rs`): bone proportions, skin colour and pattern painted through a
skin mask, recoloured clothes, and features bolted onto the head (crests,
horns, tusks, compound eyes, mandibles, antennae, frills, glowing eyes). The
Tessari, Vorr and Ixil are fixed recipes. Each new game also rolls two new
species with generated names. Set `BTF_SEED=<n>` to replay a universe.

## Every game is different

Your look (body type, hair, skin, build, coverall colour) and your ships
(names, paint, engine tuning) are rolled fresh each run, along with this
universe's alien species. `BTF_SEED=<n>` replays a particular roll.

## Testing

You start with 100,000 credits, every weapon, 20 medkits and every
upgrade (vest, trauma implant, bright lamp, boot jets), to try everything.

## Debugging

- `BTF_SHOTS=<dir> [BTF_ONLY=<name>] cargo run`: scripted screenshot tour.
- `BTF_LIVE=<dir> [BTF_LIVE_FP=1] cargo run`: screenshots of plain play from launch.
- `BTF_LAND=<1|2|3>`: start on foot on Rime, Cinder or Ochre. `BTF_BOARD=<n>`: start aboard traffic ship n (`BTF_BOARD=sphere`: aboard the green sphere).
- `BTF_OUTFIT=<0-12>`: start in a given outfit.
- `BTF_HOVER=<1-3>` parks your freighter 600 m over a world (watch the ground populate); `BTF_SHIPVIEW=<n>` / `BTF_GLOBEVIEW=1` frame a traffic ship / the green sphere.
- `BTF_LOOK=<0-3>`: start as human / Tessari / Vorr / unknown species. `BTF_BIOME=<0-3>` forces a biome; `BTF_CAVE=1` drops you into the first cavern. `BTF_RAM=1` flings your freighter at a traffic ship (collision test).
- `BTF_DUMP_FPS=1` / `BTF_DUMP_FRAMES=1` / `BTF_DUMP_JITTER=1` / `BTF_DUMP_COUNTS=1` / `BTF_DUMP_MESHOWNERS=1` / `BTF_DUMP_DIRTY=1`: frame rate, frame-time spread, on-screen ship wobble, entity/mesh/light counts, which objects own the visible meshes, and which moved this frame. `BTF_NOSHADOW=1` / `BTF_CASCADES=<n>`: sun shadows off / cascade count. `BTF_PACE=1|30`: pacing on at launch / always capped. `BTF_NOVSYNC=1`: no vsync. `BTF_NO_MIPS=1`: textures without mipmaps.
- `BTF_HOVER_DROP=1`: with `BTF_HOVER`, the ship is let go to fall onto the ground (terrain collision test).
- `BTF_SHIPVIEW_MOVE=1`: the `BTF_SHIPVIEW` ship keeps flying. `BTF_AT=x,z,yaw`: where you start aboard (with `BTF_BOARD`). `BTF_STOW_TEST=1`: everyone counts as far for 6 s (tests far-character culling).
- `BTF_AT_SITE=<m>` (with `BTF_HOVER` / `BTF_LAND`): start that far from the world's set piece. `BTF_SITEVIEW=world,dist,height,angle`: the camera frames a set piece. `BTF_HOVER_ALT=<m>`, `BTF_HOVER_LAND=1`, `BTF_HOVER_DIR=x,y,z`, `BTF_ORBIT=yaw,pitch`, `BTF_CHASE=<scale>`: hover-test placement, landing and chase camera.
- `BTF_DUMP_MODELANIMS=1` / `BTF_DUMP_FEET=1` / `BTF_DUMP_STAND=1` / `BTF_DUMP_CROSS=1` / `BTF_DUMP_AIRLOCK=1` / `BTF_DUMP_DECK=1`: creature animation, creature ground contact, camera steadiness on foot, ground-cell handovers, airlocks after landing, your ship's floor plan.
- `BTF_DOCKTEST=<n>`: clamps your freighter to traffic ship n's docking collar and reports the airlocks and doors; `BTF_DOCKCAM=x,y,z` looks at the junction from there (freighter-local).
- `BTF_WANTED=1`: security and patrols stay hostile. `BTF_SLICE=<s>`: cut your ship in two at that time.

## Credits

- People: [Universal Base Characters](https://quaternius.com/packs/universalbasecharacters.html)
  by Quaternius (CC0), in `assets/quaternius/`, animated with his Universal
  Animation Library 1 and 2 (CC0, `assets/quaternius/anim/`). Outfits are painted onto the
  bodies by `tools/bake_outfits.py`.
- Ships, weapons and props from `open_models/`: see `assets/models/CREDITS.md`
  (GPL, CC BY and CC0 mixed). `tools/obj_to_glb.py` converts OBJ models.
- Props, plants, rocks and ground textures: [Poly Haven](https://polyhaven.com) (CC0),
  in `assets/polyhaven/`.
