//! Inventory screen: [I] opens it, [Esc] closes it, and the game pauses while it is up.
//!
//! Shows seven equipment slots (Helmet, Cape, Weapon Hand, Off Hand, Chest, Legs, Boots), a stat
//! card for the equipped weapon, the weapon list, and a bag of everything else the hero owns.
//! Click a bag item to equip it (whatever held that slot goes back to the bag), click a filled
//! slot to unequip it, click a weapon (or press [1]-[4]) to put it in the Weapon Hand.
//!
//! When an equippable item is received or picked up it auto-fills its slot if that slot is empty;
//! if the slot is already in use it goes to the bag and a hint says so.
//!
//! Discovery: items.json is the catalog of every item. Items without a `stat` are owned once the
//! player discovers them (send `DiscoverItem("id")` from any system, mark the item
//! `discovered_by_default`, or use the `?discover=id,id2` test link). Undiscovered items show as
//! "???" in their slot's list. Discovered items and generic equipment choices are saved in the
//! browser (`tendy_inventory_v1`) and cleared with "Clear save".
//!
//! Names, descriptions, stats and slot assignments come from `assets/data/items.json`
//! (`crate::items`). Pausing reuses the pause-menu mechanism: `ui::gameplay_running` gates
//! gameplay systems while `InventoryState::open`, and `Time<Virtual>` is paused.

use std::collections::{HashMap, HashSet};
use std::hash::{DefaultHasher, Hash, Hasher};

use bevy::prelude::*;
use bevy::window::{CursorGrabMode, PrimaryWindow};
use serde::{Deserialize, Serialize};

use crate::audio::play_sfx;
use crate::items::{self, ItemDef, WeaponKind};
use crate::state::{GameState, PlayerStats};

#[derive(Resource, Default)]
pub struct InventoryState {
    pub open: bool,
    /// Signature of what the panel currently shows; a change triggers a rebuild.
    shown: Option<u64>,
    /// We paused `Time<Virtual>` on open (so we only unpause what we paused).
    paused_time: bool,
    /// Equipment slot selected on the left; the right side and the bag follow it.
    selected: Option<String>,
}

/// Equipment state for items without their own `PlayerStats` flag (slot id -> item id), plus the
/// owned counts seen last frame so new acquisitions can auto-equip.
#[derive(Resource, Default)]
pub struct Equipment {
    slots: HashMap<String, String>,
    last_owned: HashMap<String, u32>,
    initialized: bool,
    /// Item ids the player has discovered (saved).
    discovered: HashSet<String>,
    /// Discoveries waiting for the first frame after load (test link, early events).
    pending: Vec<String>,
    /// Last JSON written to browser storage (only re-save on change).
    saved: String,
}

/// Discover an item by id: it becomes available in the inventory (auto-equipping into an empty
/// slot). Send from any system with `EventWriter<DiscoverItem>`.
#[derive(Event, Clone)]
pub struct DiscoverItem(pub String);

impl Equipment {
    /// Whether the item with this id has been discovered (or is pending discovery this frame).
    pub fn has_discovered(&self, id: &str) -> bool {
        self.discovered.contains(id) || self.pending.iter().any(|p| p == id)
    }
}

/// What's stored in the browser.
#[derive(Serialize, Deserialize, Default)]
struct SavedInventory {
    #[serde(default)]
    discovered: Vec<String>,
    #[serde(default)]
    slots: HashMap<String, String>,
}

#[derive(Component)]
struct InventoryRoot;

/// The currently selected equipment slot box (keeps its highlight after hover).
#[derive(Component)]
struct InvSelected;

/// Clickable things on the panel.
#[derive(Component, Clone)]
enum InvAction {
    Close,
    /// Select (or deselect) an equipment slot.
    Select(String),
    /// Unequip whatever is in this slot (back to the bag).
    Unequip(String),
    /// Equip this item id into its slot.
    Equip(String),
    /// Put this weapon slot in the Weapon Hand.
    Weapon(u8),
}

pub struct InventoryPlugin;

impl Plugin for InventoryPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<InventoryState>()
            .init_resource::<Equipment>()
            .add_event::<DiscoverItem>()
            .add_systems(
                Update,
                (handle_discoveries, auto_equip_new_items, toggle_inventory, handle_inventory_actions, refresh_inventory, hover_inventory_buttons)
                    .chain(),
            );
    }
}

/// States where the hero is in control and the inventory may open.
fn gameplay_state(s: &GameState) -> bool {
    matches!(
        s,
        GameState::Playing
            | GameState::BossFight
            | GameState::CityPlay
            | GameState::CasinoPlay
            | GameState::ClubPlay
            | GameState::CraftPlay
    )
}

/// How many of an item the hero has, from the `stat` named in items.json.
pub fn owned_count(stats: &PlayerStats, stat: Option<&str>) -> u32 {
    match stat {
        Some("always") => 1,
        Some("grenades") => {
            if stats.grenades_unlocked() {
                stats.grenades
            } else {
                0
            }
        }
        Some("estus_flasks") => stats.estus_flasks,
        Some("tendy_wendies") => stats.tendy_wendies,
        Some("has_license") => stats.has_license as u32,
        _ => 0,
    }
}

/// How many of an item the player has: items without a `stat` are owned once discovered.
fn owned(stats: &PlayerStats, eq: &Equipment, it: &ItemDef) -> u32 {
    match it.stat.as_deref() {
        None | Some("discovered") => eq.discovered.contains(&it.id) as u32,
        s => owned_count(stats, s),
    }
}

fn is_discovered(stats: &PlayerStats, eq: &Equipment, it: &ItemDef) -> bool {
    eq.discovered.contains(&it.id) || owned(stats, eq, it) > 0
}

/// Total AC bonus from equipped gear (each item's `ac` in items.json).
pub fn equipped_ac(stats: &PlayerStats, eq: &Equipment) -> i32 {
    items::db().items.iter().filter(|it| is_equipped(stats, eq, it)).map(|it| it.ac).sum()
}

/// "  (AC +2)" suffix for gear with an AC bonus.
fn ac_suffix(it: &ItemDef) -> String {
    if it.ac != 0 {
        format!("  (AC {:+})", it.ac)
    } else {
        String::new()
    }
}

/// Is this item currently worn in its equipment slot?
fn is_equipped(stats: &PlayerStats, eq: &Equipment, it: &ItemDef) -> bool {
    owned(stats, eq, it) > 0 && it.equip_slot.as_ref().is_some_and(|slot| eq.slots.get(slot) == Some(&it.id))
}

/// Equip (`on`) or unequip an item (generic slot bookkeeping, saved with the inventory).
fn set_equipped(_stats: &mut PlayerStats, eq: &mut Equipment, it: &ItemDef, on: bool) {
    let Some(slot) = it.equip_slot.clone() else {
        return;
    };
    if on {
        eq.slots.insert(slot, it.id.clone());
    } else if eq.slots.get(&slot) == Some(&it.id) {
        eq.slots.remove(&slot);
    }
}

/// The item worn in `slot`, if any (other than `except`).
fn occupant<'a>(stats: &PlayerStats, eq: &Equipment, slot: &str, except: Option<&str>) -> Option<&'a ItemDef> {
    items::db().items.iter().find(|it| {
        it.equip_slot.as_deref() == Some(slot) && Some(it.id.as_str()) != except && is_equipped(stats, eq, it)
    })
}

/// Equip `it`, sending whatever held its slot back to the bag.
fn equip_swapping(stats: &mut PlayerStats, eq: &mut Equipment, it: &ItemDef) {
    if let Some(slot) = it.equip_slot.as_deref() {
        if let Some(prev) = occupant(stats, eq, slot, Some(&it.id)) {
            set_equipped(stats, eq, prev, false);
        }
    }
    set_equipped(stats, eq, it, true);
}

fn slot_label(id: &str) -> &'static str {
    match id {
        "helmet" => "HELMET",
        "cape" => "CAPE",
        "weapon_hand" => "WEAPON HAND",
        "off_hand" => "OFF HAND",
        "chest" => "CHEST",
        "legs" => "LEGS",
        "boots" => "BOOTS",
        _ => "SLOT",
    }
}

/// Auto-fill: an equippable item that was just received goes into its slot if the slot is empty;
/// if the slot is taken it stays in the bag and the hint line says so. Runs every frame (also
/// while paused) so it catches pickups, rewards and purchases from anywhere in the game.
fn auto_equip_new_items(mut stats: ResMut<PlayerStats>, mut eq: ResMut<Equipment>) {
    let first = !eq.initialized;
    eq.initialized = true;
    if first {
        load_saved(&mut eq);
    }
    // Anything the player has ever held counts as discovered
    for it in &items::db().items {
        if !eq.discovered.contains(&it.id) && owned_count(&stats, it.stat.as_deref()) > 0 && it.stat.is_some() {
            eq.discovered.insert(it.id.clone());
        }
    }
    for it in &items::db().items {
        let Some(slot) = it.equip_slot.as_deref() else {
            continue;
        };
        let now = owned(&stats, &eq, it);
        let before = eq.last_owned.get(&it.id).copied().unwrap_or(0);
        if now != before {
            eq.last_owned.insert(it.id.clone(), now);
        }
        if now == 0 {
            // Used up or lost: free its slot
            if eq.slots.get(slot) == Some(&it.id) {
                eq.slots.remove(slot);
            }
            continue;
        }
        if !first && now <= before {
            continue;
        }
        let other = occupant(&stats, &eq, slot, Some(&it.id)).map(|o| o.name.clone());
        match other {
            None => {
                if !is_equipped(&stats, &eq, it) {
                    set_equipped(&mut stats, &mut eq, it, true);
                } else if !first && before > 0 {
                    // Already wearing one: the extra waits in the bag
                    stats.hint_text = format!("Spare {} added to your bag.", it.name);
                    stats.hint_bump = stats.hint_bump.wrapping_add(1);
                }
            }
            Some(other_name) => {
                // Slot already in use: this one waits in the bag
                if is_equipped(&stats, &eq, it) {
                    set_equipped(&mut stats, &mut eq, it, false);
                }
                if !first {
                    stats.hint_text = format!(
                        "{} added to your bag: {} slot already holds {}. Press [I] to swap.",
                        it.name,
                        slot_label(slot),
                        other_name
                    );
                    stats.hint_bump = stats.hint_bump.wrapping_add(1);
                }
            }
        }
    }
    save_if_changed(&mut eq);
}

/// Load discovered items + equipment from the browser, add default discoveries, and queue any
/// `?discover=` test-link items.
fn load_saved(eq: &mut Equipment) {
    let raw = crate::audio::load_inventory();
    if let Ok(saved) = serde_json::from_str::<SavedInventory>(&raw) {
        eq.discovered.extend(saved.discovered);
        eq.slots.extend(saved.slots);
    }
    for it in &items::db().items {
        if it.discovered_by_default {
            eq.discovered.insert(it.id.clone());
        }
    }
    eq.pending.extend(
        crate::audio::discover_from_url()
            .split(',')
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty()),
    );
    eq.saved = raw;
}

fn save_if_changed(eq: &mut Equipment) {
    let mut discovered: Vec<String> = eq.discovered.iter().cloned().collect();
    discovered.sort();
    let saved = SavedInventory { discovered, slots: eq.slots.clone() };
    let Ok(json) = serde_json::to_string(&saved) else {
        return;
    };
    if json != eq.saved {
        crate::audio::save_inventory(&json);
        eq.saved = json;
    }
}

/// Applies `DiscoverItem` events (and test-link discoveries) once the save is loaded.
fn handle_discoveries(mut events: EventReader<DiscoverItem>, mut eq: ResMut<Equipment>, mut stats: ResMut<PlayerStats>) {
    let mut ids: Vec<String> = events.read().map(|e| e.0.clone()).collect();
    if ids.is_empty() && eq.pending.is_empty() {
        return;
    }
    ids.extend(std::mem::take(&mut eq.pending));
    if !eq.initialized {
        eq.pending = ids;
        return;
    }
    // Several discoveries in one frame (e.g. a reward of two items) share one message
    let mut equipped_names: Vec<String> = Vec::new();
    let mut bag_names: Vec<String> = Vec::new();
    for id in ids {
        let Some(it) = items::db().items.iter().find(|it| it.id == id) else {
            warn!("DiscoverItem: no item '{id}' in assets/data/items.json");
            continue;
        };
        if !eq.discovered.insert(id.clone()) {
            continue;
        }
        // Auto-fill reports the "slot already in use" case; here we announce the rest
        let slot_free = it
            .equip_slot
            .as_deref()
            .map(|slot| occupant(&stats, &eq, slot, Some(&it.id)).is_none());
        match (slot_free, it.equip_slot.as_deref()) {
            (Some(true), Some(slot)) => equipped_names.push(format!("{} ({})", it.name, slot_label(slot))),
            (None, _) => bag_names.push(it.name.clone()),
            _ => {}
        }
        play_sfx("powerup");
    }
    let msg = match (equipped_names.is_empty(), bag_names.is_empty()) {
        (false, true) => Some(format!(
            "New item{} discovered: {}! Equipped.",
            if equipped_names.len() > 1 { "s" } else { "" },
            equipped_names.join(" and ")
        )),
        (true, false) => Some(format!(
            "New item{} discovered: {}! Press [I] to see {}.",
            if bag_names.len() > 1 { "s" } else { "" },
            bag_names.join(" and "),
            if bag_names.len() > 1 { "them" } else { "it" }
        )),
        (false, false) => Some(format!(
            "New items discovered: {} (equipped) and {}! Press [I].",
            equipped_names.join(" and "),
            bag_names.join(" and ")
        )),
        (true, true) => None,
    };
    if let Some(msg) = msg {
        stats.hint_text = msg;
        stats.hint_bump = stats.hint_bump.wrapping_add(1);
    }
}

#[allow(clippy::too_many_arguments)]
fn toggle_inventory(
    mut commands: Commands,
    keys: Res<ButtonInput<KeyCode>>,
    state: Res<State<GameState>>,
    help: Res<crate::ui::HelpPause>,
    mut stats: ResMut<PlayerStats>,
    mut inv: ResMut<InventoryState>,
    mut virtual_time: ResMut<Time<Virtual>>,
    mut window_q: Query<&mut Window, With<PrimaryWindow>>,
    root_q: Query<Entity, With<InventoryRoot>>,
) {
    let allowed = gameplay_state(state.get())
        && !help.open
        && !(stats.phone_open
            || stats.bartender_open
            || stats.char_select_open
            || stats.craft_modal_open
            || stats.club_modal_open);
    if inv.open {
        let esc = keys.just_pressed(KeyCode::Escape);
        if esc || !allowed {
            if esc {
                // Don't let the same Esc press open the pause menu
                stats.casino_esc_grace = true;
                play_sfx("text_blip");
            }
            close_inventory(&mut commands, &mut inv, &mut virtual_time, &root_q);
        }
    } else if keys.just_pressed(KeyCode::KeyI) && allowed {
        inv.open = true;
        inv.shown = None;
        inv.selected = None;
        if !virtual_time.is_paused() {
            virtual_time.pause();
            inv.paused_time = true;
        }
        // Free the mouse so slots and items can be clicked
        if let Ok(mut w) = window_q.get_single_mut() {
            w.cursor_options.grab_mode = CursorGrabMode::None;
            w.cursor_options.visible = true;
        }
        play_sfx("text_blip");
    }
}

fn close_inventory(
    commands: &mut Commands,
    inv: &mut InventoryState,
    virtual_time: &mut Time<Virtual>,
    root_q: &Query<Entity, With<InventoryRoot>>,
) {
    inv.open = false;
    inv.shown = None;
    if inv.paused_time && virtual_time.is_paused() {
        virtual_time.unpause();
    }
    inv.paused_time = false;
    for e in root_q {
        commands.entity(e).despawn_recursive();
    }
}

#[allow(clippy::too_many_arguments)]
fn handle_inventory_actions(
    mut commands: Commands,
    keys: Res<ButtonInput<KeyCode>>,
    mut inv: ResMut<InventoryState>,
    mut stats: ResMut<PlayerStats>,
    mut eq: ResMut<Equipment>,
    mut virtual_time: ResMut<Time<Virtual>>,
    btn_q: Query<(&Interaction, &InvAction), Changed<Interaction>>,
    root_q: Query<Entity, With<InventoryRoot>>,
) {
    if !inv.open {
        return;
    }
    let mut actions: Vec<InvAction> = btn_q
        .iter()
        .filter(|(i, _)| **i == Interaction::Pressed)
        .map(|(_, a)| a.clone())
        .collect();
    // Number keys still pick weapons while the game is paused
    for (k, slot) in [(KeyCode::Digit1, 0u8), (KeyCode::Digit2, 1), (KeyCode::Digit3, 2), (KeyCode::Digit4, 3)] {
        if keys.just_pressed(k) {
            actions.push(InvAction::Weapon(slot));
        }
    }
    for action in actions {
        match action {
            InvAction::Close => {
                play_sfx("text_blip");
                close_inventory(&mut commands, &mut inv, &mut virtual_time, &root_q);
                return;
            }
            InvAction::Select(slot) => {
                inv.selected = if inv.selected.as_deref() == Some(slot.as_str()) { None } else { Some(slot) };
                inv.shown = None;
                play_sfx("text_blip");
            }
            InvAction::Weapon(slot) => {
                if stats.equipped_weapon != slot {
                    stats.equipped_weapon = slot;
                    play_sfx("saber_ignite");
                }
            }
            InvAction::Equip(id) => {
                if let Some(it) = items::db().items.iter().find(|it| it.id == id) {
                    if owned(&stats, &eq, it) > 0 {
                        equip_swapping(&mut stats, &mut eq, it);
                        play_sfx("powerup");
                    }
                }
            }
            InvAction::Unequip(slot) => {
                if let Some(it) = occupant(&stats, &eq, &slot, None) {
                    set_equipped(&mut stats, &mut eq, it, false);
                    play_sfx("chip_bet");
                }
            }
        }
    }
}

// --- 8-bit panel styling ---
const PANEL_BG: Color = Color::srgb(0.03, 0.03, 0.07);
const SLOT_BG: Color = Color::srgb(0.07, 0.07, 0.12);
const SLOT_HOVER: Color = Color::srgb(0.16, 0.14, 0.26);
const GOLD: Color = Color::srgb(1.0, 0.86, 0.30);
const DIM: Color = Color::srgb(0.45, 0.45, 0.52);
const SLOT_W: f32 = 108.0;
const SLOT_H: f32 = 62.0;

const CRAFT_BLOCK_NAMES: [&str; 6] = ["Brick", "Wood", "Stone", "Glass", "Tendy Gold", "Neon 217"];

fn text(parent: &mut ChildBuilder, s: impl Into<String>, size: f32, color: Color) {
    parent.spawn((Text::new(s), TextFont { font_size: size, ..default() }, TextColor(color)));
}

/// A clickable row/button with the 8-bit border.
fn button(parent: &mut ChildBuilder, action: InvAction, border: Color, f: impl FnOnce(&mut ChildBuilder)) {
    parent
        .spawn((
            action,
            Button,
            Node {
                flex_direction: FlexDirection::Column,
                padding: UiRect::axes(Val::Px(8.0), Val::Px(5.0)),
                border: UiRect::all(Val::Px(2.0)),
                ..default()
            },
            BackgroundColor(SLOT_BG),
            BorderColor(border),
        ))
        .with_children(f);
}

fn spawn_slot(grid: &mut ChildBuilder, slot: Option<&str>, item_name: Option<String>, selected: bool) {
    let Some(slot) = slot else {
        // Spacer keeping the paper-doll shape
        grid.spawn(Node { width: Val::Px(SLOT_W), height: Val::Px(SLOT_H), ..default() });
        return;
    };
    let filled = item_name.is_some();
    let mut e = grid.spawn((
        InvAction::Select(slot.to_string()),
        Button,
        Node {
            width: Val::Px(SLOT_W),
            height: Val::Px(SLOT_H),
            flex_direction: FlexDirection::Column,
            justify_content: JustifyContent::SpaceBetween,
            padding: UiRect::all(Val::Px(6.0)),
            border: UiRect::all(Val::Px(3.0)),
            ..default()
        },
        BackgroundColor(if selected { SLOT_HOVER } else { SLOT_BG }),
        BorderColor(if selected {
            Color::WHITE
        } else if filled {
            GOLD
        } else {
            DIM
        }),
    ));
    if selected {
        e.insert(InvSelected);
    }
    e.with_children(|b| {
        text(b, slot_label(slot), 10.0, if selected { Color::WHITE } else { DIM });
        match item_name {
            Some(n) => text(b, n, 12.5, Color::WHITE),
            None => text(b, "- empty -", 11.0, DIM),
        }
    });
}

fn signature(stats: &PlayerStats, eq: &Equipment, selected: Option<&str>, craft: Option<&crate::craft::CraftWorldData>) -> u64 {
    let mut h = DefaultHasher::new();
    selected.hash(&mut h);
    stats.equipped_weapon.hash(&mut h);
    stats.in_city.hash(&mut h);
    for it in &items::db().items {
        owned(stats, eq, it).hash(&mut h);
        is_equipped(stats, eq, it).hash(&mut h);
        is_discovered(stats, eq, it).hash(&mut h);
    }
    stats.in_craft_level.hash(&mut h);
    if stats.in_craft_level {
        if let Some(c) = craft {
            c.inventory.hash(&mut h);
        }
    }
    h.finish()
}

/// Stat lines for a weapon card.
fn weapon_card_lines(weapon: &items::WeaponDef) -> Vec<String> {
    let mut card = Vec::new();
    match weapon.kind {
        WeaponKind::Melee => {
            card.push(format!("Damage  {} per swing", weapon.damage));
            card.push(format!("Heavy   x{}", weapon.heavy_multiplier));
            card.push(format!("Lexie finisher  {}", weapon.full_power_damage));
        }
        WeaponKind::Gun => {
            let per_shot = weapon.damage * weapon.pellets.max(1) as f32;
            if weapon.pellets > 1 {
                card.push(format!("Damage  {} x {} pellets", weapon.damage, weapon.pellets));
            } else {
                card.push(format!("Damage  {}", weapon.damage));
            }
            if weapon.fire_interval > 0.0 {
                card.push(format!("Fire rate  {:.1} / sec", 1.0 / weapon.fire_interval));
                card.push(format!("Approx DPS  {:.0}", per_shot / weapon.fire_interval));
            }
            card.push(format!("Knockback  {}", weapon.impulse));
            card.push(format!("Automatic  {}", if weapon.automatic { "yes" } else { "no" }));
        }
    }
    card
}

/// Bordered info card (equipped item / weapon).
fn card(parent: &mut ChildBuilder, f: impl FnOnce(&mut ChildBuilder)) {
    parent
        .spawn((
            Node {
                flex_direction: FlexDirection::Column,
                row_gap: Val::Px(3.0),
                padding: UiRect::all(Val::Px(8.0)),
                border: UiRect::all(Val::Px(3.0)),
                ..default()
            },
            BackgroundColor(SLOT_BG),
            BorderColor(GOLD),
        ))
        .with_children(f);
}

#[allow(clippy::too_many_lines)]
fn refresh_inventory(
    mut commands: Commands,
    mut inv: ResMut<InventoryState>,
    stats: Res<PlayerStats>,
    eq: Res<Equipment>,
    craft: Option<Res<crate::craft::CraftWorldData>>,
    root_q: Query<Entity, With<InventoryRoot>>,
) {
    if !inv.open {
        return;
    }
    let selected = inv.selected.clone();
    let sig = signature(&stats, &eq, selected.as_deref(), craft.as_deref());
    if inv.shown == Some(sig) {
        return;
    }
    inv.shown = Some(sig);
    for e in &root_q {
        commands.entity(e).despawn_recursive();
    }

    let db = items::db();
    let weapon = items::weapon(stats.equipped_weapon);
    let slot_exists = |id: &str| db.equip_slots.is_empty() || db.equip_slots.iter().any(|s| s == id);
    let worn_in = |slot: &str| -> Option<String> {
        if slot == "weapon_hand" {
            return Some(weapon.name.clone());
        }
        occupant(&stats, &eq, slot, None).map(|it| it.name.clone())
    };
    // Paper-doll layout: helmet on top, cape / chest / off hand, weapon hand / legs, boots
    let layout: [[Option<&str>; 3]; 4] = [
        [None, Some("helmet"), None],
        [Some("cape"), Some("chest"), Some("off_hand")],
        [Some("weapon_hand"), Some("legs"), None],
        [None, Some("boots"), None],
    ];

    // Unequipped gear in the bag: (id, slot, label)
    let mut bag_gear: Vec<(String, String, String)> = Vec::new();
    let mut bag_other: Vec<String> = Vec::new();
    for it in &db.items {
        let n = owned(&stats, &eq, it);
        if n == 0 {
            continue;
        }
        let is_flag = it.stat.as_deref().is_some_and(|s| s.starts_with("has_"));
        if let Some(slot) = it.equip_slot.as_deref() {
            let spare = n - is_equipped(&stats, &eq, it) as u32;
            if spare > 0 {
                let label = if spare > 1 {
                    format!("{}  x{}{}", it.name, spare, ac_suffix(it))
                } else {
                    format!("{}{}", it.name, ac_suffix(it))
                };
                bag_gear.push((it.id.clone(), slot.to_string(), label));
            }
        } else {
            bag_other.push(if is_flag { it.name.clone() } else { format!("{}  x{}", it.name, n) });
        }
    }
    let discovered_n = db.items.iter().filter(|it| is_discovered(&stats, &eq, it)).count();
    let total_ac = equipped_ac(&stats, &eq);
    let craft_blocks: Vec<String> = match (stats.in_craft_level, craft.as_deref()) {
        (true, Some(c)) => CRAFT_BLOCK_NAMES
            .iter()
            .zip(c.inventory.iter())
            .map(|(name, n)| format!("{name}  x{n}"))
            .collect(),
        _ => Vec::new(),
    };

    commands
        .spawn((
            InventoryRoot,
            Node {
                position_type: PositionType::Absolute,
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                padding: UiRect::horizontal(Val::Px(12.0)),
                ..default()
            },
            BackgroundColor(Color::srgba(0.0, 0.0, 0.0, 0.62)),
            GlobalZIndex(70),
        ))
        .with_children(|root| {
            root.spawn((
                Node {
                    flex_direction: FlexDirection::Column,
                    row_gap: Val::Px(12.0),
                    padding: UiRect::all(Val::Px(16.0)),
                    border: UiRect::all(Val::Px(4.0)),
                    width: Val::Percent(100.0),
                    max_width: Val::Px(820.0),
                    max_height: Val::Percent(96.0),
                    overflow: Overflow::clip(),
                    ..default()
                },
                BackgroundColor(PANEL_BG),
                BorderColor(Color::WHITE),
            ))
            .with_children(|panel| {
                // Header
                panel
                    .spawn(Node {
                        justify_content: JustifyContent::SpaceBetween,
                        align_items: AlignItems::Center,
                        ..default()
                    })
                    .with_children(|hdr| {
                        text(hdr, "INVENTORY  -  PAUSED", 20.0, GOLD);
                        text(hdr, format!("ARMOR CLASS  {:+}", total_ac), 15.0, Color::WHITE);
                        button(hdr, InvAction::Close, Color::WHITE, |b| text(b, "X", 13.0, Color::WHITE));
                    });

                // Body: equipment on the left, the selected slot's options + bag on the right
                panel
                    .spawn(Node {
                        flex_direction: FlexDirection::Row,
                        flex_wrap: FlexWrap::Wrap,
                        column_gap: Val::Px(20.0),
                        row_gap: Val::Px(14.0),
                        ..default()
                    })
                    .with_children(|body| {
                        body.spawn(Node {
                            flex_direction: FlexDirection::Column,
                            row_gap: Val::Px(6.0),
                            ..default()
                        })
                        .with_children(|col| {
                            text(col, "EQUIPMENT  (click a slot)", 12.0, GOLD);
                            for row in &layout {
                                col.spawn(Node { column_gap: Val::Px(6.0), ..default() }).with_children(|r| {
                                    for cell in row {
                                        let cell = cell.filter(|id| slot_exists(id));
                                        let name = cell.and_then(|id| worn_in(id));
                                        spawn_slot(r, cell, name, cell.is_some() && cell == selected.as_deref());
                                    }
                                });
                            }
                        });

                        body.spawn(Node {
                            flex_direction: FlexDirection::Column,
                            row_gap: Val::Px(8.0),
                            flex_grow: 1.0,
                            flex_basis: Val::Px(260.0),
                            ..default()
                        })
                        .with_children(|col| {
                            match selected.as_deref() {
                                None => {
                                    text(col, "Click a slot to see its options.", 12.5, DIM);
                                    text(col, format!("DISCOVERED  {} / {} items", discovered_n, db.items.len()), 11.5, DIM);
                                    // Whole bag: gear (click to equip), consumables, blocks
                                    text(col, "BAG", 12.0, GOLD);
                                    col.spawn(Node { flex_direction: FlexDirection::Column, row_gap: Val::Px(4.0), ..default() })
                                        .with_children(|b| {
                                            if bag_gear.is_empty() && bag_other.is_empty() {
                                                text(b, "None", 12.5, DIM);
                                            }
                                            for (id, slot, label) in &bag_gear {
                                                button(b, InvAction::Equip(id.clone()), GOLD, |bb| {
                                                    text(bb, format!("{label}  ({})", slot_label(slot)), 13.0, Color::WHITE);
                                                });
                                            }
                                            for line in &bag_other {
                                                text(b, line.clone(), 13.0, Color::WHITE);
                                            }
                                            if !craft_blocks.is_empty() {
                                                text(b, "BLOCKS", 12.0, GOLD);
                                                for line in &craft_blocks {
                                                    text(b, line.clone(), 13.0, Color::WHITE);
                                                }
                                            }
                                        });
                                }
                                Some("weapon_hand") => {
                                    text(col, "WEAPON HAND", 13.0, Color::WHITE);
                                    card(col, |c| {
                                        text(c, "EQUIPPED", 10.0, DIM);
                                        text(c, weapon.name.clone(), 16.0, GOLD);
                                        if !weapon.description.is_empty() {
                                            text(c, weapon.description.clone(), 12.0, Color::srgb(0.85, 0.85, 0.9));
                                        }
                                        for line in weapon_card_lines(weapon) {
                                            text(c, line, 12.5, Color::WHITE);
                                        }
                                        if !stats.in_city && weapon.kind == WeaponKind::Gun {
                                            text(c, "Guns only fire in Cedar Rapids", 10.5, DIM);
                                        }
                                    });
                                    // Bag filtered to weapons: the ones not in hand
                                    text(col, "BAG  -  WEAPONS  (click or [1]-[4])", 12.0, GOLD);
                                    col.spawn(Node { flex_direction: FlexDirection::Column, row_gap: Val::Px(4.0), ..default() })
                                        .with_children(|b| {
                                            let others: Vec<_> = db.weapons.iter().filter(|w| w.slot != stats.equipped_weapon).collect();
                                            if others.is_empty() {
                                                text(b, "None", 12.5, DIM);
                                            }
                                            for w in others {
                                                button(b, InvAction::Weapon(w.slot), GOLD, |bb| {
                                                    text(bb, format!("[{}] {}", w.slot + 1, w.name), 13.0, Color::WHITE);
                                                });
                                            }
                                        });
                                }
                                Some(slot) => {
                                    text(col, slot_label(slot), 13.0, Color::WHITE);
                                    let worn = occupant(&stats, &eq, slot, None);
                                    card(col, |c| {
                                        text(c, "EQUIPPED", 10.0, DIM);
                                        match worn {
                                            Some(it) => {
                                                text(c, it.name.clone(), 16.0, GOLD);
                                                text(c, format!("AC bonus  {:+}", it.ac), 12.5, Color::WHITE);
                                                if !it.description.is_empty() {
                                                    text(c, it.description.clone(), 12.0, Color::srgb(0.85, 0.85, 0.9));
                                                }
                                            }
                                            None => text(c, "Empty", 14.0, DIM),
                                        }
                                    });
                                    if worn.is_some() {
                                        button(col, InvAction::Unequip(slot.to_string()), Color::WHITE, |b| {
                                            text(b, "UNEQUIP  (move to bag)", 12.5, Color::WHITE);
                                        });
                                    }
                                    // Bag filtered to this slot
                                    text(col, format!("BAG  -  {}", slot_label(slot)), 12.0, GOLD);
                                    col.spawn(Node { flex_direction: FlexDirection::Column, row_gap: Val::Px(4.0), ..default() })
                                        .with_children(|b| {
                                            let fits: Vec<_> = bag_gear.iter().filter(|(_, s, _)| s == slot).collect();
                                            if fits.is_empty() {
                                                text(b, "None", 12.5, DIM);
                                            }
                                            for (id, _, label) in fits {
                                                button(b, InvAction::Equip(id.clone()), GOLD, |bb| {
                                                    text(bb, format!("Equip  {label}"), 13.0, Color::WHITE);
                                                });
                                            }
                                            // The rest of the catalog for this slot: used up, or still undiscovered
                                            for it in db.items.iter().filter(|it| it.equip_slot.as_deref() == Some(slot)) {
                                                if !is_discovered(&stats, &eq, it) {
                                                    text(b, "???  (undiscovered)", 12.0, DIM);
                                                } else if owned(&stats, &eq, it) == 0 {
                                                    text(b, format!("{}  (none left)", it.name), 12.0, DIM);
                                                }
                                            }
                                        });
                                }
                            }
                        });
                    });

                // Footer
                panel
                    .spawn(Node { justify_content: JustifyContent::Center, ..default() })
                    .with_children(|f| text(f, "Press ESC to close", 13.0, Color::srgb(0.85, 0.85, 0.9)));
            });
        });
}

/// Hover highlight for slots, weapons and bag items.
fn hover_inventory_buttons(
    inv: Res<InventoryState>,
    mut q: Query<(&Interaction, &mut BackgroundColor, Has<InvSelected>), (With<InvAction>, Changed<Interaction>)>,
) {
    if !inv.open {
        return;
    }
    for (i, mut bg, selected) in &mut q {
        bg.0 = match i {
            Interaction::Hovered | Interaction::Pressed => SLOT_HOVER,
            Interaction::None if selected => SLOT_HOVER,
            Interaction::None => SLOT_BG,
        };
    }
}
