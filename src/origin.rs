//! Floating origin. Positions are 32-bit floats: tens of kilometres out (on
//! the planets, at the wreck) every vertex rounds to a millimetre-scale grid,
//! and a gun 30 cm from your eye visibly boils. So the world is kept shifted
//! so that you're always within a kilometre of (0, 0, 0): when you stray
//! further, everything at the top level moves back by whole kilometres.
//! [`Origin`] is where render-space zero sits in the universe; add it to a
//! render-space position for the true universe coordinates.

use bevy::{prelude::*, transform::TransformSystems};

#[derive(Resource, Default, Clone, Copy)]
pub struct Origin(pub Vec3);

impl Origin {
    /// A fixed universe position (a constant) in today's render space.
    pub fn here(&self, universe: Vec3) -> Vec3 {
        universe - self.0
    }
}

pub struct OriginPlugin;

impl Plugin for OriginPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Origin>().add_systems(PostUpdate, recentre.after(TransformSystems::Propagate));
    }
}

const STEP: f32 = 1000.0;

pub(crate) fn recentre(
    mut origin: ResMut<Origin>,
    mut roots: Query<&mut Transform, Without<ChildOf>>,
    mut globals: Query<&mut GlobalTransform, Without<crate::player::PlayerCamera>>,
    mut cams: Query<&mut GlobalTransform, With<crate::player::PlayerCamera>>,
    mut traffic: Query<&mut crate::universe::Traffic>,
) {
    let Some(p) = cams.iter().next().map(|g| g.translation()) else { return };
    if p.abs().max_element() < STEP {
        return;
    }
    // Whole kilometres, so the offset itself stays exact.
    let shift = (p / STEP).round() * STEP;
    for mut t in &mut roots {
        t.translation -= shift;
    }
    // Shift the already-propagated globals too, so nothing sees a half-moved
    // world before the next propagation.
    let mv = |g: &mut GlobalTransform| {
        let mut a = g.affine();
        a.translation -= bevy::math::Vec3A::from(shift);
        *g = GlobalTransform::from(a);
    };
    for mut g in &mut globals {
        mv(&mut g);
    }
    for mut g in &mut cams {
        mv(&mut g);
    }
    for mut t in &mut traffic {
        t.shift(-shift);
    }
    origin.0 += shift;
}
