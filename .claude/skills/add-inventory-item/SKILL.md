---
name: add-inventory-item
description: Add a new item, piece of gear, or weapon to Tendy Quest's inventory catalog (assets/data/items.json), with its slot, description and AC bonus, and optionally wire up how the player discovers it. Use this whenever someone wants a new helmet, cape, chest piece, legs, boots, off-hand item, cosmetic, consumable, key item, or weapon in the game; wants to change an item's name, description, slot or stats; wants an item to be found, picked up, rewarded or unlocked somewhere (a cutscene, a boss, a chest, the Ferris wheel, a shop); or asks how items, equipment slots, the bag, or "???" undiscovered items work. Use it even if they just say "give the player a ___" or "add loot".
---

# Add an inventory item

Tendy Quest is a Rust/Bevy game (source in `rust/`, built web game in `dist/web/`). Every weapon
and item lives in one catalog, `assets/data/items.json`, which is compiled into the game at build
time (`rust/src/items.rs` uses `include_str!`). The inventory screen (`rust/src/inventory.rs`,
opened with [I]) reads that catalog. So most items are pure data: add a JSON entry, decide how the
player discovers it, rebuild.

## 1. Ask for the item details

Always ask the user for these, and wait for their answers rather than inventing them (they own
the game's content and wording). Skip a question only if they already answered it in their
request:

```
Name:
Slot:
Description:
AC bonus:        (every non-weapon item)
```

- **Slot** is one of the JSON's `equip_slots`: `helmet`, `cape`, `off_hand`, `chest`, `legs`,
  `boots`, or `bag` for items that aren't worn. `weapon_hand` means it's a weapon (section 4),
  which takes weapon stats instead of AC.
- **AC bonus** (armor class) is a whole number added to the player's AC while the item is
  equipped. Ask for it for **anything that isn't a weapon**; 0 is a fine answer.

Then treat it as an **inventory item only**: no gameplay effect and no model on Stan unless the
user asks for one (section 5). New items start **undiscovered** (`???` in the inventory). Don't
make discovery a blocker: if the user hasn't said how it's found, leave it undiscovered, tell them
the `?discover=` test link, and note that discovery can be wired later (section 3).

## 2. Add the catalog entry

Append to the `items` array in `assets/data/items.json`:

```json
{
  "id": "viking_cape",
  "name": "Viking Cape",
  "kind": "armor",
  "description": "Flows dramatically in the Cedar Rapids wind.",
  "equip_slot": "cape",
  "ac": 2
}
```

Fields:

| Field | Meaning |
|---|---|
| `id` | Unique, lowercase_with_underscores. Code and test links refer to it, so don't rename it once used. |
| `name`, `description` | Shown in the inventory. |
| `kind` | Free-form label: `armor`, `cosmetic`, `consumable`, `throwable`, `key`, `currency`, `powerup`... |
| `equip_slot` | One of `equip_slots`. Omit for bag-only items (slot answer `bag`). |
| `ac` | AC bonus while equipped (whole number, default 0). The inventory shows it per item and totals it as ARMOR CLASS. Set it on every non-weapon item. |
| `stat` | **Usually omit.** With no `stat`, the item is owned once discovered (one copy). Only set it to tie the item to an existing game value: `always`, `grenades`, `estus_flasks`, `tendy_wendies`, `has_license`. A new counted resource needs a new case in `owned_count()` in `rust/src/inventory.rs`. |
| `discovered_by_default` | `true` = every new game starts with it. |

Keep the `_comment` at the top of the file accurate if you change how things work.

## 3. Wire up discovery (when the user is ready)

Items without a `stat` show as `??? (undiscovered)` in their slot until discovered. Leave new
items undiscovered unless the user says how they're found. When they do, pick one:

- **Start with it**: `"discovered_by_default": true`.
- **Found in the game**: send the event where the moment happens. Any system can do it:

  ```rust
  fn award_cape(mut discover: EventWriter<crate::inventory::DiscoverItem>, /* ... */) {
      // ...when the player opens the chest / beats the boss / finishes the ride:
      discover.send(crate::inventory::DiscoverItem("viking_cape".into()));
  }
  ```

  Find the right spot by searching for the event that should award it (for example the full
  Ferris ride reward in `rust/src/ferris.rs`, which already sends
  `DiscoverItem("viking_pillow_helmet")` and `DiscoverItem("viking_cape")`, `lexie_defeated` for
  beating Lexie, or a cutscene's final beat). Sending it twice is harmless, and items discovered
  in the same frame share one "New items discovered" message.
- **Testing only**: the link `?discover=item_id` (comma-separate several), e.g.
  `https://<site>/tendy-quest/?city=1&discover=viking_cape`.

On discovery the game auto-equips the item if its slot is empty ("New item discovered: X!
Equipped (CAPE).") or puts it in the bag with a note if the slot is taken. Discoveries and
equipment are saved in the browser (`tendy_inventory_v1`) and wiped by Clear save, so no save
code is needed.

## 4. Weapons

Weapons live in the `weapons` array, not `items`. Fields: `id`, `slot`, `name`, `kind`
(`melee` or `gun`), `description`, `damage`, and for guns `fire_interval`, `automatic`,
`projectile_speed`, `projectile_life`, `pellets`, `pellet_spread`, `pellet_vertical_jitter`,
`aim_jitter` ([horizontal, vertical]), `impulse`, `car_knock`, `shake`, `sound` (a name
`play_sfx` knows, e.g. `gunshot`, `shotgun`, `smg_shot`). Melee uses `heavy_multiplier` and
`full_power_damage`.

Changing stats of the four existing weapons is data only. A **fifth** weapon is not: the [1]-[4]
keys, the [C] cycle (`% 4` in `rust/src/weapons.rs`), the touch WEP button and the HUD pills all
assume four slots. Tell the user that and make those code changes too if they want it.

## 5. Effects and visuals (only if asked)

Items are inventory-only by default. Only do this if the user explicitly asks for an item to do
something or appear on the character. The JSON can't make an item *do* something. Look at how
existing items do it:

- **Gameplay effect**: add a check of the item's equipped state where the effect applies.
  `is_equipped` / `equipped_ac` in `rust/src/inventory.rs` show how to read equipment.
  Status pickups like the Ranch Shield (`stats.has_ranch_shield`) are deliberately *not*
  inventory items; don't move them into the catalog unless the user asks.
- **Shows on Stan**: needs a model built in code and attached to the hero, the way the retired
  River Star propeller hat was (`spawn_ferris_cool_hat` in `rust/src/boss.rs`).

## 6. Validate, build, test

1. Check the catalog (from the repo root):

   ```bash
   python3 -I .claude/skills/add-inventory-item/scripts/validate_items.py assets/data/items.json
   ```

   It checks the JSON parses, ids are unique, slots and stats are valid, and weapons are sane. A
   broken items.json makes the game panic at startup, so don't skip this.
2. If you touched Rust: `cd rust && cargo check --target wasm32-unknown-unknown`.
3. Rebuild the web game (the deployed site serves `dist/web/`, not the source):

   ```bash
   cd rust && trunk build --release --public-url ./ --dist ../dist/web && rm -f ../dist/web/.trunk-lock
   ```
4. Work on the user's test branch, not `main`; `main` is what gets PR'd upstream. Commit the
   JSON, any Rust changes and `dist/web`, and ask before pushing (a push deploys the user's
   GitHub Pages site). Give them a test link with `?discover=<id>` so they can see it straight
   away, and say whether its real discovery is wired yet.
