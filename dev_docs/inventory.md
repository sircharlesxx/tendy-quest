# Inventory System

How Tendy Quest's inventory works, where everything lives, and how to add new items (by hand or
with the Claude Code skill).

## At a glance

- Every weapon and item is defined in one catalog: [`assets/data/items.json`](../assets/data/items.json).
- The catalog is compiled into the game at build time, so changing it means rebuilding `dist/web`.
- Players open the inventory with **`I`** and close it with **`Esc`**. The game pauses while it's open.
- Seven equipment slots: **Helmet, Cape, Weapon Hand, Off Hand, Chest, Legs, Boots**. Everything
  else the player owns sits in the **bag**.
- Items start **undiscovered** (shown as `???`) until something in the game discovers them.
- Discovered items and equipment choices are saved in the browser.
- Items can carry an **AC bonus**. The inventory adds it up as ARMOR CLASS. AC is display only for
  now; nothing in combat uses it yet.

## Files

| File | What it does |
|---|---|
| [`assets/data/items.json`](../assets/data/items.json) | The catalog: equipment slots, weapons, items, and Lexie combat multipliers. |
| [`rust/src/items.rs`](../rust/src/items.rs) | Loads the catalog (`include_str!` + `serde_json`) and exposes `db()`, `weapon(slot)`, `combat()`. |
| [`rust/src/inventory.rs`](../rust/src/inventory.rs) | The inventory screen, equipping, discovery, auto-fill, AC totals, and saving. |
| [`rust/src/weapons.rs`](../rust/src/weapons.rs) | Gun firing, driven by the weapon stats in the catalog. |
| [`rust/src/ferris.rs`](../rust/src/ferris.rs) | Example of awarding items: the full River Star ride discovers the Viking Pillow Helmet and Viking Blanket Cape. |
| [`.claude/skills/add-inventory-item/`](../.claude/skills/add-inventory-item/SKILL.md) | Claude Code skill for adding items, plus the catalog validator script. |

## The catalog: `items.json`

The file has four sections.

### `equip_slots`

The slots shown in the inventory: `helmet`, `cape`, `weapon_hand`, `off_hand`, `chest`, `legs`,
`boots`.

### `combat`

Rules for damaging Lexie:

| Field | Meaning |
|---|---|
| `bullet_vs_lexie_chip_multiplier` | Share of bullet damage Lexie takes before the hero has all 50 tendies (0.5). |
| `bullet_vs_lexie_full_power_multiplier` | Multiplier once the hero has all 50 (1.4). |
| `lexie_chip_floor_hp` | Chip damage can't take her below this until all 50 tendies are eaten (75). |

### `weapons`

The four weapons. `slot` is the equip number (key `1` = slot 0).

| Field | Applies to | Meaning |
|---|---|---|
| `id`, `name`, `description` | all | Identity and inventory text. |
| `slot` | all | 0 Lightsaber, 1 Pistol, 2 Tendy Shotgun, 3 SMG. |
| `kind` | all | `melee` or `gun`. |
| `damage` | all | Per swing, per bullet, or per pellet. |
| `heavy_multiplier`, `full_power_damage` | melee | Heavy-attack multiplier; damage to Lexie at full 50-tendy power. |
| `fire_interval`, `automatic` | guns | Seconds between shots; hold-to-fire. |
| `projectile_speed`, `projectile_life` | guns | Bullet speed and lifetime. |
| `pellets`, `pellet_spread`, `pellet_vertical_jitter` | guns | Spread guns fan pellets evenly across ±spread. |
| `aim_jitter` | guns | `[horizontal, vertical]` wobble while firing (the SMG). |
| `impulse`, `car_knock`, `shake`, `sound` | guns | Knockback on people and cars, camera shake, sound effect name. |

Changing these numbers is data only. Adding a **fifth** weapon is not: the `1`-`4` keys, the `C`
cycle, the touch WEP button and the HUD pills all assume four, so that needs code changes too.

### `items`

Everything that isn't a weapon.

| Field | Meaning |
|---|---|
| `id` | Unique, `lowercase_with_underscores`. Code and test links refer to it, so don't rename it once used. |
| `name`, `description` | Shown in the inventory. |
| `kind` | Free-form label: `armor`, `consumable`, `throwable`, `key`, `currency`... |
| `equip_slot` | Which slot it's worn in. Leave it out for bag-only items. |
| `ac` | AC bonus while equipped (whole number, default 0). |
| `stat` | Usually left out: the item is owned once discovered. Only set for items tied to an existing game value: `always`, `grenades`, `estus_flasks`, `tendy_wendies`, `has_license`. |
| `discovered_by_default` | `true` = every new game starts with it. |

Current items:

| Item | Slot | AC | How it's obtained |
|---|---|---|---|
| Buffalo Plaid Onesie | Chest | +1 | Starts equipped |
| Viking Pillow Helmet | Helmet | +1 | Full River Star Ferris ride |
| Viking Blanket Cape | Cape | +1 | Full River Star Ferris ride |
| Grenade | Bag | — | Grenade count (once unlocked) |
| Estus Flask | Bag | — | Estus flask count |
| Tendy Wendies | Bag | — | Currency balance |
| License | Bag | — | License unlock |
| Tarot: The Magician | Bag | — | Flush at 3 Card Poker (`tarot.rs`) |
| Tarot: The Fool | Bag | — | Straight at 3 Card Poker |
| Tarot: Wheel of Fortune | Bag | — | Natural Blackjack |
| Tarot: The Emperor | Bag | — | Winning a Blackjack double down |
| Tarot: The Star | Bag | — | Sweeney's Jackpot (3 blondes) on Sydney's Sweeney Slot |
| Tarot: The Tower | Bag | — | Buffalo Jackpot (3 Wild Buffalo) on a Buffalo Stampede slot |
| Tarot: The Devil / The Moon | Bag | — | Not obtainable yet |

The **Ranch Shield** is deliberately *not* an inventory item: it's a status pickup that blocks the
next hit.

## How it works

### Owning items

How many of an item the player has (`owned_count` / `owned` in `inventory.rs`):

- **No `stat`**: one, once discovered.
- **`stat` set**: read from the game's `PlayerStats` (for example `grenades`). A new counted
  resource needs a new case in `owned_count()`.

### Discovery

New items are undiscovered and appear as `??? (undiscovered)` in their slot's list. Three ways to
discover one:

1. **From the start**: `"discovered_by_default": true` in the catalog.
2. **In the game**: send the event from whatever system handles the moment (a pickup, a boss, a
   cutscene, a reward):

   ```rust
   fn award_cape(mut discover: EventWriter<crate::inventory::DiscoverItem>) {
       discover.send(crate::inventory::DiscoverItem("viking_cape".into()));
   }
   ```

   Sending it again later is harmless. Items discovered in the same frame share one
   "New items discovered" message.
3. **For testing**: add `?discover=item_id` to the game URL, comma-separating several:

   ```
   ?city=1&discover=viking_pillow_helmet,viking_cape
   ```

### Auto-fill

When an equippable item is received or discovered:

- **Slot empty**: it's equipped straight away ("New item discovered: X (HELMET)! Equipped.").
- **Slot taken**: it goes to the bag with a note ("X added to your bag: HELMET slot already holds Y.
  Press [I] to swap.").

### Saving

Discovered items and the chosen equipment are saved in the browser's local storage under
`tendy_inventory_v1`. They survive reloads and the auto-updater, and **Pause → Clear save** wipes
them. Counted items (grenades, estus flasks, Tendy Wendies, license) keep using the game's existing
save data.

### AC

Each equipped item's `ac` is added up and shown as **ARMOR CLASS** in the inventory header; each
item card shows its own bonus. No combat code reads AC yet.

## Using the inventory screen

| Action | How |
|---|---|
| Open | `I` (during gameplay; not in cutscenes or other menus) |
| Close | `Esc`, or the `X` button |
| Select a slot | Click it (click again to deselect). The right side then shows only that slot. |
| Equip | Select a slot, then click an item under **BAG - SLOT**. Whatever was there goes back to the bag. |
| Unequip | Select a slot, then click **UNEQUIP**. |
| Change weapon | Select Weapon Hand and click a weapon, or press `1`-`4` (also works in-game with `C`, the WEP button and the HUD pills). |

With no slot selected, the right side shows the whole bag and how many items have been discovered.

Not done yet: there's no touch or gamepad button to open the inventory, and new items have no model
on Stan (they're inventory-only).

## Adding an item by hand

1. Add an entry to `items` in `assets/data/items.json`:

   ```json
   {
     "id": "viking_blanket_boots",
     "name": "Viking Blanket Boots",
     "kind": "armor",
     "description": "Fleece-lined and absolutely not waterproof.",
     "equip_slot": "boots",
     "ac": 1
   }
   ```

2. Decide how it's discovered (see **Discovery**). Leaving it undiscovered is fine until you know.
3. Validate the catalog. A broken `items.json` stops the game at startup:

   ```bash
   python3 .claude/skills/add-inventory-item/scripts/validate_items.py assets/data/items.json
   ```

4. If you changed Rust code, check it compiles:

   ```bash
   cd rust && cargo check --target wasm32-unknown-unknown
   ```

5. Rebuild the web game (the site serves `dist/web`, not the source):

   ```bash
   cd rust && trunk build --release --public-url ./ --dist ../dist/web
   ```

6. Test with `?city=1&discover=<id>`.

## Adding an item with Claude Code

The repo includes a [Claude Code](https://claude.com/claude-code) project skill,
[`add-inventory-item`](../.claude/skills/add-inventory-item/SKILL.md), that does the steps above.

1. Open Claude Code in this repo.
2. Ask in plain words, for example *"add a viking blanket boots item"*, or run `/add-inventory-item`.
   Claude Code picks the skill up automatically from `.claude/skills/`.
3. It asks for:

   ```
   Name:
   Slot:
   Description:
   AC bonus:        (anything that isn't a weapon)
   ```

4. It adds the catalog entry (undiscovered unless you say how it's found), runs the validator,
   rebuilds `dist/web`, commits to your working branch, and gives you a `?discover=` test link.
   It asks before pushing.

To wire up discovery later, tell it where the item should be found (for example "award the boots for
beating Lexie") and it adds the `DiscoverItem` call there.

The skill can also change existing items (names, descriptions, slots, AC, weapon stats). It treats
items as inventory-only unless you ask for a gameplay effect or a model on Stan.
