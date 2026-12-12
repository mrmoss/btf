//! Multiplayer, first pass: one player hosts, the others join by address.
//! The host is the authority: everyone sends to it, it passes on what each
//! sends to all the others, and the universe is the host's (a joining game
//! restarts itself on the host's seed, so both build the same universe, the
//! same ships in the same places).
//!
//! What crosses the wire, twenty times a second, over plain UDP:
//! - where each player is (on which deck of which ship, or out in the
//!   universe), which way they face, whether they're at a helm, and what
//!   they look like;
//! - the ship each player is flying: where it is, how it's turned, how
//!   fast it's going;
//! - every shot and beam fired from a ship someone is flying, which the
//!   others see (the shooter's side deals the damage).
//!
//! Start it from the network panel (on launch, or MULTIPLAYER in the ESC
//! menu), or from the command line: `btf --host [port]`, `btf --join
//! <address[:port]>`. Test mode hosts too: `btf --explore --host`, and a
//! client joining it comes up in test mode beside the host.

use bevy::{input::keyboard::KeyboardInput, prelude::*};
use std::{
    collections::HashMap,
    net::{SocketAddr, ToSocketAddrs, UdpSocket},
    sync::Mutex,
    time::{Duration, Instant},
};

use crate::{
    fleet::{arms, FleetEntry},
    player::{BodyType, Mode, Player, PlayerLook},
    ship::{Deck, Ship, Vessel},
};

pub const PORT: u16 = 47800;
const MAGIC: [u8; 3] = *b"BTF";
const VERSION: u8 = 9;
/// Sends a second.
const RATE: f32 = 20.0;
/// Seconds of silence before a player is taken as gone.
const TIMEOUT: f32 = 15.0;

// ---------------------------------------------------------------------------
// Before the game starts.

/// What the command line (or a restart to join) asked for, settled before
/// the universe is built.
struct Prepared {
    role: Role,
    sock: Option<UdpSocket>,
    me: u8,
    host: Option<SocketAddr>,
    status: String,
}

static PREPARED: Mutex<Option<Prepared>> = Mutex::new(None);

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Role {
    #[default]
    Single,
    Host,
    Client,
}

fn arg_after(flag: &str) -> Option<Option<String>> {
    let args: Vec<String> = std::env::args().collect();
    let i = args.iter().position(|a| a == flag)?;
    Some(args.get(i + 1).filter(|v| !v.starts_with("--")).cloned())
}

/// Whether this run asked for test mode (`--explore`), or is joining a host
/// that's in it.
pub fn explore_requested() -> bool {
    std::env::args().any(|a| a == "--explore") || std::env::var_os("BTF_NET_EXPLORE").is_some()
}

fn resolve(addr: &str) -> Option<SocketAddr> {
    let a = if addr.contains(':') { addr.to_string() } else { format!("{addr}:{PORT}") };
    a.to_socket_addrs().ok()?.next()
}

/// Called first thing in `main`: hosts open their port; a joining game asks
/// the host for its universe's seed (and whether it's in test mode) and
/// takes it on, so the universe it builds next is the host's.
pub fn prepare() {
    let mut p = Prepared { role: Role::Single, sock: None, me: 0, host: None, status: String::new() };
    let host = arg_after("--host").or_else(|| std::env::var("BTF_HOST").ok().map(Some));
    let join = arg_after("--join").flatten().or_else(|| std::env::var("BTF_JOIN").ok());
    if let Some(addr) = join {
        match handshake(&addr) {
            Ok((sock, host, seed, me, explore)) => {
                // SAFETY: nothing else is running yet (no threads).
                unsafe {
                    std::env::set_var("BTF_SEED", seed.to_string());
                    if explore {
                        std::env::set_var("BTF_NET_EXPLORE", "1");
                    }
                }
                p.status = format!("JOINED {host} AS PLAYER {}", me + 1);
                p = Prepared { role: Role::Client, sock: Some(sock), me, host: Some(host), status: p.status };
            }
            Err(e) => {
                // (Not a game on its own instead: joining was what was asked.)
                eprintln!("could not join {addr}: {e}");
                std::process::exit(1);
            }
        }
    } else if let Some(port) = host {
        let port = port.and_then(|v| v.parse().ok()).unwrap_or(PORT);
        match open_host(port) {
            Ok(sock) => {
                p.status = format!("HOSTING ON PORT {port}");
                p.role = Role::Host;
                p.sock = Some(sock);
            }
            Err(e) => p.status = format!("COULD NOT HOST ON {port}: {e}"),
        }
    }
    *PREPARED.lock().unwrap() = Some(p);
}

fn open_host(port: u16) -> std::io::Result<UdpSocket> {
    let s = UdpSocket::bind(("0.0.0.0", port))?;
    s.set_nonblocking(true)?;
    Ok(s)
}

/// Asks the host to let us in: (socket, host, seed, our number, test mode).
fn handshake(addr: &str) -> Result<(UdpSocket, SocketAddr, u32, u8, bool), String> {
    let host = resolve(addr).ok_or("no such address")?;
    let sock = UdpSocket::bind(("0.0.0.0", 0)).map_err(|e| e.to_string())?;
    sock.set_read_timeout(Some(Duration::from_millis(400))).map_err(|e| e.to_string())?;
    let hello = W::new(K_HELLO).0;
    // Waits for the host as long as it takes: it may not be started yet, or
    // still building its universe. (BTF_JOIN_WAIT=<s>: give up after that.)
    let start = Instant::now();
    let limit = std::env::var("BTF_JOIN_WAIT").ok().and_then(|v| v.parse::<u64>().ok()).map(Duration::from_secs);
    let mut said = Instant::now() - Duration::from_secs(60);
    let mut buf = [0u8; 1500];
    while limit.is_none_or(|l| start.elapsed() < l) {
        if said.elapsed() >= Duration::from_secs(5) {
            said = Instant::now();
            eprintln!("waiting for the host at {host} ({} s so far; Ctrl+C to stop)", start.elapsed().as_secs());
        }
        // (A send can fail while the host's machine isn't up: try again.)
        if sock.send_to(&hello, host).is_err() {
            std::thread::sleep(Duration::from_millis(400));
            continue;
        }
        if let Ok((n, from)) = sock.recv_from(&mut buf) {
            if from != host {
                continue;
            }
            if n >= 4 && buf[..3] == MAGIC && buf[3] != VERSION {
                return Err(format!("the host runs another version of BTF (protocol {} here, {} there): pull and build both", VERSION, buf[3]));
            }
            let Some((K_WELCOME, mut r)) = R::open(&buf[..n]) else { continue };
            let (Some(seed), Some(me), Some(explore)) = (r.u32(), r.u8(), r.u8()) else { continue };
            sock.set_nonblocking(true).map_err(|e| e.to_string())?;
            return Ok((sock, host, seed, me, explore != 0));
        }
    }
    Err("no answer (is the host running, and its port open?)".into())
}

// ---------------------------------------------------------------------------
// The wire format: "BTF", a version, a kind, then the fields, little-endian.

const K_HELLO: u8 = 1;
const K_WELCOME: u8 = 2;
const K_STATE: u8 = 3;
const K_SHIP: u8 = 4;
pub(crate) const K_SHOT: u8 = 5;
pub(crate) const K_BEAM: u8 = 6;
const K_BYE: u8 = 7;
pub(crate) const K_HIT: u8 = 8;

pub(crate) struct W(pub(crate) Vec<u8>);

impl W {
    pub(crate) fn new(kind: u8) -> Self {
        let mut v = MAGIC.to_vec();
        v.push(VERSION);
        v.push(kind);
        W(v)
    }
    pub(crate) fn u8(mut self, x: u8) -> Self {
        self.0.push(x);
        self
    }
    pub(crate) fn u16(mut self, x: u16) -> Self {
        self.0.extend_from_slice(&x.to_le_bytes());
        self
    }
    pub(crate) fn u32(mut self, x: u32) -> Self {
        self.0.extend_from_slice(&x.to_le_bytes());
        self
    }
    pub(crate) fn f32(mut self, x: f32) -> Self {
        self.0.extend_from_slice(&x.to_le_bytes());
        self
    }
    pub(crate) fn v3(self, v: Vec3) -> Self {
        self.f32(v.x).f32(v.y).f32(v.z)
    }
    pub(crate) fn q(self, q: Quat) -> Self {
        self.f32(q.x).f32(q.y).f32(q.z).f32(q.w)
    }
}

pub(crate) struct R<'a>(&'a [u8]);

impl<'a> R<'a> {
    pub(crate) fn open(b: &'a [u8]) -> Option<(u8, Self)> {
        if b.len() < 5 || b[..3] != MAGIC || b[3] != VERSION {
            return None;
        }
        Some((b[4], R(&b[5..])))
    }
    fn take<const N: usize>(&mut self) -> Option<[u8; N]> {
        let (a, rest) = self.0.split_first_chunk::<N>()?;
        self.0 = rest;
        Some(*a)
    }
    pub(crate) fn u8(&mut self) -> Option<u8> {
        self.take::<1>().map(|a| a[0])
    }
    pub(crate) fn u16(&mut self) -> Option<u16> {
        self.take().map(u16::from_le_bytes)
    }
    pub(crate) fn u32(&mut self) -> Option<u32> {
        self.take().map(u32::from_le_bytes)
    }
    pub(crate) fn f32(&mut self) -> Option<f32> {
        self.take().map(f32::from_le_bytes).filter(|x: &f32| x.is_finite())
    }
    pub(crate) fn v3(&mut self) -> Option<Vec3> {
        Some(Vec3::new(self.f32()?, self.f32()?, self.f32()?))
    }
    pub(crate) fn q(&mut self) -> Option<Quat> {
        let q = Quat::from_xyzw(self.f32()?, self.f32()?, self.f32()?, self.f32()?);
        (q.length_squared() > 0.5).then(|| q.normalize())
    }
}

/// A ship's name as a number both sides agree on (FNV-1a).
pub(crate) fn name_hash(name: &str) -> u32 {
    name.bytes().fold(2166136261u32, |h, b| (h ^ b as u32).wrapping_mul(16777619)).max(1)
}

// ---------------------------------------------------------------------------
// In the game.

#[derive(Resource, Default)]
pub struct Net {
    pub role: Role,
    sock: Option<UdpSocket>,
    /// Our player number (the host is 0).
    pub me: u8,
    host: Option<SocketAddr>,
    /// (Host) who's joined: address, player number, last heard from.
    peers: Vec<(SocketAddr, u8, f32)>,
    /// (Client) last heard from the host.
    heard: f32,
    next_send: f32,
    pub status: String,
    /// (Client) put next to the host once, on joining.
    placed: bool,
    /// Our shots' numbers (so we can say where each hit).
    pub(crate) next_shot: u16,
}

/// Where packets are read (`netsync` handles its kinds after).
#[derive(SystemSet, Debug, Hash, PartialEq, Eq, Clone)]
pub struct NetReceive;

/// Messages for the systems in `netsync`: (kind, bytes), this frame's.
#[derive(Resource, Default)]
pub(crate) struct Inbox(pub(crate) Vec<(u8, Vec<u8>)>);

impl Net {
    /// On line (hosting, or joined).
    pub fn live(&self) -> bool {
        self.role != Role::Single && self.sock.is_some()
    }
    pub(crate) fn send_all(&self, bytes: &[u8], except: Option<SocketAddr>) {
        let Some(s) = &self.sock else { return };
        match self.role {
            Role::Host => {
                for (a, ..) in &self.peers {
                    if Some(*a) != except {
                        let _ = s.send_to(bytes, a);
                    }
                }
            }
            Role::Client => {
                if let Some(h) = self.host {
                    let _ = s.send_to(bytes, h);
                }
            }
            Role::Single => {}
        }
    }
}

/// Another player, as we see them.
#[derive(Component)]
pub struct Remote {
    pub id: u8,
    /// Ship (name hash) and deck it stands on; 0: out in the universe.
    anchor: (u32, u8),
    /// Where it's going (in its anchor's frame), which way it faces.
    goal: Vec3,
    yaw: f32,
    /// Its whole turn in the universe (used out of any ship).
    turn: Quat,
    seen: f32,
    seated: bool,
    /// Helmet on.
    suited: bool,
    /// Body type and look, as they chose them.
    look: (u8, PlayerLook),
    /// Shown once their body is dressed (never the stand-in).
    shown: bool,
}

/// Another player's shot, as we see it: (their number, the shot's number),
/// so their game can tell us where it hit.
#[derive(Component)]
pub struct RemoteShot(pub(crate) u8, pub(crate) u16);

/// A ship someone else is flying: their controls, as last heard, which it
/// flies on between their updates (until they stop coming: then it coasts).
#[derive(Component)]
pub(crate) struct RemoteDriven {
    thrust: Vec3,
    turn: Vec3,
    braking: bool,
    dampers: bool,
    heard: f32,
}

pub struct NetPlugin;

impl Plugin for NetPlugin {
    fn build(&self, app: &mut App) {
        let p = PREPARED.lock().unwrap().take();
        let mut net = Net::default();
        if let Some(p) = p {
            net.role = p.role;
            net.sock = p.sock;
            net.me = p.me;
            net.host = p.host;
            net.status = p.status;
        }
        let show_panel = net.role == Role::Single && net.status.is_empty() && !explore_requested() && std::env::var_os("BTF_LIVE").is_none() && std::env::var_os("BTF_NONET").is_none();
        app.insert_resource(net)
            .init_resource::<Inbox>()
            .insert_resource(Panel { open: show_panel, field: String::new(), note: String::new() })
            .add_systems(Startup, spawn_ui)
            .add_systems(Update, (receive.in_set(NetReceive), drive_remote).chain().after(crate::player::PlayerSet).before(crate::ship::PoolSet))
            .add_systems(Update, (place_beside_host, avatars, send).chain().after(drive_remote))
            .add_systems(Update, (panel_input, panel_ui, status_ui))
            .add_systems(Last, goodbye);
    }
}

/// Wall-clock seconds (game time stalls and clamps when frames are slow,
/// and the network doesn't).
pub(crate) fn now(_time: &Time) -> f32 {
    static START: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();
    START.get_or_init(Instant::now).elapsed().as_secs_f32()
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn receive(
    mut commands: Commands,
    time: Res<Time>,
    mut net: ResMut<Net>,
    seed: Res<crate::alien::UniverseSeed>,
    origin: Res<crate::origin::Origin>,
    (aa, bullets): (Option<Res<arms::ArmsAssets>>, Option<Res<crate::projectile::BulletAssets>>),
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    vessels: Query<(Entity, &Vessel, Option<&FleetEntry>)>,
    mut ships: Query<(&mut Transform, &mut Ship, Option<&ChildOf>), Without<Remote>>,
    (kids, decks, is_ship, parents): (Query<&Children>, Query<(), With<Deck>>, Query<(), With<Ship>>, Query<&ChildOf, Without<Ship>>),
    mut ports: Query<(Entity, &mut crate::docking::DockingPort, &GlobalTransform)>,
    mut remotes: Query<(Entity, &mut Remote)>,
    (player, mut inbox): (Query<(&Player, &ChildOf)>, ResMut<Inbox>),
) {
    let t = now(&time);
    inbox.0.clear();
    if net.sock.is_none() {
        return;
    }
    let by_hash: HashMap<u32, (Entity, ())> = vessels.iter().map(|(e, v, _)| (name_hash(v.name), (e, ()))).collect();
    // The ship we're flying ourselves, if any (being aboard one someone else
    // flies is fine: it moves as they fly it, and we with it).
    let flying = player.iter().next().filter(|(p, _)| p.flying()).and_then(|(_, c)| {
        let mut e = c.parent();
        for _ in 0..6 {
            if is_ship.contains(e) {
                return Some(e);
            }
            e = parents.get(e).ok()?.parent();
        }
        None
    });
    let mut buf = [0u8; 1500];
    let mut packets = Vec::new();
    while let Some(s) = &net.sock {
        match s.recv_from(&mut buf) {
            Ok((n, from)) => packets.push((buf[..n].to_vec(), from)),
            Err(_) => break,
        }
    }
    if std::env::var_os("BTF_NETLOG").is_some() && !packets.is_empty() {
        info!("net: {} packets in (kinds {:?})", packets.len(), packets.iter().map(|p| p.0.get(4).copied().unwrap_or(0)).collect::<Vec<_>>());
    }
    // (A backlog, after a long frame: only each player's newest state counts.)
    let mut newest: HashMap<u8, usize> = HashMap::new();
    for (i, (b, _)) in packets.iter().enumerate() {
        if b.get(4) == Some(&K_STATE) {
            if let Some(id) = b.get(5) {
                newest.insert(*id, i);
            }
        }
    }
    let mut made: Vec<u8> = Vec::new();
    for (i, (bytes, from)) in packets.into_iter().enumerate() {
        // (A game of another version asking in: told so, so it can say.)
        if net.role == Role::Host && bytes.len() >= 5 && bytes[..3] == MAGIC && bytes[3] != VERSION && bytes[4] == K_HELLO {
            if let Some(s) = &net.sock {
                let _ = s.send_to(&W::new(K_WELCOME).0, from);
            }
            continue;
        }
        let Some((kind, mut r)) = R::open(&bytes) else { continue };
        if kind == K_STATE && bytes.get(5).is_some_and(|id| newest.get(id) != Some(&i)) {
            continue;
        }
        // Only the host speaks to a client; a host takes anyone.
        if net.role == Role::Client {
            if Some(from) != net.host {
                continue;
            }
            net.heard = t;
        }
        if net.role == Role::Host {
            if kind == K_HELLO {
                let id = match net.peers.iter().find(|p| p.0 == from) {
                    Some(p) => p.1,
                    None => {
                        let id = (1..=250u8).find(|i| !net.peers.iter().any(|p| p.1 == *i)).unwrap_or(250);
                        net.peers.push((from, id, t));
                        info!("net: player {} joined from {from}", id + 1);
                        id
                    }
                };
                let w = W::new(K_WELCOME).u32(seed.0).u8(id).u8(explore_requested() as u8);
                if let Some(s) = &net.sock {
                    let _ = s.send_to(&w.0, from);
                }
                continue;
            }
            match net.peers.iter_mut().find(|p| p.0 == from) {
                Some(p) => p.2 = t,
                // (Someone we'd given up on while their universe was still
                // being built: their state says who they are; take them back.)
                None if kind == K_STATE => {
                    let Some(id) = bytes.get(5).copied() else { continue };
                    if id == 0 || net.peers.iter().any(|p| p.1 == id) {
                        continue;
                    }
                    info!("net: player {} is back from {from}", id + 1);
                    net.peers.push((from, id, t));
                }
                None => continue,
            }
            // Pass it on to everyone else.
            net.send_all(&bytes, Some(from));
        }
        match kind {
            K_STATE => {
                let (Some(id), Some(ship), Some(deck), Some(pos), Some(yaw), Some(flags)) = (r.u8(), r.u32(), r.u8(), r.v3(), r.f32(), r.u8()) else { continue };
                let Some(look) = read_look(&mut r) else { continue };
                let Some(mimic) = read_mimic(&mut r, flags & 1 != 0) else { continue };
                let Some(turn) = r.q() else { continue };
                let (seated, suited) = (flags & 1 != 0, flags & 2 != 0);
                if id == net.me || made.contains(&id) {
                    continue;
                }
                // Where it stands: a deck of a ship, or the universe.
                let parent = if ship == 0 { None } else { by_hash.get(&ship).map(|(e, _)| deck_of(*e, deck, &kids, &decks)) };
                if let Some((e, mut rm)) = remotes.iter_mut().find(|(_, r)| r.id == id) {
                    rm.goal = if ship == 0 { pos - origin.0 } else { pos };
                    rm.yaw = yaw;
                    rm.turn = turn;
                    rm.seen = t;
                    rm.seated = seated;
                    rm.suited = suited;
                    commands.entity(e).insert(mimic);
                    if rm.anchor != (ship, deck) || rm.look != look {
                        // Moved to another deck (or changed how they look): start again there.
                        info!("net: player {} moved from {:?} to {:?}", id + 1, rm.anchor, (ship, deck));
                        commands.entity(e).try_despawn();
                    } else {
                        continue;
                    }
                }
                let at = if ship == 0 { pos - origin.0 } else { pos };
                let Some(parent) = parent.or(if ship == 0 { Some(None) } else { None }) else { continue };
                info!("net: player {} appears on {:?} at {at:.1?}", id + 1, (ship, deck));
                made.push(id);
                let who = spawn_avatar(&mut commands, &mut meshes, &mut materials, parent, at, yaw, look, seed.0);
                commands.entity(who).insert((Remote { id, anchor: (ship, deck), goal: at, yaw, turn, seen: t, seated, suited, look, shown: false }, mimic));
            }
            K_SHIP => {
                let (Some(_id), Some(h), Some(pos), Some(rot), Some(vel), Some(ang), Some(thrust), Some(turn), Some(flags), Some(owner_at), Some(hold_at), Some(hold_rot)) = (r.u8(), r.u32(), r.v3(), r.q(), r.v3(), r.v3(), r.v3(), r.v3(), r.u8(), r.v3(), r.v3(), r.q()) else { continue };
                let Some((e, _)) = by_hash.get(&h) else { continue };
                // (Never fight the player for the ship they're flying.)
                if flying == Some(*e) {
                    commands.entity(*e).remove::<RemoteDriven>();
                    continue;
                }
                let docked = flags & 1 != 0;
                let Ok((mut tf, mut ship, parent)) = ships.get_mut(*e) else { continue };
                if ship.docked && parent.is_some() {
                    if docked {
                        // Docked here as there: its helm still pushes what
                        // it's docked to (see ship::pool_docked).
                        commands.entity(*e).insert(RemoteDriven { thrust, turn, braking: flags & 4 != 0, dampers: flags & 2 != 0, heard: t });
                        continue;
                    }
                    // They've cast off: our copy leaves its berth too, into
                    // the world frame (where their updates are).
                    for (_, mut port, _) in &mut ports {
                        if port.occupant == Some(*e) {
                            port.occupant = None;
                        }
                    }
                    commands.entity(*e).remove::<ChildOf>();
                    ship.docked = false;
                    tf.translation = pos - origin.0;
                    tf.rotation = rot;
                }
                // They've docked at a port: our copy is clamped in at the same
                // port, the same way (the collar runs out, the clamps draw it in).
                if docked && flags & 8 != 0 && !ship.docked {
                    let want = owner_at - origin.0;
                    let port = ports.iter_mut().filter(|(o, ..)| o != e).min_by(|a, b| a.2.translation().distance(want).total_cmp(&b.2.translation().distance(want)));
                    if let Some((owner, mut port, ogt)) = port.filter(|p| p.2.translation().distance(want) < 10.0) {
                        if !port.landing {
                            port.occupant = Some(*e);
                        }
                        let from = GlobalTransform::from(*tf).reparented_to(ogt);
                        let to = Transform::from_translation(hold_at).with_rotation(hold_rot);
                        commands.entity(*e).insert((ChildOf(owner), from, crate::docking::DockingMotion { from, to, t: 0.0 }));
                        ship.docked = true;
                        ship.vel = Vec3::ZERO;
                        ship.ang_vel = Vec3::ZERO;
                        ship.thrust = Vec3::ZERO;
                        ship.rot_cmd = Vec3::ZERO;
                        if std::env::var_os("BTF_NETLOG").is_some() {
                            info!("net: their ship docked: clamping ours in at {owner:?}");
                        }
                        continue;
                    }
                }
                let at = pos - origin.0;
                if std::env::var_os("BTF_NETLOG").is_some() {
                    info!("net: ship {h} to {at:.1?} (ours {:.1?}, docked here {})", tf.translation, ship.docked);
                }
                // Snap if far off, else ease toward it; between updates it
                // flies on their controls, as they fly it.
                tf.translation = if tf.translation.distance(at) > 30.0 { at } else { tf.translation.lerp(at, 0.35) };
                tf.rotation = if tf.rotation.angle_between(rot) > 0.5 { rot } else { tf.rotation.slerp(rot, 0.35) };
                ship.vel = vel;
                ship.ang_vel = ang;
                commands.entity(*e).insert(RemoteDriven { thrust, turn, braking: flags & 4 != 0, dampers: flags & 2 != 0, heard: t });
            }
            K_SHOT => {
                let (Some(pid), Some(h), Some(sid), Some(from_u), Some(rel), Some(carrier), Some(scale), Some(streak), Some(glow), Some(heavy), Some(blast)) = (r.u8(), r.u32(), r.u16(), r.v3(), r.v3(), r.v3(), r.v3(), r.f32(), r.v3(), r.u8(), r.f32()) else { continue };
                if let (Some(aa), Some(b)) = (&aa, &bullets) {
                    // (Their ship is the shooter: a ghost passes through it, and anything.)
                    let shooter = by_hash.get(&h).map(|(e, _)| *e);
                    // (The very colour it is in their game.)
                    let mat = arms::glow_mat(aa, &mut materials, glow);
                    let e = arms::remote_shot(&mut commands, mat, b, from_u - origin.0, rel, carrier, scale, streak, heavy != 0, shooter, blast);
                    commands.entity(e).insert(RemoteShot(pid, sid));
                }
            }
            K_BYE => {
                let Some(id) = r.u8() else { continue };
                for (e, rm) in &remotes {
                    if rm.id == id {
                        commands.entity(e).try_despawn();
                    }
                }
                if net.role == Role::Host {
                    net.peers.retain(|p| p.1 != id);
                }
            }
            // (The rest: see netsync.)
            k => inbox.0.push((k, bytes.clone())),
        }
    }
    // Gone quiet: gone.
    for (e, rm) in &remotes {
        if t - rm.seen > TIMEOUT {
            info!("net: player {} went quiet", rm.id + 1);
            commands.entity(e).try_despawn();
        }
    }
    if net.role == Role::Host {
        let before = net.peers.len();
        net.peers.retain(|p| t - p.2 < TIMEOUT);
        if net.peers.len() != before {
            info!("net: a player timed out");
        }
    }
    if net.role == Role::Client && net.heard > 0.0 && t - net.heard > TIMEOUT {
        net.status = "LOST THE HOST".into();
    }
}

/// Ships others fly, flown on their controls (the helm code idles every
/// ship but yours each frame: this comes after it, before the ships move).
/// Gone quiet (they've left the helm, or swapped ships): it coasts.
fn drive_remote(time: Res<Time>, mut commands: Commands, mut q: Query<(Entity, &RemoteDriven, &mut Ship)>) {
    let t = now(&time);
    for (e, rd, mut ship) in &mut q {
        if t - rd.heard > 0.5 {
            commands.entity(e).remove::<RemoteDriven>();
            continue;
        }
        ship.thrust = rd.thrust;
        ship.rot_cmd = rd.turn;
        ship.braking = rd.braking;
        ship.dampers = rd.dampers;
    }
}

/// A ship's `n`th deck (255: the ship itself is the deck).
pub(crate) fn deck_of(ship: Entity, n: u8, kids: &Query<&Children>, decks: &Query<(), With<Deck>>) -> Option<Entity> {
    if n == 255 {
        return Some(ship);
    }
    kids.get(ship).ok()?.iter().filter(|k| decks.contains(*k)).nth(n as usize)
}

/// Which of its ship's decks this is (255 if the ship is the deck itself).
pub(crate) fn deck_index(deck: Entity, ship: Entity, kids: &Query<&Children>, decks: &Query<(), With<Deck>>) -> u8 {
    if deck == ship {
        return 255;
    }
    kids.get(ship).ok().and_then(|k| k.iter().filter(|k| decks.contains(*k)).position(|k| k == deck)).map(|i| i as u8).unwrap_or(255)
}

/// Another player: their body, dressed as they chose, standing on `parent`
/// (a deck) or out in the universe.
#[allow(clippy::too_many_arguments)]
fn spawn_avatar(commands: &mut Commands, meshes: &mut Assets<Mesh>, materials: &mut Assets<StandardMaterial>, parent: Option<Entity>, at: Vec3, yaw: f32, look: (u8, PlayerLook), universe: u32) -> Entity {
    let (body, look) = look;
    let body = [BodyType::Male, BodyType::Female, BodyType::Androgynous][body as usize % 3];
    let who = commands
        .spawn((Transform::from_translation(at).with_rotation(Quat::from_rotation_y(yaw)), Visibility::Hidden, crate::player::WornLook(look)))
        .id();
    if let Some(p) = parent {
        commands.entity(who).insert(ChildOf(p));
    }
    crate::player::spawn_player_body(commands, who, meshes, materials, body, look.seed, look.morph(universe));
    who
}

/// What their body is doing (see `player::Mimic`).
fn write_mimic(w: W, m: &crate::player::Mimic) -> W {
    use crate::gear::Item;
    let item = match m.item {
        Item::Hands => 0,
        Item::Pistol => 1,
        Item::Scanner => 2,
        Item::Carbine => 3,
        Item::Relic => 4,
    };
    let f = m.rolling as u8 | (m.airborne as u8) << 1 | (m.rising as u8) << 2 | (m.landing as u8) << 3 | (m.ready as u8) << 4 | (m.dead as u8) << 5 | (m.flashlight as u8) << 6 | (m.swim as u8) << 7;
    w.u8(f).f32(m.crouch).f32(m.pitch).u8(item)
}

fn read_mimic(r: &mut R, piloting: bool) -> Option<crate::player::Mimic> {
    use crate::gear::Item;
    let (f, crouch, pitch, item) = (r.u8()?, r.f32()?, r.f32()?, r.u8()?);
    let item = [Item::Hands, Item::Pistol, Item::Scanner, Item::Carbine, Item::Relic][(item as usize).min(4)];
    Some(crate::player::Mimic {
        piloting,
        rolling: f & 1 != 0,
        airborne: f & 2 != 0,
        rising: f & 4 != 0,
        landing: f & 8 != 0,
        crouch,
        pitch,
        item,
        ready: f & 16 != 0,
        dead: f & 32 != 0,
        flashlight: f & 64 != 0,
        swim: f & 128 != 0,
    })
}

fn write_look(w: W, body: BodyType, l: &PlayerLook) -> W {
    let body = match body {
        BodyType::Male => 0,
        BodyType::Female => 1,
        BodyType::Androgynous => 2,
    };
    w.u8(body).u32(l.seed).u8(l.species).u8(l.variant).u8(l.arms).u8(l.outfit).u8(l.helmet).u8(l.armour).u8(l.boots).u8(l.primary).u8(l.secondary).u8(l.plate).u8(l.lights).u8(l.skin).u8(l.hair)
}

fn read_look(r: &mut R) -> Option<(u8, PlayerLook)> {
    let body = r.u8()?;
    let l = PlayerLook {
        seed: r.u32()?,
        species: r.u8()?,
        variant: r.u8()?,
        arms: r.u8()?,
        outfit: r.u8()?,
        helmet: r.u8()?,
        armour: r.u8()?,
        boots: r.u8()?,
        primary: r.u8()?,
        secondary: r.u8()?,
        plate: r.u8()?,
        lights: r.u8()?,
        skin: r.u8()?,
        hair: r.u8()?,
    };
    Some((body, l))
}

/// A client that has just joined is put beside the host, wherever they
/// are: on their deck, a step away.
#[allow(clippy::type_complexity)]
fn place_beside_host(
    mut commands: Commands,
    mut net: ResMut<Net>,
    remotes: Query<(&Remote, Option<&ChildOf>, &Transform), Without<Player>>,
    decks: Query<&Deck>,
    mut player: Query<(Entity, &mut Transform, &mut Player)>,
) {
    if net.role != Role::Client || net.placed {
        return;
    }
    let Some((rm, parent, rtf)) = remotes.iter().find(|(r, ..)| r.id == 0) else { return };
    info!("net: the host is at {:.1?} on {:?}", rm.goal, rm.anchor);
    net.placed = true;
    // (Testing: a joiner given its own start on the station keeps it.)
    if std::env::var_os("BTF_STATION_AT").is_some() {
        eprintln!("JOIN keeping BTF_STATION_AT start");
        return;
    }
    if rm.anchor.0 == 0 {
        // Out on a world (or floating in space): put down beside them there
        // (worlds::join_beside finds the world and the ground).
        commands.insert_resource(crate::worlds::JoinAt(rtf.translation + rtf.rotation * Vec3::new(1.5, 0.0, 0.0)));
        net.status = format!("{} - BESIDE THE HOST", net.status);
        return;
    }
    let Some(parent) = parent else { return };
    let Ok(deck) = decks.get(parent.parent()) else { return };
    // (Not into a fighter's one-seat cockpit: there's no room to stand.)
    let room: f32 = deck.floors.iter().map(|f| f.size().x * f.size().y).sum();
    if room < 25.0 {
        net.status = format!("{} - THE HOST IS IN A ONE-SEAT CRAFT", net.status);
        return;
    }
    let Ok((pe, mut tf, mut p)) = player.single_mut() else { return };
    // A step to the host's side, on the floor if there's floor there.
    let mut at = rtf.translation + rtf.rotation * Vec3::new(1.2, 0.0, 0.0);
    if !deck.floors.iter().any(|f| f.contains(at.xz())) {
        at = rtf.translation + rtf.rotation * Vec3::new(0.0, 0.0, 1.2);
    }
    at.y = rtf.translation.y;
    p.mode = Mode::Walking;
    tf.translation = at;
    tf.rotation = Quat::IDENTITY;
    commands.entity(pe).insert(ChildOf(parent.parent()));
    net.status = format!("{} - BESIDE THE HOST", net.status);
}

/// How far up another player sits in a seat (their game puts them on its floor).
const SEAT_RAISE: f32 = 0.1;

/// Other players glide toward where they last said they were.
#[allow(clippy::type_complexity)]
fn avatars(
    time: Res<Time>,
    mut q: Query<(Entity, &mut Remote, &mut Transform, &mut Visibility)>,
    children: Query<&Children>,
    dressed: Query<(), (With<crate::rig::RigModel>, Without<crate::rig::Reveal>)>,
    mut helmet: Query<&mut Visibility, (With<crate::humanoid::HelmetPart>, Without<Remote>, Without<crate::humanoid::HairPart>)>,
    mut hair: Query<&mut Visibility, (With<crate::humanoid::HairPart>, Without<Remote>, Without<crate::humanoid::HelmetPart>)>,
    parents: Query<&ChildOf>,
) {
    let k = (time.delta_secs() * 10.0).min(1.0);
    // Seats they're in (so we don't sit in their lap and fight them for the ship).
    let taken: Vec<(Entity, Vec3)> = q.iter().filter(|r| r.1.seated).filter_map(|r| parents.get(r.0).ok().map(|c| (c.parent(), r.1.goal))).collect();
    *crate::player::TAKEN_SEATS.lock().unwrap() = taken;
    for (e, mut rm, mut tf, mut vis) in &mut q {
        // In a seat their game puts them on its middle; a seated body's hips
        // sit behind its feet, so (like the crew) they sit forward of it, on
        // the cushion rather than in the backrest, pack clear of it.
        // (And up a touch: the helm seats are deeper than a crew chair.)
        let goal = if rm.seated { rm.goal + Quat::from_rotation_y(rm.yaw) * Vec3::NEG_Z * (crate::boarding::SEAT_REACH + 0.04) + Vec3::Y * SEAT_RAISE } else { rm.goal };
        if tf.translation.distance(goal) > 8.0 {
            tf.translation = goal;
        } else {
            tf.translation = tf.translation.lerp(goal, k);
        }
        let want = if rm.anchor.0 == 0 { rm.turn } else { Quat::from_rotation_y(rm.yaw) };
        tf.rotation = tf.rotation.slerp(want, k);
        // Not until their real body is dressed; then helmet on or off, as theirs is.
        if !rm.shown && children.iter_descendants(e).any(|d| dressed.contains(d)) {
            rm.shown = true;
            *vis = Visibility::Inherited;
        }
        for d in children.iter_descendants(e) {
            if let Ok(mut v) = helmet.get_mut(d) {
                v.set_if_neq(if rm.suited { Visibility::Inherited } else { Visibility::Hidden });
            }
            if let Ok(mut v) = hair.get_mut(d) {
                v.set_if_neq(if rm.suited { Visibility::Hidden } else { Visibility::Inherited });
            }
        }
    }
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn send(
    time: Res<Time>,
    mut net: ResMut<Net>,
    (look, body): (Res<PlayerLook>, Res<BodyType>),
    origin: Res<crate::origin::Origin>,
    player: Query<(&Player, &ChildOf, &GlobalTransform, &Transform)>,
    is_ship: Query<(), With<Ship>>,
    parents: Query<&ChildOf>,
    ships: Query<(&Vessel, &GlobalTransform, &Ship, Option<&FleetEntry>)>,
    (berth, frames, ports): (Query<(&Transform, Option<&crate::docking::DockingMotion>), With<Ship>>, Query<&GlobalTransform>, Query<(), With<crate::docking::DockingPort>>),
    kids: Query<&Children>,
    decks: Query<(), With<Deck>>,
    mut hits: ResMut<crate::projectile::NetHits>,
    (gear, status): (Res<crate::gear::Gear>, Res<crate::moon::MoonStatus>),
    driven: Query<(), With<RemoteDriven>>,
) {
    if net.role == Role::Single || net.sock.is_none() {
        hits.0.clear();
        return;
    }
    // Where our shots hit (so the others' copies stop there too).
    for (id, at, n, flesh) in hits.0.drain(..) {
        if std::env::var_os("BTF_NETLOG").is_some() {
            info!("net: our shot {id} hit at {at}");
        }
        net.send_all(&W::new(K_HIT).u8(net.me).u16(id).v3(at + origin.0).v3(n).u8(flesh as u8).0, None);
    }
    let Ok((p, parent, pgt, ptf)) = player.single() else { return };
    let deck = parent.parent();
    let ship = crate::player::vessel_of(deck, &is_ship, &parents);
    let flying = ship.filter(|_| p.flying());
    let t = now(&time);
    if t < net.next_send {
        return;
    }
    net.next_send = t + 1.0 / RATE;
    // Where we are: on a ship's deck (deck frame), or in the universe.
    let (hash, di, pos) = match ship.and_then(|s| ships.get(s).ok().map(|v| (s, v.0))) {
        Some((s, v)) => (name_hash(v.name), deck_index(deck, s, &kids, &decks), ptf.translation),
        None => (0, 0, pgt.translation() + origin.0),
    };
    if std::env::var_os("BTF_NETLOG").is_some() {
        info!("net: sending state as {} to {:?} ({} peers)", net.me, net.host, net.peers.len());
    }
    let flags = (p.mode == Mode::Piloting) as u8 | (*crate::player::SUITED.lock().unwrap() as u8) << 1;
    let w = write_look(W::new(K_STATE).u8(net.me).u32(hash).u8(di).v3(pos).f32(p.body_yaw).u8(flags), *body, &look);
    let w = write_mimic(w, &crate::player::Mimic::of(p, &gear, status.player_dead_t > 0.0));
    // (Out of any ship, on a world's ground say, the body's whole turn in
    // the universe: which way is up there, and which way it faces. The yaw
    // alone is in the ground patch's own frame.)
    let frame = frames.get(deck).map(|g| g.rotation()).unwrap_or_default();
    let w = w.q(frame * Quat::from_rotation_y(p.body_yaw));
    net.send_all(&w.0, None);
    // And the ship we're flying.
    if let Some((f, (v, gt, sh, _))) = flying.and_then(|f| ships.get(f).ok().map(|s| (f, s))) {
        let (_, rot, tr) = gt.to_scale_rotation_translation();
        // Docked at a port: where the port is, and where in it the clamps
        // hold the ship (so the others' copies dock there too).
        let port = sh.docked.then(|| parents.get(f).ok().map(|c| c.parent())).flatten().filter(|o| ports.contains(*o));
        let (owner_at, hold) = match (port, berth.get(f)) {
            (Some(o), Ok((tf, motion))) => (frames.get(o).map(|g| g.translation() + origin.0).unwrap_or_default(), motion.map(|m| m.to).unwrap_or(*tf)),
            _ => (Vec3::ZERO, Transform::IDENTITY),
        };
        let flags = sh.docked as u8 | (sh.dampers as u8) << 1 | (sh.braking as u8) << 2 | (port.is_some() as u8) << 3;
        let w = W::new(K_SHIP).u8(net.me).u32(name_hash(v.name)).v3(tr + origin.0).q(rot).v3(sh.vel).v3(sh.ang_vel).v3(sh.thrust).v3(sh.rot_cmd).u8(flags).v3(owner_at).v3(hold.translation).q(hold.rotation);
        net.send_all(&w.0, None);
        // Docked to a ship nobody else is flying: we move it (pushing it from
        // ours), so we say where it is too.
        if sh.docked {
            let mut at = f;
            for _ in 0..8 {
                let Ok(p) = parents.get(at) else { break };
                at = p.parent();
                if let Ok((rv, rgt, rs, _)) = ships.get(at) {
                    if !rs.docked && !driven.contains(at) {
                        let (_, rot, tr) = rgt.to_scale_rotation_translation();
                        let flags = (rs.dampers as u8) << 1;
                        let w = W::new(K_SHIP).u8(net.me).u32(name_hash(rv.name)).v3(tr + origin.0).q(rot).v3(rs.vel).v3(rs.ang_vel).v3(Vec3::ZERO).v3(Vec3::ZERO).u8(flags).v3(Vec3::ZERO).v3(Vec3::ZERO).q(Quat::IDENTITY);
                        net.send_all(&w.0, None);
                    }
                    if !rs.docked {
                        break;
                    }
                }
            }
        }
    }
}

/// Tell the others we're going.
fn goodbye(mut exit: MessageReader<AppExit>, net: Res<Net>) {
    if exit.read().next().is_some() && net.role != Role::Single {
        net.send_all(&W::new(K_BYE).u8(net.me).0, None);
    }
}

// ---------------------------------------------------------------------------
// The network panel and the status line.

#[derive(Resource)]
pub struct Panel {
    pub open: bool,
    field: String,
    note: String,
}

#[derive(Component)]
struct PanelRoot;
#[derive(Component)]
struct PanelText;
#[derive(Component)]
struct StatusText;
#[derive(Component, Clone, Copy)]
enum PanelButton {
    Single,
    Host,
    Join,
}

const AMBER: Color = Color::srgb(1.0, 0.68, 0.22);
const AMBER_DIM: Color = Color::srgba(1.0, 0.68, 0.22, 0.55);
const BUTTON: Color = Color::srgba(1.0, 0.68, 0.22, 0.08);
const BUTTON_HOVER: Color = Color::srgba(1.0, 0.68, 0.22, 0.25);

fn spawn_ui(mut commands: Commands) {
    let button = |label: &str, b: PanelButton| {
        (
            Button,
            b,
            Node { width: px(220), height: px(34), justify_content: JustifyContent::Center, align_items: AlignItems::Center, border: UiRect::all(px(1)), ..default() },
            BorderColor::all(AMBER_DIM),
            BackgroundColor(BUTTON),
            children![(Text::new(label), TextFont { font_size: 16.0, ..default() }, TextColor(AMBER))],
        )
    };
    commands
        .spawn((
            PanelRoot,
            Node { position_type: PositionType::Absolute, width: percent(100), height: percent(100), justify_content: JustifyContent::Center, align_items: AlignItems::Center, ..default() },
            BackgroundColor(Color::srgba(0.0, 0.0, 0.0, 0.55)),
            GlobalZIndex(110),
            Visibility::Hidden,
        ))
        .with_children(|root| {
            root.spawn((
                Node { flex_direction: FlexDirection::Column, padding: UiRect::all(px(24)), row_gap: px(10), border: UiRect::all(px(1)), width: px(520), align_items: AlignItems::Center, ..default() },
                BorderColor::all(AMBER_DIM),
                BackgroundColor(Color::srgba(0.02, 0.02, 0.03, 0.94)),
            ))
            .with_children(|p| {
                p.spawn((Text::new("BTF // PLAY"), TextFont { font_size: 26.0, ..default() }, TextColor(AMBER)));
                p.spawn(button("SINGLE PLAYER", PanelButton::Single));
                p.spawn(button("HOST A GAME", PanelButton::Host));
                p.spawn((Text::new(""), TextFont { font_size: 16.0, ..default() }, TextColor(AMBER), PanelText, Node { margin: UiRect::vertical(px(6)), ..default() }));
                p.spawn(button("JOIN THAT ADDRESS", PanelButton::Join));
            });
        });
    commands.spawn((
        Text::new(""),
        TextFont { font_size: 14.0, ..default() },
        TextColor(AMBER),
        StatusText,
        Node { position_type: PositionType::Absolute, top: px(6), left: percent(40), ..default() },
        GlobalZIndex(90),
    ));
}

/// Typing the address to join, and the panel's own keys.
fn panel_input(mut panel: ResMut<Panel>, mut typed: MessageReader<KeyboardInput>, mut keys: ResMut<ButtonInput<KeyCode>>, mut menu: ResMut<crate::settings::Menu>) {
    menu.net = panel.open;
    if !panel.open {
        typed.clear();
        return;
    }
    for k in typed.read() {
        if !k.state.is_pressed() {
            continue;
        }
        match &k.logical_key {
            bevy::input::keyboard::Key::Character(c) => {
                for ch in c.chars() {
                    if (ch.is_ascii_alphanumeric() || ".:-[]".contains(ch)) && panel.field.len() < 60 {
                        panel.field.push(ch);
                    }
                }
            }
            bevy::input::keyboard::Key::Backspace => {
                panel.field.pop();
            }
            _ => {}
        }
    }
    // (The game sees no keys while it's up.)
    keys.reset_all();
}

#[allow(clippy::type_complexity)]
fn panel_ui(
    mut panel: ResMut<Panel>,
    mut net: ResMut<Net>,
    mut menu: ResMut<crate::settings::Menu>,
    mut root: Single<&mut Visibility, With<PanelRoot>>,
    mut text: Single<&mut Text, With<PanelText>>,
    mut buttons: Query<(&Interaction, &PanelButton, &mut BackgroundColor), Changed<Interaction>>,
    mut exit: MessageWriter<AppExit>,
    keys: Res<ButtonInput<KeyCode>>,
) {
    // The ESC menu's MULTIPLAYER button.
    if std::mem::take(&mut menu.open_net) {
        panel.open = true;
        menu.open = false;
    }
    if std::mem::take(&mut menu.esc_net) {
        panel.open = false;
        menu.just_closed = true;
    }
    root.set_if_neq(if panel.open { Visibility::Inherited } else { Visibility::Hidden });
    if !panel.open {
        return;
    }
    let _ = keys;
    let shown = format!("ADDRESS TO JOIN:  {}_\n{}", panel.field, panel.note);
    if text.0 != shown {
        text.0 = shown;
    }
    for (i, b, mut bg) in &mut buttons {
        bg.0 = if *i == Interaction::None { BUTTON } else { BUTTON_HOVER };
        if *i != Interaction::Pressed {
            continue;
        }
        match b {
            PanelButton::Single => panel.open = false,
            PanelButton::Host => {
                if net.role == Role::Host {
                    panel.open = false;
                    continue;
                }
                match open_host(PORT) {
                    Ok(s) => {
                        net.role = Role::Host;
                        net.sock = Some(s);
                        net.status = format!("HOSTING ON PORT {PORT}  ({})", local_addresses());
                        panel.open = false;
                    }
                    Err(e) => panel.note = format!("COULD NOT HOST: {e}"),
                }
            }
            PanelButton::Join => {
                let addr = panel.field.trim().to_string();
                if addr.is_empty() {
                    panel.note = "TYPE THE HOST'S ADDRESS FIRST".into();
                    continue;
                }
                // Joining builds the host's universe: start again on it.
                let Ok(exe) = std::env::current_exe() else { continue };
                let args: Vec<String> = std::env::args().skip(1).filter(|a| a != "--host").collect();
                match std::process::Command::new(exe).args(args).arg("--join").arg(&addr).spawn() {
                    Ok(_) => {
                        exit.write(AppExit::Success);
                    }
                    Err(e) => panel.note = format!("COULD NOT RESTART TO JOIN: {e}"),
                }
            }
        }
    }
}

/// This machine's address, as others on the network would see it (best
/// guess: the one a route out would use).
fn local_addresses() -> String {
    UdpSocket::bind(("0.0.0.0", 0))
        .and_then(|s| {
            s.connect(("192.0.2.1", 9))?;
            s.local_addr()
        })
        .map(|a| a.ip().to_string())
        .unwrap_or_else(|_| "?".into())
}

fn status_ui(net: Res<Net>, mut text: Single<&mut Text, With<StatusText>>, remotes: Query<&Remote>) {
    let s = match net.role {
        Role::Single if net.status.is_empty() => String::new(),
        Role::Single => net.status.clone(),
        Role::Host => format!("{}  //  {} JOINED", net.status, net.peers.len()),
        Role::Client => format!("{}  //  {} OTHERS HERE", net.status, remotes.iter().count()),
    };
    if text.0 != s {
        text.0 = s;
    }
}
