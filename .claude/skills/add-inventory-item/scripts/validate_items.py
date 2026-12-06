#!/usr/bin/env python3
"""Validate Tendy Quest's item catalog (assets/data/items.json).

Usage: python3 -I validate_items.py path/to/items.json

Checks the things that would make the game panic at startup or misbehave in the inventory:
valid JSON, the sections items.rs requires, unique ids, known equip slots and stat sources,
and sane weapon definitions. Exits non-zero with a list of problems.
"""
import json
import re
import sys

# Stat sources understood by owned_count() in rust/src/inventory.rs ("discovered" / none = owned
# once discovered). Add here when adding a new case there.
KNOWN_STATS = {
    "always",
    "grenades",
    "estus_flasks",
    "tendy_wendies",
    "has_license",
    "discovered",
}
ID_RE = re.compile(r"^[a-z][a-z0-9_]*$")


def main(path: str) -> int:
    errors: list[str] = []
    warnings: list[str] = []
    try:
        with open(path, encoding="utf-8") as f:
            data = json.load(f)
    except (OSError, json.JSONDecodeError) as e:
        print(f"FAIL: cannot read {path}: {e}")
        return 1

    for key in ("combat", "weapons", "items"):
        if key not in data:
            errors.append(f"missing top-level '{key}' (items.rs requires it)")
    for key in ("bullet_vs_lexie_chip_multiplier", "bullet_vs_lexie_full_power_multiplier", "lexie_chip_floor_hp"):
        if key not in data.get("combat", {}):
            errors.append(f"combat.{key} is missing")

    slots = data.get("equip_slots", [])
    seen: set[str] = set()

    weapons = data.get("weapons", [])
    weapon_slots: set[int] = set()
    for i, w in enumerate(weapons):
        where = f"weapons[{i}] ({w.get('id', '?')})"
        for req in ("id", "slot", "name", "kind"):
            if req not in w:
                errors.append(f"{where}: missing '{req}'")
        if w.get("kind") not in ("melee", "gun"):
            errors.append(f"{where}: kind must be 'melee' or 'gun'")
        slot = w.get("slot")
        if isinstance(slot, int):
            if slot in weapon_slots:
                errors.append(f"{where}: weapon slot {slot} used twice")
            weapon_slots.add(slot)
            if slot > 3:
                warnings.append(f"{where}: slot {slot} > 3 needs code changes (keys 1-4, [C] cycles % 4)")
        else:
            errors.append(f"{where}: slot must be an integer")
        if w.get("kind") == "gun":
            if not w.get("fire_interval", 0) > 0:
                errors.append(f"{where}: guns need fire_interval > 0")
            if not w.get("projectile_speed", 0) > 0:
                errors.append(f"{where}: guns need projectile_speed > 0")
            jitter = w.get("aim_jitter", [0, 0])
            if not (isinstance(jitter, list) and len(jitter) == 2):
                errors.append(f"{where}: aim_jitter must be [horizontal, vertical]")
        wid = w.get("id")
        if wid in seen:
            errors.append(f"{where}: duplicate id '{wid}'")
        seen.add(wid)
    if weapons and 0 not in weapon_slots:
        errors.append("no weapon in slot 0 (the lightsaber/fallback weapon)")

    for i, it in enumerate(data.get("items", [])):
        where = f"items[{i}] ({it.get('id', '?')})"
        for req in ("id", "name", "kind"):
            if req not in it:
                errors.append(f"{where}: missing '{req}'")
        iid = it.get("id", "")
        if iid and not ID_RE.match(iid):
            errors.append(f"{where}: id should be lowercase_with_underscores")
        if iid in seen:
            errors.append(f"{where}: duplicate id '{iid}'")
        seen.add(iid)
        slot = it.get("equip_slot")
        if slot is not None and slots and slot not in slots:
            errors.append(f"{where}: equip_slot '{slot}' is not in equip_slots {slots}")
        if slot == "weapon_hand":
            errors.append(f"{where}: weapons go in the 'weapons' array, not equip_slot weapon_hand")
        stat = it.get("stat")
        if stat is not None and stat not in KNOWN_STATS:
            errors.append(
                f"{where}: stat '{stat}' is unknown; omit it (owned once discovered) or add a case to owned_count() in rust/src/inventory.rs"
            )
        if not it.get("description"):
            warnings.append(f"{where}: no description (the inventory shows a blank)")
        ac = it.get("ac")
        if ac is not None and not (isinstance(ac, int) and not isinstance(ac, bool)):
            errors.append(f"{where}: ac must be a whole number")
        if ac is None and slot is not None:
            warnings.append(f"{where}: no 'ac' (AC bonus); ask the user, 0 is fine")

    for w in warnings:
        print(f"warn: {w}")
    if errors:
        for e in errors:
            print(f"FAIL: {e}")
        return 1
    print(f"OK: {len(weapons)} weapons, {len(data.get('items', []))} items, slots {slots}")
    return 0


if __name__ == "__main__":
    if len(sys.argv) != 2:
        print(__doc__)
        sys.exit(2)
    sys.exit(main(sys.argv[1]))
