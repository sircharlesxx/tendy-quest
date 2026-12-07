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
//! - **Buffalo Stampede slots:** three Wild Buffalo across the centre (the Buffalo Jackpot, also
//!   1 in 20 spins until found) wins The Tower, with the same jackpot party at that machine once
//!   the buffalo stampede has run.
//! - All six found (`TAROT_QUEST_CARDS`) unlocks the Stargate Coaster. The Devil and The Moon
//!   have card art (`CasinoArt::tarot_cards`) but aren't in the catalog or the quest.
//!
//! The games raise `TarotTrigger`s through `casino::CasinoTarotLink`; this module turns new ones
//! into `DiscoverItem` events and plays the scenes. While a scene runs,
//! `PlayerStats::tarot_scene_playing` freezes the table controls and station camera.

use std::collections::{HashSet, VecDeque};
use std::f32::consts::TAU;
use std::sync::atomic::{AtomicUsize, Ordering};

use bevy::prelude::*;

use crate::audio::{is_voice_speaking, play_sfx, speak_voice, stop_voice};
use crate::casino::{
    card_table_world, dealer_head_world, slot_cab_world, spawn_coin_burst, CasinoArt, CasinoFxAssets,
    CasinoTarotLink, CasinoUiRoot, TarotTrigger, POKER_TABLE, SYDNEY_CAB,
};
use crate::chillary::{ChillaryDealerLimb, ChillaryDealerPart};
use crate::inventory::{DiscoverItem, Equipment};
use crate::state::{GameState, LevelEntity, PlayerStats};

pub struct TarotPlugin;

impl Plugin for TarotPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<TarotScenes>()
            .add_systems(
                Update,
                (debug_tarot_scene_link, process_tarot_triggers, run_tarot_scene, animate_party)
                    .chain()
                    .run_if(in_state(GameState::CasinoPlay)),
            )
            .add_systems(OnExit(GameState::CasinoPlay), reset_tarot_scenes);
    }
}

/// Card ids in `CasinoArt::tarot_cards` order (Devil and Moon are art only, not in items.json).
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
/// Cards in the quest (Magician, Fool, Wheel of Fortune, Emperor, Star, Tower); finding all of
/// them unlocks the Stargate Coaster (`casino_arcade.rs`).
pub const TAROT_QUEST_CARDS: u8 = 6;
const QUEST: [usize; 6] = [0, 1, 2, 3, 4, 6];
const MAGICIAN: usize = 0;
const FOOL: usize = 1;
const WHEEL: usize = 2;
const EMPEROR: usize = 3;
const STAR: usize = 4;
const TOWER: usize = 6;

const BILLARY_FIRST: &str = "I feel your pain... take this, for safe keeping.";
const BILLARY_SECOND: &str =
    "You have defeated me. I am no match for your Viking prowess. You may take this card too. Use it bravely, for Odin is watching!";
/// Billary opens with which hand uncovered the card (his or the player's).
const FLUSH_UNCOVERED: &str = "A flush was uncovered!";
const STRAIGHT_UNCOVERED: &str = "A straight was uncovered!";
/// After his victory sax solo.
const BILLARY_AFTER_SAX: &str = "You've done well to defeat my juicy saxophone. You may wish to find my wife's Blackjack table, two cards exist there. My favorite, however, is Sweeney's slot... giggity. Seek one tarot card there.";
const CHILLARY_FIRST: &str = "You little bastard, you'd do well to watch yourself. The eye is watching... take this.";
const CHILLARY_SECOND: &str = "You've uncovered another tarot card. Beware the Buffalo Stampede... they hide a tarot card.";
/// Chillary's dark, storm-lit moment on her table (second Blackjack card): something cryptic.
const QUEEN_LINE: &str = "The eye has opened... When the last card turns, the House will collect what it is owed.";
const SWEENEY_LINE: &str = "You found a tarot card in Sweeney's slot! Congratulations!!";
const BUFFALO_LINE: &str = "You found a tarot card in the Buffalo Stampede! Congratulations!!";

/// Billary's victory sax solo: hop up onto the table, then dance while the solo plays.
const HOP_SECS: f32 = 0.9;
const SAX_SOLO_SECS: f32 = 7.6;
/// Chillary's storm moment: hop up, lights die, lightning, a cryptic line (`QUEEN_LINE`).
const QUEEN_SECS: f32 = 6.2;
/// Dealers stand here (table-local) behind the table, and here up on the felt facing the player.
const DEALER_SPOT: Vec3 = Vec3::new(0.0, 0.0, -2.05);
const TABLE_TOP: Vec3 = Vec3::new(0.0, 1.30, 0.15);
/// Lightning strikes (seconds into the queen moment).
const STRIKES: [f32; 5] = [0.9, 2.2, 3.0, 4.4, 5.3];

/// Card table whose dealer rig a scene is driving (`usize::MAX` = none).
static STAGED_TABLE: AtomicUsize = AtomicUsize::new(usize::MAX);

/// True while a tarot scene owns the dealer rig at `table` (casino.rs skips its idle animation).
pub fn dealer_staged(table: usize) -> bool {
    STAGED_TABLE.load(Ordering::Relaxed) == table
}

/// Seconds after the winning hand before the scene starts (so the result is seen first).
const START_DELAY: f32 = 1.4;
const SWEENEY_SECS: f32 = 7.5;
/// The Buffalo Jackpot also sets off the buffalo stampede; let it run before the party.
const BUFFALO_START_DELAY: f32 = 6.0;

#[derive(Clone, Copy)]
enum Who {
    Billary,
    Chillary { table: usize },
    /// Jackpot party at a slot cabinet (Sweeney's or a Buffalo machine).
    SlotParty { cab: usize },
}

#[derive(Clone, Copy)]
struct Scene {
    who: Who,
    card: usize,
    line: &'static str,
    /// Spoken first (Billary: "A flush / straight was uncovered!"), then `line`.
    intro: Option<&'static str>,
    /// Billary's second card: sax solo + dance on his table, then `BILLARY_AFTER_SAX`.
    sax: bool,
    /// Chillary's second card: she leaps onto her table as a dark queen first (`QUEEN_LINE`).
    queen: bool,
}

/// Scene phase: the dealer's line, the sax solo, then the closing line (Billary); or the dark
/// queen moment, then her line (Chillary).
#[derive(Clone, Copy, PartialEq, Eq)]
enum Phase {
    Line,
    Sax,
    AfterSax,
    Queen,
}

impl Default for Phase {
    fn default() -> Self {
        Phase::Line
    }
}

#[derive(Resource, Default)]
struct TarotScenes {
    queue: VecDeque<Scene>,
    current: Option<(Scene, f32)>,
    phase: Phase,
    phase_t: f32,
    delay: f32,
    /// Cards awarded this session (guards against repeat triggers before the inventory updates).
    awarded: HashSet<usize>,
    party_t: f32,
    /// We paused `Time<Virtual>` for the scene (so we only unpause what we paused).
    paused_game: bool,
    /// Lights dimmed for the queen moment: (light, original intensity), and the ambient level.
    dimmed: Vec<(Entity, f32)>,
    ambient_orig: Option<f32>,
    /// Quest cards found as of last frame (`None` until first counted), and a pending
    /// "Stargate Coaster unlocked" announcement for when the scenes finish.
    last_count: Option<u8>,
    announce_unlock: bool,
}

#[derive(Component)]
struct TarotOverlay;

/// Lightning bolts / flash light / cold glow for Chillary's queen moment.
#[derive(Component)]
struct QueenFx {
    /// Bolt index (shown on its strike), or `None` for the lights.
    bolt: Option<usize>,
    flash: bool,
}

#[derive(Component)]
struct TarotCardImage;

#[derive(Component)]
struct TarotLineText;

/// Billary's saxophone (child of his rig during the victory solo).
#[derive(Component)]
struct SaxProp;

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
        TarotTrigger::BuffaloJackpot => TOWER,
    }
}

fn found(eq: &Equipment, scenes: &TarotScenes, card: usize) -> bool {
    scenes.awarded.contains(&card) || eq.has_discovered(TAROT_CARDS[card])
}

/// Test links: `?casino=1&tarot_scene=billary1|billary2|chillary1|chillary2|sweeney|buffalo` plays that
/// hand-over scene a couple of seconds after the casino loads (no card is awarded).
fn debug_tarot_scene_link(time: Res<Time<Real>>, mut scenes: ResMut<TarotScenes>, mut waited: Local<Option<f32>>) {
    let Some(w) = waited.as_mut() else {
        *waited = Some(0.0);
        return;
    };
    if *w < 0.0 {
        return;
    }
    *w += time.delta_secs();
    if *w < 2.0 {
        return;
    }
    *w = -1.0;
    let scene = match crate::audio::url_param("tarot_scene").as_str() {
        "billary1" => Scene { who: Who::Billary, card: MAGICIAN, line: BILLARY_FIRST, intro: Some(FLUSH_UNCOVERED), sax: false, queen: false },
        "billary2" => Scene { who: Who::Billary, card: FOOL, line: BILLARY_SECOND, intro: Some(STRAIGHT_UNCOVERED), sax: true, queen: false },
        "chillary1" => Scene { who: Who::Chillary { table: 0 }, card: WHEEL, line: CHILLARY_FIRST, intro: None, sax: false, queen: false },
        "chillary2" => Scene { who: Who::Chillary { table: 0 }, card: EMPEROR, line: CHILLARY_SECOND, intro: None, sax: false, queen: true },
        "sweeney" => Scene { who: Who::SlotParty { cab: SYDNEY_CAB }, card: STAR, line: SWEENEY_LINE, intro: None, sax: false, queen: false },
        "buffalo" => Scene { who: Who::SlotParty { cab: 1 }, card: TOWER, line: BUFFALO_LINE, intro: None, sax: false, queen: false },
        _ => return,
    };
    scenes.delay = 0.0;
    scenes.queue.push_back(scene);
}

/// Turns new tarot triggers into inventory discoveries and queued hand-over scenes.
fn process_tarot_triggers(
    mut link: ResMut<CasinoTarotLink>,
    mut scenes: ResMut<TarotScenes>,
    mut stats: ResMut<PlayerStats>,
    eq: Res<Equipment>,
    mut discover: EventWriter<DiscoverItem>,
) {
    // Quest progress (drives the objective line and the Stargate Coaster lock)
    let count = QUEST.iter().filter(|&&c| found(&eq, &scenes, c)).count() as u8;
    if stats.tarot_cards_found != count {
        stats.tarot_cards_found = count;
    }
    if count >= TAROT_QUEST_CARDS && scenes.last_count.is_some_and(|c| c < TAROT_QUEST_CARDS) {
        scenes.announce_unlock = true;
    }
    scenes.last_count = Some(count);
    if scenes.announce_unlock && scenes.current.is_none() && scenes.queue.is_empty() {
        scenes.announce_unlock = false;
        stats.hint_text = "ALL 6 TAROT CARDS FOUND! The Stargate Coaster is unlocked!".to_string();
        stats.hint_bump = stats.hint_bump.wrapping_add(1);
        play_sfx("slot_jackpot");
    }
    link.sweeney_found = found(&eq, &scenes, STAR);
    link.buffalo_found = found(&eq, &scenes, TOWER);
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
                    intro: Some(if card == MAGICIAN { FLUSH_UNCOVERED } else { STRAIGHT_UNCOVERED }),
                    sax: both,
                    queen: false,
                }
            }
            WHEEL | EMPEROR => {
                let both = found(&eq, &scenes, WHEEL) && found(&eq, &scenes, EMPEROR);
                Scene {
                    who: Who::Chillary { table: link.bj_table },
                    card,
                    line: if both { CHILLARY_SECOND } else { CHILLARY_FIRST },
                    intro: None,
                    sax: false,
                    queen: both,
                }
            }
            _ => Scene {
                who: Who::SlotParty { cab: link.slot_cab },
                card,
                line: if card == TOWER { BUFFALO_LINE } else { SWEENEY_LINE },
                intro: None,
                sax: false,
                queen: false,
            },
        };
        if scenes.queue.is_empty() && scenes.current.is_none() {
            scenes.delay = if card == TOWER { BUFFALO_START_DELAY } else { START_DELAY };
        }
        scenes.queue.push_back(scene);
    }
    link.sweeney_found = found(&eq, &scenes, STAR);
    link.buffalo_found = found(&eq, &scenes, TOWER);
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
    mut casino_ui_q: Query<&mut Visibility, (With<CasinoUiRoot>, Without<QueenFx>)>,
    (overlay_q, mut card_img_q, party_q, mut line_q): (
        Query<Entity, With<TarotOverlay>>,
        Query<&mut Node, With<TarotCardImage>>,
        Query<Entity, Or<(With<PartyActor>, With<PartyLight>, With<SaxProp>, With<QueenFx>)>>,
        Query<&mut Text, With<TarotLineText>>,
    ),
    mut rig_q: Query<(Entity, &ChillaryDealerPart, &mut Transform), Without<Camera3d>>,
    mut virtual_time: ResMut<Time<Virtual>>,
    (mut light_q, mut fx_q, mut ambient): (
        Query<(Entity, &mut PointLight), (Without<QueenFx>, Without<PartyLight>)>,
        Query<(&QueenFx, &mut Visibility, Option<&mut PointLight>), Without<CasinoUiRoot>>,
        ResMut<AmbientLight>,
    ),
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
        scenes.phase = if scene.queen { Phase::Queen } else { Phase::Line };
        scenes.phase_t = 0.0;
        stats.tarot_scene_playing = true;
        crate::skip::set_inline_cutscene(true);
        for mut v in &mut casino_ui_q {
            *v = Visibility::Hidden;
        }
        let (speaker, voice, portrait) = match scene.who {
            Who::Billary => ("BILLARY CLINTON", "billary", Some(art.billary_portrait.clone())),
            Who::Chillary { .. } => ("CHILLARY CLINTON", "chillary", Some(art.chillary_portrait.clone())),
            Who::SlotParty { .. } => ("NARRATOR", "narrator", None),
        };
        let spoken = if scene.queen {
            QUEEN_LINE.to_string()
        } else {
            match scene.intro {
                Some(intro) => format!("{} {}", intro, scene.line),
                None => scene.line.to_string(),
            }
        };
        spawn_overlay(&mut commands, speaker, &spoken, portrait, art.tarot_cards[scene.card].clone());
        // The game world pauses behind the scene (the scene runs on real time)
        if !virtual_time.is_paused() {
            virtual_time.pause();
            scenes.paused_game = true;
        }
        if let Who::SlotParty { cab } = scene.who {
            spawn_party(&mut commands, &mut meshes, &mut materials, cab);
            play_sfx("slot_jackpot");
            play_sfx("coin_win");
            speak_voice(&spoken, voice);
        } else if let (true, Who::Chillary { table }) = (scene.queen, scene.who) {
            // The lights die, a cold glow rises, and the sky behind her cracks open
            STAGED_TABLE.store(table, Ordering::Relaxed);
            scenes.dimmed = light_q
                .iter_mut()
                .map(|(e, mut l)| {
                    let orig = l.intensity;
                    l.intensity *= 0.08;
                    (e, orig)
                })
                .collect();
            scenes.ambient_orig = Some(ambient.brightness);
            ambient.brightness *= 0.1;
            spawn_queen_fx(&mut commands, &mut meshes, &mut materials, table);
            play_sfx("ethereal_boom");
            speak_voice(&spoken, voice);
        } else {
            play_sfx("card_flip");
            speak_voice(&spoken, voice);
        }
        return;
    }

    let (scene, t) = scenes.current.expect("checked some");
    let t = t + dt;
    scenes.current = Some((scene, t));
    scenes.phase_t += dt;
    let (phase, pt) = (scenes.phase, scenes.phase_t);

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

    // ---- Dealer up on the table: Billary's sax dance, Chillary's dark queen ----
    let staged = match (scene.who, phase) {
        (Who::Billary, Phase::Sax | Phase::AfterSax) => Some(POKER_TABLE),
        (Who::Chillary { table }, _) if scene.queen => Some(table),
        _ => None,
    };
    if let Some(table) = staged {
        stage_dealer(&mut rig_q, table, phase, pt);
    }

    // ---- Camera ----
    let (cam_pos, look, fov) = match (scene.who, phase) {
        // Party-mode close-up of Billary on the felt: pulses in and out on the beat
        (Who::Billary, Phase::Sax) => {
            let (tp, tr) = card_table_world(POKER_TABLE);
            let breathe = 0.5 + 0.5 * (pt * TAU * 0.35).sin();
            let beat = (pt * TAU * 2.6).sin();
            let dist = 3.9 - 1.3 * breathe;
            (
                tp + tr * Vec3::new((pt * 0.5).sin() * 0.5, 2.6 + 0.2 * breathe, TABLE_TOP.z + dist),
                tp + tr * Vec3::new(0.0, TABLE_TOP.y + 1.55, TABLE_TOP.z),
                0.64 + 0.07 * beat,
            )
        }
        // Low angle, slow push-in on the dark queen
        (Who::Chillary { table }, Phase::Queen) => {
            let (tp, tr) = card_table_world(table);
            let push = (pt / QUEEN_SECS).min(1.0) * 1.4;
            (
                tp + tr * Vec3::new(0.25, 1.35, 4.4 - push),
                tp + tr * Vec3::new(0.0, TABLE_TOP.y + 1.9, TABLE_TOP.z),
                0.74,
            )
        }
        // Still up on the table: close-up at head height
        (Who::Billary, Phase::AfterSax) | (Who::Chillary { .. }, _) if staged.is_some() => {
            let table = staged.unwrap_or(POKER_TABLE);
            let (tp, tr) = card_table_world(table);
            let head = tp + tr * Vec3::new(0.0, TABLE_TOP.y + 2.15, TABLE_TOP.z);
            (head + tr * Vec3::new(0.3, -0.1, 2.3), head - Vec3::Y * 0.1, 0.6)
        }
        (Who::Billary | Who::Chillary { .. }, _) => {
            let table = match scene.who {
                Who::Chillary { table } => table,
                _ => POKER_TABLE,
            };
            let (head, rot) = dealer_head_world(table);
            let push = (t * 0.05).min(0.3);
            (head + rot * Vec3::new(0.35, 0.05, 1.9 - push), head - Vec3::Y * 0.08, 0.6)
        }
        (Who::SlotParty { cab }, _) => {
            let (cp, cr) = slot_cab_world(cab);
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
            p.fov += (fov - p.fov) * (k * 2.0).min(1.0);
        }
    }

    // ---- Slot jackpot party: coins erupt from every machine ----
    if let Who::SlotParty { cab: party_cab } = scene.who {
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
            spawn_confetti(&mut commands, &mut meshes, &mut materials, seed, party_cab);
        }
    }

    // ---- Lightning: double flashes on each strike, the matching bolt shown ----
    if phase == Phase::Queen {
        let mut strike_on: Option<usize> = None;
        for (i, &st) in STRIKES.iter().enumerate() {
            let u = pt - st;
            if (0.0..0.12).contains(&u) || (0.2..0.32).contains(&u) {
                strike_on = Some(i);
            }
            if pt >= st && pt - dt < st {
                play_sfx("thunder");
            }
        }
        for (q, mut vis, light) in &mut fx_q {
            let on = match q.bolt {
                Some(b) => strike_on.is_some_and(|i| i % 3 == b),
                None => true,
            };
            *vis = if on { Visibility::Inherited } else { Visibility::Hidden };
            if let Some(mut l) = light {
                if q.flash {
                    l.intensity = if strike_on.is_some() { 900_000.0 } else { 0.0 };
                }
            }
        }
    }

    let skipped = crate::skip::skipping();
    let min_t = if matches!(scene.who, Who::SlotParty { .. }) { SWEENEY_SECS } else { 3.5 };
    let line_done = (pt >= min_t && !is_voice_speaking()) || pt >= 14.0;
    if !skipped {
        match phase {
            Phase::Line if scene.sax && line_done => {
                // Out comes the saxophone; up onto the table he goes
                scenes.phase = Phase::Sax;
                scenes.phase_t = 0.0;
                STAGED_TABLE.store(POKER_TABLE, Ordering::Relaxed);
                if let Some((root, ..)) = rig_q
                    .iter()
                    .find(|(_, p, _)| p.table_idx == POKER_TABLE && p.kind == ChillaryDealerLimb::BodyRoot)
                {
                    spawn_sax(&mut commands, root, &mut meshes, &mut materials);
                }
                spawn_table_strobes(&mut commands, POKER_TABLE);
                for mut txt in &mut line_q {
                    txt.0 = "*Billary jumps up on the table, whips out a golden saxophone and starts to groove*".to_string();
                }
                return;
            }
            Phase::Sax => {
                if pt >= HOP_SECS && pt - dt < HOP_SECS {
                    play_sfx("jazz_solo_sax");
                }
                if pt >= HOP_SECS + SAX_SOLO_SECS {
                    scenes.phase = Phase::AfterSax;
                    scenes.phase_t = 0.0;
                    speak_voice(BILLARY_AFTER_SAX, "billary");
                    for mut txt in &mut line_q {
                        txt.0 = format!("\"{}\"", BILLARY_AFTER_SAX);
                    }
                }
                return;
            }
            Phase::Queen => {
                if pt >= QUEEN_SECS && !is_voice_speaking() {
                    // The storm passes: lights back up, then her line
                    restore_lights(&mut scenes, &mut light_q, &mut ambient);
                    for (q, mut vis, _) in &mut fx_q {
                        if q.bolt.is_some() || q.flash {
                            *vis = Visibility::Hidden;
                        }
                    }
                    scenes.phase = Phase::Line;
                    scenes.phase_t = 0.0;
                    speak_voice(scene.line, "chillary");
                    for mut txt in &mut line_q {
                        txt.0 = format!("\"{}\"", scene.line);
                    }
                }
                return;
            }
            _ if !line_done => return,
            _ => {}
        }
    }
    stop_voice();
    restore_lights(&mut scenes, &mut light_q, &mut ambient);
    let staged_table = STAGED_TABLE.swap(usize::MAX, Ordering::Relaxed);
    if staged_table != usize::MAX {
        // Back down behind the table
        for (_, p, mut tf) in &mut rig_q {
            if p.table_idx == staged_table && p.kind == ChillaryDealerLimb::BodyRoot {
                tf.translation = DEALER_SPOT;
                tf.rotation = Quat::IDENTITY;
            }
        }
    }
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
        if scenes.paused_game {
            scenes.paused_game = false;
            virtual_time.unpause();
        }
        for mut v in &mut casino_ui_q {
            *v = Visibility::Inherited;
        }
    } else {
        // Next scene (e.g. a straight flush wins both poker cards): re-arm skip for it
        crate::skip::set_inline_cutscene(false);
    }
}

/// Puts back any lights dimmed for the queen moment.
fn restore_lights(
    scenes: &mut TarotScenes,
    light_q: &mut Query<(Entity, &mut PointLight), (Without<QueenFx>, Without<PartyLight>)>,
    ambient: &mut AmbientLight,
) {
    for (e, orig) in scenes.dimmed.drain(..) {
        if let Ok((_, mut l)) = light_q.get_mut(e) {
            l.intensity = orig;
        }
    }
    if let Some(b) = scenes.ambient_orig.take() {
        ambient.brightness = b;
    }
}

/// Lightning bolts behind the table, a strike flash light and a cold glow on the queen.
fn spawn_queen_fx(commands: &mut Commands, meshes: &mut Assets<Mesh>, materials: &mut Assets<StandardMaterial>, table: usize) {
    let (tp, tr) = card_table_world(table);
    let bolt_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.85, 0.92, 1.0),
        emissive: LinearRgba::rgb(8.0, 10.0, 16.0),
        unlit: true,
        ..default()
    });
    let seg = meshes.add(Cuboid::new(0.12, 1.0, 0.12));
    for b in 0..3 {
        let x0 = -3.0 + b as f32 * 3.0;
        // Jagged zig-zag from high up down toward the floor
        let pts = [
            Vec3::new(x0, 10.0, -6.5),
            Vec3::new(x0 + 0.9, 8.2, -6.5),
            Vec3::new(x0 - 0.5, 6.6, -6.5),
            Vec3::new(x0 + 0.7, 4.9, -6.5),
            Vec3::new(x0 - 0.2, 3.0, -6.5),
        ];
        let mut bolt = commands.spawn((
            LevelEntity,
            QueenFx { bolt: Some(b), flash: false },
            Transform::from_translation(tp).with_rotation(tr),
            Visibility::Hidden,
        ));
        bolt.with_children(|p| {
            for w in pts.windows(2) {
                let mid = (w[0] + w[1]) * 0.5;
                let d = w[1] - w[0];
                p.spawn((
                    Mesh3d(seg.clone()),
                    MeshMaterial3d(bolt_mat.clone()),
                    Transform::from_translation(mid)
                        .with_rotation(Quat::from_rotation_arc(Vec3::Y, d.normalize()))
                        .with_scale(Vec3::new(1.0, d.length(), 1.0)),
                ));
            }
        });
    }
    // Strike flash behind her, and a steady cold glow lighting her from the front
    commands.spawn((
        LevelEntity,
        QueenFx { bolt: None, flash: true },
        PointLight {
            color: Color::srgb(0.75, 0.85, 1.0),
            intensity: 0.0,
            range: 30.0,
            shadows_enabled: false,
            ..default()
        },
        Transform::from_translation(tp + tr * Vec3::new(0.0, 5.0, -4.5)),
        Visibility::Inherited,
    ));
    commands.spawn((
        LevelEntity,
        QueenFx { bolt: None, flash: false },
        PointLight {
            color: Color::srgb(0.70, 0.82, 1.0),
            intensity: 70_000.0,
            range: 9.0,
            shadows_enabled: false,
            ..default()
        },
        Transform::from_translation(tp + tr * Vec3::new(0.0, 3.4, 1.8)),
        Visibility::Inherited,
    ));
}

/// Coloured party strobes around a card table (Billary's sax solo).
fn spawn_table_strobes(commands: &mut Commands, table: usize) {
    let (tp, tr) = card_table_world(table);
    for (i, (col, off)) in [
        (Color::srgb(1.0, 0.3, 0.7), Vec3::new(-2.6, 3.6, 1.2)),
        (Color::srgb(0.3, 0.8, 1.0), Vec3::new(2.6, 3.6, 1.2)),
        (Color::srgb(1.0, 0.85, 0.3), Vec3::new(0.0, 4.2, -1.6)),
    ]
    .into_iter()
    .enumerate()
    {
        commands.spawn((
            LevelEntity,
            PartyLight(i),
            PointLight {
                color: col,
                intensity: 0.0,
                range: 12.0,
                shadows_enabled: false,
                ..default()
            },
            Transform::from_translation(tp + tr * off),
        ));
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
                                TarotLineText,
                                Text::new(format!("\"{}\"", line)),
                                TextFont { font_size: 16.0, ..default() },
                                TextColor(Color::WHITE),
                            ));
                        });
                });
            });
        });
}

/// Drives the dealer rig at `table` during an on-table moment: a hop up onto the felt, then
/// Billary's hip-thrusting sax dance or Chillary's rising, arms-raised dark queen pose.
fn stage_dealer(
    rig_q: &mut Query<(Entity, &ChillaryDealerPart, &mut Transform), Without<Camera3d>>,
    table: usize,
    phase: Phase,
    pt: f32,
) {
    let hopping = matches!(phase, Phase::Sax | Phase::Queen);
    let hop = if hopping { (pt / HOP_SECS).min(1.0) } else { 1.0 };
    let sax_dance = phase == Phase::Sax && pt >= HOP_SECS;
    let queen = phase == Phase::Queen && pt >= HOP_SECS;
    let tt = pt - HOP_SECS;
    for (_, p, mut tf) in rig_q.iter_mut() {
        if p.table_idx != table {
            continue;
        }
        match p.kind {
            ChillaryDealerLimb::BodyRoot => {
                // Hop: arc from behind the table up onto the felt
                let e = hop * hop * (3.0 - 2.0 * hop);
                let mut pos = DEALER_SPOT.lerp(TABLE_TOP, e);
                pos.y += (hop * std::f32::consts::PI).sin() * 0.9;
                let mut rot = Quat::IDENTITY;
                if sax_dance {
                    // Big, fast pelvic thrusts on every beat, sway, a bounce and a twist
                    let beat = tt * TAU * 2.6;
                    pos.x += (tt * TAU * 0.65).sin() * 0.22;
                    pos.y += beat.sin().abs() * 0.07;
                    pos.z += beat.sin().max(0.0) * 0.12;
                    rot = Quat::from_rotation_y((tt * TAU * 0.65).sin() * 0.35)
                        * Quat::from_rotation_x(-beat.sin().max(0.0) * 0.34)
                        * Quat::from_rotation_z((tt * TAU * 1.3).sin() * 0.08);
                } else if queen {
                    // Rising, swaying slightly as the power takes her
                    let rise = (tt / 1.6).clamp(0.0, 1.0);
                    pos.y += rise * 0.18 + (tt * 1.7).sin() * 0.03;
                    rot = Quat::from_rotation_x(0.06 * rise) * Quat::from_rotation_y((tt * 0.8).sin() * 0.06);
                }
                tf.translation = pos;
                tf.rotation = rot;
            }
            ChillaryDealerLimb::Head => {
                tf.rotation = if sax_dance {
                    Quat::from_rotation_x(0.1 + (tt * TAU * 2.6).sin() * 0.14)
                } else if queen {
                    Quat::from_rotation_x(-0.18)
                } else {
                    Quat::from_rotation_x(0.06)
                };
            }
            ChillaryDealerLimb::RightDealArm => {
                tf.rotation = if phase == Phase::Sax || phase == Phase::AfterSax {
                    Quat::from_euler(EulerRot::XYZ, -1.05, -0.5, 0.45)
                } else if queen {
                    Quat::from_euler(EulerRot::XYZ, -2.6, -0.25, 0.7 + (tt * 2.0).sin() * 0.05)
                } else {
                    Quat::from_euler(EulerRot::XYZ, -0.4, -0.1, 0.1)
                };
            }
            ChillaryDealerLimb::LeftIdleArm => {
                tf.rotation = if phase == Phase::Sax || phase == Phase::AfterSax {
                    Quat::from_euler(EulerRot::XYZ, -1.2, 0.5, -0.45)
                } else if queen {
                    Quat::from_euler(EulerRot::XYZ, -2.6, 0.25, -0.7 - (tt * 2.0).sin() * 0.05)
                } else {
                    Quat::from_euler(EulerRot::XYZ, -0.4, 0.1, -0.1)
                };
            }
        }
    }
}

/// Golden saxophone held at Billary's mouth: neck, body tube, curved bottom bow and flared bell.
fn spawn_sax(commands: &mut Commands, root: Entity, meshes: &mut Assets<Mesh>, materials: &mut Assets<StandardMaterial>) {
    let brass = materials.add(StandardMaterial {
        base_color: Color::srgb(0.95, 0.74, 0.25),
        metallic: 0.9,
        perceptual_roughness: 0.25,
        emissive: LinearRgba::rgb(0.18, 0.12, 0.02),
        ..default()
    });
    let black = materials.add(StandardMaterial {
        base_color: Color::srgb(0.05, 0.05, 0.05),
        ..default()
    });
    commands.entity(root).with_children(|r| {
        r.spawn((SaxProp, Transform::from_xyz(0.0, 0.0, 0.0), Visibility::default()))
            .with_children(|s| {
                // Mouthpiece & neck from the lips down and forward
                s.spawn((
                    Mesh3d(meshes.add(Cylinder::new(0.014, 0.07))),
                    MeshMaterial3d(black),
                    Transform::from_xyz(0.0, 1.64, 0.27).with_rotation(Quat::from_rotation_x(1.2)),
                ));
                s.spawn((
                    Mesh3d(meshes.add(Cylinder::new(0.02, 0.24))),
                    MeshMaterial3d(brass.clone()),
                    Transform::from_xyz(0.03, 1.56, 0.36).with_rotation(Quat::from_rotation_x(0.75)),
                ));
                // Main body tube
                s.spawn((
                    Mesh3d(meshes.add(ConicalFrustum { radius_top: 0.035, radius_bottom: 0.06, height: 0.62 })),
                    MeshMaterial3d(brass.clone()),
                    Transform::from_xyz(0.06, 1.17, 0.42).with_rotation(Quat::from_rotation_z(-0.12)),
                ));
                // Bottom bow and upturned bell
                s.spawn((
                    Mesh3d(meshes.add(Sphere::new(0.07))),
                    MeshMaterial3d(brass.clone()),
                    Transform::from_xyz(0.11, 0.86, 0.43),
                ));
                s.spawn((
                    Mesh3d(meshes.add(ConicalFrustum { radius_top: 0.11, radius_bottom: 0.06, height: 0.24 })),
                    MeshMaterial3d(brass.clone()),
                    Transform::from_xyz(0.2, 0.98, 0.46).with_rotation(Quat::from_rotation_z(-0.45)),
                ));
                // Key buttons down the body
                for k in 0..4 {
                    s.spawn((
                        Mesh3d(meshes.add(Sphere::new(0.018))),
                        MeshMaterial3d(brass.clone()),
                        Transform::from_xyz(0.02 + k as f32 * 0.01, 1.34 - k as f32 * 0.11, 0.47),
                    ));
                }
            });
    });
}

/// Champagne waitress, three celebrating patrons and strobing party lights around slot `cab`.
fn spawn_party(commands: &mut Commands, meshes: &mut Assets<Mesh>, materials: &mut Assets<StandardMaterial>, cab: usize) {
    let (cp, cr) = slot_cab_world(cab);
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

fn spawn_confetti(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    seed: u32,
    cab: usize,
) {
    let (cp, cr) = slot_cab_world(cab);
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
fn reset_tarot_scenes(
    mut scenes: ResMut<TarotScenes>,
    mut stats: ResMut<PlayerStats>,
    mut virtual_time: ResMut<Time<Virtual>>,
) {
    if scenes.paused_game {
        virtual_time.unpause();
    }
    STAGED_TABLE.store(usize::MAX, Ordering::Relaxed);
    let awarded = std::mem::take(&mut scenes.awarded);
    *scenes = TarotScenes { awarded, ..default() };
    if stats.tarot_scene_playing {
        stats.tarot_scene_playing = false;
        crate::skip::set_inline_cutscene(false);
    }
}
