"""Import Mekanism's own assets and vanilla-type data for every id we register.

Reads a local checkout of mekanism/Mekanism (branch 26.3) and copies, for the
ids in `scripts/registry.json` (written by `gen_resources.py`), into the content
mod of each id's namespace (`content/mekanism`, `content/mekanismgenerators`):

- blockstates, item definitions, models (following `parent`/`model` refs, also
  into the other namespace) and the textures they use (+ `.mcmeta`), from
  `src/main/resources`, `src/generators/resources` and `src/datagen/generated`;
- recipes of vanilla types (`minecraft:crafting_*`, `smelting`, `blasting`)
  whose every Mekanism id is registered here, and of the Mekanism machine
  types in MACHINE_RECIPES (chemical tags resolved, `neoforge:or` flattened);
  other machine recipe types are skipped until their machines exist;
- block/item tags and the TAG_KINDS types (own, vanilla and convention namespaces),
  filtered to ids that exist here, merged into ours;
- the sound events in SOUNDS (`sounds.json` entries and their `.ogg` files),
  played by native/mekanism_native;
- every upstream language file, all keys, merged over ours;
- extra plain models of registered blocks (EXTRA_MODELS) and composite children's textures;
- armor trim materials and their palettes, `mekanism:evaporating` recipes as they are (W6).

Mekanism is MIT licensed; its LICENSE is copied to each mod's LICENSE-MEKANISM.

Usage: python scripts/import_upstream.py <path to Mekanism checkout>
"""
from pathlib import Path
import json
import re
import shutil
import sys

ROOT = Path(__file__).resolve().parents[1]
NS = 'mekanism'
GEN = 'mekanismgenerators'
# Upstream source folder of each mod's hand-written resources.
SOURCES = {NS: 'src/main/resources', GEN: 'src/generators/resources'}
VANILLA_RECIPES = {'minecraft:crafting_shaped', 'minecraft:crafting_shapeless', 'minecraft:smelting',
                   'minecraft:blasting', 'minecraft:smoking', 'minecraft:campfire_cooking',
                   'minecraft:stonecutting'}
# Pipes, tubes and conductors (M06): blockstates, models and item definitions by gen_resources.py (upstream's
# are OBJ models behind a custom loader); their textures `block/models/multipart/<id>(_vertical).png` are
# upstream's, copied as they are.
# Universal Cables (M03) and Logistical, Restrictive and Diversion Transporters (M08) are the same kind of block.
TRANSMITTERS = {f'{NS}:{t}_{k}' for k in ('mechanical_pipe', 'pressurized_tube', 'thermodynamic_conductor',
                                          'universal_cable', 'logistical_transporter')
                for t in ('basic', 'advanced', 'elite', 'ultimate')} | {
    f'{NS}:restrictive_transporter', f'{NS}:diversion_transporter'}
# Assets written elsewhere: the energy cubes by scripts/import_energy_cube.py (custom model loader
# turned into plain models), the debug blocks and transmitters by gen_resources.py.
ASSET_SKIP = {f'{NS}:{t}_energy_cube' for t in ('basic', 'advanced', 'elite', 'ultimate', 'creative')} | {
    f'{NS}:debug_energy_source', f'{NS}:debug_energy_sink', f'{NS}:debug_chemical_source'} | TRANSMITTERS | {
    f'{NS}:debug_radioactive_source'}
# Item definitions written by gen_resources.py (upstream's use a custom item model type).
ITEM_SKIP = {f'{NS}:{t}_fluid_tank' for t in ('basic', 'advanced', 'elite', 'ultimate', 'creative')} | TRANSMITTERS | {
    f'{NS}:geiger_counter'}
# Upstream blockstate variants mapped to the boolean states the native mod sets (Horizon block states here are
# booleans): the Boiler Valve's `mode` becomes `active` (the coolant mode is not ported).
STATE_RENAMES = {f'{NS}:boiler_valve': {'mode=input': 'active=false', 'mode=output_steam': 'active=true'}}
# The Seismic Vibrator's item definition is written by gen_resources.py (upstream's model is a neoforge:composite).
ITEM_SKIP |= {f'{NS}:seismic_vibrator'}
# W6 modules (session w6-modules-meka): gen_resources.py writes the item definitions of the Module (a select on the
# type's `custom_model_data` string), the Meka-Tool (upstream: an OBJ model) and the MekaSuit (upstream: a tint type
# of Mekanism's own).
ITEM_SKIP |= {f'{NS}:module', f'{NS}:meka_tool'} | {f'{NS}:mekasuit_{p}' for p in ('helmet', 'bodyarmor', 'pants', 'boots')}

# The Robit's item definition and item model are written by gen_resources.py (upstream's is the special model
# type `mekanism:robit`, session w6-robit-qio).
ITEM_SKIP |= {f'{NS}:robit'}
REF = re.compile(r'"(#?)(mekanism|mekanismgenerators):([a-z0-9_/.]+)"')
# Mekanism machine recipe types whose machine exists here.
MACHINE_RECIPES = {'mekanism:metallurgic_infusing', 'mekanism:chemical_conversion', 'mekanism:enriching',
                   'mekanism:crushing', 'mekanism:compressing', 'mekanism:combining', 'mekanism:sawing',
                   'mekanism:purifying', 'mekanism:injecting', 'mekanism:oxidizing', 'mekanism:chemical_infusing',
                   'mekanism:separating', 'mekanism:rotary', 'mekanism:dissolution', 'mekanism:washing',
                   'mekanism:crystallizing', 'mekanism:pigment_extracting', 'mekanism:pigment_mixing',
                   'mekanism:painting', 'mekanism:reaction', 'mekanism:centrifuging', 'mekanism:activating',
                   'mekanism:nucleosynthesizing'}
# W8: Mekanism's special crafting recipes, crafting serializers registered by native/mekanism_native/src/crafting_recipes.rs.
SPECIAL_CRAFTING = {'mekanism:bin_extract', 'mekanism:bin_insert', 'mekanism:clear_configuration',
                    # W8: read by process.rs `charge_from_slot` (energy slots), shipped as upstream's.
                    'mekanism:energy_conversion'}
# Recipes whose `input` and `output` are both chemicals.
CHEMICAL_TO_CHEMICAL = {'mekanism:centrifuging', 'mekanism:activating'}
# Chemicals with Mekanism's infuse-type attribute: what the Metallurgic Infuser takes.
INFUSE_TYPES = {f'{NS}:{t}' for t in ('carbon', 'redstone', 'diamond', 'refined_obsidian', 'tin', 'gold',
                                      'bio', 'fungi')}
# Chemicals a machine's buffer is filled with from items (`chemical_conversion`): the infuse types
# the Osmium Compressor's osmium, the Purification and Injection Chambers' oxygen and hydrogen
# chloride, and (Wave 10) the Dissolution Chamber's sulfuric acid, filled from its acid item slot. (Water vapor, the injector's third chemical, has no item conversion upstream.)
BUFFER_CHEMICALS = INFUSE_TYPES | {f'{NS}:{c}' for c in ('osmium', 'oxygen', 'hydrogen_chloride', 'sulfuric_acid')}

# Sound events whose block plays them (native/mekanism_native loops them while running).
SOUNDS = {
    NS: ['tile.machine.metallurgic_infuser', 'tile.machine.enrichment_chamber', 'tile.machine.crusher',
         'tile.machine.compressor', 'tile.machine.combiner', 'tile.machine.precision_sawmill',
         'tile.machine.energized_smelter',
         'tile.machine.purification_chamber', 'tile.machine.chemical_injection_chamber',
         'tile.machine.chemical_oxidizer', 'tile.machine.chemical_infuser',
         'tile.machine.electrolytic_separator', 'tile.machine.rotary_condensentrator',
         'tile.machine.chemical_dissolution_chamber', 'tile.machine.chemical_washer',
         'tile.machine.chemical_crystallizer', 'tile.machine.nutritional_liquifier',
         'tile.machine.pigment_extractor', 'tile.machine.pigment_mixer', 'tile.machine.painting_machine',
         'tile.machine.pressurized_reaction_chamber', 'tile.machine.isotopic_centrifuge',
         'tile.machine.antiprotonic_nucleosynthesizer',
         # Wave 6 (heaters.rs, alarms.rs).
         'tile.machine.resistive_heater', 'tile.machine.industrial_alarm'],
    'mekanismgenerators': ['tile.generator.heat', 'tile.generator.solar', 'tile.generator.bio',
                           'tile.generator.wind', 'tile.generator.gas'],
}

# M10: lang keys of the radiation damage type and the radiation readouts (`radiations.rs` writes English).
RADIATION_LANG = ['death.attack.mekanism.radiation', 'death.attack.mekanism.radiation.player',
                  'gui.mekanism.radiation_exposure', 'gui.mekanism.radiation_decay_time',
                  'tooltip.mekanism.decay_immune']


# W3 content parity: models of registered blocks that upstream picks in code, not in a blockstate (renderer
# parts, the QIO drive slots, the lit Redstone Adapter, the Digital Miner's holiday screens). Plain models only;
# the native mod may draw them, nothing selects them yet.
EXTRA_MODELS = {
    f'{NS}:pigment_mixer': [f'{NS}:block/pigment_mixer_shaft'],
    f'{NS}:seismic_vibrator': [f'{NS}:block/vibrator_shaft'],
    # W6: the MekaSuit's item models, named by gen_resources.py's item definitions (ITEM_SKIP).
    **{f'{NS}:mekasuit_{p}': [f'{NS}:item/mekasuit_{p}'] for p in ('helmet', 'bodyarmor', 'pants', 'boots')},
    f'{NS}:qio_drive_array': [f'{NS}:block/qio_drive/qio_drive_{s}' for s in ('empty', 'full', 'offline', 'partial')],
    f'{NS}:qio_redstone_adapter': [f'{NS}:block/qio_redstone_adapter_lit'],
    f'{NS}:digital_miner': [f'{NS}:block/digital_miner_active_april_fools', f'{NS}:block/digital_miner_active_may_4th'],
    f'{NS}:thermal_evaporation_block': [f'{NS}:block/thermal_evaporation/block_4'],
}
# Tag types imported besides block and item: their Mekanism members must exist here as data files
# (`data/<ns>/<type>/<path>.json`, e.g. the radiation damage type). Mekanism's own registries (chemicals,
# upgrades) and data components are not content types here.
TAG_KINDS = ('block', 'item', 'entity_type', 'damage_type', 'fluid', 'game_event', 'mob_effect')


def flat_or(ingredient):
    """NeoForge's `neoforge:or` (any child matches) as a plain list, which Horizon reads."""
    if isinstance(ingredient, dict) and ingredient.get('type') == 'neoforge:or':
        children = ingredient['values']
    elif isinstance(ingredient, list):
        children = ingredient
    else:
        return ingredient
    out = []
    for v in children:
        v = flat_or(v)
        out.extend(v if isinstance(v, list) else [v])
    return out


def without(up, ingredient):
    """NeoForge's `neoforge:difference` (a Mekanism item tag minus one item, the Painting Machine's colorable
    items) as a plain list of ids: Horizon reads no such ingredient. Other ingredients stay."""
    if not (isinstance(ingredient, dict) and ingredient.get('type', ingredient.get('neoforge:ingredient_type')) == 'neoforge:difference'):
        return ingredient
    ns, _, path = ingredient['base'][1:].partition(':')
    tag = json.loads((up / 'src/datagen/generated' / NS / 'data' / ns / 'tags/item' / f'{path}.json').read_text(encoding='utf-8'))
    return [v for v in tag['values'] if v != ingredient['subtracted']]


def fluid_id(gen, ref):
    """The fluid a recipe's fluid tag stands for: `#minecraft:water` is water, `#c:brine` the first fluid of
    upstream's tag (`mekanism:brine`, `#c:deuterium` `mekanismgenerators:deuterium`; the tags hold one fluid
    and its flowing form), as the id the native mod's tanks use. None for anything else."""
    if not ref.startswith('#'):
        return ref
    ns, _, path = ref[1:].partition(':')
    if ns == 'minecraft':
        return f'minecraft:{path}'
    if ns == 'c':
        for root in gen.values():
            tag = root / 'data/c/tags/fluid' / f'{path}.json'
            if tag.is_file():
                return json.loads(tag.read_text(encoding='utf-8'))['values'][0]
    return None


def world_fluid(ns, path):
    """Whether `<ns>:<path>` is a world fluid here, its source or flowing form: a fluid file with `world`
    (`data/<ns>/horizon/fluid/<id>.json`, written by scripts/gen_chemicals.py)."""
    for name in (path, path.removeprefix('flowing_')):
        f = content(ns) / 'data' / ns / 'horizon/fluid' / f'{name}.json'
        if f.is_file() and 'world' in json.loads(f.read_text(encoding='utf-8')):
            return name == path or path.startswith('flowing_')
    return False


# World fluid buckets (session w4-mod-fluids): upstream's item definitions draw the fluid through NeoForge's
# `neoforge:item/mask/bucket_fluid`, a sprite Horizon does not ship and a mod may not add in that namespace.
# The package has its own: the opening of vanilla's bucket (rows 2-5 of `item/bucket`), opaque white.
BUCKET_MASK = 'item/mask/bucket_fluid'
BUCKET_MASK_ROWS = ['................', '................', '.....######.....', '...##########...',
                    '...##########...', '.....######.....'] + ['................'] * 10


def png(rows):
    """A 16 x 16 RGBA PNG: `#` opaque white, `.` transparent."""
    import struct
    import zlib
    raw = b''.join(b'\x00' + b''.join(b'\xff\xff\xff\xff' if c == '#' else b'\x00' * 4 for c in row) for row in rows)

    def chunk(kind, data):
        return struct.pack('>I', len(data)) + kind + data + struct.pack('>I', zlib.crc32(kind + data))
    return (b'\x89PNG\r\n\x1a\n' + chunk(b'IHDR', struct.pack('>IIBBBBB', 16, len(rows), 8, 6, 0, 0, 0))
            + chunk(b'IDAT', zlib.compress(raw)) + chunk(b'IEND', b''))


def content(ns):
    return ROOT / 'content' / ns


def main(up):
    gen = {ns: up / 'src/datagen/generated' / ns for ns in SOURCES}
    asset_roots = {ns: [gen[ns] / 'assets' / ns, up / src / 'assets' / ns] for ns, src in SOURCES.items()}
    reg = json.loads((ROOT / 'scripts/registry.json').read_text(encoding='utf-8'))
    known = {f'{ns}:{i}' for ns, r in reg.items() for i in r['items'] + r['blocks']}
    stats = {}

    def find(ns, rel):
        for r in asset_roots[ns]:
            if (r / rel).is_file():
                return r / rel
        return None

    def copy_asset(ns, rel):
        src = find(ns, rel)
        if not src:
            return None
        dst = content(ns) / 'assets' / ns / rel
        dst.parent.mkdir(parents=True, exist_ok=True)
        shutil.copyfile(src, dst)
        return src

    def split(ref):
        ns, _, path = ref.partition(':')
        return (ns, path) if ns in SOURCES else (None, None)

    # --- models + textures, followed transitively ---
    seen_models, textures = set(), set()

    def model(ref):
        ns, path = split(ref)
        if not ns or ref in seen_models:
            return
        seen_models.add(ref)
        src = copy_asset(ns, f'models/{path}.json')
        if not src:
            print(f'  missing model {ref}')
            return
        data = json.loads(src.read_text(encoding='utf-8'))
        if 'parent' in data:
            model(data['parent'])
        for tex in data.get('textures', {}).values():
            if isinstance(tex, str) and split(tex)[0]:
                textures.add(tex)
        for v in data.get('children', {}).values() if isinstance(data.get('children'), dict) else []:
            if isinstance(v, dict) and 'parent' in v:
                model(v['parent'])
            # A composite child's own textures (the active Smelting Factory's front) are used too.
            for tex in (v.get('textures', {}) if isinstance(v, dict) else {}).values():
                if isinstance(tex, str) and split(tex)[0]:
                    textures.add(tex)

    def walk_models(obj):
        if isinstance(obj, dict):
            for k, v in obj.items():
                if k == 'model' and isinstance(v, str):
                    model(v)
                else:
                    walk_models(v)
        elif isinstance(obj, list):
            for v in obj:
                walk_models(v)

    for full in sorted(known - ASSET_SKIP):
        ns, id_ = split(full)
        for kind in ('blockstates', 'items'):
            if kind == 'items' and full in ITEM_SKIP:
                continue
            src = copy_asset(ns, f'{kind}/{id_}.json')
            if src and kind == 'blockstates' and full in STATE_RENAMES:
                dst = content(ns) / 'assets' / ns / kind / f'{id_}.json'
                variants = json.loads(dst.read_text(encoding='utf-8'))['variants']
                renamed = {STATE_RENAMES[full][k]: v for k, v in variants.items() if k in STATE_RENAMES[full]}
                dst.write_text(json.dumps({'variants': renamed}, indent=2) + '\n', encoding='utf-8')
            if src:
                walk_models(json.loads(src.read_text(encoding='utf-8')))
            elif kind == 'items':
                print(f'  no upstream item definition for {full}')
    # W3 content parity: models no blockstate or item definition names, of blocks registered here.
    for full, refs in EXTRA_MODELS.items():
        if full in known:
            for ref in refs:
                model(ref)
    # W6: the module textures, which gen_resources.py's per-type models name (both namespaces).
    if f'{NS}:module' in known:
        for ns in SOURCES:
            for r in asset_roots[ns]:
                for f in (r / 'textures/item/module').glob('*.png'):
                    textures.add(f'{ns}:item/module/{f.stem}')
    for tex in sorted(textures):
        ns, path = split(tex)
        for suffix in ('.png', '.png.mcmeta'):
            if not copy_asset(ns, f'textures/{path}{suffix}') and suffix == '.png':
                print(f'  missing texture {tex}')
    # The transmitters' own models are written by gen_resources.py, so nothing above follows them to
    # their textures: copy those here (`block/models/multipart/<id>.png` and `<id>_vertical.png`).
    for full in sorted(TRANSMITTERS):
        for suffix in ('', '_vertical'):
            if not copy_asset(NS, f'textures/block/models/multipart/{full.partition(":")[2]}{suffix}.png'):
                print(f'  missing transmitter texture {full}{suffix}')
    stats['models'], stats['textures'] = len(seen_models), len(textures)

    # --- recipes ---
    chem_tags = {}
    # Generators' chemical tags (`#mekanism:deuterium`) are in its own datagen folder.
    for f in (f for root in gen.values() for f in (root / 'data/mekanism/tags/mekanism/chemical').glob('*.json')):
        values = json.loads(f.read_text(encoding='utf-8')).get('values', [])
        if values and isinstance(values[0], str):
            # A tag of several chemicals (water vapor, steam) becomes its first.
            chem_tags[f'#{NS}:{f.stem}'] = values[0]
    n = 0
    for ns in SOURCES:
        recipe_dir = gen[ns] / 'data' / ns / 'recipe'
        for src in recipe_dir.rglob('*.json'):
            text = src.read_text(encoding='utf-8')
            recipe = json.loads(text)
            kind = recipe.get('type')
            if kind == 'mekanism:mek_data':
                # Shaped crafting that also carries the inputs' stored contents over. Horizon has no such
                # type yet, so it is plain shaped crafting: a crafted cube starts empty.
                recipe['type'] = 'minecraft:crafting_shaped'
                text = json.dumps(recipe, indent=2)
            elif kind in SPECIAL_CRAFTING:
                pass  # shipped as upstream's `{"type": ...}`
            elif kind in MACHINE_RECIPES:
                # Read by native/mekanism_native (Horizon keeps mod recipe types as their JSON).
                # Conversions only into a machine's buffer; the others feed later machines.
                if kind == 'mekanism:chemical_conversion' and recipe['output']['id'] not in BUFFER_CHEMICALS:
                    continue
                # A chemical tag becomes its one chemical; a plain id stays. Chemical-to-chemical
                # recipes (centrifuging, activating) have it as `input`.
                chem = recipe.get('chemical_input') or (recipe['input'] if kind in CHEMICAL_TO_CHEMICAL else None)
                if chem:
                    tag = chem['ingredient']
                    if tag.startswith('#'):
                        if tag not in chem_tags:
                            print(f'  unresolved chemical {tag} in {src.name}')
                            continue
                        chem['ingredient'] = chem_tags[tag]
                # The fluid a separating or rotary recipe takes: its tag becomes the fluid's id.
                fluid = recipe.get('input') if kind == 'mekanism:separating' else recipe.get('fluid_input')
                if fluid:
                    # Generators' chemicals (`mekanismgenerators:deuterium`) get their tank id in the native
                    # mod (`chemicals::from_recipe`), so the heavy water separation comes along.
                    if not fluid_id(gen, fluid['ingredient']):
                        print(f'  unresolved fluid {fluid["ingredient"]} in {src.name}')
                        continue
                    fluid['ingredient'] = fluid_id(gen, fluid['ingredient'])
                if kind == 'mekanism:reaction' or not fluid:
                    for slot in ('input', 'item_input', 'main_input', 'extra_input'):
                        if slot in recipe and kind not in CHEMICAL_TO_CHEMICAL:
                            recipe[slot]['ingredient'] = flat_or(without(up, recipe[slot]['ingredient']))
                text = json.dumps(recipe, indent=2)
            elif kind == 'mekanism:evaporating':
                # W6 content parity: shipped as upstream's. evaporation.rs hardcodes these two recipes and
                # does not read them.
                pass
            elif kind not in VANILLA_RECIPES:
                continue
            # W6 modules: a module recipe's result carries its type as the data component `mekanism:module_type`,
            # unknown here. The native mod reads `custom_data.mekanism_module` instead; `custom_model_data` picks the
            # texture and `item_name` the type's name (modules.rs `module_stack` writes the same).
            result = recipe.get('result') if isinstance(recipe.get('result'), dict) else {}
            module_type = result.get('components', {}).pop('mekanism:module_type', None)
            if module_type:
                m_ns, m_path = module_type.split(':')
                result['components'].update({
                    'minecraft:custom_data': {'mekanism_module': module_type},
                    'minecraft:custom_model_data': {'strings': [m_path]},
                    'minecraft:item_name': {'translate': f'module.{m_ns}.{m_path}'}})
                text = json.dumps(recipe, indent=2)
            # `type` and `group` name no item, chemicals are no items; every other plain Mekanism id
            # must be registered.
            skip = ('type', 'group', 'chemical_input', 'fluid_input', 'fluid_output', 'chemical_output') + (
                ('output',) if kind in ('mekanism:chemical_conversion', 'mekanism:oxidizing', 'mekanism:dissolution',
                                        'mekanism:washing') else ()) + (
                ('left_input', 'right_input', 'output') if kind in ('mekanism:chemical_infusing', 'mekanism:pigment_mixing') else ()) + (
                ('output',) if kind == 'mekanism:pigment_extracting' else ()) + (
                ('input', 'output') if kind == 'mekanism:separating' else ()) + (
                ('input',) if kind == 'mekanism:crystallizing' else ()) + (
                ('input', 'output') if kind in CHEMICAL_TO_CHEMICAL or kind == 'mekanism:evaporating' else ())
            scanned = {k: v for k, v in recipe.items() if k not in skip}
            if kind == 'mekanism:reaction' and 'output' in scanned:
                # Only the item output names an item; its chemical output is a chemical id.
                scanned['output'] = scanned['output'].get('item', {})
            if module_type:
                # The type id in `custom_data` names no item.
                scanned['result'] = {'id': result['id']}
            scan = json.dumps(scanned)
            refs = {f'{m.group(2)}:{m.group(3)}' for m in REF.finditer(scan) if not m.group(1)}
            if refs <= known:
                dst = content(ns) / 'data' / ns / 'recipe' / src.relative_to(recipe_dir)
                dst.parent.mkdir(parents=True, exist_ok=True)
                dst.write_text(text, encoding='utf-8')
                n += 1
    stats['recipes'] = n

    # --- tags (block + item), filtered and merged ---
    def keep_value(v, kind):
        if not isinstance(v, str) or v.startswith('#') or not split(v)[0]:
            return True
        if kind in ('block', 'item'):
            return v in known
        v_ns, v_path = split(v)
        if kind == 'fluid':
            return world_fluid(v_ns, v_path)
        if kind == 'entity_type':
            # W7: content entity types are declared under `data/<ns>/horizon/entity_type/` (the Robit).
            return any((content(m) / 'data' / v_ns / 'horizon' / 'entity_type' / f'{v_path}.json').is_file() for m in SOURCES)
        return any((content(m) / 'data' / v_ns / kind / f'{v_path}.json').is_file() for m in SOURCES)

    n = 0
    for ns in SOURCES:
        # Horizon lets a content mod add tags only to its own, vanilla and convention (c) namespaces.
        # W6 content parity: the generators also add to Mekanism's own tags (`mekanism:structures`).
        for data_ns in (gen[ns] / 'data' / d for d in dict.fromkeys((ns, NS, 'minecraft', 'c'))):
            for kind in TAG_KINDS:
                tag_dir = data_ns / 'tags' / kind
                if not tag_dir.is_dir():
                    continue
                for src in tag_dir.rglob('*.json'):
                    up_tag = json.loads(src.read_text(encoding='utf-8'))
                    keep = [v for v in up_tag.get('values', []) if keep_value(v, kind)]
                    # W6 content parity: Horizon's tag loader reads NeoForge's `remove` (the Hazmat Suit leaves
                    # `minecraft:trimmable_armor`); only ids that exist here are kept.
                    remove = [v for v in up_tag.get('remove', []) if keep_value(v, kind)]
                    # W7: upstream's empty Mekanism block/mob_effect tags (miner_blacklist, incorrect_for_*) ship as
                    # empty tags: parity, harmless.
                    if not keep and not remove and not (data_ns.name == NS and kind in ('block', 'mob_effect')
                                                        and not up_tag.get('values')):
                        continue
                    dst = content(ns) / 'data' / data_ns.name / 'tags' / kind / src.relative_to(tag_dir)
                    old = json.loads(dst.read_text(encoding='utf-8')) if dst.exists() else {}
                    tag = {'replace': False, 'values': list(dict.fromkeys(old.get('values', []) + keep))}
                    if remove or old.get('remove'):
                        tag['remove'] = list(dict.fromkeys(old.get('remove', []) + remove))
                    dst.parent.mkdir(parents=True, exist_ok=True)
                    dst.write_text(json.dumps(tag, indent=2) + '\n', encoding='utf-8')
                    n += 1
    # A tag naming a Mekanism tag that is not shipped here (the fission reactor's) would fail to load:
    # drop such references, and tags left empty, until none is left.
    tag_files = {f for ns in SOURCES for f in (content(ns) / 'data').glob('*/tags/*/**/*.json')}
    changed = True
    while changed:
        changed = False
        for f in sorted(tag_files):
            kind_dir = f.parent
            while kind_dir.parent.name != 'tags':
                kind_dir = kind_dir.parent

            def exists(ref):
                ns, path = split(ref[1:])
                if not ns and kind_dir.name in TAG_KINDS[2:] and ref.startswith('#c:'):
                    # Convention tags of the other types are only what is shipped here (`c:radiation_immune`
                    # names only the Robit, so it is not).
                    ns, path = 'c', ref[3:]
                return not ns or any((content(m) / 'data' / ns / 'tags' / kind_dir.name / f'{path}.json').is_file()
                                     for m in SOURCES)

            data = json.loads(f.read_text(encoding='utf-8'))
            keep = [v for v in data['values'] if not (isinstance(v, str) and v.startswith('#')) or exists(v)]
            if keep == data['values']:
                continue
            changed = True
            if keep:
                f.write_text(json.dumps({**data, 'values': keep}, indent=2) + '\n', encoding='utf-8')
            else:
                f.unlink()
                tag_files.discard(f)
                n -= 1
    stats['tags'] = n

    # --- sounds ---
    n = 0
    for ns, events in SOUNDS.items():
        src = find(ns, 'sounds.json')
        up_sounds = json.loads(src.read_text(encoding='utf-8'))
        dst = content(ns) / 'assets' / ns / 'sounds.json'
        ours = json.loads(dst.read_text(encoding='utf-8')) if dst.exists() else {}
        for event in events:
            entry = up_sounds[event]
            ours[event] = entry
            for sound in entry['sounds']:
                s_ns, path = split(sound if isinstance(sound, str) else sound['name'])
                if not copy_asset(s_ns, f'sounds/{path}.ogg'):
                    print(f'  missing sound {s_ns}:{path}')
                n += 1
        dst.write_text(json.dumps(dict(sorted(ours.items())), indent=2) + '\n', encoding='utf-8')
    stats['sounds'] = n

    # --- names ---
    # W3 content parity: every upstream key of every upstream language (Horizon layers a language over en_us,
    # so a key missing in one falls back to English), merged over ours, which keeps the keys only we have
    # (debug blocks, Energy Cube screen, upgrade items). Keys of content not ported yet are unused text.
    # Language codes are lower case; upstream also has an empty `ry_UA.json` next to `ry_ua.json`, which would
    # collide with it on case-insensitive file systems (Windows), so mixed-case names are skipped.
    langs = {ns: sorted({p.stem for r in asset_roots[ns] for p in (r / 'lang').glob('*.json') if p.stem == p.stem.lower()})
             for ns in SOURCES}
    for ns in SOURCES:
        for lang in langs[ns]:
            up_lang = {}
            for r in reversed(asset_roots[ns]):  # generated over hand-written
                if (r / 'lang' / f'{lang}.json').is_file():
                    up_lang.update(json.loads((r / 'lang' / f'{lang}.json').read_text(encoding='utf-8')))
            dst = content(ns) / f'assets/{ns}/lang/{lang}.json'
            ours = json.loads(dst.read_text(encoding='utf-8')) if dst.exists() else {}
            ours.update(up_lang)
            dst.parent.mkdir(parents=True, exist_ok=True)
            dst.write_text(json.dumps(dict(sorted(ours.items())), indent=2, ensure_ascii=False) + '\n',
                           encoding='utf-8')

    # --- M07 upgrades and Configurator (session m07-machine-framework) ---
    # Upstream's one `mekanism:upgrade` item (a data component picks the kind) is one item per kind here, with
    # its model, texture, name and recipe; the Configurator's definition drops the component-selected models
    # (Horizon has no `mekanism:configurator_mode` component) for its default model.
    # W6 content parity: each kind's model fills upstream's template `item/upgrade` (`layer0` = `#upgrade`, the
    # texture upstream's `mekanism:component_item` model picks), and its recipe keeps upstream's id `upgrade/<kind>`.
    ns_dir = content(NS)
    copy_asset(NS, 'models/item/upgrade.json')
    for kind in ('speed', 'energy', 'muffling', 'chemical', 'anchor', 'filter', 'stone_generator', 'xp_containment'):
        item_id = f'upgrade_{kind}'
        copy_asset(NS, f'textures/item/upgrade/{kind}.png')
        for rel, obj in ((f'assets/{NS}/items/{item_id}.json',
                          {'model': {'type': 'minecraft:model', 'model': f'{NS}:item/{item_id}'}}),
                         (f'assets/{NS}/models/item/{item_id}.json',
                          {'parent': f'{NS}:item/upgrade', 'textures': {'upgrade': f'{NS}:item/upgrade/{kind}'}})):
            (ns_dir / rel).parent.mkdir(parents=True, exist_ok=True)
            (ns_dir / rel).write_text(json.dumps(obj, indent=2) + '\n', encoding='utf-8')
        recipe = json.loads((gen[NS] / f'data/{NS}/recipe/upgrade/{kind}.json').read_text(encoding='utf-8'))
        recipe['result'] = {'id': f'{NS}:{item_id}'}
        dst = ns_dir / f'data/{NS}/recipe/upgrade/{kind}.json'
        dst.parent.mkdir(parents=True, exist_ok=True)
        dst.write_text(json.dumps(recipe, indent=2) + '\n', encoding='utf-8')
    configurator = ns_dir / f'assets/{NS}/items/configurator.json'
    configurator.write_text(json.dumps({'model': {'type': 'minecraft:model', 'model': f'{NS}:item/configurator'}},
                                       indent=2) + '\n', encoding='utf-8')
    for lang in langs[NS]:
        src = find(NS, f'lang/{lang}.json')
        if not src:
            continue
        up_lang = json.loads(src.read_text(encoding='utf-8'))
        dst = ns_dir / f'assets/{NS}/lang/{lang}.json'
        ours = json.loads(dst.read_text(encoding='utf-8'))
        # A language without its own `%1$s` format keeps English's upgrade names (Horizon falls back to en_us).
        fmt = up_lang.get('gui.mekanism.upgrade', '%1$s Upgrade' if lang == 'en_us' else '')
        for kind in ('speed', 'energy', 'muffling', 'chemical', 'anchor', 'filter', 'stone_generator', 'xp_containment'):
            name = up_lang.get(f'upgrade.mekanism.{kind}')
            if name and '%1$s' in fmt:
                ours[f'item.{NS}.upgrade_{kind}'] = fmt.replace('%1$s', name)
            else:
                ours.pop(f'item.{NS}.upgrade_{kind}', None)
        dst.write_text(json.dumps(dict(sorted(ours.items())), indent=2, ensure_ascii=False) + '\n', encoding='utf-8')

    # --- World fluids (session w4-mod-fluids): bucket mask, fluid sprites and their atlas source ---
    mask = content(NS) / f'assets/{NS}/textures/{BUCKET_MASK}.png'
    mask.parent.mkdir(parents=True, exist_ok=True)
    mask.write_bytes(png(BUCKET_MASK_ROWS))
    for ns in SOURCES:
        for f in (content(ns) / f'assets/{ns}/items').glob('*_bucket.json'):
            text = f.read_text(encoding='utf-8')
            if 'neoforge:item/mask/bucket_fluid' in text:
                f.write_text(text.replace('neoforge:item/mask/bucket_fluid', f'{NS}:{BUCKET_MASK}'), encoding='utf-8')
    # The still and flowing sprites the fluid files and the native fluid models name (`mek_liquid/`), in the
    # block atlas through upstream's `directory` source (its `mek_chemical` source has no files here).
    for name in ('liquid', 'liquid_flow', 'steam', 'steam_flow'):
        for suffix in ('.png', '.png.mcmeta'):
            if not copy_asset(NS, f'textures/mek_liquid/{name}{suffix}') and suffix == '.png':
                print(f'  missing fluid sprite mek_liquid/{name}')
    atlas = json.loads((gen[NS] / 'assets/minecraft/atlases/blocks.json').read_text(encoding='utf-8'))
    atlas['sources'] = [src for src in atlas['sources'] if src.get('source') == 'mek_liquid']
    # Wave 6 (session w6-robit-qio): the Robit's skins, drawn by its item model and entity renderer from this atlas
    # (upstream has its own atlas `mekanism:entity/robit`, `atlases/entity/robit.json`).
    atlas['sources'].append({'type': 'minecraft:directory', 'source': 'entity/robit', 'prefix': 'entity/robit/'})
    # Wave 6 (session w6-additions-fold): the balloon's textures, drawn by its item models and entity renderer
    # (upstream: `mekanismadditions`' own `assets/minecraft/atlases/blocks.json`; one package holds one such file).
    for name in ('balloon', 'balloon_string'):
        atlas['sources'].append({'type': 'minecraft:single', 'resource': f'mekanismadditions:entity/{name}'})
    dst = content(NS) / 'assets/minecraft/atlases/blocks.json'
    dst.parent.mkdir(parents=True, exist_ok=True)
    dst.write_text(json.dumps(atlas, indent=2) + '\n', encoding='utf-8')
    # --- end w4-mod-fluids ---
    # --- W6 content parity: armor trim materials (their items carry `minecraft:provides_trim_material`, written
    # by gen_resources.py) and the palettes they and the Mekanism Tools armors' `trim_overrides` name ---
    for src in sorted((gen[NS] / f'data/{NS}/trim_material').glob('*.json')):
        dst = content(NS) / f'data/{NS}/trim_material' / src.name
        dst.parent.mkdir(parents=True, exist_ok=True)
        shutil.copyfile(src, dst)
    for src in sorted((up / SOURCES[NS] / f'assets/{NS}/textures/palettes/trim').glob('*.png')):
        copy_asset(NS, f'textures/palettes/trim/{src.name}')
    # --- end W6 trims ---
    for ns in SOURCES:
        shutil.copyfile(up / 'LICENSE', content(ns) / 'LICENSE-MEKANISM')
    # --- M08/W4: the Crafting Formula's item model selects on the custom property
    # `mekanism:crafting_formula` (invalid/encoded), which Horizon does not know. The native mod writes the
    # state as `minecraft:custom_model_data` strings (assemblicators.rs), so select on those instead.
    formula = content('mekanism') / 'assets/mekanism/items/crafting_formula.json'
    if formula.exists():
        look = lambda m: {'type': 'minecraft:model', 'model': f'mekanism:item/{m}'}
        formula.write_text(json.dumps({'model': {
            'type': 'minecraft:select', 'property': 'minecraft:custom_model_data', 'index': 0,
            'cases': [{'when': 'invalid', 'model': look('crafting_formula_invalid')},
                      {'when': 'encoded', 'model': look('crafting_formula_encoded')}],
            'fallback': look('crafting_formula')}}, indent=2) + '\n', encoding='utf-8')
    # Wave 5: the Configuration Card's model is a condition on `mekanism:config_card` (holds data), unknown to
    # Horizon. The native mod (cards.rs) writes `encoded` as a `minecraft:custom_model_data` string instead.
    card = content('mekanism') / 'assets/mekanism/items/configuration_card.json'
    if card.exists():
        look = lambda m: {'type': 'minecraft:model', 'model': f'mekanism:item/{m}'}
        card.write_text(json.dumps({'model': {
            'type': 'minecraft:select', 'property': 'minecraft:custom_model_data', 'index': 0,
            'cases': [{'when': 'encoded', 'model': look('configuration_card_encoded')}],
            'fallback': look('configuration_card')}}, indent=2) + '\n', encoding='utf-8')
    # `mekanism:holiday_selector` is a Mekanism blockstate type Horizon does not know; keep the plain model.
    for f in (content('mekanism') / 'assets/mekanism/blockstates').glob('*.json'):
        text = f.read_text(encoding='utf-8')
        if 'holiday_selector' not in text:
            continue
        state = json.loads(text)
        for variant in state.get('variants', {}).values():
            variant.pop('type', None)
            variant.pop('holidays', None)
        f.write_text(json.dumps(state, indent=2) + '\n', encoding='utf-8')
    # QIO (M08): the drive array's `mekanism:qio_drive` and the redstone adapter's
    # `mekanism:special/qio_redstone_adapter` blockstate types are Mekanism's own; keep the plain model
    # (the adapter's unlit one; its lit model is built at runtime upstream). Rotations to 0..270.
    for f in (content('mekanism') / 'assets/mekanism/blockstates').glob('qio_*.json'):
        state = json.loads(f.read_text(encoding='utf-8'))
        for variant in state.get('variants', {}).values():
            variant.pop('type', None)
            variant.pop('lit', None)
            unlit = variant.pop('unlit', None)
            if unlit and 'model' not in variant:
                variant['model'] = unlit
            for axis in ('x', 'y'):
                if axis in variant:
                    variant[axis] %= 360
        f.write_text(json.dumps(state, indent=2) + '\n', encoding='utf-8')
    # Wave 6 (session w6-robit-qio): the Robit (gen_resources.py writes its item definition and item model: upstream's is the special model
    # type `mekanism:robit`): its two models (base and Allay skin), every skin texture and the particle.
    # Before the QIO loops below: they reuse the name `model` for a dict.
    for name in ('robit', 'robit_allay'):
        model(f'{NS}:robit/{name}')
    copy_asset(NS, 'textures/item/robit_particle.png')
    for root in asset_roots[NS]:
        for tex_file in sorted((root / 'textures/entity/robit').glob("*.png")):
            copy_asset(NS, f'textures/entity/robit/{tex_file.name}')
    # QIO item definitions: `mekanism:qio_drive_item` and the `mekanism:color_component` tint are
    # Mekanism's own; keep the plain model.
    for f in (content('mekanism') / 'assets/mekanism/items').glob('qio_*.json'):
        model = json.loads(f.read_text(encoding='utf-8')).get('model', {})
        if model.get('type') != 'minecraft:model' or 'tints' in model:
            plain = {'type': 'minecraft:model', 'model': model.get('model')}
            f.write_text(json.dumps({'model': plain}, indent=2) + '\n', encoding='utf-8')
    # Wave 6 (session w6-robit-qio): the Portable QIO Dashboard's definition tints its LED with
    # `mekanism:color_component` and its model gives the LED layer as a NeoForge sprite object
    # (`neoforge_data.light_emission`); both are Mekanism's/NeoForge's own: plain model, plain sprite.
    textures_extra = set()
    for f in (content('mekanism') / 'assets/mekanism/items').glob('portable_qio_dashboard.json'):
        model = json.loads(f.read_text(encoding='utf-8')).get('model', {})
        f.write_text(json.dumps({'model': {'type': 'minecraft:model', 'model': model.get('model')}}, indent=2) + '\n',
                     encoding='utf-8')
    for f in (content('mekanism') / 'assets/mekanism/models/item').glob('portable_qio_dashboard.json'):
        data = json.loads(f.read_text(encoding='utf-8'))
        for k, v in list(data.get('textures', {}).items()):
            if isinstance(v, dict) and 'sprite' in v:
                data['textures'][k] = v['sprite']
                textures_extra.add(v['sprite'])
        f.write_text(json.dumps(data, indent=2) + '\n', encoding='utf-8')
    for tex in sorted(textures_extra):
        ns, path = split(tex)
        copy_asset(ns, f'textures/{path}.png')
    # --- end M08 ---
    # --- M10 radiation (session m10-radiation): the Hazmat Suit's worn look (an `equipment` asset and its
    # layer textures), and the lines the radiation damage type and the Dosimeter/Geiger Counter use.
    copy_asset(NS, 'equipment/hazmat.json')
    for layer in ('humanoid', 'humanoid_baby', 'humanoid_leggings'):
        copy_asset(NS, f'textures/entity/equipment/{layer}/hazmat.png')
    # HDPE-Reinforced Elytra (session w3-hdpe-plastic): its `wings` equipment asset and texture.
    copy_asset(NS, 'equipment/hdpe_elytra.json')
    copy_asset(NS, 'textures/entity/equipment/wings/hdpe_elytra.png')
    for lang in ('en_us', 'de_de'):
        src = find(NS, f'lang/{lang}.json')
        dst = ns_dir / f'assets/{NS}/lang/{lang}.json'
        if not src or not dst.exists():
            continue
        up_lang = json.loads(src.read_text(encoding='utf-8'))
        ours = json.loads(dst.read_text(encoding='utf-8'))
        for key in RADIATION_LANG:
            if key in up_lang:
                ours[key] = up_lang[key]
        dst.write_text(json.dumps(dict(sorted(ours.items())), indent=2, ensure_ascii=False) + '\n',
                       encoding='utf-8')
    # --- end M10 ---
    print('imported:', stats)


if __name__ == '__main__':
    main(Path(sys.argv[1]))
