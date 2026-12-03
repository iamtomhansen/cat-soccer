//! Dribbling: a narrow, invisible box just in front of the cat's nose that grips the ball.
//!
//! While the ball's centre is inside the box, its velocity is pulled towards the box's own velocity
//! at that spot, separately along each of the cat's two ground axes:
//! - Sideways (left-right): when the cat turns, its nose sweeps sideways and drags the ball along,
//!   so the cat can work a ball off a wall. When the cat holds still, a ball rolling across its
//!   nose is slowed. A weak spring also pulls the ball towards the centre of the nose.
//! - Forwards (along the heading): drag only, no spring. A cat chasing a ball slows it to its own
//!   pace, and a cat receiving a ball can trap it instead of letting it hit its face. This is
//!   paused briefly after each kick, so the cat doesn't brake its own kicks.

use avian3d::prelude::*;
use bevy::ecs::entity::EntityHashMap;
use bevy::prelude::*;

use super::movement::CatMotion;
use super::Cat;
use crate::ball::{Ball, BALL_RADIUS};
use crate::model::ModelBounds;
use crate::physics::Kicked;

/// Width of the dribble box, as a fraction of the cat's own width.
const DRIBBLE_WIDTH_FRACTION: f32 = 0.75;
/// How far the dribble box reaches forward from the cat's nose, in ball radii. The centre of a
/// ball touching the nose is one radius away, so this must be more than 1.
const DRIBBLE_REACH_RADII: f32 = 2.5;
/// How quickly the ball's sideways speed matches the nose's, per second. Higher grips harder;
/// lower makes the cat clumsier. `0` turns dribbling off.
const DRIBBLE_GRIP: f32 = 20.0;
/// Stiffness of the spring pulling the ball towards the centre of the nose, per second squared.
/// `0` turns the spring off.
const DRIBBLE_SPRING: f32 = 30.0;
/// How quickly the ball's forward speed matches the nose's, per second, to trap or slow it.
/// Higher traps harder; `0` turns it off.
const DRIBBLE_TRAP: f32 = 10.0;
/// Seconds after a kick during which the trap leaves the kicked ball alone.
const KICK_GRACE_SECONDS: f32 = 0.3;

/// Plugin that lets the cat steer, slow and trap the ball with its nose.
pub struct CatDribblePlugin;

impl Plugin for CatDribblePlugin {
    fn build(&self, app: &mut App) {
        // FixedUpdate runs just before the physics step, so the grip is applied once per step.
        // Kicks are recorded in Update, where they are sent, so none are missed between steps.
        app.init_resource::<LastKicks>()
            .add_systems(Update, record_kicks)
            .add_systems(FixedUpdate, dribble);
    }
}

/// When each ball was last kicked, in virtual seconds.
#[derive(Resource, Default)]
struct LastKicks(EntityHashMap<f32>);

/// Records the time of each kick, so the trap can leave freshly kicked balls alone.
fn record_kicks(
    mut kicks: MessageReader<Kicked>,
    time: Res<Time<Virtual>>,
    mut last: ResMut<LastKicks>,
) {
    for kick in kicks.read() {
        last.0.insert(kick.entity, time.elapsed_secs());
    }
}

/// Grips balls in each cat's dribble box, pulling their speed towards the nose's along each axis.
fn dribble(
    time: Res<Time>,
    virtual_time: Res<Time<Virtual>>,
    last_kicks: Res<LastKicks>,
    cats: Query<(&Transform, &CatMotion, &ModelBounds), With<Cat>>,
    mut balls: Query<(Entity, &Position, &mut LinearVelocity), With<Ball>>,
) {
    let dt = time.delta_secs();
    if dt <= 0.0 {
        return;
    }
    // Fraction of each speed difference removed this step; independent of step length.
    let grip = 1.0 - (-DRIBBLE_GRIP * dt).exp();
    let trap = 1.0 - (-DRIBBLE_TRAP * dt).exp();
    let now = virtual_time.elapsed_secs();

    for (cat, motion, bounds) in &cats {
        // The cat looks along its local -Z, so its nose is the bounds' -Z face and +X is its right.
        let half_width = bounds.half_extents.x * DRIBBLE_WIDTH_FRACTION;
        let nose = bounds.center.z - bounds.half_extents.z;
        let reach = BALL_RADIUS * DRIBBLE_REACH_RADII;
        let top = bounds.center.y + bounds.half_extents.y;
        let right = (cat.rotation * Vec3::X).with_y(0.0).normalize_or_zero();
        let forward = (cat.rotation * Vec3::NEG_Z).with_y(0.0).normalize_or_zero();

        for (ball, position, mut velocity) in &mut balls {
            let offset = position.0 - cat.translation;
            let local = cat.rotation.inverse() * offset;
            let inside = local.x.abs() <= half_width
                && local.z <= nose
                && local.z >= nose - reach
                && local.y <= top;
            if !inside {
                continue;
            }

            // Velocity of the box at the ball: the cat's walk plus the sweep from its turning.
            let sweep = Vec3::Y * motion.yaw_rate;
            let box_velocity = motion.velocity + sweep.cross(offset.with_y(0.0));

            let slip = velocity.0 - box_velocity;

            let sideways = -slip.dot(right) * grip - DRIBBLE_SPRING * local.x * dt;
            velocity.0 += right * sideways;

            let kicked = last_kicks.0.get(&ball).is_some_and(|&t| now - t < KICK_GRACE_SECONDS);
            if !kicked {
                velocity.0 -= forward * slip.dot(forward) * trap;
            }
        }
    }
}
