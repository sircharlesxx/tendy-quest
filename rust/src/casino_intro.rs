//! Casino entrance cutscene (Level 3): plays on the real casino floor every time the crew comes
//! down the Pub 217 stairwell (`spiral_intro.rs` sets `PlayerStats::casino_intro_pending`), or with
//! `?casino_intro=1`.
//!
//! The wooden stairwell door on the south wall (`casino.rs`, `CasinoEntranceDoor`) swings open and
//! Stan, TJ, Nate, Glenn and Derek file out onto the red carpet. The hooded, bearded sage (same rig
//! as Pub 217, now with a green lantern on his staff) walks up and welcomes them, sets the quest
//! (8 tarot cards unlock the Stargate Coaster guardian) and grants 1,000 Tendy Wendies of free
//! play, then walks toward the centre Blackjack table and fades away. Hold Enter / Start to skip.
//!
//! While it runs, `PlayerStats::casino_intro_playing` keeps player input, HUD, prompts, weapons,
//! the pause menu and the follow camera off. The door stays locked afterwards: walking up to it
//! only shows a hint.

use std::collections::HashMap;
use std::f32::consts::PI;

use bevy::prelude::*;

use crate::audio::{is_voice_speaking, play_sfx, set_touch_playing, speak_voice, stop_voice};
use crate::casino::{CasinoEntranceDoor, CASINO_LEVEL_ORIGIN};
use crate::player::Player;
use crate::state::{CameraOrbit, GameState, LevelEntity, PlayerStats};
use crate::ui::HudOverlay;

pub struct CasinoIntroPlugin;

impl Plugin for CasinoIntroPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<CasinoIntroState>()
            .add_systems(
                Update,
                (update_casino_intro, locked_door_hint).run_if(in_state(GameState::CasinoPlay)),
            )
            .add_systems(OnExit(GameState::CasinoPlay), exit_casino_intro);
    }
}

/// (speaker, line, voice profile, minimum seconds). Empty lines are action-only beats.
const BEATS: [(&str, &str, &str, f32); 13] = [
    ("", "", "", 5.6), // door opens, the crew files out
    ("", "", "", 3.4), // the sage approaches
    ("MYSTERIOUS SAGE", "Welcome, travelers... to the Tendy Palace Casino.", "sage", 3.2),
    ("MYSTERIOUS SAGE", "Many have descended those stairs. Few have ever climbed back out.", "sage", 3.8),
    ("MYSTERIOUS SAGE", "Scattered across this floor lie eight tarot cards, lost long ago to the House.", "sage", 4.2),
    ("MYSTERIOUS SAGE", "Find all eight. Bring them together... and the path to the Stargate Coaster shall open.", "sage", 4.6),
    ("MYSTERIOUS SAGE", "But the Coaster does not carry the unworthy. A guardian waits there. Defeat it, and you may leave this place.", "sage", 5.4),
    ("MYSTERIOUS SAGE", "Heed me well. Nothing here is as it seems. Smiles hide teeth... and the House always watches.", "sage", 5.0),
    ("MYSTERIOUS SAGE", "Take this. One thousand Tendy Wendies in free play from an old friend. Spend them wisely.", "sage", 4.6),
    ("MYSTERIOUS SAGE", "The cards are calling. Go forth.", "sage", 2.8),
    ("MYSTERIOUS SAGE", "I would recommend starting at Billary Clinton's poker table. Two cards can be uncovered there.", "sage", 4.4),
    ("MYSTERIOUS SAGE", "The eye in the sky is always watching.", "sage", 3.4),
    ("", "", "", 4.4), // the sage walks toward the Blackjack table and fades out
];
const APPROACH_BEAT: usize = 1;
const GIFT_BEAT: usize = 8;
const FADE_BEAT: usize = 12;
const FREE_PLAY_TW: u32 = 1000;

/// Character scale on the casino floor (matches the dealers: `city_body_scale(1.8)`).
const S: f32 = 1.224;
/// Where each of the crew stops on the carpet (casino-local): Stan, TJ, Nate, Glenn, Derek.
const CREW_SPOTS: [Vec3; 5] = [
    Vec3::new(0.0, 0.0, 15.2),
    Vec3::new(-1.4, 0.0, 15.9),
    Vec3::new(1.4, 0.0, 15.9),
    Vec3::new(-2.6, 0.0, 16.8),
    Vec3::new(2.6, 0.0, 16.8),
];
const DOOR_Z: f32 = 21.4;
const CREW_START_T: f32 = 0.9;
const CREW_STAGGER: f32 = 0.6;
const WALK_SPEED: f32 = 2.2;
const SAGE_START: Vec3 = Vec3::new(0.0, 0.0, 4.0);
const SAGE_STOP: Vec3 = Vec3::new(0.0, 0.0, 12.6);
const SAGE_EXIT: Vec3 = Vec3::new(0.0, 0.0, 5.0);
const FADE_SECS: f32 = 0.45;

#[derive(Resource, Default)]
struct CasinoIntroState {
    started: bool,
    beat: usize,
    beat_t: f32,
    t: f32,
    granted: bool,
    /// Seconds into the closing fade to black (then back to gameplay).
    ending: Option<f32>,
    door_hint_shown: bool,
    /// We paused `Time<Virtual>` for the scene (so we only unpause what we paused).
    paused_game: bool,
}

#[derive(Component, Clone, Copy, PartialEq, Eq)]
enum IntroActor {
    Crew(usize),
    Sage,
}

#[derive(Component)]
struct IntroUi;

#[derive(Component)]
struct IntroCard;

#[derive(Component)]
struct IntroSpeaker;

#[derive(Component)]
struct IntroLine;

#[derive(Component)]
struct IntroFade;

fn local(p: Vec3) -> Vec3 {
    CASINO_LEVEL_ORIGIN + p
}

/// Crew member `i`'s position and walking flag at scene time `t` (walking out of the door).
fn crew_pose(i: usize, t: f32) -> Option<(Vec3, bool)> {
    let start = CREW_START_T + i as f32 * CREW_STAGGER;
    if t < start {
        return None;
    }
    let from = Vec3::new(CREW_SPOTS[i].x * 0.25, 0.0, DOOR_Z);
    let to = CREW_SPOTS[i];
    let dist = from.distance(to);
    let u = ((t - start) * WALK_SPEED / dist).min(1.0);
    Some((from.lerp(to, u), u < 1.0))
}

/// Camera (position, look-at, fov) for a beat, in casino-local space.
fn shot(beat: usize, bt: f32) -> (Vec3, Vec3, f32) {
    match beat {
        0 => (Vec3::new(0.0, 3.0, 9.6), Vec3::new(0.0, 1.8, 19.5), 0.78),
        1 => (Vec3::new(6.2, 3.0, 13.4), Vec3::new(0.0, 1.6, 13.6), 0.74),
        FADE_BEAT => (Vec3::new(0.0, 3.4, 19.4), Vec3::new(0.0, 1.5, 6.0), 0.74),
        b => {
            let sage_head = SAGE_STOP + Vec3::Y * 2.15;
            let push = (bt * 0.04).min(0.25);
            match b % 3 {
                // Medium close-up on the sage, from beside the crew
                2 => (Vec3::new(-1.3, 2.3, 14.6 - push), sage_head, 0.62),
                // Over Stan's shoulder
                0 => (Vec3::new(0.85, 2.7, 16.4 - push), sage_head, 0.66),
                // Wide two-shot from the side
                _ => (Vec3::new(6.0, 3.1, 14.0), Vec3::new(0.0, 1.6, 14.0), 0.74),
            }
        }
    }
}

#[allow(clippy::too_many_arguments, clippy::type_complexity, clippy::too_many_lines)]
fn update_casino_intro(
    mut commands: Commands,
    time: Res<Time<Real>>,
    asset_server: Res<AssetServer>,
    mut st: ResMut<CasinoIntroState>,
    mut stats: ResMut<PlayerStats>,
    mut orbit: ResMut<CameraOrbit>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut actor_q: Query<(Entity, &IntroActor, &mut Transform, &mut Visibility), Without<Camera3d>>,
    mut door_q: Query<&mut Transform, (With<CasinoEntranceDoor>, Without<IntroActor>, Without<Camera3d>)>,
    mut cam_q: Query<(&mut Transform, &mut Projection), (With<Camera3d>, Without<IntroActor>, Without<Player>)>,
    mut player_q: Query<(&mut Transform, &mut Visibility), (With<Player>, Without<IntroActor>, Without<Camera3d>, Without<CasinoEntranceDoor>)>,
    mut hud_q: Query<&mut Visibility, (With<HudOverlay>, Without<IntroActor>, Without<Player>)>,
    mut virtual_time: ResMut<Time<Virtual>>,
    (ui_q, mut card_q, mut spk_q, mut line_q, mut fade_q): (
        Query<Entity, With<IntroUi>>,
        Query<&mut Node, With<IntroCard>>,
        Query<&mut Text, (With<IntroSpeaker>, Without<IntroLine>)>,
        Query<&mut Text, (With<IntroLine>, Without<IntroSpeaker>)>,
        Query<&mut BackgroundColor, With<IntroFade>>,
    ),
    (children_q, mat_q, mut light_q, mut fade_orig): (
        Query<&Children>,
        Query<&MeshMaterial3d<StandardMaterial>>,
        Query<&mut PointLight>,
        Local<HashMap<Entity, f32>>,
    ),
) {
    // Keep running through the closing fade-in even after control has been handed back
    if !stats.casino_intro_playing && st.ending.is_none() {
        return;
    }
    let dt = time.delta_secs().min(0.05);

    if !st.started {
        *st = CasinoIntroState { started: true, ..default() };
        fade_orig.clear();
        spawn_actors(&mut commands, &asset_server, &mut meshes, &mut materials);
        spawn_ui(&mut commands);
        crate::skip::set_inline_cutscene(true);
        set_touch_playing(false);
        // The game world pauses behind the scene (the scene runs on real time)
        if !virtual_time.is_paused() {
            virtual_time.pause();
            st.paused_game = true;
        }
        for mut v in &mut hud_q {
            *v = Visibility::Hidden;
        }
        for (_, mut v) in &mut player_q {
            *v = Visibility::Hidden;
        }
        if let Ok((mut c_tf, _)) = cam_q.get_single_mut() {
            let (p, l, _) = shot(0, 0.0);
            *c_tf = Transform::from_translation(local(p)).looking_at(local(l), Vec3::Y);
        }
        return;
    }

    // Skip: pay the gift if it hasn't been paid yet, then wrap up
    if crate::skip::skipping() && st.ending.is_none() {
        stop_voice();
        st.ending = Some(0.0);
    }

    // ---- Closing fade: to black, hand control back, fade in ----
    if let Some(f) = st.ending {
        let f = f + dt;
        st.ending = Some(f);
        if !st.granted {
            grant_free_play(&mut stats, &mut st);
        }
        let alpha = if f < FADE_SECS {
            f / FADE_SECS
        } else {
            1.0 - ((f - FADE_SECS) / FADE_SECS).min(1.0)
        };
        for mut bg in &mut fade_q {
            bg.0 = Color::srgba(0.0, 0.0, 0.0, alpha.clamp(0.0, 1.0));
        }
        if f >= FADE_SECS && actor_q.iter().next().is_some() {
            // Fully black: clear the scene and put Stan where he stood on the carpet
            for (e, ..) in &actor_q {
                commands.entity(e).despawn_recursive();
            }
            for mut c in &mut card_q {
                c.display = Display::None;
            }
            // The door shuts behind them (it's locked from this side)
            for mut d_tf in &mut door_q {
                d_tf.rotation = Quat::IDENTITY;
            }
            let spot = local(CREW_SPOTS[0]);
            for (mut p_tf, mut v) in &mut player_q {
                p_tf.translation = spot;
                p_tf.rotation = Quat::IDENTITY;
                *v = Visibility::Visible;
            }
            orbit.yaw = 0.0;
            orbit.follow_pos = spot;
            orbit.last_player_pos = spot;
            orbit.snap_follow = true;
            if let Ok((mut c_tf, _)) = cam_q.get_single_mut() {
                c_tf.translation = spot + Vec3::new(0.0, 4.4, 8.6);
                c_tf.look_at(spot + Vec3::new(0.0, 2.0, -4.0), Vec3::Y);
            }
            for mut v in &mut hud_q {
                *v = Visibility::Inherited;
            }
            stats.casino_intro_playing = false;
            crate::skip::set_inline_cutscene(false);
            set_touch_playing(true);
            if st.paused_game {
                st.paused_game = false;
                virtual_time.unpause();
            }
            stats.hint_text = format!(
                "FIND THE 8 LOST TAROT CARDS! The Sage granted you {} TW of free play.",
                FREE_PLAY_TW
            );
            stats.hint_bump = stats.hint_bump.wrapping_add(1);
        }
        if f >= FADE_SECS * 2.0 {
            for e in &ui_q {
                commands.entity(e).despawn_recursive();
            }
            st.ending = None;
            st.started = false;
        }
        return;
    }

    st.t += dt;
    st.beat_t += dt;
    let (t, bt, beat) = (st.t, st.beat_t, st.beat);

    // ---- Advance beats ----
    let (_, line, _, min_t) = BEATS[beat];
    let line_done = line.is_empty() || !is_voice_speaking() || bt >= 14.0;
    if bt >= min_t && line_done {
        if beat + 1 >= BEATS.len() {
            st.ending = Some(0.0);
            return;
        }
        st.beat += 1;
        st.beat_t = 0.0;
        let (spk, line, voice, _) = BEATS[st.beat];
        if !line.is_empty() {
            speak_voice(line, voice);
        }
        if st.beat == GIFT_BEAT {
            grant_free_play(&mut stats, &mut st);
        }
        for mut c in &mut card_q {
            c.display = if line.is_empty() { Display::None } else { Display::Flex };
        }
        for mut txt in &mut spk_q {
            txt.0 = spk.to_string();
        }
        for mut txt in &mut line_q {
            txt.0 = format!("\"{}\"", line);
        }
        return;
    }

    // ---- Door swings open into the casino ----
    for mut d_tf in &mut door_q {
        let u = (t / 1.1).clamp(0.0, 1.0);
        let e = u * u * (3.0 - 2.0 * u);
        d_tf.rotation = Quat::from_rotation_y(1.45 * e);
    }

    // ---- Actors ----
    for (root, actor, mut tf, mut vis) in &mut actor_q {
        match *actor {
            IntroActor::Crew(i) => {
                let Some((p, walking)) = crew_pose(i, t) else {
                    *vis = Visibility::Hidden;
                    continue;
                };
                *vis = Visibility::Inherited;
                let bob = if walking { (t * 9.0 + i as f32).sin().abs() * 0.06 } else { 0.0 };
                tf.translation = local(p) + Vec3::Y * bob;
            }
            IntroActor::Sage => {
                let (p, yaw, walking) = match beat {
                    0 => (SAGE_START, 0.0, false),
                    APPROACH_BEAT => {
                        let u = (bt / BEATS[APPROACH_BEAT].3).min(1.0);
                        (SAGE_START.lerp(SAGE_STOP, u), 0.0, u < 1.0)
                    }
                    FADE_BEAT => {
                        let u = (bt / BEATS[FADE_BEAT].3).min(1.0);
                        (SAGE_STOP.lerp(SAGE_EXIT, u), PI, true)
                    }
                    _ => (SAGE_STOP, 0.0, false),
                };
                let bob = if walking { (t * 7.0).sin().abs() * 0.05 } else { 0.0 };
                tf.translation = local(p) + Vec3::Y * bob;
                tf.rotation = Quat::from_rotation_y(yaw);
                *vis = Visibility::Inherited;
                if beat == FADE_BEAT {
                    let fade = 1.0 - (bt / (BEATS[FADE_BEAT].3 * 0.9)).clamp(0.0, 1.0);
                    fade_sage(root, fade, &children_q, &mat_q, &mut materials, &mut light_q, &mut fade_orig);
                }
            }
        }
    }

    // ---- Camera ----
    if let Ok((mut c_tf, mut proj)) = cam_q.get_single_mut() {
        let (p, l, fov) = shot(beat, bt);
        let k = 1.0 - (-3.5 * dt).exp();
        let want = local(p);
        c_tf.translation = c_tf.translation.lerp(want, k);
        let goal = Transform::from_translation(c_tf.translation).looking_at(local(l), Vec3::Y).rotation;
        c_tf.rotation = c_tf.rotation.slerp(goal, k);
        if let Projection::Perspective(ref mut pp) = *proj {
            pp.fov += (fov - pp.fov) * k;
        }
    }
}

fn grant_free_play(stats: &mut PlayerStats, st: &mut CasinoIntroState) {
    st.granted = true;
    stats.add_tendy_wendies(FREE_PLAY_TW);
    play_sfx("slot_jackpot");
}

/// Fades the sage (every material and light in his rig) to `fade` (1 = solid, 0 = gone).
fn fade_sage(
    root: Entity,
    fade: f32,
    children_q: &Query<&Children>,
    mat_q: &Query<&MeshMaterial3d<StandardMaterial>>,
    materials: &mut Assets<StandardMaterial>,
    light_q: &mut Query<&mut PointLight>,
    orig: &mut HashMap<Entity, f32>,
) {
    for e in children_q.iter_descendants(root) {
        if let Ok(m) = mat_q.get(e) {
            if let Some(mat) = materials.get_mut(&m.0) {
                mat.alpha_mode = AlphaMode::Blend;
                mat.base_color.set_alpha(fade);
                let base = *orig.entry(e).or_insert_with(|| mat.emissive.red.max(mat.emissive.green));
                if base > 0.0 {
                    let scale = fade * base / mat.emissive.red.max(mat.emissive.green).max(1e-4);
                    mat.emissive = mat.emissive * scale;
                }
            }
        }
        if let Ok(mut l) = light_q.get_mut(e) {
            let base = *orig.entry(e).or_insert(l.intensity);
            l.intensity = base * fade;
        }
    }
}

fn spawn_actors(
    commands: &mut Commands,
    asset_server: &AssetServer,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
) {
    let hidden = |i: usize| (LevelEntity, IntroActor::Crew(i), Visibility::Hidden);
    // Stan (glTF hero faces -Z, i.e. into the casino)
    commands.spawn((
        hidden(0),
        SceneRoot(asset_server.load("models/plaid_hero.glb#Scene0")),
        Transform::from_translation(local(Vec3::new(0.0, 0.0, DOOR_Z))).with_scale(Vec3::splat(S * 1.24)),
    ));
    // TJ, Nate, Glenn, Derek (procedural rigs face +Z, so turn them to face into the casino)
    let face_in = Quat::from_rotation_y(PI);
    let rig_tf = |s: f32| {
        Transform::from_translation(local(Vec3::new(0.0, 0.0, DOOR_Z))).with_rotation(face_in).with_scale(Vec3::splat(s))
    };
    commands
        .spawn((hidden(1), rig_tf(S)))
        .with_children(|p| crate::tj::spawn_tj_rig(p, meshes, materials, false, false));
    let nate_mats = crate::nate::make_nate_materials(materials);
    commands
        .spawn((hidden(2), rig_tf(S)))
        .with_children(|p| crate::nate::spawn_nate_rig(p, meshes, &nate_mats, false));
    let glenn_mats = crate::glenn::make_glenn_materials(materials);
    commands
        .spawn((hidden(3), rig_tf(S * 0.95)))
        .with_children(|p| crate::glenn::spawn_glenn_rig(p, meshes, &glenn_mats));
    let derek_mats = crate::derek::make_derek_materials(materials);
    commands
        .spawn((hidden(4), rig_tf(S)))
        .with_children(|p| crate::derek::spawn_derek_rig(p, meshes, &derek_mats, false));
    // The sage, now with his green lantern
    commands
        .spawn((
            LevelEntity,
            IntroActor::Sage,
            Transform::from_translation(local(SAGE_START)).with_scale(Vec3::splat(S * 1.05)),
            Visibility::Inherited,
        ))
        .with_children(|s| crate::pub_portal::spawn_sage_rig(s, meshes, materials, true));
}

/// Letterbox bar, dialogue card (same look as the Pub 217 cutscene) and a fade layer.
fn spawn_ui(commands: &mut Commands) {
    commands
        .spawn((
            IntroUi,
            Node {
                position_type: PositionType::Absolute,
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                flex_direction: FlexDirection::Column,
                justify_content: JustifyContent::SpaceBetween,
                align_items: AlignItems::Center,
                ..default()
            },
            GlobalZIndex(940),
        ))
        .with_children(|root| {
            root.spawn((
                Node {
                    width: Val::Percent(100.0),
                    height: Val::Percent(7.5),
                    ..default()
                },
                BackgroundColor(Color::BLACK),
            ));
            root.spawn(Node {
                width: Val::Percent(100.0),
                flex_direction: FlexDirection::Column,
                align_items: AlignItems::Center,
                padding: UiRect::bottom(Val::Px(22.0)),
                ..default()
            })
            .with_children(|bot| {
                bot.spawn((
                    IntroCard,
                    Node {
                        width: Val::Percent(88.0),
                        max_width: Val::Px(820.0),
                        flex_direction: FlexDirection::Column,
                        padding: UiRect::all(Val::Px(14.0)),
                        row_gap: Val::Px(5.0),
                        border: UiRect::all(Val::Px(2.0)),
                        display: Display::None,
                        ..default()
                    },
                    BackgroundColor(Color::srgba(0.08, 0.04, 0.09, 0.90)),
                    BorderColor(Color::srgb(0.98, 0.78, 0.28)),
                    BorderRadius::all(Val::Px(12.0)),
                ))
                .with_children(|card| {
                    card.spawn((
                        IntroSpeaker,
                        Text::new(""),
                        TextFont { font_size: 14.0, ..default() },
                        TextColor(Color::srgb(0.55, 1.0, 0.55)),
                    ));
                    card.spawn((
                        IntroLine,
                        Text::new(""),
                        TextFont { font_size: 16.0, ..default() },
                        TextColor(Color::WHITE),
                    ));
                });
            });
            root.spawn((
                IntroFade,
                Node {
                    position_type: PositionType::Absolute,
                    width: Val::Percent(100.0),
                    height: Val::Percent(100.0),
                    ..default()
                },
                BackgroundColor(Color::srgba(0.0, 0.0, 0.0, 0.0)),
            ));
        });
}

/// The stairwell door is locked: walking up to it just says so.
fn locked_door_hint(
    mut st: ResMut<CasinoIntroState>,
    mut stats: ResMut<PlayerStats>,
    player_q: Query<&Transform, With<Player>>,
) {
    if stats.casino_intro_playing {
        return;
    }
    let Ok(p_tf) = player_q.get_single() else {
        return;
    };
    let p = p_tf.translation - CASINO_LEVEL_ORIGIN;
    let near = p.z > 19.0 && p.x.abs() < 3.0;
    if near && !st.door_hint_shown {
        stats.hint_text = "The stairwell door is locked tight. The only way out is the Stargate Coaster...".to_string();
        stats.hint_bump = stats.hint_bump.wrapping_add(1);
    }
    st.door_hint_shown = near;
}

/// Leaving the casino mid-scene (e.g. a network warp) must not leave input locked.
fn exit_casino_intro(
    mut st: ResMut<CasinoIntroState>,
    mut stats: ResMut<PlayerStats>,
    mut virtual_time: ResMut<Time<Virtual>>,
) {
    if st.paused_game {
        st.paused_game = false;
        virtual_time.unpause();
    }
    if stats.casino_intro_playing {
        stats.casino_intro_playing = false;
        crate::skip::set_inline_cutscene(false);
        set_touch_playing(true);
    }
    st.started = false;
    st.ending = None;
}
