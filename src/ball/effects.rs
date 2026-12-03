//! Visual flair for the ball: a translucent flash where it is kicked, and a trail of fading
//! spheres behind it while it moves fast, from white when slower to fuchsia when faster.

use bevy::ecs::entity::EntityHashMap;
use bevy::light::NotShadowCaster;
use avian3d::prelude::LinearVelocity;
use bevy::prelude::*;

use super::{Ball, BALL_RADIUS};
use crate::physics::Kicked;

/// How long a kick flash takes to fade away, in seconds.
const FLASH_SECONDS: f32 = 0.25;
/// Flash radius when it appears, as a fraction of the ball radius.
const FLASH_START_SCALE: f32 = 0.3;
/// Flash radius when it has faded, as a fraction of the ball radius.
const FLASH_END_SCALE: f32 = 1.4;
/// Colour of the flash.
const FLASH_COLOR: Color = Color::srgb(1.0, 0.95, 0.8);
/// Opacity of the flash from the hardest kick.
const FLASH_MAX_ALPHA: f32 = 0.7;
/// Opacity of the flash from the softest kick.
const FLASH_MIN_ALPHA: f32 = 0.15;
/// Kick speed gain, in m/s, that gives a flash of full opacity.
const FLASH_FULL_SPEED_GAIN: f32 = 1.5;
/// Shortest time between flashes on the same ball, so a ball held against a wall or dribbled
/// (which is kicked every frame) doesn't fill the screen with flashes.
const FLASH_COOLDOWN_SECONDS: f32 = 0.2;

/// Ball speed, in m/s, below which no trail is left, so dribbling and rolling stay clean.
const TRAIL_MIN_SPEED: f32 = 1.0;
/// Ball speed, in m/s, at which the trail is fully opaque and fully `TRAIL_FAST_COLOR`.
const TRAIL_FULL_SPEED: f32 = 2.5;
/// Distance between trail spheres, in world units. Spacing by distance keeps the trail even
/// at any frame rate.
const TRAIL_SPACING: f32 = 0.025;
/// Most trail spheres dropped in one frame, so a long hitch can't flood the scene.
const TRAIL_MAX_PER_FRAME: u32 = 8;
/// How long a trail sphere takes to fade away, in seconds.
const TRAIL_SECONDS: f32 = 0.3;
/// Trail sphere radius when it appears, as a fraction of the ball radius.
const TRAIL_START_SCALE: f32 = 0.7;
/// Opacity of a trail sphere when the ball is at `TRAIL_FULL_SPEED`.
const TRAIL_MAX_ALPHA: f32 = 0.6;
/// Trail colour at `TRAIL_MIN_SPEED`.
const TRAIL_SLOW_COLOR: Color = Color::WHITE;
/// Trail colour at `TRAIL_FULL_SPEED` and above.
const TRAIL_FAST_COLOR: Color = Color::srgb(1., 0.643, 1.);

/// Plugin for the ball's visual effects.
pub struct BallEffectsPlugin;

impl Plugin for BallEffectsPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, setup_flash_mesh)
            .add_systems(Update, (
                spawn_kick_flashes,
                fade_kick_flashes,
                spawn_trail,
                fade_trail,
            ));
    }
}

/// Mesh shared by all kick flashes: a unit sphere scaled per flash.
#[derive(Resource)]
struct FlashMesh(Handle<Mesh>);

/// A fading sphere left where the ball was kicked.
#[derive(Component)]
struct KickFlash {
    /// Time since the flash appeared.
    timer: Timer,
    /// Opacity the flash started at.
    alpha: f32,
}

/// A fading, shrinking sphere left behind a fast ball.
#[derive(Component)]
struct TrailSphere {
    /// Time since the sphere appeared.
    timer: Timer,
    /// Opacity the sphere started at.
    alpha: f32,
}

/// Creates the shared flash mesh.
fn setup_flash_mesh(mut commands: Commands, mut meshes: ResMut<Assets<Mesh>>) {
    commands.insert_resource(FlashMesh(meshes.add(Sphere::new(1.0).mesh().uv(16, 12))));
}

/// Spawns a flash at the point of each ball kick, brighter for harder kicks.
fn spawn_kick_flashes(
    mut commands: Commands,
    mut kicks: MessageReader<Kicked>,
    time: Res<Time>,
    mut last_flash: Local<EntityHashMap<f32>>,
    balls: Query<(), With<Ball>>,
    flash_mesh: Res<FlashMesh>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let now = time.elapsed_secs();
    for kick in kicks.read() {
        if !balls.contains(kick.entity) {
            continue;
        }
        if last_flash.get(&kick.entity).is_some_and(|&t| now - t < FLASH_COOLDOWN_SECONDS) {
            continue;
        }
        last_flash.insert(kick.entity, now);

        let strength = (kick.speed_gain / FLASH_FULL_SPEED_GAIN).clamp(0.0, 1.0);
        let alpha = FLASH_MIN_ALPHA.lerp(FLASH_MAX_ALPHA, strength);
        // Each flash has its own material so it can fade on its own.
        let material = materials.add(StandardMaterial {
            base_color: FLASH_COLOR.with_alpha(alpha),
            alpha_mode: AlphaMode::Blend,
            unlit: true,
            ..default()
        });
        commands.spawn((
            Name::new("Kick flash"),
            KickFlash { timer: Timer::from_seconds(FLASH_SECONDS, TimerMode::Once), alpha },
            Mesh3d(flash_mesh.0.clone()),
            MeshMaterial3d(material),
            Transform::from_translation(kick.point)
                .with_scale(Vec3::splat(BALL_RADIUS * FLASH_START_SCALE)),
            NotShadowCaster,
        ));
    }
}

/// Grows and fades each kick flash, then removes it.
fn fade_kick_flashes(
    mut commands: Commands,
    time: Res<Time>,
    mut flashes: Query<(Entity, &mut KickFlash, &mut Transform, &MeshMaterial3d<StandardMaterial>)>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    for (entity, mut flash, mut transform, material) in &mut flashes {
        flash.timer.tick(time.delta());
        if flash.timer.is_finished() {
            commands.entity(entity).despawn();
            continue;
        }
        let t = flash.timer.fraction();
        // Ease out: grow fast at first, then settle.
        let grow = 1.0 - (1.0 - t) * (1.0 - t);
        transform.scale = Vec3::splat(BALL_RADIUS * FLASH_START_SCALE.lerp(FLASH_END_SCALE, grow));
        if let Some(mut material) = materials.get_mut(&material.0) {
            material.base_color.set_alpha(flash.alpha * (1.0 - t));
        }
    }
}
/// Drops spheres behind each fast-moving ball, evenly spaced along its path. Each sphere keeps the
/// colour it was dropped with, set by the ball's speed at that moment.
fn spawn_trail(
    mut commands: Commands,
    balls: Query<(Entity, &Transform, &LinearVelocity), With<Ball>>,
    mut last_drop: Local<EntityHashMap<Vec3>>,
    flash_mesh: Res<FlashMesh>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    last_drop.retain(|ball, _| balls.contains(*ball));
    for (ball, transform, velocity) in &balls {
        let now = transform.translation;
        let speed = velocity.length();
        if speed < TRAIL_MIN_SPEED {
            // Start afresh next time, rather than filling the gap since the ball slowed down.
            last_drop.insert(ball, now);
            continue;
        }
        let from = *last_drop.entry(ball).or_insert(now);
        let gap = now - from;
        let drops = ((gap.length() / TRAIL_SPACING) as u32).min(TRAIL_MAX_PER_FRAME);
        if drops == 0 {
            continue;
        }

        let strength = ((speed - TRAIL_MIN_SPEED) / (TRAIL_FULL_SPEED - TRAIL_MIN_SPEED)).clamp(0.0, 1.0);
        let alpha = TRAIL_MAX_ALPHA * strength.max(0.2);
        let color = TRAIL_SLOW_COLOR.mix(&TRAIL_FAST_COLOR, strength).with_alpha(alpha);
        for i in 1..=drops {
            let point = from + gap.normalize_or_zero() * TRAIL_SPACING * i as f32;
            // Each sphere has its own material so it can fade on its own.
            let material = materials.add(StandardMaterial {
                base_color: color,
                alpha_mode: AlphaMode::Blend,
                unlit: true,
                ..default()
            });
            commands.spawn((
                Name::new("Ball trail"),
                TrailSphere { timer: Timer::from_seconds(TRAIL_SECONDS, TimerMode::Once), alpha },
                Mesh3d(flash_mesh.0.clone()),
                MeshMaterial3d(material),
                Transform::from_translation(point)
                    .with_scale(Vec3::splat(BALL_RADIUS * TRAIL_START_SCALE)),
                NotShadowCaster, // Trail sphere are unlit, no extra lighting or shadows.
            ));
        }
        // Skip ahead to the ball if the drops were capped, so the trail doesn't lag behind.
        let reached = if drops == TRAIL_MAX_PER_FRAME {
            now
        } else {
            from + gap.normalize_or_zero() * TRAIL_SPACING * drops as f32
        };
        last_drop.insert(ball, reached);
    }
}

/// Shrinks and fades each trail sphere, then removes it.
fn fade_trail(
    mut commands: Commands,
    time: Res<Time>,
    mut spheres: Query<(Entity, &mut TrailSphere, &mut Transform, &MeshMaterial3d<StandardMaterial>)>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    for (entity, mut sphere, mut transform, material) in &mut spheres {
        sphere.timer.tick(time.delta());
        if sphere.timer.is_finished() {
            commands.entity(entity).despawn();
            continue;
        }
        let left = 1.0 - sphere.timer.fraction();
        transform.scale = Vec3::splat(BALL_RADIUS * TRAIL_START_SCALE * left);
        if let Some(mut material) = materials.get_mut(&material.0) {
            material.base_color.set_alpha(sphere.alpha * left);
        }
    }
}
