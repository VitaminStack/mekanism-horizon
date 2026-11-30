"""Furnace recipes for the Energized Smelter and the Smelting Factories as `mekanism:smelting` recipes.

Mekanism's smelter runs every `minecraft:smelting` recipe through its `mekanism:smelting` recipe type
(`MekanismRecipeType.SMELTING`, a wrapper around the furnace recipes). Horizon gives native mods no
`minecraft:*` recipes (`recipes_of_type` returns only other namespaces), so this script writes each
furnace recipe once more under that type, in the item-to-item shape the native mod reads for the
Enrichment Chamber (`recipe.rs`): `input` {`ingredient`, `count`}, `output` {`id`, `count`}.

Sources:
- every `minecraft:smelting` recipe of the four content mods under `content/` (MIT, as their upstream
  files): written next to it in the same mod, as `data/<ns>/recipe/smelting/<path>` for the recipe
  `data/<ns>/recipe/<path>`, and committed. A mod's recipes stay in that mod, so the Tools' ingots are
  only known when Mekanism Tools is installed;
- with `--vanilla <client jar, zip or folder with data/minecraft/recipe>`: vanilla's furnace recipes,
  written to `content/mekanism/data/mekanism/recipe/smelting/minecraft/`. That folder is in `.gitignore`:
  the recipes are Mojang's data, so each build makes them from the local game instead of the repository.

Furnace recipes of other mods are not seen (they are not in this repository): Mekanism's smelter would
run them too.

Run after scripts/import_upstream.py (and gen_tools.py), whose `minecraft:smelting` recipes it reads:
  python scripts/gen_smelting.py [--vanilla <path>]
"""
from pathlib import Path
import argparse
import json
import shutil
import sys
import zipfile

ROOT = Path(__file__).resolve().parents[1]
MODS = ['mekanism', 'mekanismgenerators', 'mekanismtools', 'mekanismadditions']
DIR = 'smelting'  # the generated recipes' folder inside a namespace's recipe folder
VANILLA_OUT = ROOT / 'content' / 'mekanism' / 'data' / 'mekanism' / 'recipe' / DIR / 'minecraft'
TYPE = 'mekanism:smelting'
VANILLA_NS = 'minecraft'


def convert(recipe):
    """The `mekanism:smelting` form of a furnace recipe, or None if it is not one or cannot be read."""
    if not isinstance(recipe, dict) or recipe.get('type') != 'minecraft:smelting':
        return None
    ingredient, result = recipe.get('ingredient'), recipe.get('result')
    if isinstance(result, str):  # older format: the result is just an id
        result = {'id': result}
    if not ingredient or not isinstance(result, dict) or not isinstance(result.get('id'), str):
        return None
    output = {'id': result['id']}
    if result.get('count', 1) != 1:
        output['count'] = result['count']
    return {'type': TYPE, 'input': {'count': 1, 'ingredient': ingredient}, 'output': output}


def generated_dirs():
    """Every content mod's `data/<ns>/recipe/smelting` folder."""
    return sorted(d for mod in MODS for d in (ROOT / 'content' / mod / 'data').glob(f'*/recipe/{DIR}') if d.is_dir())


def mod_recipes():
    """(output file, recipe) of every furnace recipe in the content mods, the file in the recipe's own mod."""
    for mod in MODS:
        data = ROOT / 'content' / mod / 'data'
        for f in sorted(data.glob('*/recipe/**/*.json')):
            ns = f.relative_to(data).parts[0]
            rel = f.relative_to(data / ns / 'recipe')
            if rel.parts[0] == DIR:
                continue
            yield data / ns / 'recipe' / DIR / rel, json.loads(f.read_text(encoding='utf-8'))


def vanilla_recipes(src):
    """(path, recipe) of vanilla's recipe files from a jar/zip or a folder that holds `data/minecraft/recipe`."""
    prefix = f'data/{VANILLA_NS}/recipe/'
    if src.is_dir():
        base = src / prefix
        if not base.is_dir():
            sys.exit(f'{src}: no {prefix} folder')
        for f in sorted(base.rglob('*.json')):
            yield f.relative_to(base).with_suffix('').as_posix(), json.loads(f.read_text(encoding='utf-8'))
        return
    with zipfile.ZipFile(src) as z:
        names = sorted(n for n in z.namelist() if n.startswith(prefix) and n.endswith('.json'))
        if not names:
            sys.exit(f'{src}: no {prefix} files')
        for n in names:
            yield n[len(prefix):-len('.json')], json.loads(z.read(n).decode('utf-8'))


def write(f, recipe):
    f.parent.mkdir(parents=True, exist_ok=True)
    f.write_text(json.dumps(recipe, indent=2, ensure_ascii=False) + '\n', encoding='utf-8')


def main():
    ap = argparse.ArgumentParser(description=__doc__.split('\n\n')[0])
    ap.add_argument('--vanilla', type=Path, help='Minecraft client jar, zip or folder with data/minecraft/recipe')
    args = ap.parse_args()

    # Regenerate the committed part; keep the vanilla part unless new vanilla recipes are given.
    for d in generated_dirs():
        for e in d.iterdir():
            if e != VANILLA_OUT or args.vanilla:
                shutil.rmtree(e) if e.is_dir() else e.unlink()

    counts = {}
    for out, recipe in mod_recipes():
        converted = convert(recipe)
        if converted:
            write(out, converted)
            mod = out.relative_to(ROOT / 'content').parts[0]
            counts[mod] = counts.get(mod, 0) + 1
    if args.vanilla:
        for path, recipe in vanilla_recipes(args.vanilla):
            converted = convert(recipe)
            if converted:
                write(VANILLA_OUT / f'{path}.json', converted)
                counts[VANILLA_NS] = counts.get(VANILLA_NS, 0) + 1
    elif not VANILLA_OUT.is_dir():
        print('note: no vanilla furnace recipes (pass --vanilla <client jar>); the smelter only knows the mods\' own')
    print('mekanism:smelting recipes:', ', '.join(f'{ns} {n}' for ns, n in sorted(counts.items())) or 'none')


if __name__ == '__main__':
    main()
