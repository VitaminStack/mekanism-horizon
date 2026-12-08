"""Generate the native mod's fluid and chemical table (M06) from a Mekanism 26.3 checkout:
`native/mekanism_native/src/chemicals_table.rs`.

Sources (upstream, pinned commit in TODO.md):
- fluids: `MekanismFluids` (registration order; tint from the matching chemical for liquid
  chemicals, else from the registration), names `block.mekanism.<id>` from en_us;
- chemicals: the datapack registry `data/mekanism/mekanism/chemical/*.json` and Mekanism Generators'
  `data/mekanismgenerators/mekanism/chemical/*.json` (26.3 makes chemicals
  datapack entries), tint from `tint` (or `color_representation` for infuse types), pigments from
  `EnumColor`'s RGB, names `chemical.mekanism.<id>` from en_us.

Horizon has no chemical registry, so both live in block-entity tanks as fluid ids (see
docs/CHEMISTRY.md): fluids as `mekanism:<id>`, chemicals as `mekanism:chemical/<id>`, which keeps a
chemical and the liquid of the same name apart.

World fluids (session w4-mod-fluids): Mekanism's 18 fluids and Mekanism Generators' 4
(`GeneratorsFluids`: bioethanol, deuterium, fusion fuel, tritium) are Horizon content fluids. This
script also writes their look files `content/<ns>/data/<ns>/horizon/fluid/<id>.json` (sprite, tint,
`"world": {}`); each makes Horizon register the fluid with its block `<ns>:<id>`, its flowing form
`<ns>:flowing_<id>` and its bucket `<ns>:<id>_bucket`, as Mekanism's `FluidDeferredRegister` does.
Flow values are Mekanism's (`BaseFlowingFluid` defaults: tick delay 5, drop off 1, slope distance 4,
no source conversion), which are Horizon's `WorldFluid` defaults. The fluid's id stays the tank id
the native mod used before, so saved tanks keep their contents. Run `scripts/gen_resources.py` after
this one: it lists the fluid blocks and buckets in `scripts/registry.json` for the importer.

Run: `python scripts/gen_chemicals.py <Mekanism checkout>`.
"""
from pathlib import Path
import json
import re
import sys
from package_layout import NATIVE, content_dir

ROOT = Path(__file__).resolve().parents[1]
OUT = NATIVE / 'src/chemicals_table.rs'

def pigment_rgb(up):
    """Pigment colour by registry prefix (`blue`, `dark_red`), from Mekanism's `EnumColor`."""
    src = (up / 'src/api/java/mekanism/api/text/EnumColor.java').read_text(encoding='utf-8')
    out = {}
    for m in re.finditer(r'^\s+[A-Z_]+\((?:DyeColor\.([A-Z_]+)|"([a-z_]+)"), "[^"]+", 0x([0-9A-Fa-f]{6})', src, re.M):
        out[(m.group(1) or m.group(2)).lower()] = int(m.group(3), 16)
    return out


def argb(hex_text):
    return int(hex_text.lstrip('#'), 16) & 0xFFFFFFFF


def main(up):
    gen = up / 'src/datagen/generated/mekanism'
    lang = json.loads((gen / 'assets/mekanism/lang/en_us.json').read_text(encoding='utf-8'))
    chem_dir = gen / 'data/mekanism/mekanism/chemical'

    rgb = pigment_rgb(up)
    chemicals = []
    for f in sorted(chem_dir.glob('*.json')):
        if f.stem == 'empty':
            continue
        data = json.loads(f.read_text(encoding='utf-8'))
        if data.get('type') == 'mekanism:enum_color_pigment':
            color = 0xFF000000 | rgb[data['color']]
        else:
            # A white tint draws an untinted icon texture; take a light grey for the gauge.
            color = argb(data.get('color_representation') or data.get('tint', '#ffffffff'))
            if color == 0xFFFFFFFF:
                color = 0xFFC8C8C8
        name = lang.get(f'chemical.mekanism.{f.stem}', f.stem.replace('_', ' ').title())
        chemicals.append((f.stem, name, color))
    # Mekanism Generators' chemicals (deuterium, tritium, D-T fuel) come last, so the menu indices of the
    # ones before stay put. Recipes name them `mekanismgenerators:<id>`; the tank id is `mekanism:chemical/<id>`.
    gen_root = up / 'src/datagen/generated/mekanismgenerators'
    gen_lang = json.loads((gen_root / 'assets/mekanismgenerators/lang/en_us.json').read_text(encoding='utf-8'))
    for f in sorted((gen_root / 'data/mekanismgenerators/mekanism/chemical').glob('*.json')):
        data = json.loads(f.read_text(encoding='utf-8'))
        name = gen_lang.get(f'chemical.mekanismgenerators.{f.stem}', f.stem.replace('_', ' ').title())
        chemicals.append((f.stem, name, argb(data.get('color_representation') or data['tint'])))
    tint = {c[0]: c[2] for c in chemicals}

    # World fluid looks (`FluidDeferredRegister.FluidTypeRenderProperties`): still and flowing sprite, tint.
    liquid = ('mekanism:mek_liquid/liquid', 'mekanism:mek_liquid/liquid_flow')

    def fluid_entries(java, ns, lang, constants):
        """(id, name, tint, (still, flowing) or None) per `FLUIDS.register*` call of a `*Fluids` class, in order."""
        out = []
        calls = re.finditer(r'(?:FLUIDS\.(registerLiquidChemical\(\w+\.(\w+)\)|register\("(\w+)"(.*?)\);)'
                            r'|registerLiquidGas\("(\w+)", 0x([0-9A-Fa-f]{8})\))', java, re.S)
        for m in calls:
            sprites = liquid
            if m.group(2):  # a liquid chemical: the chemical's tint
                id_ = m.group(2).lower()
                color = constants[id_]
            elif m.group(5):  # Generators' `registerLiquidGas(name, tint)`
                id_, color = m.group(5), int(m.group(6), 16)
            else:
                id_, rest = m.group(3), m.group(4)
                t = re.search(r'tint\(0x([0-9A-Fa-f]{8})\)', rest)
                color = int(t.group(1), 16) if t else 0xFFFFFFFF
                tex = re.search(r'texture\((\w+)\.rl\("([a-z_/]+)"\), \w+\.rl\("([a-z_/]+)"\)\)', rest)
                if tex:
                    sprites = (f'{ns}:{tex.group(2)}', f'{ns}:{tex.group(3)}')
                elif 'withDefaultNamespace("block/water_still")' in rest:
                    sprites = None  # water's sprites (and overlay) in its own tint
            out.append((id_, lang.get(f'block.{ns}.{id_}', id_), color, sprites))
        return out

    src = (up / 'src/main/java/mekanism/common/registries/MekanismFluids.java').read_text(encoding='utf-8')
    world = [('mekanism', e) for e in fluid_entries(src, 'mekanism', lang, tint)]
    gen_src = (up / 'src/generators/java/mekanism/generators/common/registries/GeneratorsFluids.java').read_text(encoding='utf-8')
    world += [('mekanismgenerators', e) for e in fluid_entries(gen_src, 'mekanismgenerators', gen_lang, tint)]
    # The gauge colour of an untinted fluid (steam): a light grey, as for a white chemical.
    gauge = lambda c: 0xFFC8C8C8 if c == 0xFFFFFFFF else c
    fluids = [(e[0], e[1], gauge(e[2])) for ns, e in world if ns == 'mekanism']
    gen_fluids = [(e[0], e[1], gauge(e[2])) for ns, e in world if ns == 'mekanismgenerators']

    for ns, (id_, _, color, sprites) in world:
        look = {}
        if sprites:
            look['sprite'] = sprites[0]
        if color != 0xFFFFFFFF:
            look['tint'] = color
        look['world'] = {}
        dst = content_dir(ns) / 'data' / ns / 'horizon/fluid' / f'{id_}.json'
        dst.parent.mkdir(parents=True, exist_ok=True)
        dst.write_text(json.dumps(look, indent=2) + '\n', encoding='utf-8')

    def rows(entries):
        return '\n'.join(f'    ("{i}", "{n}", 0x{c:08X}),' for i, n, c in entries)

    def world_rows():
        flowing = lambda sprites: f'Some("{sprites[1]}")' if sprites else 'None'
        return '\n'.join(f'    ("{ns}:{e[0]}", {flowing(e[3])}),' for ns, e in world)

    OUT.write_text(f'''// Generated by scripts/gen_chemicals.py from Mekanism 26.3; do not edit.

/// Mekanism's fluids (`MekanismFluids`): id path, English name, tint.
pub const FLUIDS: [(&str, &str, u32); {len(fluids)}] = [
{rows(fluids)}
];

/// Mekanism's chemicals (`data/mekanism/mekanism/chemical`): id path, English name, tint.
pub const CHEMICALS: [(&str, &str, u32); {len(chemicals)}] = [
{rows(chemicals)}
];

/// Mekanism Generators' fluids (`GeneratorsFluids`, namespace `mekanismgenerators`): id path, English name, tint.
pub const GENERATOR_FLUIDS: [(&str, &str, u32); {len(gen_fluids)}] = [
{rows(gen_fluids)}
];

/// The world fluids (content files `data/<ns>/horizon/fluid/<id>.json`, block `<id>`, bucket `<id>_bucket`):
/// id and the flowing sprite of its model (None: the look's sprite, or water's for a fluid without one).
pub const WORLD_FLUIDS: [(&str, Option<&str>); {len(world)}] = [
{world_rows()}
];
''', encoding='utf-8')
    print(f'{len(fluids)} + {len(gen_fluids)} fluids ({len(world)} world fluid files), {len(chemicals)} chemicals'
          f' -> {OUT.relative_to(ROOT)}')


if __name__ == '__main__':
    main(Path(sys.argv[1]))
