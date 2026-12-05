//! Shared combat plumbing: health pools, hit spheres that rays can strike,
//! and a damage queue everyone writes to.

use bevy::prelude::*;

pub struct CombatPlugin;

impl Plugin for CombatPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<DamageQueue>()
            .init_resource::<HurtFlash>()
            .init_resource::<Attacks>()
            .add_systems(PostUpdate, apply_damage.in_set(DamageSet).before(TransformSystems::Propagate));
    }
}

#[derive(Component)]
pub struct Health {
    pub hp: f32,
    pub max: f32,
    /// Seconds since last hit (counts up).
    pub since_hit: f32,
}

impl Health {
    pub fn new(max: f32) -> Self {
        Self { hp: max, max, since_hit: 99.0 }
    }
    pub fn alive(&self) -> bool {
        self.hp > 0.0
    }
}

/// Whatever is out to kill you right now, for guns set to fire on their
/// own: (position, velocity, size), world space.
#[derive(Resource, Default)]
pub struct Threats(pub Vec<(Vec3, Vec3, f32)>);

/// A sphere (at this entity's global position) that belongs to `owner`.
#[derive(Component)]
pub struct HitSphere {
    pub radius: f32,
    pub owner: Entity,
}

#[derive(Resource, Default)]
pub struct DamageQueue(pub Vec<(Entity, f32)>);

/// Who hit whom this frame: (victim, attacker, amount). Cleared after damage
/// is applied; read by whatever cares about grudges.
#[derive(Resource, Default)]
pub struct Attacks(pub Vec<(Entity, Entity, f32)>);

/// Damage is applied in this set (PostUpdate). Reroute or inspect hits before it.
#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub struct DamageSet;

/// A hit sphere around a whole ship's hull. Only rounds flying in open space
/// test against these, never rounds fired inside the ship.
#[derive(Component)]
pub struct HullSphere;

/// Red screen flash when you get hurt (0..1), read by the HUD.
#[derive(Resource, Default)]
pub struct HurtFlash(pub f32);

fn apply_damage(time: Res<Time>, mut queue: ResMut<DamageQueue>, mut attacks: ResMut<Attacks>, mut q: Query<&mut Health>) {
    attacks.0.clear();
    for mut h in &mut q {
        h.since_hit += time.delta_secs();
    }
    for (e, amount) in queue.0.drain(..) {
        if let Ok(mut h) = q.get_mut(e) {
            if h.alive() {
                h.hp = (h.hp - amount).max(0.0);
                h.since_hit = 0.0;
            }
        }
    }
}

/// Nearest hit sphere along a world-space ray: (owner, distance).
pub fn ray_spheres<'a>(
    origin: Vec3,
    dir: Vec3,
    max: f32,
    spheres: impl Iterator<Item = (&'a HitSphere, &'a GlobalTransform)>,
    skip: Option<Entity>,
) -> Option<(Entity, f32)> {
    let mut best: Option<(Entity, f32)> = None;
    for (s, gt) in spheres {
        if Some(s.owner) == skip {
            continue;
        }
        let r = s.radius * gt.scale().max_element();
        let oc = origin - gt.translation();
        if oc.length_squared() < r * r {
            // Fired from inside (point blank): it's a hit.
            if best.is_none_or(|(_, bt)| bt > 0.0) {
                best = Some((s.owner, 0.0));
            }
            continue;
        }
        let b = oc.dot(dir);
        let disc = b * b - (oc.length_squared() - r * r);
        if disc < 0.0 {
            continue;
        }
        let t = -b - disc.sqrt();
        if t > 0.0 && t < max && best.is_none_or(|(_, bt)| t < bt) {
            best = Some((s.owner, t));
        }
    }
    best
}
