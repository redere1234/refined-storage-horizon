#!/usr/bin/env python3
"""Checks that need no compiler: versions agree, JSON files parse, the changelog names the version."""
import json, pathlib, re, sys, tomllib

root = pathlib.Path(__file__).resolve().parents[2]
errors = []

cargo = tomllib.loads((root / "Cargo.toml").read_text())
manifest = tomllib.loads((root / "horizon-mod.toml").read_text())
version = cargo["package"]["version"]
if manifest.get("version") != version:
    errors.append(f"Cargo.toml dice {version} pero horizon-mod.toml dice {manifest.get('version')}")

lock = (root / "Cargo.lock").read_text()
m = re.search(r'name = "mod-refined_storage_horizon"\nversion = "([^"]+)"', lock)
if not m or m.group(1) != version:
    errors.append(f"Cargo.lock no tiene la versión {version} del mod")

readme = (root / "README.md").read_text()
if f"**{version}**" not in readme:
    errors.append(f"El README no tiene changelog para la {version}")
if f"alt=\"version {version}\"" not in readme:
    errors.append(f"La insignia de versión del README no dice {version}")

for key in ("id", "name", "api", "side", "license"):
    if not manifest.get(key):
        errors.append(f"horizon-mod.toml no tiene '{key}'")

bad = 0
for p in list((root / "assets").rglob("*.json")) + list((root / "data").rglob("*.json")):
    try:
        json.loads(p.read_text(encoding="utf-8"))
    except Exception as e:
        bad += 1
        errors.append(f"JSON inválido: {p.relative_to(root)}: {e}")

langs = {p.stem: json.loads(p.read_text(encoding="utf-8")) for p in (root / "assets").rglob("lang/*.json")}
if "en_us" in langs:
    for name, table in langs.items():
        missing = set(langs["en_us"]) - set(table)
        if missing:
            print(f"aviso: {name} no traduce {len(missing)} claves de en_us (p. ej. {sorted(missing)[:3]})")

tag = sys.argv[1] if len(sys.argv) > 1 else ""
if tag.startswith("v") and tag[1:] != version:
    errors.append(f"El tag {tag} no coincide con la versión {version}")

if errors:
    for e in errors:
        print(f"::error::{e}")
    sys.exit(1)
print(f"OK: versión {version}, JSON y changelog en orden")
