"""Offline structural sanity checks; does NOT replace official cargo horizon-mod check."""
from pathlib import Path
import json
import sys
import tomllib

from package_layout import NATIVE, PACKAGE, PACKAGE_NAMESPACES, ROOT, content_dir

CONTENT = content_dir(PACKAGE)


def main():
    manifest = tomllib.loads((CONTENT / 'horizon-mod.toml').read_text(encoding='utf-8'))
    assert manifest['id'] == 'mekanism'
    assert manifest['api'] == '0.2'
    assert manifest['side'] == 'both'
    assert 'registries' in manifest['capabilities']
    # The native + content package (scripts/package_layout.py): one manifest with [native] and the other
    # namespaces; the crate stays in native/ and is merged in by scripts/assemble_mekanism.py.
    assert manifest['namespaces'] == PACKAGE_NAMESPACES[1:]
    native = manifest['native']
    assert native['game'] == '26.3'
    for pin in ('horizon', 'mixins'):
        assert len(native[pin]) == 40 and all(c in '0123456789abcdef' for c in native[pin]), f'[native] {pin}'
    assert not (CONTENT / 'Cargo.toml').exists(), 'The crate lives in native/, merged in by assemble_mekanism.py'
    assert (NATIVE / 'Cargo.toml').is_file() and (NATIVE / 'src/lib.rs').is_file()
    assert 'horizon-mod-api = { path = ".horizon/sdk/api/crates/horizon-mod-api" }' in (NATIVE / 'Cargo.toml').read_text(encoding='utf-8')
    import gen_native_ids  # the block/item table Hooks::register declares from
    assert gen_native_ids.OUT.read_text(encoding='utf-8') == gen_native_ids.render(),         'native content_ids.rs is out of date: run python scripts/gen_native_ids.py'
    for ns in PACKAGE_NAMESPACES[1:]:
        assert not (content_dir(ns) / 'horizon-mod.toml').exists(), f'{ns} ships in {PACKAGE}, no manifest of its own'
    # World fluids (scripts/gen_chemicals.py): Horizon makes each one's block and bucket from its fluid file,
    # so neither may be declared again; the bucket needs its item definition, the native table every fluid.
    table = (NATIVE / 'src/chemicals_table.rs').read_text(encoding='utf-8')
    for ns in PACKAGE_NAMESPACES:
        root = content_dir(ns)
        for f in sorted((root / f'data/{ns}/horizon/fluid').glob('*.json')):
            if 'world' not in json.loads(f.read_text(encoding='utf-8')):
                continue
            assert not (root / f'data/{ns}/horizon/block/{f.stem}.json').exists(), f'{ns}:{f.stem} declared twice'
            assert not (root / f'data/{ns}/horizon/item/{f.stem}_bucket.json').exists(), f'{ns}:{f.stem}_bucket declared twice'
            assert (root / f'assets/{ns}/items/{f.stem}_bucket.json').is_file(), f'Missing item model: {ns}:{f.stem}_bucket'
            assert f'("{ns}:{f.stem}", ' in table, f'{ns}:{f.stem} missing in WORLD_FLUIDS: run scripts/gen_chemicals.py'
    json_files = sorted(CONTENT.rglob('*.json'))
    for path in json_files:
        json.loads(path.read_text(encoding='utf-8'))
    assert len(json_files) >= 10, 'Expected item, block, model, loot, recipe and language files'
    item = json.loads((CONTENT/'data/mekanism/horizon/item/ingot_osmium.json').read_text(encoding='utf-8'))
    block = json.loads((CONTENT/'data/mekanism/horizon/block/block_osmium.json').read_text(encoding='utf-8'))
    assert item['template'].startswith('minecraft:')
    assert block['template'].startswith('minecraft:')
    for name in ['ingot_osmium', 'block_osmium', 'basic_energy_cube']:
        assert (CONTENT/f'assets/mekanism/items/{name}.json').exists(), f'Missing item model: {name}'
    cube = json.loads((CONTENT/'data/mekanism/horizon/block/basic_energy_cube.json').read_text(encoding='utf-8'))
    assert cube['item'] is True
    assert cube['template'] == 'minecraft:barrel', 'Energy cubes need a menu-opening template'
    assert 'facing' not in cube['state_properties'], 'Barrel already defines facing'
    menu = json.loads((CONTENT/'data/mekanism/horizon/menu/energy_cube.json').read_text(encoding='utf-8'))
    assert menu == {'slots': 1, 'data_slots': 11, 'results': [0]}
    for tier in ['basic', 'advanced', 'elite', 'ultimate', 'creative']:
        tier_data = json.loads((CONTENT/f'data/mekanism/horizon/block/{tier}_energy_cube.json').read_text(encoding='utf-8'))
        assert tier_data['template'] == 'minecraft:barrel'
        assert 'facing' not in tier_data['state_properties']
    for rel in ['assets/mekanism/blockstates/basic_energy_cube.json',
                'assets/mekanism/models/block/basic_energy_cube.json',
                'data/mekanism/loot_table/blocks/basic_energy_cube.json',
                'data/mekanism/recipe/energy_cube/basic.json']:
        assert (CONTENT/rel).is_file(), f'Missing Energy Cube file: {rel}'
    # Cube needs any pickaxe (no tool tier), like Mekanism machines.
    rel = 'data/minecraft/tags/block/mineable/pickaxe.json'
    assert 'mekanism:basic_energy_cube' in json.loads((CONTENT/rel).read_text(encoding='utf-8'))['values']

    # Generators (M04): upstream ids in their own namespace, shipped inside the package (package_layout.py).
    gen = content_dir('mekanismgenerators')
    gen_files = sorted(gen.rglob('*.json'))
    for path in gen_files:
        json.loads(path.read_text(encoding='utf-8'))
    for name in ['heat_generator', 'solar_generator']:
        decl = json.loads((gen/f'data/mekanismgenerators/horizon/block/{name}.json').read_text(encoding='utf-8'))
        assert decl['template'] == 'minecraft:barrel', 'Generators need a menu-opening template'
        assert (gen/f'data/mekanismgenerators/horizon/menu/{name}.json').is_file()
        assert (gen/f'assets/mekanismgenerators/blockstates/{name}.json').is_file()
        assert (gen/f'data/mekanismgenerators/loot_table/blocks/{name}.json').is_file()
    json_files += gen_files

    # Tools (M12): generated by scripts/gen_tools.py; every item is a vanilla template plus components.
    tools = ROOT / 'content' / 'mekanismtools'
    manifest = tomllib.loads((tools / 'horizon-mod.toml').read_text(encoding='utf-8'))
    assert manifest['id'] == 'mekanismtools' and manifest['api'] == '0.2'
    tool_files = sorted(tools.rglob('*.json'))
    for path in tool_files:
        json.loads(path.read_text(encoding='utf-8'))
    decls = sorted((tools / 'data/mekanismtools/horizon/item').glob('*.json'))
    assert len(decls) == 91, f'Expected 91 tool/armor/paxel items, found {len(decls)}'
    for decl in decls:
        assert json.loads(decl.read_text(encoding='utf-8'))['template'].startswith('minecraft:')
        assert (tools / f'assets/mekanismtools/items/{decl.name}').is_file(), f'Missing item model: {decl.name}'
    json_files += tool_files
    # Additions (M12): generated by scripts/gen_additions.py (plastic blocks, glow panels, Obsidian TNT).
    adds = ROOT / 'content' / 'mekanismadditions'
    manifest = tomllib.loads((adds / 'horizon-mod.toml').read_text(encoding='utf-8'))
    assert manifest['id'] == 'mekanismadditions' and manifest['api'] == '0.2'
    add_files = sorted(adds.rglob('*.json'))
    for path in add_files:
        json.loads(path.read_text(encoding='utf-8'))
    decls = sorted((adds / 'data/mekanismadditions/horizon/block').glob('*.json'))
    assert len(decls) == 271, f'Expected 271 additions blocks, found {len(decls)}'
    for decl in decls:
        n = decl.stem
        assert json.loads(decl.read_text(encoding='utf-8'))['template'].startswith('minecraft:')
        for rel in (f'assets/mekanismadditions/blockstates/{n}.json', f'assets/mekanismadditions/items/{n}.json',
                    f'data/mekanismadditions/loot_table/blocks/{n}.json'):
            assert (adds / rel).is_file(), f'Missing additions file: {rel}'
    json_files += add_files
    print(f'OK: {len(json_files)} JSON-Dateien + Manifeste geprueft (nur Strukturtest).')
    print(r'Fuer offizielle Pruefung: .\scripts\Build-Content.ps1')


if __name__ == '__main__':
    try:
        main()
    except Exception as exc:
        print(f'FEHLER: {exc}', file=sys.stderr)
        sys.exit(1)
