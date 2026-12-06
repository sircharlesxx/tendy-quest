//! Casino tarot quest (Level 3): the eight tarot cards the sage speaks of in the entrance
//! cutscene (`casino_intro.rs`). Each card is an inventory item (`assets/data/items.json`,
//! `tarot_*`), won once, and handed over with a short cutscene:
//!
//! - **3 Card Poker (Billary):** a flush wins The Magician, a straight wins The Fool (a straight
//!   flush counts as both), whether or not Pair Plus was played. The first one gets "I feel your
//!   pain...", the second "You have defeated me...".
//! - **Blackjack (Chillary):** a natural Blackjack wins Wheel of Fortune, winning a double down
//!   wins The Emperor. First: "You little bastard...", second: "You've uncovered another tarot card."
//! - **Sydney's Sweeney Slot:** three blondes across the centre (Sweeney's Jackpot, boosted to
//!   1 in 20 spins until found) wins The Star, with a jackpot party: coins from every machine,
//!   strobing lights, a champagne waitress floating by, celebrating patrons and confetti.
//! - The Devil, The Tower and The Moon exist in the catalog but aren't obtainable yet.
//!
//! The games raise `TarotTrigger`s through `casino::CasinoTarotLink`; this module turns new ones
//! into `DiscoverItem` events and plays the scenes. While a scene runs,
//! `PlayerStats::tarot_scene_playing` freezes the table controls and station camera.

use std::collections::{HashSet, VecDeque};
use std::f32::consts::TAU;

use bevy::prelude::*;

use crate::audio::{is_voice_speaking, play_sfx, speak_voice, stop_voice};
use crate::casino::{
    dealer_head_world, slot_cab_world, spawn_coin_burst, CasinoArt, CasinoFxAssets, CasinoTarotLink,
    CasinoUiRoot, TarotTrigger, POKER_TABLE, SYDNEY_CAB,
};
use crate::inventory::{DiscoverItem, Equipment};
use crate::state::{GameState, LevelEntity, PlayerStats};

pub struct TarotPlugin;

impl Plugin for TarotPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<TarotScenes>()
            .add_systems(
                Update,
                (process_tarot_triggers, run_tarot_scene, animate_party)
                    .chain()
                    .run_if(in_state(GameState::CasinoPlay)),
            )
            .add_systems(OnExit(GameState::CasinoPlay), reset_tarot_scenes);
    }
}

/// Item ids in `items.json`, in `CasinoArt::tarot_cards` order.
pub const TAROT_CARDS: [&str; 8] = [
    "tarot_magician",
    "tarot_fool",
    "tarot_wheel_of_fortune",
    "tarot_emperor",
    "tarot_star",
    "tarot_devil",
    "tarot_tower",
    "tarot_moon",
];
const MAGICIAN: usize = 0;
const FOOL: usize = 1;
const WHEEL: usize = 2;
const EMPEROR: usize = 3;
const STAR: usize = 4;

const BILLARY_FIRST: &str = "I feel your pain... take this, for safe keeping.";
const BILLARY_SECOND: &str =
    "You have defeated me. I am no match for your Viking prowess. You may take this card too. Use it bravely, for Odin is watching!";
const CHILLARY_FIRST: &str = "You little bastard, you'd do well to watch yourself. The eye is watching... take this.";
const CHILLARY_SECOND: &str = "You've uncovered another tarot card.";
const SWEENEY_LINE: &str = "You found a tarot card in Sweeney's slot! Congratulations!!";

/// Seconds after the winning hand before the scene starts (so the result is seen first).
const START_DELAY: f32 = 1.4;
const SWEENEY_SECS: f32 = 7.5;

#[derive(Clone, Copy)]
enum Who {
    Billary,
    Chillary { table: usize },
    Sweeney,
}

#[derive(Clone, Copy)]
struct Scene {
    who: Who,
    card: usize,
    line: &'static str,
}

#[derive(Resource, Default)]
struct TarotScenes {
    queue: VecDeque<Scene>,
    current: Option<(Scene, f32)>,
    delay: f32,
    /// Cards awarded this session (guards against repeat triggers before the inventory updates).
    awarded: HashSet<usize>,
    party_t: f32,
}

#[derive(Component)]
struct TarotOverlay;

#[derive(Component)]
struct TarotCardImage;

/// Sweeney party actors: 0 = waitress (floats in a circle), 1.. = jumping patrons.
#[derive(Component)]
struct PartyActor {
    idx: usize,
    center: Vec3,
}

#[derive(Component)]
struct Confetti {
    vel: Vec3,
    spin: Vec3,
    life: f32,
}

#[derive(Component)]
struct PartyLight(usize);

fn card_for(t: TarotTrigger) -> usize {
    match t {
        TarotTrigger::PokerFlush => MAGICIAN,
        TarotTrigger::PokerStraight => FOOL,
        TarotTrigger::BlackjackNatural => WHEEL,
        TarotTrigger::BlackjackDoubleWin => EMPEROR,
        TarotTrigger::SweeneyJackpot => STAR,
    }
}

fn found(eq: &Equipment, scenes: &TarotScenes, card: usize) -> bool {
    scenes.awarded.contains(&card) || eq.has_discovered(TAROT_CARDS[card])
}

/// Turns new tarot triggers into inventory discoveries and queued hand-over scenes.
fn process_tarot_triggers(
    mut link: ResMut<CasinoTarotLink>,
    mut scenes: ResMut<TarotScenes>,
    eq: Res<Equipment>,
    mut discover: EventWriter<DiscoverItem>,
) {
    link.sweeney_found = found(&eq, &scenes, STAR);
    if link.queue.is_empty() {
        return;
    }
    let triggers: Vec<TarotTrigger> = link.queue.drain(..).collect();
    for t in triggers {
        let card = card_for(t);
        if found(&eq, &scenes, card) {
            continue;
        }
        scenes.awarded.insert(card);
        discover.send(DiscoverItem(TAROT_CARDS[card].to_string()));
        let scene = match card {
            MAGICIAN | FOOL => {
                let both = found(&eq, &scenes, MAGICIAN) && found(&eq, &scenes, FOOL);
                Scene {
                    who: Who::Billary,
                    card,
                    line: if both { BILLARY_SECOND } else { BILLARY_FIRST },
                }
            }
            WHEEL | EMPEROR => {
                let both = found(&eq, &scenes, WHEEL) && found(&eq, &scenes, EMPEROR);
                Scene {
                    who: Who::Chillary { table: link.bj_table },
                    card,
                    line: if both { CHILLARY_SECOND } else { CHILLARY_FIRST },
                }
            }
            _ => Scene {
                who: Who::Sweeney,
                card,
                line: SWEENEY_LINE,
            },
        };
        if scenes.queue.is_empty() && scenes.current.is_none() {
            scenes.delay = START_DELAY;
        }
        scenes.queue.push_back(scene);
    }
    link.sweeney_found = found(&eq, &scenes, STAR);
}

#[allow(clippy::too_many_arguments, clippy::type_complexity, clippy::too_many_lines)]
fn run_tarot_scene(
    mut commands: Commands,
    time: Res<Time<Real>>,
    mut scenes: ResMut<TarotScenes>,
    mut stats: ResMut<PlayerStats>,
    art: Option<Res<CasinoArt>>,
    fx: Option<Res<CasinoFxAssets>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut cam_q: Query<(&mut Transform, &mut Projection), With<Camera3d>>,
    mut casino_ui_q: Query<&mut Visibility, With<CasinoUiRoot>>,
    overlay_q: Query<Entity, With<TarotOverlay>>,
    mut card_img_q: Query<&mut Node, With<TarotCardImage>>,
    party_q: Query<Entity, Or<(With<PartyActor>, With<PartyLight>)>>,
) {
    let (Some(art), Some(fx)) = (art, fx) else {
        return;
    };
    let dt = time.delta_secs().min(0.05);

    // ---- Start the next queued scene ----
    if scenes.current.is_none() {
        if scenes.queue.is_empty() {
            return;
        }
        if scenes.delay > 0.0 {
            scenes.delay -= dt;
            return;
        }
        let scene = scenes.queue.pop_front().expect("checked non-empty");
        scenes.current = Some((scene, 0.0));
        scenes.party_t = 0.0;
        stats.tarot_scene_playing = true;
        crate::skip::set_inline_cutscene(true);
        for mut v in &mut casino_ui_q {
            *v = Visibility::Hidden;
        }
        let (speaker, voice, portrait) = match scene.who {
            Who::Billary => ("BILLARY CLINTON", "billary", Some(art.billary_portrait.clone())),
            Who::Chillary { .. } => ("CHILLARY CLINTON", "chillary", Some(art.chillary_portrait.clone())),
            Who::Sweeney => ("NARRATOR", "narrator", None),
        };
        spawn_overlay(&mut commands, speaker, scene.line, portrait, art.tarot_cards[scene.card].clone());
        speak_voice(scene.line, voice);
        if matches!(scene.who, Who::Sweeney) {
            spawn_party(&mut commands, &mut meshes, &mut materials);
            play_sfx("slot_jackpot");
            play_sfx("coin_win");
        } else {
            play_sfx("card_flip");
        }
        return;
    }

    let (scene, t) = scenes.current.expect("checked some");
    let t = t + dt;
    scenes.current = Some((scene, t));

    // ---- Tarot card pops onto the screen ----
    let pop = {
        let u = ((t - 0.3) / 0.45).clamp(0.0, 1.0);
        let over = 1.0 + 0.18 * (u * std::f32::consts::PI).sin();
        u * over
    };
    for mut node in &mut card_img_q {
        node.width = Val::Px(120.0 * pop);
        node.height = Val::Px(192.0 * pop);
    }

    // ---- Camera ----
    let (cam_pos, look, fov) = match scene.who {
        Who::Billary | Who::Chillary { .. } => {
            let table = match scene.who {
                Who::Chillary { table } => table,
                _ => POKER_TABLE,
            };
            let (head, rot) = dealer_head_world(table);
            let push = (t * 0.05).min(0.3);
            (head + rot * Vec3::new(0.35, 0.05, 1.9 - push), head - Vec3::Y * 0.08, 0.6)
        }
        Who::Sweeney => {
            let (cp, cr) = slot_cab_world(SYDNEY_CAB);
            let center = cp + cr * Vec3::new(0.0, 1.6, 2.0);
            let a = t * 0.45;
            (center + Vec3::new(a.cos() * 6.0, 2.2, a.sin() * 6.0), center, 0.8)
        }
    };
    if let Ok((mut c_tf, mut proj)) = cam_q.get_single_mut() {
        let k = 1.0 - (-4.0 * dt).exp();
        c_tf.translation = c_tf.translation.lerp(cam_pos, k);
        let goal = Transform::from_translation(c_tf.translation).looking_at(look, Vec3::Y).rotation;
        c_tf.rotation = c_tf.rotation.slerp(goal, k);
        if let Projection::Perspective(ref mut p) = *proj {
            p.fov += (fov - p.fov) * k;
        }
    }

    // ---- Sweeney jackpot party: coins erupt from every machine ----
    if matches!(scene.who, Who::Sweeney) {
        scenes.party_t += dt;
        if scenes.party_t >= 0.55 {
            scenes.party_t = 0.0;
            let seed = (t * 1000.0) as u32;
            for cab in 0..8 {
                let (cp, cr) = slot_cab_world(cab);
                spawn_coin_burst(&mut commands, &fx, cp + cr * Vec3::new(0.0, 2.6, 0.9), cr, 7, seed + cab as u32 * 13);
            }
            if (t as u32) % 2 == 0 {
                play_sfx("coin_win");
            }
            spawn_confetti(&mut commands, &mut meshes, &mut materials, seed);
        }
    }

    // ---- End: voice finished (and minimum time), or skipped ----
    let min_t = if matches!(scene.who, Who::Sweeney) { SWEENEY_SECS } else { 3.5 };
    let done = crate::skip::skipping() || (t >= min_t && !is_voice_speaking()) || t >= 14.0;
    if !done {
        return;
    }
    stop_voice();
    for e in &overlay_q {
        commands.entity(e).despawn_recursive();
    }
    for e in &party_q {
        commands.entity(e).despawn_recursive();
    }
    scenes.current = None;
    scenes.delay = 0.4;
    if scenes.queue.is_empty() {
        stats.tarot_scene_playing = false;
        crate::skip::set_inline_cutscene(false);
        for mut v in &mut casino_ui_q {
            *v = Visibility::Inherited;
        }
    } else {
        // Next scene (e.g. a straight flush wins both poker cards): re-arm skip for it
        crate::skip::set_inline_cutscene(false);
    }
}

fn spawn_overlay(commands: &mut Commands, speaker: &str, line: &str, portrait: Option<Handle<Image>>, card: Handle<Image>) {
    commands
        .spawn((
            TarotOverlay,
            LevelEntity,
            Node {
                position_type: PositionType::Absolute,
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                flex_direction: FlexDirection::Column,
                justify_content: JustifyContent::SpaceBetween,
                align_items: AlignItems::Center,
                ..default()
            },
            GlobalZIndex(945),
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
            // The tarot card, popping in at the centre
            root.spawn(Node {
                flex_grow: 1.0,
                width: Val::Percent(100.0),
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                ..default()
            })
            .with_children(|mid| {
                mid.spawn((
                    TarotCardImage,
                    ImageNode::new(card),
                    Node {
                        width: Val::Px(0.0),
                        height: Val::Px(0.0),
                        ..default()
                    },
                ));
            });
            root.spawn(Node {
                width: Val::Percent(100.0),
                flex_direction: FlexDirection::Column,
                align_items: AlignItems::Center,
                padding: UiRect::bottom(Val::Px(22.0)),
                ..default()
            })
            .with_children(|bot| {
                bot.spawn((
                    Node {
                        width: Val::Percent(88.0),
                        max_width: Val::Px(820.0),
                        flex_direction: FlexDirection::Row,
                        align_items: AlignItems::Center,
                        column_gap: Val::Px(12.0),
                        padding: UiRect::all(Val::Px(14.0)),
                        border: UiRect::all(Val::Px(2.0)),
                        ..default()
                    },
                    BackgroundColor(Color::srgba(0.08, 0.04, 0.09, 0.90)),
                    BorderColor(Color::srgb(0.98, 0.78, 0.28)),
                    BorderRadius::all(Val::Px(12.0)),
                ))
                .with_children(|card_box| {
                    if let Some(p) = portrait {
                        card_box.spawn((
                            ImageNode::new(p),
                            Node {
                                width: Val::Px(56.0),
                                height: Val::Px(56.0),
                                border: UiRect::all(Val::Px(2.0)),
                                ..default()
                            },
                            BorderColor(Color::srgb(0.98, 0.78, 0.24)),
                        ));
                    }
                    card_box
                        .spawn(Node {
                            flex_direction: FlexDirection::Column,
                            row_gap: Val::Px(5.0),
                            flex_shrink: 1.0,
                            ..default()
                        })
                        .with_children(|col| {
                            col.spawn((
                                Text::new(speaker),
                                TextFont { font_size: 14.0, ..default() },
                                TextColor(Color::srgb(1.0, 0.84, 0.30)),
                            ));
                            col.spawn((
                                Text::new(format!("\"{}\"", line)),
                                TextFont { font_size: 16.0, ..default() },
                                TextColor(Color::WHITE),
                            ));
                        });
                });
            });
        });
}

/// Champagne waitress, three celebrating patrons and strobing party lights around Sweeney's slot.
fn spawn_party(commands: &mut Commands, meshes: &mut Assets<Mesh>, materials: &mut Assets<StandardMaterial>) {
    let (cp, cr) = slot_cab_world(SYDNEY_CAB);
    let front = cp + cr * Vec3::new(0.0, 0.0, 2.4);
    let tray_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.85, 0.85, 0.88),
        metallic: 0.9,
        perceptual_roughness: 0.25,
        ..default()
    });
    let champagne = materials.add(StandardMaterial {
        base_color: Color::srgba(1.0, 0.88, 0.45, 0.8),
        emissive: LinearRgba::rgb(0.6, 0.45, 0.1),
        alpha_mode: AlphaMode::Blend,
        ..default()
    });
    let scale = 1.224;
    // Waitress with a tray of champagne flutes (style 0: platinum blonde)
    commands
        .spawn((
            LevelEntity,
            PartyActor { idx: 0, center: front },
            Transform::from_translation(front).with_scale(Vec3::splat(scale)),
            Visibility::default(),
        ))
        .with_children(|w| {
            crate::pub_portal::spawn_attractive_woman_rig(w, meshes, materials, 0, 0);
            w.spawn((
                Mesh3d(meshes.add(Cylinder::new(0.22, 0.02))),
                MeshMaterial3d(tray_mat.clone()),
                Transform::from_xyz(0.38, 1.45, 0.2),
            ))
            .with_children(|tray| {
                for (x, z) in [(-0.09_f32, -0.05_f32), (0.08, -0.06), (0.0, 0.09)] {
                    tray.spawn((
                        Mesh3d(meshes.add(Cylinder::new(0.025, 0.16))),
                        MeshMaterial3d(champagne.clone()),
                        Transform::from_xyz(x, 0.09, z),
                    ));
                }
            });
        });
    // Celebrating patrons
    for i in 1..4 {
        let offset = cr * Vec3::new(-2.2 + (i as f32 - 1.0) * 2.2, 0.0, 3.6);
        commands
            .spawn((
                LevelEntity,
                PartyActor { idx: i, center: cp + offset },
                Transform::from_translation(cp + offset)
                    .with_rotation(cr * Quat::from_rotation_y(std::f32::consts::PI))
                    .with_scale(Vec3::splat(scale)),
                Visibility::default(),
            ))
            .with_children(|p| crate::pub_portal::spawn_attractive_woman_rig(p, meshes, materials, i, i));
    }
    // Strobing coloured lights
    for (i, col) in [Color::srgb(1.0, 0.3, 0.7), Color::srgb(1.0, 0.85, 0.3), Color::srgb(0.3, 0.8, 1.0)]
        .into_iter()
        .enumerate()
    {
        commands.spawn((
            LevelEntity,
            PartyLight(i),
            PointLight {
                color: col,
                intensity: 0.0,
                range: 14.0,
                shadows_enabled: false,
                ..default()
            },
            Transform::from_translation(cp + cr * Vec3::new(-2.0 + i as f32 * 2.0, 4.0, 2.5)),
        ));
    }
}

fn spawn_confetti(commands: &mut Commands, meshes: &mut Assets<Mesh>, materials: &mut Assets<StandardMaterial>, seed: u32) {
    let (cp, cr) = slot_cab_world(SYDNEY_CAB);
    let base = cp + cr * Vec3::new(0.0, 5.5, 2.4);
    let mesh = meshes.add(Cuboid::new(0.08, 0.01, 0.05));
    let cols = [
        Color::srgb(1.0, 0.3, 0.6),
        Color::srgb(1.0, 0.85, 0.3),
        Color::srgb(0.4, 0.85, 1.0),
        Color::srgb(0.6, 1.0, 0.5),
    ];
    for i in 0..14u32 {
        let h = |k: u32| {
            let x = (seed.wrapping_mul(2_654_435_761) ^ (i * 97 + k * 31)).wrapping_mul(1_103_515_245);
            (x >> 8) as f32 / (u32::MAX >> 8) as f32
        };
        let mat = materials.add(StandardMaterial {
            base_color: cols[(i as usize) % 4],
            unlit: true,
            ..default()
        });
        commands.spawn((
            LevelEntity,
            Confetti {
                vel: Vec3::new(h(1) * 3.0 - 1.5, h(2) * 1.5, h(3) * 3.0 - 1.5),
                spin: Vec3::new(h(4) * 10.0, h(5) * 10.0, h(6) * 10.0),
                life: 3.0,
            },
            Mesh3d(mesh.clone()),
            MeshMaterial3d(mat),
            Transform::from_translation(base + Vec3::new(h(7) * 4.0 - 2.0, 0.0, h(8) * 4.0 - 2.0)),
        ));
    }
}

/// Waitress floats around in a circle with her tray, patrons jump for joy, lights strobe,
/// confetti flutters down.
#[allow(clippy::type_complexity)]
fn animate_party(
    mut commands: Commands,
    time: Res<Time<Real>>,
    mut actor_q: Query<(&PartyActor, &mut Transform), (Without<Confetti>, Without<PartyLight>)>,
    mut light_q: Query<(&PartyLight, &mut PointLight)>,
    mut confetti_q: Query<(Entity, &mut Confetti, &mut Transform), (Without<PartyActor>, Without<PartyLight>)>,
) {
    let t = time.elapsed_secs();
    let dt = time.delta_secs().min(0.05);
    for (a, mut tf) in &mut actor_q {
        if a.idx == 0 {
            let ang = t * 0.9;
            let r = 2.3;
            tf.translation = a.center + Vec3::new(ang.cos() * r, 0.35 + (t * 2.2).sin() * 0.25, ang.sin() * r);
            tf.rotation = Quat::from_rotation_y(-ang);
        } else {
            let ph = a.idx as f32 * 1.3;
            tf.translation.y = a.center.y + ((t * 6.0 + ph).sin().abs()) * 0.55;
        }
    }
    for (l, mut pl) in &mut light_q {
        let on = ((t * 8.0) as usize + l.0) % 3 == 0;
        pl.intensity = if on { 120_000.0 } else { 15_000.0 };
    }
    for (e, mut c, mut tf) in &mut confetti_q {
        c.life -= dt;
        if c.life <= 0.0 {
            commands.entity(e).despawn_recursive();
            continue;
        }
        c.vel.y -= 2.2 * dt;
        c.vel.y = c.vel.y.max(-1.6);
        let v = c.vel;
        tf.translation += v * dt;
        tf.rotate(Quat::from_euler(EulerRot::XYZ, c.spin.x * dt, c.spin.y * dt, c.spin.z * dt * TAU / 6.0));
    }
}

/// Leaving the casino mid-scene must not leave the tables frozen.
fn reset_tarot_scenes(mut scenes: ResMut<TarotScenes>, mut stats: ResMut<PlayerStats>) {
    let awarded = std::mem::take(&mut scenes.awarded);
    *scenes = TarotScenes { awarded, ..default() };
    if stats.tarot_scene_playing {
        stats.tarot_scene_playing = false;
        crate::skip::set_inline_cutscene(false);
    }
}
