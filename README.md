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
./install_deps.sh        # Ubuntu/Debian: build tools, libraries, Vulkan drivers, Rust
cargo run --release      # first build takes a few minutes
```

On Intel graphics (Arc or built-in) and other integrated GPUs the game starts
with lighter settings the first time (FXAA, medium shadows, 75% render scale;
ESC > settings to change them). `BTF_LOWSPEC=1` asks for them on any GPU, and
`BTF_BACKEND=vulkan|gl|dx12` picks the graphics API if a driver misbehaves.
`BTF_GPU=nvidia` (or any part of a GPU's name: `arc`, `radeon`) picks that GPU,
for laptops with two. The GPU in use is printed at startup.

If the game crashes, the details go to `~/.config/btf/crash.log`, and the next
start runs in safe mode (basic GPU features, no MSAA, no shadows); `BTF_SAFE=1`
asks for safe mode any time. Textures are kept to 2048 px (1024 on built-in
and Intel GPUs, 512 in safe mode); `BTF_TEX_MAX=<px>` changes that. If the
game fills the card's video memory the driver can stall the whole desktop:
lower it. `BTF_PRESENT=fifo|relaxed|mailbox|immediate`
forces a present mode (vsync uses mailbox). `btf --help` lists the command-line
options (`--windowed`, `--safe`, `--gpu`, `--backend`, `--nofleet`...).
The GPU in use is printed in the log at startup.

### Multiplayer

One player hosts, the others join by address (UDP, port 47800): from the
network panel (on launch, or MULTIPLAYER in the ESC menu), or with
`btf --host [port]` and `btf --join <address[:port]>`. A joining game
builds the host's universe and starts beside the host. A joining game waits
for the host to come up (printing that it's waiting every 5 s; Ctrl+C to
stop, `BTF_JOIN_WAIT=<s>` to give up after that long) and never falls back
to a game of its own. Everyone sees the
others as they chose to look (body, species, outfit, colours, helmet on or
off), walking the decks or at a helm; a ship someone flies moves for
everyone, with anyone aboard riding along, and docks and undocks for
everyone at the same collar (its clamps and passage with it); their shots
and beams come from that ship, and each shot stops where it hit in the
shooter's game. A helm someone else is flying from shows HELM TAKEN. What
each player does shows for the others: how they move, crouch and look, the
item in their hand and its lamp, their shots (heard as well as seen) and
scanner sweeps, standing true to the ground out on a world. Every shot,
shell, bomb and burst shows in every game, leaving the gun with its muzzle
flash and striking just what it struck in the shooter's game, with the same
sparks, scorch, flare, blood and sound (only the shooter's game deals damage),
and anyone aboard a ship hears its guns. A ship's turrets, beams and drones point the same way in
every game, and its bolts glow the same colour. The host runs the crew,
station folk, station security, traffic and wildlife, and the other games
follow it: where they go, whom they aim at, their shots, and what dies on the
host dies everywhere. Damage is dealt by
the game that owns the target, and ship hits land in every game. When you're
hit the view shakes and the hull rings. Docked at a collar, either ship's
helm can fire and steer, and the two move as one. All players need the same
version: a game ignores another version's traffic.

Click the window to capture the mouse, `Esc` to release it. `Esc` always
puts away whatever's on top first (the outfitter, a shop, the explorer's
blueprint); with nothing else up it opens the settings menu, and while that's
open the game takes no keys. The mouse is freed for the menu, the explorer's
overview and its blueprint, and captured again when the last of them goes.

### Ship explorer (debug)

```sh
cargo run --release --features explorer -- --explore
```

A debug mode, left out of normal builds. Every fleet ship and station is
lined up in one review, a row per race and a column per class (fighter,
bomber, runabout, small craft, cargo, warship, capital, station), bows level.

- `F1`: overview (camera over the lineup) / walk (you, aboard).
- `F2`: blueprint of the selected ship, or the one you're on: every deck, rooms named, you marked. Click a deck to walk there (the mouse is freed for it, walking too). `Esc` puts it away.
- `F1` and `F2` put the outfitter (`I`) away, and `I` the blueprint; `Esc` opens the settings menu from the overview too.
- Overview: arrows or `[` `]` pick a ship, `PgUp`/`PgDn` a race, `Home` the whole lineup, drag to orbit, wheel to zoom, `Enter` to board.
- Walking: `F3`/`F4` board the previous / next ship; `F5` takes you to its helm seat (then `F` to sit and fly). Boarding always puts you on the bridge, just behind the helm, facing forward (or in the collar, for anything without a helm).
- The range: set a ship's turrets loose (`T` at the helm) and six target drones (orange, a glowing ring round each) start circling it at all heights, near and far; each one shot down comes back a few seconds later somewhere else, and they go when you call the turrets back.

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
| | (the pistol is held in both hands, aimed or carried low; right mouse raises it) |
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
| Mouse wheel | in the chase camera: pull it in or out (0.35x to 8x), to see more of a big ship (not in the seat's own view) |
| T | fleet craft: turrets on their own (they pick their own targets, and keep at it if you leave the seat) / back on your sight. A secondary launcher that turns (the LONG VOYAGE's missile turret, say) is set loose with them and fires its salvos on its own, at the nearest thing in its reach (shorter for slow mines and spheres); one fixed in the hull still waits for B |
| F | leave the helm (the ship keeps coasting, attitude held) |

Anywhere: **F6–F9** go straight to a world (the jungle moon, Rime, Cinder, Ochre): at the helm of a ship in flight, the ship goes, hovering 600 m over the landing ground (G lands); otherwise you're set down on foot there. **M** cycles minimap range, **F11** toggles fullscreen, **F10** toggles frame pacing, **Esc** opens the settings menu (and frees the mouse; Esc again resumes).

Settings (Esc): display mode (windowed / borderless / exclusive fullscreen), resolution, render scale, upscale sharpening, vsync, frame rate limit, frame pacing, anti-aliasing (off / FXAA / SMAA / MSAA 2x / 4x), shadows (off / low / medium / high / ultra), bloom, field of view, brightness and HUD scale. The defaults are the game's normal look. They apply at once and are saved to `~/.config/btf/settings.txt` (`%APPDATA%\btf` on Windows).

Resolution is the window's size in a window and the screen mode in exclusive fullscreen; in borderless fullscreen it's the size the game draws at, scaled up to fill the screen. Render scale (50% to 100%, named like FSR's presets: 85% ultra quality, 75% quality, 67% balanced, 59% performance) draws the 3D picture smaller still and scales it up, filtered and then sharpened with AMD's contrast-adaptive sharpening (CAS; off / low / medium / high); the HUD is always drawn at full resolution on top. For a slow machine: render scale 67% or 75%, shadows LOW or OFF, FXAA, and a 60 fps limit. (`BTF_SCALE=<percent>` sets the render scale for a test run.)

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
under it. On foot aboard a ship or station it shows the deck you're on
instead, forward up, you in the middle: walls, furniture, stairs (green),
lifts and ladders (cyan), airlocks (red), helm seats (yellow) and other
players. Fleet ships and stations have signs by their doors: a picture of
the helm, stairs, a lift, the airlock, bunks, the mess, the medbay and so on.

- **The fleet anchorage** surrounds the station: Concord (human) ships and
  an outpost off its port side, Tessari ships and their waystation above and
  behind them, Vorr ships and a fortress off the starboard side, the Ixil
  and their hive node above those, the Oruun and their waystation beneath
  the station, three Ancient derelicts and an outpost adrift high
  overhead, and the Silent (the green sphere's makers) far below and astern,
  keeping to themselves. Every one is walkable: its decks are laid out inside
  the hull you see from outside (windows where you see lit windows, a turret
  outside every gun room, hangar pods reached through their struts). Dock at
  any collar. Stairs climb between decks; lifts take F. Every ship but the
  stations can be flown: small craft from their cockpit seat, everything
  bigger from the helm chair on its bridge (F to sit, F again to leave). Big
  ships are slow to answer and can't dock (they're bigger than anything
  they'd dock with), but they go through the gates. The Ancients' SPLINTER,
  PAIRED and SHARD still answer to someone in the seat.

  Windows are cut through the hull: each one is a lined well from the room's
  wall out to the skin, flaring as it goes (the glass on the hull is bigger
  than the window inside, so even a cockpit deep in a long nose sees wide),
  but never so far that the glass wraps round onto the flanks: there's
  always a frame of hull round it. The skin is cut away exactly along the
  well and glazed flush where it was, with no gap. Anything stuck on the
  skin over the glass is cut away with it; anything standing out from the
  hull further off (an Ancient lens's stone frame, say) stays whole, and
  you see it from the window. The Vorr and the Silent put no glass in their
  bows at all, and nor does any bridge whose nose is more than 20 m out in
  front of it (THE CANTOR, THE OSSUARY, THE LISTENING POST, the CHOIR OF
  RETURNING, the HIVE SHIP, one deck of the DAWN LANCE): a window there would
  look down a long tunnel, if at all. Their cockpits and bridges show the
  bow camera's view on a wall-wide screen, on whenever you're aboard. The
  camera takes one wide picture and each screen shows the slice that fits
  its shape, so nothing is stretched: a wide screen sees wider. THE CLOSED
  EYE has one on every deck's forward hall.

  The helm is always the middle seat, in a cockpit or at a bridge's row of
  stations, and the consoles in front of it are low, their screens laid
  back, with the windows (or screen) coming down to just over them: from
  the seat you mostly see out.

  Outside, ships wear their trade: windows glazed flush in the skin (some
  lit, some dark),
  plated hulls with panel lines, and greebles by race (pipe runs, tanks,
  hatches and fins on Concord and Oruun hulls, armour slabs and exhaust
  stacks on Vorr, sensor blisters on Tessari, scutes on Ixil, carved relief
  on Ancient stone). Lights are fittings, not glowing squares: red and green
  nav lights, a white stern light, blinking beacons, and floodlights over the
  collars and flanks (the marker lights). Anything with a helm also carries
  work lights for exploring, pointing every way you might need to look: a
  bow searchlight, landing lights, floods off the belly, spine, flanks and
  stern, up-and-ahead off the brow, down-and-astern off the tail, and two
  rings of quarter floods at the diagonals (none sits on a door or a
  window); the narrow ones throw a faint beam. At the helm, L
  switches the work lights and N the marker lights. Warships, fighters and
  bombers run dark (marker lights off until you switch them on, shuttered
  windows, dimmed glow); the Ancients and the Silent show no running lights
  at all. Docking collars telescope: each one stays drawn
  into the hull until a ship is clamped on, then runs out to meet it (and
  stays out while you're standing in it); ships just passing don't stir it. When two ships dock,
  both collars run out and meet halfway between them, the bigger ship's
  doing most of the reaching. Crew at desks, helms and
  couches sit in their chairs.

  **Stations' ops band.** A station's helm (bridge or ops room) has a band
  of screens across its forward wall, fed by six cameras well out from its
  hull: the view up; a full ring level with the station (half of astern,
  port, forward in the middle, starboard, the other half of astern) as one
  unbroken strip; and the view down. In a narrow room the ring takes the
  forward wall and the views up and down go on the side walls by it; over
  bow glass it's a slim strip along the top of the window.

  Each race builds its own way:
  - **Concord**: grey plated working hardware, blue stripes, drive bells.
  - **Tessari**: pearl and gold, swept and rounded, halo rings.
  - **Vorr**: blackened iron slabs, furnaces, turrets everywhere.
  - **Ixil**: lacquered insect carapace. Overlapping plates with green light
    in the seams, wing-cases over the shoulders, closed blunt jaws at the
    bow, compound eyes, a low armoured ridge down the spine and leg-plates
    folded flush into the belly of the big ones: nothing sharp stands off
    an Ixil hull.
  - **Oruun** (the Wheelborn): built like the big orbital. Long drum-banded
    spines and a spinning spoked gyre wheel on every ship, amber rim lights,
    solar wings, radiator fins, red and white beacons. The wheels are their
    drive and their field (machinery; people live in the spines), and they
    always sit well aft of the collars, so nothing docked can touch them.
  - **Ancients**: carved black stone, built like temples. Pointed arches over
    their backs, stepped terraces, one great lens that slowly brightens and
    dims, glyphs cut along the hull, a gate of pylons and lintel at the
    stern. No air. Their seats are cut from the same stone, sized for
    someone about your height. Their small craft (the SHARD, SPLINTER and PAIRED)
    each look out through one great round glass port set flush in the stone
    of the prow, a single pane behind it, nothing across the view.
  - **The Silent**: globes, or globes strung on a neck. Near-black green,
    glossy, banded with dark armour seamed with green light, and on every
    one an eye: a flat bow face ringed like an iris round a lens. Nothing
    sticks out. No glass and no running lights; their crews watch you and
    say nothing. Nobody has seen one of them: what crews their ships is a
    dark glossy orb the size of a head, banded like the ships, a seam of
    green light round it and one green eye, hanging in the air at the
    posts where people would stand. Them, or their machines.

  Nothing big carries wings or tail fins (none of them will ever fly in
  air); only fighters, shuttles and runabouts, which can land, do.

  | Race | Small craft | Cargo | Warship | Big ship | Station |
  |---|---|---|---|---|---|
  | Concord | WREN shuttle | PATIENT MULE freighter | CNS RESOLUTE battlecruiser | LONG VOYAGE colony ship | WAYPOINT |
  | Tessari | SWIFT HERON courier | GENEROUS TIDE barque | DAWN LANCE cruiser | CHOIR OF RETURNING pilgrim ship | THE STILL SPIRE |
  | Vorr | GORE TUSK assault boat | DEEP CHEWER ore barge | IRON VERDICT warship | THE WARREN troop carrier | BASTION OF GRAK |
  | Ixil | DART skiff | BROOD BARGE | REAVER | HIVE SHIP | THE MOTHER NODE |
  | Oruun | TOLLBOAT ferry | LONG ACCOUNT hauler | STEADY HAND line ship | SLOW HOMECOMING homeship | THE HUB AT RESTING |
  | Ancients | THE SHARD | | THE CANTOR | THE OSSUARY ark | THE LISTENING POST |
  | Silent | BEAD ferry | ROSARY hauler | IRIS warship | UNBLINKING great ship | THE CLOSED EYE |

  One- and two-seaters, parked beside each race's small craft:

  | Race | Fighter (1 seat) | Bomber (2 seats) | Runabout (2 seats) |
  |---|---|---|---|
  | Concord | KESTREL | SHRIKE | TENDER LARK |
  | Tessari | GLINT | VESPER | LANTERN |
  | Vorr | SPITE | SKULLBREAKER | GRUBWAGON |
  | Ixil | STINGER | SPORECASTER | LURE |
  | Oruun | SPOKE | CAPSTAN | BOBBIN |
  | Ancients (derelict) | THE SPLINTER | THE PAIRED | |
  | Silent | MOTE | GLANCE | PEARL |

  Every ship is armed, each race in its own way (`src/fleet/arms.rs`): fly
  one of their craft and left mouse fires its primary, B its secondary,
  T lets its turrets pick their own targets.

  | Race | Primary | Secondary | Defence |
  |---|---|---|---|
  | Concord | mass driver (fast kinetic rounds) | Hammer missiles (pairs) | ablative plating: hits do 35% less |
  | Tessari | light lance (near-instant beams) | sunburst (a slow, huge blast) | veil shield: soaks hits, returns if left alone |
  | Vorr | slug thrower (slow, heavy, explosive) | scrap flak (a cone of shells) | slab armour: hits do half |
  | Ixil | bile bolts (green plasma) | spore cluster (a spread of slow bolts) | living hull: heals itself between hits |
  | Oruun | arc caster (forked lightning) | tether mines (three slow, huge blasts) | gyre field: turns aside the first 6 of every hit |
  | Ancients | the keening (a long, near-instant needle) | the hush (one slow, enormous blast) | stone: hits do 40% less |
  | Silent | stare (a held beam of green) | cut (a burst of long, heavy beams) | shell: hits under 10 do nothing |

  Every shot is drawn as a glowing tracer, never thinner than a couple of
  pixels and stretched along its flight, so even the fastest beams read as
  lines from the guns to the reticle, through glass or on a bow screen.
  Every gun fires at what's in the middle of your view, 1.5 km out: that's
  where the reticle is, in the chase view too. Flying on a screen, it's
  whatever the bow camera shows at the spot of the screen you're looking
  at. Fixed guns (a fighter's or bomber's forward cannon) turn in their
  mounts by up to 12 degrees for it, and past that fire down the nose;
  turrets physically turn and lift to it (drag the view round with the
  right button) at their own pace, slower on bigger ships, and only fire
  once they're on it. A turret that can't bear (pointing below its own
  mount, say a belly turret aimed overhead) or that would have to shoot
  through its own hull holds its fire. Every shot leaves its own muzzle,
  and the secondary has its own launcher: a fixed tube under a small
  craft's belly, a turning rack on a bigger ship's back.

  **T** sets the turrets loose: each picks the nearest thing out to kill
  you that it can see (the sphere, unless it's yours; patrol cutters while
  you're wanted), leads it, and fires on it alone, so they can all be
  shooting different ways at once. Press T again to bring them back onto
  your sight. The cockpit readout shows which mode they're in. Set loose,
  they keep fighting when you get up from the seat, as if you were still
  in it, and swing back to face front when there's nothing to shoot.

  Every turret stands in the clear: nothing of the ship (a room, the hull,
  anything built on it, a docking collar or what docks there, another
  turret) anywhere its head and gun can swing. A spot that isn't clear
  slides the turret along and round the hull until one is (a few ships
  have a turret or two fewer for it). The Ossuary's topside guns stand on
  stone plinths on the crowns of its arches, the whole sky round them.
  Barrels have a dark bore at the muzzle.

  Turrets never lay their guns into their own ship: each one knows, for
  every heading, how low its barrel can go before it touches the hull or
  anything on it, lifts over whatever is in the way as it swings (or goes
  the long way round), and holds its fire when its own ship (hull,
  superstructure, a tower right across the ship) is between it and the mark.

  **Sound in space.** There's no air out there: you hear your own ship
  (its guns, hits on its hull, collisions, its drive and manoeuvring jets,
  carried through the frame, so a turret at the far end is still heard),
  and nothing of anyone else's. Every weapon has its own voice, all of them
  beams, bolts or ordnance: a mass driver's deep, clipped thump (Concord),
  a warm energy growl (Tessari), a heavy cannon (Vorr), a wet, throaty,
  gurgling spit (Ixil), a crackling arc (Oruun), a swirling,
  whooshing whine (the Ancients), a thin needle (the Silent); missiles,
  mines, sunbursts and the spinal railgun have theirs too. The manoeuvring
  jets give a short, quiet puff as a turn starts, stops or changes, not a
  constant hiss through a held turn. Each race's drive has its own
  signature on the same deep rumble: a faint turbine whine (Concord), a
  smoother, higher purr (Tessari), a rough heavy throb (Vorr), a slow wet
  breathing swell (Ixil), an electric buzz (Oruun), a far-off chord
  (the Ancients), hardly any roar, a clean tone (the Silent). All are
  synthesised in `src/audio.rs` (`BTF_DUMP_SFX=<dir>` writes them all out as
  WAVs).

  The shots differ as much: Concord mass-driver slugs are short hot dashes,
  quick and many; the Tessari laser a long thin line of gold, there almost
  at once; Vorr shells fat, slow and red-hot; Ixil plasma slow round blobs
  of green fire; Oruun arcs forking lines; the Silent stare a solid beam
  held from the eye to whatever it rests on for half a second, a glow
  where it lands; the Ancients a slow heavy dart of their light. Out in
  space every hit flares where it lands in the shot's own colour, with a
  spray of sparks, drawn big enough to see from far off (shells burst on
  their own).
  (Debug: `BTF_TURRETS=NAME,yaw,pitch` lays a ship's turrets that way and
  prints which could fire; `BTF_AUTO=NAME` sets a ship's turrets loose from
  the start, and `BTF_DRONES=1` brings the target drones outside the
  explorer.)

  Every station can be flown too, from a seat at its ops table (THE
  LISTENING POST: from its bridge, behind the great glass lens in its
  face): station-keeping thrusters, enough to hold station or to creep.

  Hangar fighters: every hangar and flight deck (the CNS RESOLUTE's two
  pods, the BASTION OF GRAK's hangar, THE WARREN's) has real fighters
  parked on its pads, noses to the mouth, each under its own light, with
  running lights (red to port, green to starboard) and strobes. Each race
  has its own: the Concord's is the Future Fighterjet model, the Vorr's an
  armoured wedge with a slit of light for an eye, a heavy gun under each
  stub wing and two furnace drives (any other race's would be a sleek
  glass-canopied dart). The Resolute's collars are astern of its pods, so
  nothing docked there is in a launching fighter's way. There's no inside to them: walk
  up to one and F puts you straight in the seat. G launches: it lifts off
  the deck and runs out down its lane through the open mouth (the
  Resolute's open at the bow, the Vorr hangars through a lined tunnel in
  the starboard flank, edged in hazard light), and once clear it's yours.
  Fly back in, G over a free pad to land, and F climbs you out beside it.
  Parked, each one blocks only what it really covers, a strip at a time
  (narrow at the nose and tail, its wings amidships), so you can walk up
  beside it; the Resolute's two in each pod are staggered, one a length
  behind the other on the other side of the deck, so there's a way past
  both on foot.

  Catwalks over tall halls are a ceiling to the hall below: you can't jump
  up into them. Nothing hangs across them: a hold under a catwalk keeps its
  crane rails along the walls but no bridge or trolley over the middle, and
  a reactor in a tall engine room stands beside the catwalk (or, with no room
  beside it, stops short underneath), never through it. A shrine's pool has a low rim you can step up onto.

  A hull beaten to nothing loses its drives and guns. While you fly a race's
  craft the HUD takes their colours, frame and voice (`src/fleet/cockpit.rs`).
  Bigger ships have several docking collars; a collar is busy while
  something is docked at it, or while its own ship is docked elsewhere
  through it. G docks at the nearest port whose approach you're in (if
  it's busy, another free collar on the same ship), never at a ship that's
  docked to you; and G lets go of a ship docked at one of yours as well as
  releasing you from a ship you're docked to. Collars and airlocks take
  freighters and anything bigger: fighters land only in hangars (on a pad)
  or on the freighter's spine. Taking a helm centres the view and puts the
  chase camera back where it's built.

- **The fighter** rides on your freighter's spine. Climb the ladder in the
  corridor, take the seat, G to release. It docks back on the freighter, and
  can land on worlds, or on a free pad in a hangar.
- **The station**: fly into the lit hangar mouth slowly and press G, then
  walk out of the starboard airlock in the crew hold. There's a concourse, ops
  (whose helm moves the whole station, very slowly), crew quarters, a mess
  hall, a medlab, hydroponics, labs, engineering and a cargo hold.
- **Gate Alpha / Gate Beta**: fly through one, come out of the other ~45 km away.
- **The jungle moon**: land anywhere (G, low and slow): the ship settles on its legs over the ground under all of its hull, leaning with a gentle slope; it won't set down on water or a hillside steeper than about 19°. At the main site the
  crashed lander *Meridian* (board her, loot the armoury, fly her out) is
  under siege by razorbacks, and giant serpents hunt anyone on foot.
  The moon has country to cross: the site sits in a grassy valley under a
  mountain range to the north, with more peaks to the west, rivers and
  mesas, and a beach and bay to the east, and a lake by the landing zone.
  The water moves, clear over the shallows and dark over the deeps, with
  foam along the shore and the sky in it (`assets/shaders/water.wgsl`);
  wade in and it slows you, and past your chest you swim (Space up, Ctrl
  down; murky under the surface). Boulders can be jumped onto and stood on;
  you can't walk up a steep side. Sand, grass, forest floor and
  bare rock blend with height and slope (`src/planet.rs`, shaded by
  `assets/shaders/terrain.wgsl`), and slopes steeper than 45 degrees can't
  be walked up. A ship landed on a world opens its doors straight onto the
  ground (no docking sleeve).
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
- `src/fleet/`: the fleet anchorage. `plan.rs` lays decks inside lofted hulls (`hull.rs`); `furnish.rs` dresses rooms by purpose and race; `kit.rs` holds each race's materials and proportions; one file per race (`human.rs`, `tessari.rs`, `vorr.rs`, `ixil.rs`, `oruun.rs`, `ancient.rs`, `silent.rs`) plus `stations.rs`, `small.rs` (every race's fighters, bombers and runabouts) and `jet.rs` (the seat-only hangar fighters and their pads)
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
Tessari, Vorr, Ixil and Oruun are fixed recipes. The Oruun (the Wheelborn)
are long-necked and broad, warm grey-ochre banded darker, with small amber
eyes and one tall smooth dome of a head banded in tiers, like the drums on
their ships. The Silent's crews aren't people at all (see the fleet). There
are no human-like androids anywhere: the only machines are simple robots
(eye drones, walkers, crawlers). Each new game also rolls two new species
with generated names. Set `BTF_SEED=<n>` to replay a universe.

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
- `BTF_DUMP_FPS=1` / `BTF_DUMP_FRAMES=1` / `BTF_DUMP_JITTER=1` / `BTF_DUMP_COUNTS=1` / `BTF_DUMP_MESHOWNERS=1` / `BTF_DUMP_DIRTY=1`: frame rate, frame-time spread, on-screen ship wobble, entity/mesh/light counts, which objects own the visible meshes, and which moved this frame. `BTF_NOSHADOW=1` / `BTF_CASCADES=<n>`: sun shadows off / cascade count. `BTF_PACE=1|30`: pacing on at launch / always capped. `BTF_NOVSYNC=1`: no vsync. `BTF_SETTINGS=<file>`: use that settings file (test runs otherwise ignore the saved one and never write it). `BTF_LIVE_MENU=1`: the settings menu open from 3 s of a `BTF_LIVE` run. `BTF_NO_MIPS=1`: textures without mipmaps.
- `BTF_HOVER_DROP=1`: with `BTF_HOVER`, the ship is let go to fall onto the ground (terrain collision test).
- `BTF_SHIPVIEW_MOVE=1`: the `BTF_SHIPVIEW` ship keeps flying. `BTF_AT=x,z,yaw`: where you start aboard (with `BTF_BOARD`). `BTF_STOW_TEST=1`: everyone counts as far for 6 s (tests far-character culling).
- `BTF_AT_SITE=<m>` (with `BTF_HOVER` / `BTF_LAND`): start that far from the world's set piece. `BTF_SITEVIEW=world,dist,height,angle`: the camera frames a set piece. `BTF_HOVER_ALT=<m>`, `BTF_HOVER_LAND=1`, `BTF_HOVER_DIR=x,y,z`, `BTF_ORBIT=yaw,pitch`, `BTF_CHASE=<scale>`: hover-test placement, landing and chase camera.
- `BTF_DUMP_MODELANIMS=1` / `BTF_DUMP_FEET=1` / `BTF_DUMP_STAND=1` / `BTF_DUMP_CROSS=1` / `BTF_DUMP_AIRLOCK=1` / `BTF_DUMP_DECK=1`: creature animation, creature ground contact, camera steadiness on foot, ground-cell handovers, airlocks after landing, your ship's floor plan.
- `BTF_DOCKTEST=<n>`: clamps your freighter to traffic ship n's docking collar and reports the airlocks and doors; `BTF_DOCKCAM=x,y,z` looks at the junction from there (freighter-local).
- `BTF_FLEET=<name>[,deck,x,z,yaw]`: start aboard a fleet ship (any part of its name), logging its stairs and lifts and where you are every 2 s; `BTF_FLEET_USE=1` presses F at 5 s (`=2`: and again at 9 s), `BTF_FLEET_LIGHTS=1` L at 7 s, `BTF_FLEET_LAUNCH=1` G at 8 s then W from 9 s (`BTF_FLEET_REDOCK=1`: and G again at 14 s; `BTF_FLEET_DELAY=<s>` shifts those later, e.g. for a second game to join first). `BTF_NETLOG=1` logs multiplayer traffic. `BTF_GORE=1` sprays blood in front of you from 3 s. `BTF_LIVE_AT="20,30"` takes the `BTF_LIVE` screenshots at those seconds instead. `BTF_HELMCHECK=1` lists every fleet ship with how many helm seats it has and where (deck, x, z), and every bow too deep in the hull for a window (`DEEPBOW`), and exits. `BTF_COLLARCHECK=1` reports any docking collar that runs into another body of its own hull. `BTF_PADS=1` lists every hangar pad, and where you step off beside it. `BTF_FLEETVIEW=<name>[,dist,yaw,pitch]` frames one from outside; `BTF_FLEETEYE=<name>,ex,ey,ez,tx,ty,tz` looks from one point to another, both in the ship's own space. `BTF_FLEETDOCK=<name>` docks your freighter at its first collar and reports what opened. `BTF_FLEETPLAN=<dir>` writes every deck's floor plan as an image and exits. `BTF_NOFLEET=1` leaves the fleet out. `BTF_NOCARVE=1` stops ships' outsides being cut away where they'd show inside. With the explorer: `BTF_EXPLORE_SCRIPT="3:F2,5:Right,6:Enter,..."` presses keys at those seconds (also `Grab` and `LMB`, to fire; `W` holds thrust for 3 s; `L` work lights, `N` marker lights, `V` view). `BTF_SHIPLIGHTS=1` turns every ship's work lights on. `BTF_SHOTLOG=1` reports anything that stops a shot just after it's fired. `BTF_FEEDSHOT=<png>` saves the bow camera's picture once while you fly a screen-cockpit ship; `BTF_OPSSHOT=<png>` saves a station's ops band picture (all six views) once, 13 s in, while you're aboard one. `BTF_HELMCHECK=1` also lists each ship's turret fit (`TURRETFIT`) and each station's ops band (`OPSBAND`). `BTF_NOVSYNC=1` turns vsync off (screenshot runs in an unfocused window otherwise crawl at a few frames a second). F5 in the explorer puts you beside the helm seat. `BTF_POSTS=<ship name>` lists its crew posts. `BTF_LAND=0 BTF_LAND_ZONE=1` starts you on foot in the jungle moon's landing zone. `BTF_SIGNLOG=<ship>` lists where that ship's door signs went; `BTF_SIGNSHEET=<file.ppm>` writes the signs' picture sheet. `BTF_ITEM=2` (pistol) or `4` (carbine) starts you holding one; `BTF_READY=1` holds it up, aimed. The explorer script also knows `Esc` and `I` (and runs outside the explorer too). `BTF_TERRAINMAP=<file.ppm>` writes the jungle moon's whole height and ground map, `BTF_TERRAINSITE=<file.ppm>` the 6 km around its site, and exits. `BTF_HOVER_SHIP=1` hovers the ship you're flying instead of your freighter. `BTF_STATION_AT=x,z,yaw`: where you start on the station. `BTF_GHOSTLOG=1` logs shots heard from other games. `BTF_LOCKLOG=1` logs airlocks opening and shutting and, every 3 s, your ship's decks, airlocks and the ground under them; `BTF_LOCKWALK=<s>` puts you in an open airlock then and walks you out. `BTF_FIRESHOT=<dir>` saves a picture the very frame a shot goes off or a hit is shown (yours and other players'), to compare games side by side; a joining game given `BTF_STATION_AT` keeps that start instead of going beside the host. `BTF_WALKLOG=1` logs how you move on foot (anything odd: a heading change the mouse didn't make, a jump, a change of ground cell) and `BTF_SPIN=<px>` moves the mouse that far each frame. `BTF_GOTO=<s>:<world>,...` does what F6–F9 do, at those seconds. `BTF_FAUNACAM=<name>[,dist,height,angle]` looks at the nearest creature of that name from the side; `BTF_DUMP_FEET=1` reports how far each creature model's lowest point (as drawn, skinned) is from the ground. `BTF_ROCKTEST=small|big|tall` walks you into the nearest boulder of that size and jumps, logging your height. `BTF_IMGLOG=1` reports 16-bit images cut to 8 bits. `BTF_SWIMTEST=1` (or `=x,z`, toward that point; `BTF_SWIMFROM=x,z` starts you there) walks you into the water, dives and surfaces, logging depth and speed. `BTF_SHORE=1` (or `=dx,dz`, the way to walk from the site) prints where the jungle moon's ground first meets the sea, and exits. `BTF_NOSEA=1` leaves the far sea out. `BTF_LANDLOG=1` reports each landing: the hull's footprint, the ground under it, the slope and lean, or why it was refused.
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
