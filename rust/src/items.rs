//! Weapon and item definitions loaded from `assets/data/items.json`.
//!
//! The JSON is embedded at build time (`include_str!`) and parsed once on first use, so it works
//! the same on web and native with no asset loading. Weapon firing (`weapons.rs`), Lexie damage
//! (`city.rs`) and the inventory read their numbers from here. Edit the JSON and rebuild to
//! change them.

use std::sync::LazyLock;

use serde::Deserialize;

#[derive(Deserialize, Debug, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum WeaponKind {
    Melee,
    Gun,
}

fn one() -> f32 {
    1.0
}
fn one_u32() -> u32 {
    1
}
fn default_life() -> f32 {
    1.35
}

// Names, descriptions and `items` are read by the inventory screen.
#[allow(dead_code)]
#[derive(Deserialize, Debug, Clone)]
pub struct WeaponDef {
    pub id: String,
    /// Equip slot (`PlayerStats::equipped_weapon`): number key = slot + 1.
    pub slot: u8,
    pub name: String,
    pub kind: WeaponKind,
    #[serde(default)]
    pub description: String,
    /// Damage per hit (per pellet for spread guns, per swing for melee).
    #[serde(default)]
    pub damage: f32,
    /// Melee: damage multiplier on heavy attacks.
    #[serde(default = "one")]
    pub heavy_multiplier: f32,
    /// Melee: damage to Lexie once the hero has all 50 tendies.
    #[serde(default)]
    pub full_power_damage: f32,
    /// Guns: seconds between shots.
    #[serde(default)]
    pub fire_interval: f32,
    /// Guns: keep firing while the trigger is held.
    #[serde(default)]
    pub automatic: bool,
    #[serde(default)]
    pub projectile_speed: f32,
    #[serde(default = "default_life")]
    pub projectile_life: f32,
    #[serde(default = "one_u32")]
    pub pellets: u32,
    /// Spread guns: pellets fan evenly from -spread to +spread (fraction of the camera right).
    #[serde(default)]
    pub pellet_spread: f32,
    #[serde(default)]
    pub pellet_vertical_jitter: f32,
    /// Horizontal / vertical aim wobble while firing.
    #[serde(default)]
    pub aim_jitter: [f32; 2],
    /// Knockback on people hit and on cars.
    #[serde(default)]
    pub impulse: f32,
    #[serde(default)]
    pub car_knock: f32,
    /// Camera shake per shot.
    #[serde(default)]
    pub shake: f32,
    #[serde(default)]
    pub sound: String,
}

#[derive(Deserialize, Debug, Clone)]
pub struct CombatDef {
    /// Bullets do this share of their damage to Lexie before the hero has all 50 tendies...
    pub bullet_vs_lexie_chip_multiplier: f32,
    /// ...and this multiple once he does.
    pub bullet_vs_lexie_full_power_multiplier: f32,
    /// Chip damage (saber or bullets) can't take Lexie below this until all 50 tendies are eaten.
    pub lexie_chip_floor_hp: f32,
}

// Names, descriptions and `items` are read by the inventory screen.
#[allow(dead_code)]
#[derive(Deserialize, Debug, Clone)]
pub struct ItemDef {
    pub id: String,
    pub name: String,
    pub kind: String,
    #[serde(default)]
    pub description: String,
    /// `PlayerStats` field this item reflects (see `inventory::owned_count`); "always" = always owned.
    #[serde(default)]
    pub stat: Option<String>,
    /// Equipment slot it fills while owned (one of `equip_slots`); `None` = goes in the bag.
    #[serde(default)]
    pub equip_slot: Option<String>,
    /// Known (and, for items without a `stat`, owned) from the start of a new game.
    #[serde(default)]
    pub discovered_by_default: bool,
    /// Armor class bonus while equipped.
    #[serde(default)]
    pub ac: i32,
}

// Names, descriptions and `items` are read by the inventory screen.
#[allow(dead_code)]
#[derive(Deserialize, Debug)]
pub struct ItemDb {
    /// Equipment slot ids shown in the inventory (helmet, cape, weapon_hand, off_hand, ...).
    #[serde(default)]
    pub equip_slots: Vec<String>,
    pub combat: CombatDef,
    pub weapons: Vec<WeaponDef>,
    pub items: Vec<ItemDef>,
}

static DB: LazyLock<ItemDb> = LazyLock::new(|| {
    serde_json::from_str(include_str!("../../assets/data/items.json"))
        .unwrap_or_else(|e| panic!("assets/data/items.json is invalid: {e}"))
});

pub fn db() -> &'static ItemDb {
    &DB
}

/// Weapon in `slot` (falls back to the first weapon if the slot is missing from the JSON).
pub fn weapon(slot: u8) -> &'static WeaponDef {
    let db = db();
    db.weapons.iter().find(|w| w.slot == slot).unwrap_or(&db.weapons[0])
}

pub fn combat() -> &'static CombatDef {
    &db().combat
}
