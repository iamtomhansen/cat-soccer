//! The game overlay UI, giving feedback to the user.

use bevy::prelude::*;
use touchy::prelude::*;

use crate::goal::{GoalScored, Score};

/// Gap between the top of the screen and the score.
const SCORE_TOP_MARGIN: f32 = 12.0;
/// Words before the number of goals.
const SCORE_LABEL: &str = "";
/// How long the score flashes after a goal, in seconds.
const SCORE_FLASH_SECONDS: f32 = 0.9;
/// Times the flash runs through the whole rainbow.
const SCORE_FLASH_CYCLES: f32 = 2.0;
/// Saturation and lightness of the rainbow colours.
const SCORE_FLASH_SATURATION: f32 = 0.9;
const SCORE_FLASH_LIGHTNESS: f32 = 0.6;
/// How much bigger the score pops at the start of the flash, as a fraction of its size.
const SCORE_FLASH_POP: f32 = 1.0;

const WELCOME_WIDTH: f32 = 400.0;
const WELCOME_TITLE: &str = "Meow";
const WELCOME_BODY: &[&str] = &[
    "Cat soccer physics demo!",
    "Press and hold for virtual joystick.",
];

/// The welcome card that is shown at the start of the game.
#[derive(Component)]
struct WelcomeCard;

/// The text showing the number of goals scored.
#[derive(Component)]
struct ScoreText;

/// A rainbow flash on the score text after a goal.
#[derive(Component)]
struct ScoreFlash {
    /// Time since the goal.
    timer: Timer,
    /// The text's colour before the flash, restored when it ends.
    rest_color: Color,
}

/// The plugin that sets up and runs the HUD.
pub struct HudPlugin;

impl Plugin for HudPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, (setup_hud, setup_score))
            .add_systems(Update, (update_score, start_score_flash, run_score_flash).chain());
    }
}

/// Startup system to spawn the HUD (just a welcome card for now).
fn setup_hud(mut commands: Commands) {
    commands
        .spawn((WelcomeCard, UiLayer::Overlay, Column, Card))
        .node(|node| node.width = px(WELCOME_WIDTH))
        .with_children(|card| {
            card.heading(WELCOME_TITLE);
            for line in WELCOME_BODY {
                card.text(*line);
            }
            card.row(|row| {
                row.spacer();
                row.button(ButtonConfig::new("Explore"))
                    .observe(close_welcome);
            });
        });
}

/// Startup system to spawn the score at the top centre of the screen.
///
/// Every node ignores the pointer, so a press on the score still starts the joystick beneath it.
fn setup_score(mut commands: Commands) {
    commands
        .spawn((
            UiLayer::Screen,
            Node {
                position_type: PositionType::Absolute,
                top: px(SCORE_TOP_MARGIN),
                left: px(0.0),
                right: px(0.0),
                justify_content: JustifyContent::Center,
                ..default()
            },
            Pickable::IGNORE,
        ))
        .with_children(|bar| {
            bar.spawn((Node::default(), Card, Pickable::IGNORE))
                .with_children(|card| {
                    card.heading(score_words(0)).insert((ScoreText, Pickable::IGNORE));
                });
        });
}

/// Shows the latest score whenever it changes.
fn update_score(score: Res<Score>, mut texts: Query<&mut Text, With<ScoreText>>) {
    if !score.is_changed() {
        return;
    }
    for mut text in &mut texts {
        text.0 = score_words(score.0);
    }
}

/// Starts the score's rainbow flash on each goal. Driven by `GoalScored` rather than `Score`
/// changes, so the flash marks a goal, not any change to the number (such as a reset).
fn start_score_flash(
    mut commands: Commands,
    mut scored: MessageReader<GoalScored>,
    texts: Query<(Entity, &TextColor, Option<&ScoreFlash>), With<ScoreText>>,
) {
    if scored.read().count() == 0 {
        return;
    }
    for (entity, color, flash) in &texts {
        // A goal mid-flash restarts it, keeping the colour from before the first flash.
        let rest_color = flash.map_or(color.0, |flash| flash.rest_color);
        commands.entity(entity).insert(ScoreFlash {
            timer: Timer::from_seconds(SCORE_FLASH_SECONDS, TimerMode::Once),
            rest_color,
        });
    }
}

/// Cycles the flashing score through the rainbow, fading back to its own colour, with a pop in
/// size that settles as it goes.
fn run_score_flash(
    mut commands: Commands,
    time: Res<Time>,
    mut texts: Query<(Entity, &mut ScoreFlash, &mut TextColor, &mut UiTransform)>,
) {
    for (entity, mut flash, mut color, mut transform) in &mut texts {
        flash.timer.tick(time.delta());
        if flash.timer.is_finished() {
            color.0 = flash.rest_color;
            transform.scale = Vec2::ONE;
            commands.entity(entity).remove::<ScoreFlash>();
            continue;
        }
        let t = flash.timer.fraction();
        let hue = (t * SCORE_FLASH_CYCLES * 360.0) % 360.0;
        let rainbow = Color::hsl(hue, SCORE_FLASH_SATURATION, SCORE_FLASH_LIGHTNESS);
        // Ease out: full rainbow and full pop at the goal, settling back by the end.
        let fade = (1.0 - t) * (1.0 - t);
        color.0 = flash.rest_color.mix(&rainbow, fade);
        transform.scale = Vec2::splat(1.0 + SCORE_FLASH_POP * fade);
    }
}

/// What the score text reads for `goals` goals.
fn score_words(goals: u32) -> String {
    format!("{SCORE_LABEL}{goals}")
}

/// Toggle the welcome card.
fn close_welcome(
    _: On<Activate>,
    query: Query<Entity, With<WelcomeCard>>,
    mut commands: Commands,
) {
    for entity in &query {
        commands.entity(entity).despawn();
    }
}