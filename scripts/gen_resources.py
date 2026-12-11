"""Generate the Horizon-specific half of Mekanism's resource content (M02):
registry declarations (`data/<mod>/horizon/`), block loot and ore
generation, for both content mods: `content/mekanism` and, as upstream ships
the generators as their own mod, `content/mekanismgenerators` (M04). Assets, recipes, tags and names come from upstream through
`scripts/import_upstream.py`, which runs after this one.

IDs and ore-generation defaults follow Mekanism 26.3 (`MekanismItems`,
`MekanismBlocks`, `OreType`, `WorldConfig`). Run: `python scripts/gen_resources.py`.
"""
from pathlib import Path
import json

ROOT = Path(__file__).resolve().parents[1]
NS = 'mekanism'
GEN = 'mekanismgenerators'
REGISTRY = ROOT / 'scripts' / 'registry.json'

PRIMARY = ['osmium', 'tin', 'lead', 'uranium']
ALLOYS = ['bronze', 'steel', 'refined_obsidian', 'refined_glowstone']
DUSTS = ['osmium', 'tin', 'lead', 'uranium', 'bronze', 'steel', 'refined_obsidian', 'iron', 'gold',
         'copper', 'diamond', 'emerald', 'netherite', 'lapis_lazuli', 'coal', 'charcoal', 'quartz',
         'obsidian', 'sulfur', 'lithium', 'fluorite']
# Clumps: the Purification Chamber's output from ores and raw metals (crushed into dirty dust later).
CLUMPS = ['osmium', 'tin', 'lead', 'uranium', 'iron', 'gold', 'copper']
# The ore chain's other stages (M06): crystals (Chemical Crystallizer), shards (Injection Chamber) and
# dirty dusts (Crusher, from clumps) of the same seven metals as the clumps.
MISC_ITEMS = ['fluorite_gem', 'salt',
              'basic_control_circuit', 'advanced_control_circuit', 'elite_control_circuit',
              'ultimate_control_circuit', 'alloy_infused', 'alloy_reinforced', 'alloy_atomic',
              'enriched_carbon', 'enriched_redstone', 'enriched_diamond', 'enriched_refined_obsidian',
              'enriched_tin', 'enriched_gold', 'enriched_iron', 'electrolytic_core',
              'dye_base']  # dye_base: the Painting Machine's input for dyes (M06)

# registry ids in declaration order, per content mod (= namespace)
registry = {ns: {'items': [], 'blocks': []} for ns in (NS, GEN)}


def put(rel, obj, ns=NS):
    path = ROOT / 'content' / ns / rel
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(json.dumps(obj, indent=2, ensure_ascii=False) + '\n', encoding='utf-8')


# W6 content parity: armor trim materials (`MekanismTrimMaterials`; `trimMaterial(...)` on the ingots, the
# fluorite gem and the pellets in `PrimaryResource`, `MiscResource`, `MekanismItems`). The item carries
# `minecraft:provides_trim_material`; the `trim_material` files and their palettes come from import_upstream.py.
TRIM_MATERIALS = {**{f'ingot_{m}': m for m in ('osmium', 'tin', 'lead', 'uranium', 'bronze', 'steel',
                                                'refined_obsidian', 'refined_glowstone')},
                  'fluorite_gem': 'fluorite',
                  **{f'pellet_{m}': m for m in ('antimatter', 'plutonium', 'polonium')}}


def item(id_, template='minecraft:iron_ingot', stack=64, ns=NS, components=None, rarity='common'):
    registry[ns]['items'].append(id_)
    if ns == NS and id_ in TRIM_MATERIALS:
        components = {**(components or {}), 'minecraft:provides_trim_material': f'{NS}:{TRIM_MATERIALS[id_]}'}
    put(f'data/{ns}/horizon/item/{id_}.json', {'template': template, 'rarity': rarity, 'max_stack_size': stack,
                                               **({'components': components} if components else {})}, ns)


def loot(id_, drop, count=None, explosion_proof=False, ns=NS):
    entry = {'type': 'minecraft:item', 'name': f'{ns}:{drop}'}
    if count:
        entry['functions'] = [{'function': 'minecraft:set_count',
                               'count': {'type': 'minecraft:uniform', 'min': count[0], 'max': count[1]}}]
    put(f'data/{ns}/loot_table/blocks/{id_}.json', {
        'type': 'minecraft:block',
        'pools': [{'entries': [entry], 'rolls': 1} if explosion_proof else
                  {'condition': {'type': 'minecraft:survives_explosion'}, 'entries': [entry], 'rolls': 1}],
        'random_sequence': f'{ns}:blocks/{id_}',
    }, ns)


def block(id_, template, hardness, resistance, drop=None, count=None, requires_tool=True, extra=None,
          explosion_proof=False, sounds=None, ns=NS, occludes=True):
    registry[ns]['blocks'].append(id_)
    props = {'hardness': hardness, 'explosion_resistance': resistance, 'requires_tool': requires_tool}
    if sounds:
        # Sound type as a vanilla block id; overrides the template's (Horizon `properties.sounds`).
        props['sounds'] = sounds
    if not occludes:
        props['occludes'] = False
    put(f'data/{ns}/horizon/block/{id_}.json', {
        'template': template,
        'properties': props,
        **(extra or {}),
        'item': True,
    }, ns)
    loot(id_, drop or id_, count, explosion_proof, ns)


# --- items ---
for m in PRIMARY:
    item(f'ingot_{m}')
    item(f'raw_{m}', 'minecraft:raw_iron')
    item(f'nugget_{m}', 'minecraft:iron_nugget')
for a in ALLOYS:
    item(f'ingot_{a}')
    item(f'nugget_{a}', 'minecraft:iron_nugget')
for d in DUSTS:
    item(f'dust_{d}', 'minecraft:sugar')
for c in CLUMPS:
    item(f'clump_{c}', 'minecraft:sugar')
    item(f'dirty_dust_{c}', 'minecraft:sugar')
    item(f'shard_{c}', 'minecraft:quartz')
    item(f'crystal_{c}', 'minecraft:quartz')
for i in MISC_ITEMS:
    item(i, 'minecraft:quartz' if i in ('fluorite_gem',) else 'minecraft:iron_ingot')

# --- blocks (hardness/resistance from MekanismBlocks / BlockResource) ---
# Sound types: Mekanism sets none on resource blocks and steel casing (vanilla default STONE), only
# SAND on salt and DEEPSLATE on deepslate ores. Templates iron_block (METAL) and clay (GRAVEL) differ.
STONE = 'minecraft:stone'
for m in PRIMARY:
    block(f'block_{m}', 'minecraft:iron_block', 5.0, 6.0, sounds=STONE)
    block(f'block_raw_{m}', 'minecraft:raw_iron_block', 5.0, 6.0)
    block(f'{m}_ore', 'minecraft:iron_ore', 3.0, 3.0, f'raw_{m}')
    block(f'deepslate_{m}_ore', 'minecraft:deepslate_iron_ore', 4.5, 3.0, f'raw_{m}')
for a in ALLOYS:
    # Refined obsidian is blast-proof in Mekanism (resistance 1200).
    block(f'block_{a}', 'minecraft:iron_block', 50.0 if a == 'refined_obsidian' else 5.0,
          1200.0 if a == 'refined_obsidian' else 6.0, sounds=STONE)
block('block_fluorite', 'minecraft:quartz_block', 5.0, 6.0)
block('fluorite_ore', 'minecraft:diamond_ore', 3.0, 3.0, 'fluorite_gem', (1, 4))
block('deepslate_fluorite_ore', 'minecraft:deepslate_diamond_ore', 4.5, 3.0, 'fluorite_gem', (1, 4))
block('block_charcoal', 'minecraft:coal_block', 5.0, 6.0)
block('block_salt', 'minecraft:clay', 0.5, 0.5, 'salt', (4, 4), requires_tool=False,
      sounds='minecraft:sand')
block('steel_casing', 'minecraft:iron_block', 3.5, 9.0, sounds=STONE)

# --- energy (M03): cubes are ticked/buffered by native/mekanism_native ---
item('energy_tablet', stack=1)
# --- gear (M11): the native mod's `items.rs` gives these their use (docs/ITEM_HOOKS.md) ---
item('dictionary', stack=1)
item('canteen', stack=1)
item('gauge_dropper', stack=1)
# Atomic Disassembler: no durability (a stick template), mines like all four tools at speed 20 (Mekanism's normal mode); the
# energy buffer, weapon bonus and vein mode are native. Base attack 4 (3 + hand), the unpowered value.
item('atomic_disassembler', 'minecraft:stick', stack=1, components={
    'minecraft:enchantable': {'value': 10},
    'minecraft:attribute_modifiers': [
        {'type': 'minecraft:attack_damage', 'amount': 3.0, 'id': 'minecraft:base_attack_damage',
         'operation': 'add_value', 'slot': 'mainhand'},
        {'type': 'minecraft:attack_speed', 'amount': -2.4, 'id': 'minecraft:base_attack_speed',
         'operation': 'add_value', 'slot': 'mainhand'}],
    'minecraft:tool': {'rules': [
        {'blocks': f'#minecraft:mineable/{tool}', 'correct_for_drops': True, 'speed': 20.0}
        for tool in ('pickaxe', 'axe', 'shovel', 'hoe')], 'damage_per_block': 0},
})
# --- worn and held powered gear (M11, `worn.rs`): jetpacks, Free Runners, Scuba, Electric Bow, Flamethrower ---
# Armour is a stick template (no durability: their use is the stored fuel or energy) with `minecraft:equippable`; the
# worn model needs Mekanism's Java renderers and is not ported, so no `asset_id`. Armour values are MekanismStartupConfig's.
def _worn_armor(armor, toughness, slot):
    mid = f'minecraft:armor.{slot}'
    return [{'type': 'minecraft:armor', 'amount': float(armor), 'id': mid, 'operation': 'add_value', 'slot': slot},
            {'type': 'minecraft:armor_toughness', 'amount': float(toughness), 'id': mid, 'operation': 'add_value',
             'slot': slot}]


def _worn(id_, slot, armor=0, toughness=0, enchantable=None):
    comp = {'minecraft:equippable': {'slot': slot}}
    if armor or toughness:
        comp['minecraft:attribute_modifiers'] = _worn_armor(armor, toughness, slot)
    if enchantable:
        comp['minecraft:enchantable'] = {'value': enchantable}
    item(id_, 'minecraft:stick', stack=1, components=comp)


_worn('jetpack', 'chest')
_worn('jetpack_armored', 'chest', 8, 2)
_worn('free_runners', 'feet')
_worn('free_runners_armored', 'feet', 3, 2)
_worn('scuba_mask', 'head', enchantable=9)
_worn('scuba_tank', 'chest')
# Electric Bow: a bow without durability (energy instead); the native mod cancels a shot without energy.
item('electric_bow', 'minecraft:bow', stack=1, components={'!minecraft:max_damage': {}, 'minecraft:enchantable': {'value': 1}})
# Flamethrower: held down like a bow (`use_duration` hook), no durability.
item('flamethrower', 'minecraft:iron_ingot', stack=1)
# Bio Fuel (Crusher output, Bio Generator input) and its block (MekanismBlocks: strength 0.5, grass sound).
item('bio_fuel')
# Pressurized Reaction Chamber products: the substrate (also the chamber's catalyst) and the HDPE pellet.
item('substrate')
# HDPE chain (MekanismItems: all four `Rarity.UNCOMMON`): pellet (Reaction Chamber), sheet (Enrichment Chamber,
# 3 pellets), rod (2x2 pellets), stick (2 rods, `#c:rods/plastic`). Recipes and tags come from upstream.
for hdpe in ('hdpe_pellet', 'hdpe_rod', 'hdpe_sheet', 'hdpe_stick'):
    item(hdpe, rarity='uncommon')
# HDPE-Reinforced Elytra (MekanismItems.HDPE_REINFORCED_ELYTRA): a plain item, vanilla elytra behaviour through
# `minecraft:glider` (set as upstream does, not left to the template); durability 648, epic, repaired with HDPE
# sheets, worn with upstream's `mekanism:hdpe_elytra` equipment asset (wings layer, copied by import_upstream.py).
item('hdpe_elytra', 'minecraft:elytra', stack=1, rarity='epic', components={
    'minecraft:glider': {},
    'minecraft:max_damage': 648,
    'minecraft:equippable': {'slot': 'chest', 'equip_sound': 'minecraft:item.armor.equip_elytra',
                             'asset_id': f'{NS}:hdpe_elytra', 'damage_on_hurt': False},
    'minecraft:repairable': {'items': f'{NS}:hdpe_sheet'}})
# Sawdust: the Precision Sawmill's secondary output from logs (`#c:dusts/wood`).
item('sawdust')
block('block_bio_fuel', 'minecraft:hay_block', 0.5, 0.5, requires_tool=False, sounds='minecraft:grass_block')
CUBE_TIERS = ['basic', 'advanced', 'elite', 'ultimate', 'creative']
# Mekanism's BlockEnergyCube: FACING (all six directions), turned toward the placer by the native mod.
# The barrel template gives that `facing` and a block that opens its menu on use
# (`data/mekanism/horizon/menu/energy_cube.json`, filled by the native mod's screen hooks).
# `port_<side>` shows the side's energy port when its side config is not "none" (set by the native mod).
# Models, blockstates and item definitions come from `scripts/import_energy_cube.py`.
CUBE_SIDES = ['down', 'up', 'north', 'south', 'west', 'east']
CUBE_STATE = {
    'state_properties': {f'port_{d}': {'type': 'boolean'} for d in CUBE_SIDES},
    'default_state': {'facing': 'north', **{f'port_{d}': 'true' for d in CUBE_SIDES}},
}
for tier in CUBE_TIERS:
    # Mekanism drops the cube even when it is blown up (no survives_explosion), with its energy.
    block(f'{tier}_energy_cube', 'minecraft:barrel', 2.0, 2.4, extra=CUBE_STATE, explosion_proof=True)

# --- machines (M05): ticked, powered and drawn by native/mekanism_native ---
# Metallurgic Infuser: BlockTile.defaultProperties (strength 3.5, 16). The barrel template gives
# `facing` and a block that opens its menu; the native mod turns the front (north in Mekanism's
# model) toward the placer, horizontally only. Slots: 0 infusion item, 1 input, 2 output (results).
# Mekanism's energy slot is not ported (see native/mekanism_native/src/infuser.rs).
block('metallurgic_infuser', 'minecraft:barrel', 3.5, 16.0,
      extra={'default_state': {'facing': 'north'}})
put(f'data/{NS}/horizon/menu/metallurgic_infuser.json', {'slots': 3, 'data_slots': 6, 'results': [2]})
# Machine and generator blockstates come from upstream via import_upstream.py.

# Enrichment Chamber and Crusher: BlockTile.defaultProperties (3.5, 16). Slots: 0 input, 1 output
# (results). Upstream's blockstate picks the model by `active`, set by the native mod.
# Osmium Compressor (0 input, 1 osmium item, 2 output; its osmium tank in 2 more data slots),
# Combiner (0 main input, 1 extra input, 2 output) and Precision Sawmill (0 input, 1 output,
# 2 secondary output), Purification Chamber and Chemical Injection Chamber (0 input, 1 conversion
# item, 2 output; tank in 2 data slots like the compressor) the same way; slot order as in native/mekanism_native/src/machine.rs.
MACHINE_MENUS = {
    'enrichment_chamber': {'slots': 2, 'data_slots': 4, 'results': [1]},
    'crusher': {'slots': 2, 'data_slots': 4, 'results': [1]},
    # Energized Smelter: slots as the Enrichment Chamber. It runs `mekanism:smelting` and every
    # `minecraft:smelting` recipe (native/mekanism_native/src/recipe.rs).
    'energized_smelter': {'slots': 2, 'data_slots': 4, 'results': [1]},
    'osmium_compressor': {'slots': 3, 'data_slots': 6, 'results': [2]},
    'combiner': {'slots': 3, 'data_slots': 4, 'results': [2]},
    'precision_sawmill': {'slots': 3, 'data_slots': 4, 'results': [1, 2]},
    'purification_chamber': {'slots': 3, 'data_slots': 6, 'results': [2]},
    'chemical_injection_chamber': {'slots': 3, 'data_slots': 6, 'results': [2]},
}
for m, menu in MACHINE_MENUS.items():
    block(m, 'minecraft:barrel', 3.5, 16.0, extra={
        'state_properties': {'active': {'type': 'boolean'}},
        'default_state': {'facing': 'north', 'active': 'false'}})
    put(f'data/{NS}/horizon/menu/{m}.json', menu)

# Chemical Oxidizer (0 input item; output chemical tank in data slots 4-5) and Chemical Infuser (no item
# slot; left, right, output tanks in data slots 4-9): their chemicals are Horizon fluid tanks kept by the
# native mod. Upstream's blockstates have no `active` variant. One slot is a hidden placeholder where
# the machine has none.
CHEMICAL_MENUS = {
    'chemical_oxidizer': {'slots': 1, 'data_slots': 6, 'results': []},
    'chemical_infuser': {'slots': 1, 'data_slots': 10, 'results': []},
    # Separator: input, left, right tanks (data slots 4-9). Rotary: chemical and fluid tanks (4-7), then its mode.
    'electrolytic_separator': {'slots': 1, 'data_slots': 10, 'results': []},
    'rotary_condensentrator': {'slots': 1, 'data_slots': 9, 'results': []},
    # Dissolution Chamber: 0 input item; acid and slurry tanks (data slots 4-7). Washer: water, dirty and
    # clean slurry tanks (4-9), no slot. Crystallizer: 0 output item; its input tank (4-5).
    'chemical_dissolution_chamber': {'slots': 1, 'data_slots': 8, 'results': []},
    'chemical_washer': {'slots': 1, 'data_slots': 10, 'results': []},
    'chemical_crystallizer': {'slots': 1, 'data_slots': 6, 'results': [0]},
    # Nutritional Liquifier and Pigment Extractor: 0 input item; output tank (data slots 4-5). Pigment Mixer: no
    # slot; left, right, output tanks (4-9). Painting Machine: 0 paintable item, 1 painted item; pigment tank (4-5).
    'nutritional_liquifier': {'slots': 1, 'data_slots': 6, 'results': []},
    'pigment_extractor': {'slots': 1, 'data_slots': 6, 'results': []},
    'pigment_mixer': {'slots': 1, 'data_slots': 10, 'results': []},
    'painting_machine': {'slots': 2, 'data_slots': 6, 'results': [1]},

    # Pressurized Reaction Chamber: 0 input item, 1 output item (results); fluid, chemical and output
    # chemical tanks (4-9). Isotopic Centrifuge: no slot; input and output tanks (4-7), no extras.
    # Solar Neutron Activator: no slot; its tanks (4-7), then its production and best rate (8-9).
    'pressurized_reaction_chamber': {'slots': 2, 'data_slots': 10, 'results': [1]},
    'isotopic_centrifuge': {'slots': 1, 'data_slots': 8, 'results': []},
    'solar_neutron_activator': {'slots': 1, 'data_slots': 10, 'results': []},
    # Antiprotonic Nucleosynthesizer (W5): 0 input item, 1 output item (results); its antimatter tank (4-5).
    'antiprotonic_nucleosynthesizer': {'slots': 2, 'data_slots': 6, 'results': [1]},
}
for m, menu in CHEMICAL_MENUS.items():
    block(m, 'minecraft:barrel', 3.5, 16.0, extra={'default_state': {'facing': 'north'}})
    put(f'data/{NS}/horizon/menu/{m}.json', menu)

# --- factories (M07): 8 types x 4 tiers, ticked and drawn by native/mekanism_native (factory.rs, factories.rs) ---
# BlockTile.defaultProperties (3.5, 16) as the machines; barrel template for `facing` and the menu, `active` picks
# the lit model. Slot order mirrors `factory::Factory::slots`: p inputs, p outputs, p secondary outputs
# (sawing only), then one shared slot (combining: extra input; compressing, purifying, injecting, infusing: the
# slot that fills the shared chemical tank). Data slots: energy, facing, active, tank amount, tank type, then
# one progress per process (`factory::DATA_*`). Smelting factories run the Energized Smelter's recipes (`mekanism:smelting` and `minecraft:smelting`).
FACTORY_PROCESSES = {'basic': 3, 'advanced': 5, 'elite': 7, 'ultimate': 9}
FACTORY_TYPES = {  # type: (secondary output per process, shared slot)
    'enriching': (False, False), 'crushing': (False, False), 'compressing': (False, True),
    'combining': (False, True), 'purifying': (False, True), 'injecting': (False, True),
    'infusing': (False, True), 'sawing': (True, False), 'smelting': (False, False),
}
for tier, p in FACTORY_PROCESSES.items():
    for kind, (secondary, shared) in FACTORY_TYPES.items():
        fid = f'{tier}_{kind}_factory'
        block(fid, 'minecraft:barrel', 3.5, 16.0, extra={
            'state_properties': {'active': {'type': 'boolean'}},
            'default_state': {'facing': 'north', 'active': 'false'}})
        slots = 2 * p + (p if secondary else 0) + (1 if shared else 0)
        put(f'data/{NS}/horizon/menu/{fid}.json', {
            # W8: upgrade input (`slots`) and output (`slots + 1`, a results slot) after the others; data: + capacity, 4 upgrades, W10: + 11 side config entries (`sideconfig::DATA_LEN`)
            'slots': slots + 2, 'data_slots': 5 + p + 5 + 11, 'results': [*range(p, 2 * p + (p if secondary else 0)), slots + 1]})
# The sawing factory's secondary outputs sit after the outputs, as results too (`factory::Slots`).

# Tier Installers (`ItemTierInstaller`): right click on a machine or a factory (native `factories::install`).
for tier in FACTORY_PROCESSES:
    item(f'{tier}_tier_installer')

# Nutritional Liquifier recipes (`mekanism:liquification`): Mekanism has none as data; its machine turns any
# food into paste in code (`TileEntityNutritionalLiquifier.createDynamicRecipe`: nutrition x 50 mB,
# `nutritionalPasteMBPerFood`). Horizon gives a native mod no way to read an item's food values, so
# the vanilla foods are listed here (nutrition from vanilla's `Foods`); other mods' foods need their own recipe.
FOODS = {
    'apple': 4, 'baked_potato': 5, 'beef': 3, 'beetroot': 1, 'beetroot_soup': 6, 'bread': 5, 'carrot': 3,
    'chicken': 2, 'chorus_fruit': 4, 'cod': 2, 'cooked_beef': 8, 'cooked_chicken': 6, 'cooked_cod': 5,
    'cooked_mutton': 6, 'cooked_porkchop': 8, 'cooked_rabbit': 5, 'cooked_salmon': 6, 'cookie': 2,
    'dried_kelp': 1, 'enchanted_golden_apple': 4, 'glow_berries': 2, 'golden_apple': 4, 'golden_carrot': 6,
    'honey_bottle': 6, 'melon_slice': 2, 'mushroom_stew': 6, 'mutton': 2, 'poisonous_potato': 2,
    'porkchop': 3, 'potato': 1, 'pufferfish': 1, 'pumpkin_pie': 8, 'rabbit': 3, 'rabbit_stew': 10,
    'rotten_flesh': 4, 'salmon': 2, 'spider_eye': 2, 'suspicious_stew': 6, 'sweet_berries': 2, 'tropical_fish': 1,
}
for food, nutrition in FOODS.items():
    put(f'data/{NS}/recipe/liquification/{food}.json', {
        'type': f'{NS}:liquification',
        'input': {'count': 1, 'ingredient': f'minecraft:{food}'},
        'output': {'amount': nutrition * 50, 'id': f'{NS}:nutritional_paste'},
    })

# --- generators (M04), content mod `mekanismgenerators`: ticked, powered and drawn by
# native/mekanism_native. BlockTile.defaultProperties (3.5, 16) as the infuser; the barrel template
# gives `facing` and the menu, the native mod turns the front toward the placer, horizontally.
# Heat Generator slot 0: fuel (lava bucket or furnace fuel). The Solar Generator has no slot of its
# own (one hidden placeholder). Mekanism's energy (charging) slot is not ported on either.
# Wind and Advanced Solar Generator are multiblocks: the native mod fills the rest of their shape with
# `mekanism:bounding_block` (upstream's BlockBounding: strength 3.5/4.8, no item, no drops).
MACHINE_STATE = {'default_state': {'facing': 'north'}}
# Upstream's blockstate picks the model by `active` (the drum glows while burning), set by the native mod.
# The models are not full cubes: `occludes: false` keeps the faces of the blocks beside them drawn.
block('heat_generator', 'minecraft:barrel', 3.5, 16.0, ns=GEN, occludes=False, extra={
    'state_properties': {'active': {'type': 'boolean'}},
    'default_state': {'facing': 'north', 'active': 'false'}})
block('solar_generator', 'minecraft:barrel', 3.5, 16.0, extra=MACHINE_STATE, occludes=False, ns=GEN)
item('solar_panel', ns=GEN)
for gid in ('advanced_solar_generator', 'wind_generator'):
    block(gid, 'minecraft:barrel', 3.5, 16.0, extra=MACHINE_STATE, occludes=False, ns=GEN)
    put(f'data/{GEN}/horizon/menu/{gid}.json', {'slots': 1, 'data_slots': 5, 'results': [0]}, GEN)
# The barrel template lets a bounding block open a menu, as upstream's BlockBounding opens the main
# block's screen: Horizon's menus are per block type, so the native mod mirrors the main block's
# data into it (the multiblocks' 5 solar data slots, then which generator it is).
registry[NS]['blocks'].append('bounding_block')
put(f'data/{NS}/horizon/block/bounding_block.json', {
    'template': 'minecraft:barrel',
    'properties': {'hardness': 3.5, 'explosion_resistance': 4.8, 'requires_tool': False, 'occludes': False},
    'default_state': {'facing': 'north'},
    'item': False,
})
put(f'data/{NS}/horizon/menu/bounding_block.json', {'slots': 1, 'data_slots': 6, 'results': [0]})
put(f'data/{NS}/loot_table/blocks/bounding_block.json', {'type': 'minecraft:block', 'pools': [],
                                                        'random_sequence': f'{NS}:blocks/bounding_block'})
# Bio Generator: slot 0 bio fuel (`#c:fuels/bio`), its bioethanol tank kept by the native mod.
block('bio_generator', 'minecraft:barrel', 3.5, 16.0, extra=MACHINE_STATE, occludes=False, ns=GEN)
put(f'data/{GEN}/horizon/menu/bio_generator.json', {'slots': 1, 'data_slots': 4, 'results': []}, GEN)
# Gas-Burning Generator: no item slot (Mekanism's chemical and energy slots are not ported); its chemical
# tank is a Horizon block-entity tank kept by the native mod. Data: energy, mB, fuel, burn rate, facing.
block('gas_burning_generator', 'minecraft:barrel', 3.5, 16.0, extra=MACHINE_STATE, occludes=False, ns=GEN)
put(f'data/{GEN}/horizon/menu/gas_burning_generator.json', {'slots': 1, 'data_slots': 5, 'results': []}, GEN)
put(f'data/{GEN}/horizon/menu/heat_generator.json', {'slots': 1, 'data_slots': 7, 'results': []}, GEN)
put(f'data/{GEN}/horizon/menu/solar_generator.json', {'slots': 1, 'data_slots': 5, 'results': [0]}, GEN)

# Structural parts of the turbine, fission reactor and fusion reactor, and their craftable items
# (M12). They are plain blocks here: the multiblocks (formation, GUIs, valves, vents, ports, logic
# adapters, controllers) need native code and are not ported, see TODO.md (M12). Strengths as upstream:
# BlockBasicMultiblock.defaultProperties 5 / 9 (casings, frame), BlockTile 3.5 / 16 (the internal
# multiblock blocks), the laser focus matrix 3.5 / 4.8 with glass sounds. Models are not full cubes
# (glass, coil, rotor, assemblies): `occludes: false` keeps the faces beside them drawn.
item('turbine_blade', ns=GEN)
item('hohlraum', stack=1, ns=GEN)
# Industrial Turbine (M09, native/.../turbine.rs, turbines.rs): the casing is a shell block with a menu (barrel
# template, as the boiler's; data = turbine.rs DATA_LEN 32) and `formed`, set by the native mod. The valve and the
# vent are made the same way by scripts/import_generator_extras.py.
TURBINE_DATA_SLOTS = 32
block('turbine_casing', 'minecraft:barrel', 5.0, 9.0, sounds=STONE, ns=GEN, extra={
    'state_properties': {'formed': {'type': 'boolean'}}, 'default_state': {'facing': 'north', 'formed': 'false'}})
put(f'data/{GEN}/horizon/menu/turbine_casing.json', {'slots': 1, 'data_slots': TURBINE_DATA_SLOTS, 'results': [0]}, GEN)
# Fission Reactor (M10, native/.../fission.rs, fissions.rs): the casing likewise (data = fission.rs DATA_LEN 41); the
# port and the logic adapter come from scripts/import_generator_extras.py.
FISSION_DATA_SLOTS = 41
block('fission_reactor_casing', 'minecraft:barrel', 5.0, 9.0, sounds=STONE, ns=GEN, extra={
    'state_properties': {'formed': {'type': 'boolean'}}, 'default_state': {'facing': 'north', 'formed': 'false'}})
put(f'data/{GEN}/horizon/menu/fission_reactor_casing.json', {'slots': 1, 'data_slots': FISSION_DATA_SLOTS, 'results': [0]}, GEN)
# Fusion Reactor (M10/M12, native/.../fusion.rs, fusions.rs): the frame and the Laser Focus Matrix are members with a
# block entity, so barrel template, `formed` and a menu (data = fusion.rs DATA_LEN 33); reactor glass needs none. The
# controller, port and logic adapter come from scripts/import_generator_extras.py.
FUSION_DATA_SLOTS = 33
block('fusion_reactor_frame', 'minecraft:barrel', 5.0, 9.0, sounds=STONE, ns=GEN, extra={
    'state_properties': {'formed': {'type': 'boolean'}}, 'default_state': {'facing': 'north', 'formed': 'false'}})
put(f'data/{GEN}/horizon/menu/fusion_reactor_frame.json', {'slots': 1, 'data_slots': FUSION_DATA_SLOTS, 'results': [0]}, GEN)
block('reactor_glass', 'minecraft:glass', 5.0, 9.0, ns=GEN, occludes=False)
block('laser_focus_matrix', 'minecraft:barrel', 3.5, 4.8, ns=GEN, occludes=False, extra={
    'state_properties': {'formed': {'type': 'boolean'}}, 'default_state': {'facing': 'north', 'formed': 'false'}})
put(f'data/{GEN}/horizon/menu/laser_focus_matrix.json', {'slots': 1, 'data_slots': FUSION_DATA_SLOTS, 'results': [0]}, GEN)
# Turbine Rotor: its Turbine Blades (0..2) are the block state `blades` (upstream keeps them in the rotor's block
# entity, which this port does not give it); the native mod sets it on right click. The loot drops them
# (upstream `preRemoveSideEffects` pops them).
block('turbine_rotor', 'minecraft:iron_block', 3.5, 16.0, sounds=STONE, ns=GEN, occludes=False, extra={
    'state_properties': {'blades': {'type': 'enum', 'values': ['0', '1', '2']}}, 'default_state': {'blades': '0'}})
put(f'data/{GEN}/loot_table/blocks/turbine_rotor.json', {
    'type': 'minecraft:block',
    'pools': [{'condition': {'type': 'minecraft:survives_explosion'},
               'entries': [{'type': 'minecraft:item', 'name': f'{GEN}:turbine_rotor'}], 'rolls': 1}] + [
        {'condition': {'type': 'minecraft:block_state_property', 'block': f'{GEN}:turbine_rotor',
                       'properties': {'blades': str(n)}},
         'entries': [{'type': 'minecraft:item', 'name': f'{GEN}:turbine_blade',
                      'functions': [{'function': 'minecraft:set_count', 'count': n}]}], 'rolls': 1}
        for n in (1, 2)],
    'random_sequence': f'{GEN}:blocks/turbine_rotor'}, GEN)
for gid in ('electromagnetic_coil', 'rotational_complex', 'saturating_condenser',
            'fission_fuel_assembly', 'control_rod_assembly'):
    block(gid, 'minecraft:iron_block', 3.5, 16.0, sounds=STONE, ns=GEN, occludes=False)

# --- tanks (M06): contents are Horizon block-entity fluid tanks, see native/.../tank.rs ---
# Fluid tank: Mekanism's `active` blockstate (valve lit while ejecting down); chemical tank: `facing`
# (turned toward the placer by the native mod). BlockTile strength 3.5 / 16 as for machines.
# Loot has no explosion condition (Mekanism copies the contents); the native mod puts them on the drop.
TANK_STATE = {
    'fluid': {'state_properties': {'active': {'type': 'boolean'}},
              'default_state': {'facing': 'north', 'active': 'false'}},
    'chemical': {'default_state': {'facing': 'north'}},
}
for family, state in TANK_STATE.items():
    for tier in CUBE_TIERS:
        # Not full cubes: `occludes: false` keeps the faces of the blocks beside them drawn.
        block(f'{tier}_{family}_tank', 'minecraft:barrel', 3.5, 16.0, extra=state, explosion_proof=True,
              occludes=False)
    put(f'data/{NS}/horizon/menu/{family}_tank.json', {'slots': 1, 'data_slots': 4, 'results': [0]})
# Upstream's fluid tank item definitions use a custom item model type (the contents drawn inside);
# here the plain block model (import_upstream.py ITEM_SKIP leaves these alone).
for tier in CUBE_TIERS:
    put(f'assets/{NS}/items/{tier}_fluid_tank.json',
        {'model': {'type': 'minecraft:model', 'model': f'{NS}:block/fluid_tank'}})

# --- bins (M08): count in block-entity NBT, see native/.../bin.rs and bins.rs ---
# Mekanism's BlockBin: `facing` (horizontal, toward the placer) and `active` (auto-eject downwards on).
# BlockTile strength 3.5 / 16 as for machines; the loot copies the contents, so no explosion condition.
BIN_STATE = {
    'state_properties': {'active': {'type': 'boolean'}},
    'default_state': {'facing': 'north', 'active': 'false'},
}
for tier in CUBE_TIERS:
    block(f'{tier}_bin', 'minecraft:barrel', 3.5, 16.0, extra=BIN_STATE, explosion_proof=True)

# --- personal storage (M08): 9 x 6 vanilla menu, owner-only through the native mod, see storage.rs ---
# The barrel template opens `minecraft:generic_9x6` on use (the native container names it). The chest
# faces the placer horizontally; the barrel takes all six directions from the template.
block('personal_chest', 'minecraft:barrel', 3.5, 16.0, extra={'default_state': {'facing': 'north'}},
      explosion_proof=True, occludes=False)
block('personal_barrel', 'minecraft:barrel', 3.5, 16.0, extra={'default_state': {'facing': 'north'}},
      explosion_proof=True)
# Electric Pump and Fluidic Plenisher (M06): one 10-bucket Horizon block-entity fluid tank each, kept by
# native pump.rs / pumps.rs; no item slots. Data: energy, mB, fluid, working, facing, finished (the plenisher's
# walk is over). `facing` is turned toward the placer. Not full cubes: `occludes: false`.
for pid in ('electric_pump', 'fluidic_plenisher'):
    block(pid, 'minecraft:barrel', 3.5, 16.0, extra=MACHINE_STATE, occludes=False)
    put(f'data/{NS}/horizon/menu/{pid}.json', {'slots': 4, 'data_slots': 11, 'results': [2]})  # W8/W9: hidden slot, upgrade input (1) and output (2), energy slot (3); data +capacity, usage, 3 upgrades

# --- transmitters (M06): Mechanical Pipes, Pressurized Tubes, Thermodynamic Conductors; Universal Cables (M03);
# Logistical, Restrictive and Diversion Transporters (M08) ---
# Block entities of native/.../transmitter.rs; the six boolean block states `down`..`east` are the arms to
# the neighbours the block joins (set by the native mod). Mekanism's own models are OBJ models behind a
# custom loader, so the blockstates are plain multipart ones over cuboids: a centre cube (large 6 px for
# pipes, small 4 px for tubes and conductors) and one arm per side, textured from the upstream
# `block/models/multipart/<id>(_vertical).png`. Selection and collision boxes are the centre cube plus
# the joined arms, one entry per combination of the six properties (Horizon shape boxes are in blocks,
# 0..1, not pixels). Strength 3.5 / 16 as BlockTransmitter.
# kind -> centre min: cables are small (4 px) like tubes, transporters large (6 px) like pipes.
TRANSMITTER_KINDS = {'mechanical_pipe': 5, 'pressurized_tube': 6, 'thermodynamic_conductor': 6,
                     'universal_cable': 6, 'logistical_transporter': 5}
# The Restrictive and Diversion Transporters have no tier (BlockLargeTransmitter, one block each).
TRANSMITTER_SINGLES = {'restrictive_transporter': 5, 'diversion_transporter': 5}
TRANSMITTER_IDS = [f'{t}_{k}' for k in TRANSMITTER_KINDS for t in CUBE_TIERS[:4]] + list(TRANSMITTER_SINGLES)
ARM_NAMES = ['down', 'up', 'north', 'south', 'west', 'east']
TEX = f'{NS}:block/models/multipart'


def cuboid(lo, hi, side_tex, end_tex):
    """A model element; `side_tex` for the four long faces, `end_tex` for the two ends (y)."""
    faces = {f: {'texture': side_tex} for f in ('north', 'south', 'west', 'east')}
    faces.update({f: {'texture': end_tex} for f in ('up', 'down')})
    return {'from': lo, 'to': hi, 'faces': faces}


def arm_bounds(dir_, lo, hi):
    """The arm toward `dir_`, in pixels: from the centre cube (`lo`..`hi`) to the block edge."""
    a, b = list(lo), list(hi)
    axis, sign = {'down': (1, -1), 'up': (1, 1), 'north': (2, -1), 'south': (2, 1), 'west': (0, -1), 'east': (0, 1)}[dir_]
    if sign < 0:
        a[axis], b[axis] = 0, lo[axis]
    else:
        a[axis], b[axis] = hi[axis], 16
    return a, b


def arm(dir_, lo, hi):
    """The model element of the arm toward `dir_`."""
    return cuboid(*arm_bounds(dir_, lo, hi), '#side', '#center')


def transmitter_shapes(lo, hi):
    """Shapes keyed by all six arm properties: the centre cube and each joined arm, in blocks."""
    values = {}
    for mask in range(64):
        joined = [bool(mask >> i & 1) for i in range(6)]
        boxes = [lo + hi] + [sum(arm_bounds(d, lo, hi), []) for d, j in zip(ARM_NAMES, joined) if j]
        values[','.join(str(j).lower() for j in joined)] = [[v / 16 for v in b] for b in boxes]
    return {'properties': ARM_NAMES, 'values': values}


for tid in TRANSMITTER_IDS:
    lo_v = TRANSMITTER_SINGLES.get(tid) or TRANSMITTER_KINDS[next(k for k in TRANSMITTER_KINDS if tid.endswith(k))]
    lo, hi = [lo_v] * 3, [16 - lo_v] * 3
    shapes = transmitter_shapes(lo, hi)
    block(tid, 'minecraft:iron_block', 3.5, 16.0, extra={
        'state_properties': {d: {'type': 'boolean'} for d in ARM_NAMES},
        'default_state': {d: 'false' for d in ARM_NAMES},
        'shapes': shapes,
        'collision_shapes': shapes,
    }, sounds=STONE, occludes=False)
    textures = {'center': f'{TEX}/{tid}', 'side': f'{TEX}/{tid}_vertical', 'particle': f'{TEX}/{tid}'}
    put(f'assets/{NS}/models/block/transmitter/{tid}_center.json',
        {'textures': textures, 'elements': [cuboid(lo, hi, '#center', '#center')]})
    for d in ARM_NAMES:
        put(f'assets/{NS}/models/block/transmitter/{tid}_{d}.json',
            {'textures': textures, 'elements': [arm(d, lo, hi)]})
    put(f'assets/{NS}/blockstates/{tid}.json', {'multipart': [
        {'apply': {'model': f'{NS}:block/transmitter/{tid}_center'}},
        *({'when': {d: 'true'}, 'apply': {'model': f'{NS}:block/transmitter/{tid}_{d}'}} for d in ARM_NAMES)]})
    # Item: a straight piece (centre and the north and south arms).
    put(f'assets/{NS}/models/item/{tid}.json', {
        'parent': 'minecraft:block/block', 'textures': textures,
        'elements': [cuboid(lo, hi, '#center', '#center'), arm('north', lo, hi), arm('south', lo, hi)],
        'display': {'gui': {'rotation': [30, 225, 0], 'scale': [1.0, 1.0, 1.0]},
                    'ground': {'translation': [0, 3, 0], 'scale': [0.5, 0.5, 0.5]},
                    'fixed': {'scale': [1.0, 1.0, 1.0]},
                    'thirdperson_righthand': {'rotation': [75, 45, 0], 'translation': [0, 2.5, 0], 'scale': [0.5, 0.5, 0.5]},
                    'firstperson_righthand': {'rotation': [0, 45, 0], 'scale': [0.5, 0.5, 0.5]}}})
    put(f'assets/{NS}/items/{tid}.json', {'model': {'type': 'minecraft:model', 'model': f'{NS}:item/{tid}'}})

# Pushes hydrogen into neighbouring tanks (native `DEBUG_CHEMICAL_SOURCE`), for testing chemical
# tanks until a machine makes chemicals.
block('debug_chemical_source', 'minecraft:iron_block', 1.0, 1.0, requires_tool=False)
put(f'assets/{NS}/models/block/debug_chemical_source.json',
    {'parent': 'minecraft:block/cube_all', 'textures': {'all': 'minecraft:block/lapis_block'}})
put(f'assets/{NS}/blockstates/debug_chemical_source.json',
    {'variants': {'': {'model': f'{NS}:block/debug_chemical_source'}}})
put(f'assets/{NS}/items/debug_chemical_source.json',
    {'model': {'type': 'minecraft:model', 'model': f'{NS}:block/debug_chemical_source'}})

# Debug blocks for testing the cubes (TODO N08), ticked by native/mekanism_native.
for did, tex in (('debug_energy_source', 'redstone_block'), ('debug_energy_sink', 'coal_block')):
    block(did, 'minecraft:iron_block', 1.0, 1.0, requires_tool=False)
    put(f'assets/{NS}/models/block/{did}.json',
        {'parent': 'minecraft:block/cube_all', 'textures': {'all': f'minecraft:block/{tex}'}})
    put(f'assets/{NS}/blockstates/{did}.json', {'variants': {'': {'model': f'{NS}:block/{did}'}}})
    put(f'assets/{NS}/items/{did}.json', {'model': {'type': 'minecraft:model', 'model': f'{NS}:block/{did}'}})

# --- ore generation: OreType defaults, translated to vanilla features ---
# (name, per chunk, discard on air, max vein size, shape, min anchor, max anchor, plateau)
ORE_GEN = {
    'tin': [('small', 14, 0, 4, 'trapezoid', {'absolute': -20}, {'absolute': 94}, 0),
            ('large', 12, 0, 9, 'trapezoid', {'absolute': -32}, {'absolute': 72}, 0)],
    'osmium': [('upper', 65, 0, 7, 'trapezoid', {'absolute': 72}, {'below_top': -24}, 8),
               ('middle', 6, 0, 9, 'trapezoid', {'absolute': -32}, {'absolute': 56}, 0),
               ('small', 8, 0, 4, 'uniform', {'above_bottom': 0}, {'absolute': 64}, 0)],
    'uranium': [('small', 4, 0, 4, 'trapezoid', {'above_bottom': 0}, {'absolute': 8}, 0),
                ('buried', 7, 0.75, 9, 'trapezoid', {'above_bottom': -24}, {'above_bottom': 56}, 16)],
    'fluorite': [('normal', 5, 0, 5, 'uniform', {'above_bottom': 0}, {'absolute': 23}, 0),
                 ('buried', 3, 1, 13, 'trapezoid', {'above_bottom': 0}, {'absolute': 4}, 0)],
    'lead': [('normal', 8, 0.25, 9, 'trapezoid', {'above_bottom': -24}, {'absolute': 64}, 0)],
}
for m, configs in ORE_GEN.items():
    features = []
    for name, count, discard, size, shape, lo, hi, plateau in configs:
        fid = f'ore_{m}_{name}'
        # 26.3 format: fields sit on the feature itself (no `config`), states are block ids.
        put(f'data/{NS}/worldgen/feature/{fid}.json', {
            'type': 'minecraft:ore',
            'size': size, 'discard_chance_on_air_exposure': discard,
            'targets': [
                {'target': {'predicate_type': 'minecraft:tag_match', 'tag': 'minecraft:stone_ore_replaceables'},
                 'state': f'{NS}:{m}_ore'},
                {'target': {'predicate_type': 'minecraft:tag_match',
                            'tag': 'minecraft:deepslate_ore_replaceables'},
                 'state': f'{NS}:deepslate_{m}_ore'},
            ],
        })
        height = {'type': f'minecraft:{shape}', 'min_inclusive': lo, 'max_inclusive': hi}
        if plateau:
            height['plateau'] = plateau
        put(f'data/{NS}/worldgen/placed_feature/{fid}.json', {
            'feature': f'{NS}:{fid}',
            'placement': [{'type': 'minecraft:count', 'count': count}, {'type': 'minecraft:in_square'},
                          {'type': 'minecraft:height_range', 'height': height}, {'type': 'minecraft:biome'}],
        })
        features.append(f'{NS}:{fid}')
    put(f'data/{NS}/neoforge/biome_modifier/{m}.json', {
        'type': 'neoforge:add_features', 'biomes': f'#{NS}:spawn_ores', 'features': features,
        'step': 'underground_ores'})

# Salt disks (WorldConfig: 2 per chunk, radius 2-3, half height 1), as vanilla's clay disks.
put(f'data/{NS}/worldgen/feature/salt.json', {
    'type': 'minecraft:disk',
    'state_provider': {'fallback': {'type': 'minecraft:simple_state_provider', 'state': f'{NS}:block_salt'},
                       'rules': []},
    'target': {'type': 'minecraft:matching_blocks', 'blocks': ['minecraft:dirt', 'minecraft:clay']},
    'radius': {'type': 'minecraft:uniform', 'min_inclusive': 2, 'max_inclusive': 3},
    'half_height': 1,
})
put(f'data/{NS}/worldgen/placed_feature/salt.json', {
    'feature': f'{NS}:salt',
    'placement': [{'type': 'minecraft:count', 'count': 2}, {'type': 'minecraft:in_square'},
                  {'type': 'minecraft:heightmap', 'heightmap': 'OCEAN_FLOOR_WG'},
                  {'type': 'minecraft:block_predicate_filter',
                   'predicate': {'type': 'minecraft:matching_fluids', 'fluids': 'minecraft:water'}},
                  {'type': 'minecraft:biome'}],
})
put(f'data/{NS}/neoforge/biome_modifier/salt.json', {
    'type': 'neoforge:add_features', 'biomes': f'#{NS}:spawn_ores', 'features': f'{NS}:salt',
    'step': 'underground_ores'})

# Biomes that get Mekanism ores and salt (upstream tag `mekanism:spawn_ores`).
put(f'data/{NS}/tags/worldgen/biome/spawn_ores.json',
    {'replace': False, 'values': ['#minecraft:is_overworld', {'id': '#c:is_overworld', 'required': False}]})

# NeoForge's conventional item tags for vanilla items that imported recipes name. Horizon has no
# NeoForge, so nothing else defines them (members as NeoForge's `Tags.Items`).
COLORS = ['white', 'orange', 'magenta', 'light_blue', 'yellow', 'lime', 'pink', 'gray', 'light_gray',
          'cyan', 'purple', 'blue', 'brown', 'green', 'red', 'black']
CONVENTION_TAGS = {
    'cobblestones/normal': ['minecraft:cobblestone'],
    'glass_blocks/cheap': ['minecraft:glass'] + [f'minecraft:{c}_stained_glass' for c in COLORS],
    'glass_panes': ['minecraft:glass_pane'] + [f'minecraft:{c}_stained_glass_pane' for c in COLORS],
    'ingots/copper': ['minecraft:copper_ingot'],
    'mushrooms': ['minecraft:brown_mushroom', 'minecraft:red_mushroom'],
    'netherracks': ['minecraft:netherrack'],
    'player_workstations/furnaces': ['minecraft:furnace'],
    'rods/wooden': ['minecraft:stick'],
    'sands': ['minecraft:sand', 'minecraft:red_sand'],
    'storage_blocks/coal': ['minecraft:coal_block'],
    'storage_blocks/redstone': ['minecraft:redstone_block'],
    'bookshelves': ['minecraft:bookshelf'],
    'buckets/empty': ['minecraft:bucket'],
    'buckets/lava': ['minecraft:lava_bucket'],
    'cobblestones/deepslate': ['minecraft:cobbled_deepslate'],
    'cobblestones/mossy': ['minecraft:mossy_cobblestone'],
    'crops/beetroot': ['minecraft:beetroot'],
    'crops/cactus': ['minecraft:cactus'],
    'crops/carrot': ['minecraft:carrot'],
    'crops/cocoa_bean': ['minecraft:cocoa_beans'],
    'crops/melon': ['minecraft:melon_slice'],
    'crops/nether_wart': ['minecraft:nether_wart'],
    'crops/potato': ['minecraft:potato'],
    'crops/pumpkin': ['minecraft:pumpkin'],
    'crops/sugar_cane': ['minecraft:sugar_cane'],
    'crops/wheat': ['minecraft:wheat'],
    'dusts/glowstone': ['minecraft:glowstone_dust'],
    **{f'dyes/{c}': [f'minecraft:{c}_dye'] for c in COLORS},
    'fences/wooden': ['#minecraft:wooden_fences'],
    'flowers/small': ['#minecraft:small_flowers'],
    'flowers/tall': ['minecraft:sunflower', 'minecraft:lilac', 'minecraft:peony', 'minecraft:rose_bush',
                     'minecraft:pitcher_plant'],
    'foods/berry': ['minecraft:sweet_berries', 'minecraft:glow_berries'],
    'gems/emerald': ['minecraft:emerald'],
    'gems/lapis': ['minecraft:lapis_lazuli'],
    'gems/quartz': ['minecraft:quartz'],
    'gravels': ['minecraft:gravel'],
    'gunpowders': ['minecraft:gunpowder'],
    'ingots/netherite': ['minecraft:netherite_ingot'],
    'obsidians/normal': ['minecraft:obsidian'],
    **{f'ores/{o}': [f'minecraft:{o}_ore', f'minecraft:deepslate_{o}_ore']
       for o in ('coal', 'copper', 'diamond', 'emerald', 'iron', 'lapis', 'redstone')},
    'ores/gold': ['minecraft:gold_ore', 'minecraft:deepslate_gold_ore', 'minecraft:nether_gold_ore'],
    'ores/netherite_scrap': ['minecraft:ancient_debris'],
    'ores/quartz': ['minecraft:nether_quartz_ore'],
    'pumpkins/carved': ['minecraft:carved_pumpkin'],
    'pumpkins/normal': ['minecraft:pumpkin'],
    **{f'raw_materials/{m}': [f'minecraft:raw_{m}'] for m in ('copper', 'gold', 'iron')},
    **{f'storage_blocks/raw_{m}': [f'minecraft:raw_{m}_block'] for m in ('copper', 'gold', 'iron')},
    'barrels/wooden': ['minecraft:barrel'],
    'chests/wooden': ['minecraft:chest', 'minecraft:trapped_chest'],
    'rods/blaze': ['minecraft:blaze_rod'],
    'rods/breeze': ['minecraft:breeze_rod'],
    'sandstone/red_blocks': ['minecraft:red_sandstone', 'minecraft:cut_red_sandstone',
                             'minecraft:chiseled_red_sandstone', 'minecraft:smooth_red_sandstone'],
    'sandstone/uncolored_blocks': ['minecraft:sandstone', 'minecraft:cut_sandstone',
                                   'minecraft:chiseled_sandstone', 'minecraft:smooth_sandstone'],
    'seeds': ['minecraft:wheat_seeds', 'minecraft:beetroot_seeds', 'minecraft:melon_seeds',
              'minecraft:pumpkin_seeds', 'minecraft:torchflower_seeds', 'minecraft:pitcher_pod'],
    'storage_blocks/bone_meal': ['minecraft:bone_block'],
    'storage_blocks/dried_kelp': ['minecraft:dried_kelp_block'],
    'storage_blocks/resin': ['minecraft:resin_block'],
    'storage_blocks/wheat': ['minecraft:hay_block'],
}
for tag, values in CONVENTION_TAGS.items():
    put(f'data/c/tags/item/{tag}.json', {'replace': False, 'values': values})

# `#c:ores` for blocks: Mekanism's disassembler vein tag reads it, vanilla has no such tag here.
put('data/c/tags/block/ores.json', {'replace': False, 'values': [
    *(f'minecraft:{p}{o}_ore' for o in ('coal', 'copper', 'diamond', 'emerald', 'gold', 'iron', 'lapis', 'redstone')
      for p in ('', 'deepslate_')),
    'minecraft:nether_gold_ore', 'minecraft:nether_quartz_ore', 'minecraft:ancient_debris',
    *(f'#c:ores/{o}' for o in ('tin', 'osmium', 'uranium', 'fluorite', 'lead'))]})

# --- M07 machine framework (session m07-machine-framework): upgrades, energy slot, redstone, Configurator ---
# Upstream 26.3 has one `mekanism:upgrade` item with a data component; Horizon items carry no typed
# component here, so each upgrade kind is its own item (`mekanism:upgrade_<kind>`). Effects: native/mekanism_native
# `upgrade.rs`; models, names and recipes by import_upstream.py.
UPGRADE_KINDS = ['speed', 'energy', 'muffling', 'chemical', 'anchor', 'filter', 'stone_generator', 'xp_containment']
for kind in UPGRADE_KINDS:
    item(f'upgrade_{kind}')
item('configurator', stack=1)
# Every machine (but the Solar Neutron Activator, which has neither energy slot nor upgrades) gets three
# slots after its own (energy, upgrade input, upgrade output = a results slot) and four data entries after
# its own (redstone mode, installed speed, energy, muffling, chemical): `machine.rs` `all_slots` / `data_slots`
# (checked by its test `menu_files_match_the_table`).
# Wave 7: tank item slots (`itemslots.rs`, `machine.rs` `tail`) follow the three extras so no saved slot moves.
TAIL_SLOTS = {'chemical_oxidizer': 1, 'chemical_infuser': 3, 'chemical_washer': 3, 'electrolytic_separator': 3,
              'chemical_dissolution_chamber': 2, 'chemical_crystallizer': 1, 'isotopic_centrifuge': 2,
              # Wave 8
              'rotary_condensentrator': 4, 'nutritional_liquifier': 2, 'pigment_extractor': 1, 'pigment_mixer': 3,
              'painting_machine': 1, 'solar_neutron_activator': 2}
# Tail slots that only take what another slot hands on (`Role::Output`), by tail index: take-only `results`.
TAIL_RESULTS = {'chemical_washer': [1], 'rotary_condensentrator': [1, 3], 'nutritional_liquifier': [1]}
for m in ['metallurgic_infuser', *MACHINE_MENUS, *CHEMICAL_MENUS]:
    if m == 'solar_neutron_activator':
        # No energy or upgrade slots: only the tank item slots (Wave 8).
        menu_file = ROOT / 'content' / NS / f'data/{NS}/horizon/menu/{m}.json'
        menu = json.loads(menu_file.read_text(encoding='utf-8'))
        menu['slots'] += TAIL_SLOTS[m]
        put(f'data/{NS}/horizon/menu/{m}.json', menu)
        continue
    menu_file = ROOT / 'content' / NS / f'data/{NS}/horizon/menu/{m}.json'
    menu = json.loads(menu_file.read_text(encoding='utf-8'))
    menu['results'] = [*menu['results'], menu['slots'] + 2]
    menu['results'] = [*menu['results'], *(menu['slots'] + 3 + i for i in TAIL_RESULTS.get(m, []))]
    menu['slots'] += 3 + TAIL_SLOTS.get(m, 0)
    menu['data_slots'] += 5
    put(f'data/{NS}/horizon/menu/{m}.json', menu)
# Wave 4 sided I/O: every machine's menu ends with its side config, two data entries per transmission
# (items, fluids, chemicals, energy): `sideconfig::DATA_LEN`, `machine.rs` `data_side_config`.
for m in ['metallurgic_infuser', *MACHINE_MENUS, *CHEMICAL_MENUS]:
    menu_file = ROOT / 'content' / NS / f'data/{NS}/horizon/menu/{m}.json'
    menu = json.loads(menu_file.read_text(encoding='utf-8'))
    menu['data_slots'] += 8 + 3  # + sideconfig::STRICT_LEN (strict input)
    put(f'data/{NS}/horizon/menu/{m}.json', menu)
# --- M08 frequencies: Teleporter, Teleporter Frame, Portable Teleporter, Quantum Entangloporter ---
# Native side: native/.../teleporters.rs and entangloporter.rs. BlockTile strength 3.5 / 16 as for machines;
# the frame is `strength(5, 6)` (TeleporterFrame). The barrel template gives `facing` and a block that opens its
# menu: the teleporter has no facing in Mekanism (its blockstate has no variants), the entangloporter takes all six
# directions (turned toward the placer by the native mod). Both drop themselves with no contents (the buffers
# live on the frequency). Teleportation core: the teleporter's and the entangloporter's recipe ingredient.
item('teleportation_core')
item('portable_teleporter', stack=1)
block('teleporter', 'minecraft:barrel', 3.5, 16.0, extra={'default_state': {'facing': 'north'}})
block('teleporter_frame', 'minecraft:iron_block', 5.0, 6.0, sounds=STONE)
block('quantum_entangloporter', 'minecraft:barrel', 3.5, 16.0, extra={'default_state': {'facing': 'north'}})
# Teleporter data: 4 panel entries, status, energy. Entangloporter: 4 panel entries, then energy, fluid and
# chemical as two entries each and the fluid's and the chemical's kind (see entangloporter.rs).
put(f'data/{NS}/horizon/menu/teleporter.json', {'slots': 1, 'data_slots': 6, 'results': []})
put(f'data/{NS}/horizon/menu/quantum_entangloporter.json', {'slots': 1, 'data_slots': 12, 'results': []})
M08_PICKAXE = [f'{NS}:teleporter', f'{NS}:teleporter_frame', f'{NS}:quantum_entangloporter']
# --- end M08 frequencies ---
# --- M08 special machines (native/.../special.rs): block ids and menus. ---
SPECIAL_IDS = []
# Oredictionificator: input + output slot; data = didProcess, scroll, 8 filters x 3 ints (oredict.rs).
block('oredictionificator', 'minecraft:barrel', 3.5, 16.0, extra=MACHINE_STATE)
SPECIAL_IDS.append('oredictionificator')
put(f'data/{NS}/horizon/menu/oredictionificator.json', {'slots': 2, 'data_slots': 26, 'results': [1]})
# Digital Miner: 27 main slots + 9 filter slots; data = miner.rs DATA_LEN (12). Its 17 bounding blocks
# are `mekanism:bounding_block`.
block('digital_miner', 'minecraft:barrel', 3.5, 16.0, extra={'state_properties': {'active': {'type': 'boolean'}},
                                                           'default_state': {'facing': 'north', 'active': 'false'}})
SPECIAL_IDS.append('digital_miner')
put(f'data/{NS}/horizon/menu/digital_miner.json', {'slots': 49, 'data_slots': 17, 'results': [37]})  # upgrade input (36) and output (37), energy slot (38), replace targets (39..48: one per item filter, then the tag filter's)
# Formulaic Assemblicator + Crafting Formula (Wave 4, native/.../assemblicator.rs): formula, 18 stock
# slots, the 3 x 3 grid, 6 outputs (results), energy; data = energy, operating ticks, flags.
block('formulaic_assemblicator', 'minecraft:barrel', 3.5, 16.0, extra=MACHINE_STATE)
SPECIAL_IDS.append('formulaic_assemblicator')
put(f'data/{NS}/horizon/menu/formulaic_assemblicator.json', {'slots': 35, 'data_slots': 3, 'results': list(range(28, 34))})
item('crafting_formula', stack=1)
# --- end M08 ---
# --- M08 QIO (native/.../qio.rs and qios.rs): BlockTile strength 3.5 / 16, no energy. Menus: drive
# array 12 drive slots, data = frequency panel (4) + items/capacity/types/type capacity (4 x 3);
# dashboard 27 window slots, data = panel + page, pages + the same totals; importer/exporter 9 filter
# slots + a buffer, data = panel + "without filter"; redstone adapter 1 target slot, data = panel +
# threshold (3), inverted, stored (3), emitting.
for drive in ('base', 'hyper_dense', 'time_dilating', 'supermassive'):
    item(f'qio_drive_{drive}', stack=1)
QIO_MENUS = {'qio_drive_array': (12, 16), 'qio_dashboard': (27, 18), 'qio_importer': (10, 5),
             'qio_exporter': (10, 5), 'qio_redstone_adapter': (1, 12)}
for qid, (qslots, qdata) in QIO_MENUS.items():
    # `active`: online (bound to an existing frequency); on the adapter: emitting.
    block(qid, 'minecraft:barrel', 3.5, 16.0, extra={'state_properties': {'active': {'type': 'boolean'}},
                                                    'default_state': {'facing': 'north', 'active': 'false'}})
    SPECIAL_IDS.append(qid)
    put(f'data/{NS}/horizon/menu/{qid}.json', {'slots': qslots, 'data_slots': qdata, 'results': []})
# Wave 6 (native/.../qio_portable.rs): the Portable QIO Dashboard (`ItemPortableQIODashboard`: stacksTo 1,
# Rarity.RARE). Its window is a mod chest menu (`open_menu`), so it declares no menu type.
item('portable_qio_dashboard', stack=1, rarity='rare')
# --- end M08 QIO ---
# --- Wave 6 Robit (native/.../robit.rs, robits.rs; session w6-robit-qio). `ItemRobit`: stacksTo 1, Rarity.RARE.
# The entity is a content living type on the cat template (tameable: follows and teleports to its owner, sits; a
# native general entity is neither sent to clients nor movable at 8a268c6). `EntityRobit.getDefaultAttributes`:
# max health 1, movement speed 0.3. Its menu is a mod chest menu (no menu type).
item('robit', stack=1, rarity='rare')
put(f'data/{NS}/horizon/entity_type/robit.json', {
    'template': 'minecraft:cat',
    'attributes': {'minecraft:max_health': 1.0, 'minecraft:movement_speed': 0.3},
})
# Upstream draws the item and the entity with the special model type `mekanism:robit` (RenderRobitItem, RenderRobit)
# over `mekanism:robit/robit` with the skin's entity texture. Here a plain model with the base skin's first texture;
# the entity textures join the block atlas (import_upstream.py adds `entity/robit` to `assets/minecraft/atlases/blocks.json`).
put(f'assets/{NS}/items/robit.json', {'model': {'type': 'minecraft:model', 'model': f'{NS}:item/robit'}})
put(f'assets/{NS}/models/item/robit.json', {
    'parent': f'{NS}:robit/robit',
    'textures': {'robit': f'{NS}:entity/robit/robit', 'particle': f'{NS}:item/robit_particle'},
})
# --- end Wave 6 Robit ---
# --- M08 Seismic Vibrator, Seismic Reader, Security Desk (native/.../seismics.rs, securities.rs) ---
# Both blocks are two high (`AttributeHasBounding.ABOVE_ONLY`): the top is a `mekanism:bounding_block`, the
# model reaches y 32. One hidden menu slot each; data = seismic.rs / security.rs DATA_LEN (2).
block('seismic_vibrator', 'minecraft:barrel', 3.5, 16.0, extra=MACHINE_STATE, occludes=False)
SPECIAL_IDS.append('seismic_vibrator')
put(f'data/{NS}/horizon/menu/seismic_vibrator.json', {'slots': 1, 'data_slots': 2, 'results': []})
block('security_desk', 'minecraft:barrel', 3.5, 16.0, extra=MACHINE_STATE, occludes=False)
SPECIAL_IDS.append('security_desk')
put(f'data/{NS}/horizon/menu/security_desk.json', {'slots': 1, 'data_slots': 2, 'results': []})
item('seismic_reader', stack=1)
# --- M10 lasers (native/.../laser.rs, lasers.rs): six-way `facing` (the barrel's), `active` while firing. The Laser
# has no screen (one hidden slot, no menu); the amplifier's menu data = laser.rs AMPLIFIER_DATA_LEN 7, the tractor
# beam's 27 output slots (players take, never put) and TRACTOR_DATA_LEN 2. BlockTile strength 3.5 / 16.
LASER_STATE = {'state_properties': {'active': {'type': 'boolean'}}, 'default_state': {'facing': 'north', 'active': 'false'}}
for lid, lmenu in (('laser', None), ('laser_amplifier', (1, 7)), ('laser_tractor_beam', (27, 2))):
    block(lid, 'minecraft:barrel', 3.5, 16.0, extra=LASER_STATE, occludes=False)
    SPECIAL_IDS.append(lid)
    if lmenu:
        results = list(range(lmenu[0])) if lid == 'laser_tractor_beam' else []
        put(f'data/{NS}/horizon/menu/{lid}.json', {'slots': lmenu[0], 'data_slots': lmenu[1], 'results': results})
# --- end M10 lasers ---
# Upstream's vibrator item model is a `neoforge:composite` (body + shaft); the item shows the block model instead
# (import_upstream.py skips the upstream item definition).
put(f'assets/{NS}/items/seismic_vibrator.json', {'model': {'type': 'minecraft:model', 'model': f'{NS}:block/seismic_vibrator'}})
# --- end M08 Seismic/Security ---
# --- Wave 5 logistics (native/.../sorter.rs, sorters.rs, chargepads.rs, cards.rs) ---
# Logistical Sorter (`BlockLogisticalSorter`): BlockTile strength 3.5 / 16, faces any of the six ways (the front
# pushes, the back pulls), `active` while it sends. One hidden menu slot (upstream's internal slot); data =
# sorter.rs DATA_LEN (global settings, then 4 visible filter rows with the filter's text packed 2 chars a slot).
block('logistical_sorter', 'minecraft:barrel', 3.5, 16.0, occludes=False, extra={
    'state_properties': {'active': {'type': 'boolean'}}, 'default_state': {'facing': 'north', 'active': 'false'}})
SPECIAL_IDS.append('logistical_sorter')
put(f'data/{NS}/horizon/menu/logistical_sorter.json', {'slots': 1, 'data_slots': 121, 'results': []})


def chargepad_boxes(facing):
    """`BlockShapes.CHARGEPAD` (base, two stands, the port at the back), turned like the blockstate."""
    boxes = [(0, 0, 0, 16, 1, 16), (9, 1, 12, 10, 5, 15), (6, 1, 12, 7, 5, 15), (5, 5, 12, 11, 11, 15),
             (4, 4, 15, 12, 12, 16)]
    turn = {'north': lambda x, z: (x, z), 'south': lambda x, z: (16 - x, 16 - z),
            'east': lambda x, z: (16 - z, x), 'west': lambda x, z: (z, 16 - x)}[facing]
    out = []
    for x0, y0, z0, x1, y1, z1 in boxes:
        (ax, az), (bx, bz) = turn(x0, z0), turn(x1, z1)
        out.append([min(ax, bx) / 16, y0 / 16, min(az, bz) / 16, max(ax, bx) / 16, y1 / 16, max(az, bz) / 16])
    return out


# Chargepad (`BlockChargepad`): BlockTile strength 3.5 / 16, horizontal facing, the pad's shape (a player stands on
# its 1/16 base); no menu. Energy and the charging live in the native mod.
HORIZONTAL = ['north', 'south', 'east', 'west']
CHARGEPAD_SHAPES = {'properties': ['facing'], 'values': {f: chargepad_boxes(f) for f in HORIZONTAL}}
block('chargepad', 'minecraft:iron_block', 3.5, 16.0, sounds=STONE, occludes=False, extra={
    'state_properties': {'facing': {'type': 'enum', 'values': HORIZONTAL}}, 'default_state': {'facing': 'north'},
    'shapes': CHARGEPAD_SHAPES, 'collision_shapes': CHARGEPAD_SHAPES})
SPECIAL_IDS.append('chargepad')
# Configuration Card and Network Reader (`ItemConfigurationCard`, `ItemNetworkReader`): stack 1, uncommon.
item('configuration_card', stack=1, rarity='uncommon')
item('network_reader', stack=1, rarity='uncommon')
# --- end Wave 5 logistics ---
# --- Wave 6 heaters and utility blocks (native/.../heater.rs, heaters.rs, alarms.rs, stabilizer.rs, stabilizers.rs,
# cardboard.rs, cardboards.rs). Resistive and Fuelwood Heater, Dimensional Stabilizer: BlockTile strength 3.5 / 16,
# `active` while heating or loading; one menu slot (energy or fuel slot); data = heater.rs R_DATA_LEN 10 / F_DATA_LEN 7,
# stabilizer.rs DATA_LEN 4. The stabilizer has no facing (`.without(AttributeStateFacing)`).
ACTIVE_STATE = {'state_properties': {'active': {'type': 'boolean'}}, 'default_state': {'facing': 'north', 'active': 'false'}}
for hid, hdata in (('resistive_heater', 10), ('fuelwood_heater', 7)):
    block(hid, 'minecraft:barrel', 3.5, 16.0, extra=ACTIVE_STATE, occludes=hid == 'fuelwood_heater')
    SPECIAL_IDS.append(hid)
    put(f'data/{NS}/horizon/menu/{hid}.json', {'slots': 1, 'data_slots': hdata, 'results': []})
block('dimensional_stabilizer', 'minecraft:barrel', 3.5, 16.0, extra=ACTIVE_STATE)
SPECIAL_IDS.append('dimensional_stabilizer')
put(f'data/{NS}/horizon/menu/dimensional_stabilizer.json', {'slots': 1, 'data_slots': 4, 'results': []})

ALL_FACINGS = ['down', 'up', 'north', 'south', 'west', 'east']


def alarm_boxes(facing):
    """`BlockShapes.INDUSTRIAL_ALARM` (base and lamp, `rotateAllInitialDown`): the base against the block it hangs on."""
    up = [(5, 0, 5, 11, 1, 11), (6, 1, 6, 10, 5, 10)]  # standing on the floor (facing up)
    out = []
    for x0, h0, z0, x1, h1, z1 in up:
        lo, hi = {'up': (h0, h1), 'south': (h0, h1), 'east': (h0, h1)}.get(facing, (16 - h1, 16 - h0))
        box = {'up': (x0, lo, z0, x1, hi, z1), 'down': (x0, lo, z0, x1, hi, z1),
               'north': (x0, z0, lo, x1, z1, hi), 'south': (x0, z0, lo, x1, z1, hi),
               'west': (lo, z0, x0, hi, z1, x1), 'east': (lo, z0, x0, hi, z1, x1)}[facing]
        out.append([v / 16 for v in box])
    return out


# Industrial Alarm (`BlockIndustrialAlarm`): strength 2 / 2.4, no tool needed, faces the clicked face (six ways),
# `active` while powered; no menu.
ALARM_SHAPES = {'properties': ['facing'], 'values': {f: alarm_boxes(f) for f in ALL_FACINGS}}
block('industrial_alarm', 'minecraft:iron_block', 2.0, 2.4, requires_tool=False, sounds=STONE, occludes=False, extra={
    'state_properties': {'facing': {'type': 'enum', 'values': ALL_FACINGS}, 'active': {'type': 'boolean'}},
    'default_state': {'facing': 'up', 'active': 'false'}, 'shapes': ALARM_SHAPES, 'collision_shapes': ALARM_SHAPES})
SPECIAL_IDS.append('industrial_alarm')
# Cardboard Box (`BlockCardboardBox`, `ItemBlockCardboardBox`): strength 0.5 / 0.6, no tool (stacks to 64 here, upstream 16:
# a content block's item takes no stack size), `storage`
# while it holds a block. No menu; the boxed block lives in its block entity (cardboards.rs).
block('cardboard_box', 'minecraft:iron_block', 0.5, 0.6, requires_tool=False, sounds=STONE, extra={
    'state_properties': {'storage': {'type': 'boolean'}}, 'default_state': {'storage': 'false'}})
# --- end Wave 6 heaters and utility blocks ---

# --- W6 modules (session w6-modules-meka; native/.../module.rs rules, modules.rs hooks) ---
# Module Base and Module (`MekanismItems.MODULE_BASE`, `MODULE`: plain items). Upstream keeps a module's type in its
# `mekanism:module_type` data component; here it is `custom_data.mekanism_module`, plus a `custom_model_data` string
# (the type's path) that the item definition selects the texture by. import_upstream.py rewrites the module recipes
# so; the Modification Station writes the same components on a module it takes out (`modules::module_stack`).
item('module_base')
item('module')
MODULE_TYPES = [(NS, m) for m in (
    'energy_unit', 'color_modulation_unit', 'laser_dissipation_unit', 'radiation_shielding_unit',
    'excavation_escalation_unit', 'attack_amplification_unit', 'farming_unit', 'shearing_unit', 'silk_touch_unit',
    'fortune_unit', 'blasting_unit', 'vein_mining_unit', 'teleportation_unit', 'electrolytic_breathing_unit',
    'inhalation_purification_unit', 'vision_enhancement_unit', 'nutritional_injection_unit', 'dosimeter_unit',
    'geiger_unit', 'jetpack_unit', 'charge_distribution_unit', 'gravitational_modulating_unit', 'elytra_unit',
    'locomotive_boosting_unit', 'gyroscopic_stabilization_unit', 'hydrostatic_repulsor_unit', 'motorized_servo_unit',
    'hydraulic_propulsion_unit', 'magnetic_attraction_unit', 'frost_walker_unit', 'soul_surfer_unit')] + [
    (GEN, 'solar_recharging_unit'), (GEN, 'geothermal_generator_unit')]
for mns, mpath in MODULE_TYPES:
    put(f'assets/{NS}/models/item/module/{mpath}.json',
        {'parent': 'minecraft:item/generated', 'textures': {'layer0': f'{mns}:item/module/{mpath}'}})
put(f'assets/{NS}/items/module.json', {'model': {
    'type': 'minecraft:select', 'property': 'minecraft:custom_model_data', 'index': 0,
    'cases': [{'when': mpath, 'model': {'type': 'minecraft:model', 'model': f'{NS}:item/module/{mpath}'}}
              for _, mpath in MODULE_TYPES],
    'fallback': {'type': 'minecraft:model', 'model': f'{NS}:item/module/generic_unit'}}})
put(f'assets/{NS}/models/item/module/generic_unit.json',
    {'parent': 'minecraft:item/generated', 'textures': {'layer0': f'{NS}:item/module/generic_unit'}})
FIRE_PROOF = {'types': '#minecraft:is_fire'}
# Meka-Tool (`ItemMekaTool`: stack 1, epic, fire resistant): no durability (stick template), every pickaxe/axe/shovel/
# hoe block drops (upstream: every block but `#mekanism:incorrect_for_meka_tool`, which is empty), base speed 4
# (`mekaToolBaseEfficiency`; the native mod scales it by the Excavation Escalation Unit and the energy), attack 4 and
# speed -2.4 (`mekaToolBaseDamage`, `mekaToolAttackSpeed`; the native mod adds the Attack Amplification Unit).
item('meka_tool', 'minecraft:stick', stack=1, rarity='epic', components={
    'minecraft:damage_resistant': FIRE_PROOF,
    'minecraft:attribute_modifiers': [
        {'type': 'minecraft:attack_damage', 'amount': 4.0, 'id': 'minecraft:base_attack_damage',
         'operation': 'add_value', 'slot': 'mainhand'},
        {'type': 'minecraft:attack_speed', 'amount': -2.4, 'id': 'minecraft:base_attack_speed',
         'operation': 'add_value', 'slot': 'mainhand'}],
    'minecraft:tool': {'rules': [{'blocks': f'#minecraft:mineable/{tool}', 'correct_for_drops': True}
                                 for tool in ('pickaxe', 'axe', 'shovel', 'hoe')],
                       'default_mining_speed': 4.0, 'damage_per_block': 0},
})
# Upstream's Meka-Tool model is an OBJ (`neoforge:obj`); it shows the Atomic Disassembler's model here.
put(f'assets/{NS}/items/meka_tool.json', {'model': {'type': 'minecraft:model', 'model': f'{NS}:item/atomic_disassembler'}})
# MekaSuit (`ItemMekaSuitArmor`: stack 1, epic, fire resistant, netherite's armour: `MekanismStartupConfig` defaults
# 3/8/6/3, toughness 3, knockback resistance 0.1). No durability; worn without a look (upstream draws an OBJ model).
for piece, slot, points in (('helmet', 'head', 3), ('bodyarmor', 'chest', 8), ('pants', 'legs', 6), ('boots', 'feet', 3)):
    mid = f'minecraft:armor.{slot}'
    item(f'mekasuit_{piece}', 'minecraft:stick', stack=1, rarity='epic', components={
        'minecraft:equippable': {'slot': slot},
        'minecraft:damage_resistant': FIRE_PROOF,
        'minecraft:attribute_modifiers': [
            {'type': 'minecraft:armor', 'amount': float(points), 'id': mid, 'operation': 'add_value', 'slot': slot},
            {'type': 'minecraft:armor_toughness', 'amount': 3.0, 'id': mid, 'operation': 'add_value', 'slot': slot},
            {'type': 'minecraft:knockback_resistance', 'amount': 0.1, 'id': mid, 'operation': 'add_value',
             'slot': slot}]})
    # Upstream tints the second layer with `mekanism:color_modulation_unit`, unknown here: the plain model.
    put(f'assets/{NS}/items/mekasuit_{piece}.json',
        {'model': {'type': 'minecraft:model', 'model': f'{NS}:item/mekasuit_{piece}'}})
# Modification Station (`BlockTileModel`, BlockTile strength 3.5 / 16): faces the placer horizontally, three bounding
# blocks (above, right, right-above). Menu: module, container and energy slots; data = module.rs STATION_DATA.
block('modification_station', 'minecraft:iron_block', 3.5, 16.0, sounds=STONE, occludes=False, extra={
    'state_properties': {'facing': {'type': 'enum', 'values': ['north', 'south', 'east', 'west']}},
    'default_state': {'facing': 'north'}})
SPECIAL_IDS.append('modification_station')
put(f'data/{NS}/horizon/menu/modification_station.json', {'slots': 3, 'data_slots': 22, 'results': []})
# --- end W6 modules ---

# Base tag for hand-written blocks; import_upstream.py merges Mekanism's own tags into it.
put('data/minecraft/tags/block/mineable/pickaxe.json',
    {'replace': False, 'values': [f'{NS}:{t}_energy_cube' for t in CUBE_TIERS]
     + [f'{NS}:{t}_{f}_tank' for f in ('fluid', 'chemical') for t in CUBE_TIERS]
     + [f'{NS}:{t}_bin' for t in CUBE_TIERS] + [f'{NS}:personal_chest', f'{NS}:personal_barrel']
     + [f'{NS}:{m}' for m in ('metallurgic_infuser', 'electric_pump', 'fluidic_plenisher', *MACHINE_MENUS)]
     + [f'{NS}:{t}' for t in TRANSMITTER_IDS] + M08_PICKAXE + [f'{NS}:{i}' for i in SPECIAL_IDS]})
put('data/minecraft/tags/block/mineable/pickaxe.json',
    {'replace': False, 'values': [f'{GEN}:{g}' for g in (
        'heat_generator', 'solar_generator', 'bio_generator', 'advanced_solar_generator', 'wind_generator',
        'gas_burning_generator', 'turbine_casing', 'fission_reactor_casing', 'fusion_reactor_frame', 'reactor_glass', 'laser_focus_matrix',
        'turbine_rotor', 'electromagnetic_coil', 'rotational_complex', 'saturating_condenser',
        'fission_fuel_assembly', 'control_rod_assembly')]}, GEN)

# --- multiblocks (M09): structure formation lives in native/.../multiblock.rs and multiblocks.rs ---
# Shell blocks use the barrel template so they open their menu; `formed` is set by the native mod while
# the block is part of a valid structure. BlockBasicMultiblock strength 5 / 9; Structural Glass and the
# induction cells and providers are plain BlockTile-strength blocks (3.5 / 16).
MULTIBLOCK_STATE = {'state_properties': {'formed': {'type': 'boolean'}},
                    'default_state': {'facing': 'north', 'formed': 'false'}}
for mid in ('dynamic_tank', 'dynamic_valve'):
    block(mid, 'minecraft:barrel', 5.0, 9.0, extra=MULTIBLOCK_STATE)
    # Menu data: amount (3), capacity (3), contents kind, valve mode, formed.
    put(f'data/{NS}/horizon/menu/{mid}.json', {'slots': 1, 'data_slots': 9, 'results': [0]})
block('structural_glass', 'minecraft:glass', 3.5, 16.0, occludes=False)
# Induction Matrix: casing and port are shell blocks with a menu (data: energy 3, capacity 3, transfer 3,
# cells, providers, port mode, formed); cells and providers sit inside and need no block entity.
for mid in ('induction_casing', 'induction_port'):
    block(mid, 'minecraft:barrel', 5.0, 9.0, extra=MULTIBLOCK_STATE)
    put(f'data/{NS}/horizon/menu/{mid}.json', {'slots': 1, 'data_slots': 13, 'results': [0]})
for tier in ('basic', 'advanced', 'elite', 'ultimate'):
    block(f'{tier}_induction_cell', 'minecraft:iron_block', 3.5, 16.0, sounds=STONE)
    block(f'{tier}_induction_provider', 'minecraft:iron_block', 3.5, 16.0, sounds=STONE)
# Thermal Evaporation Plant (native/.../evaporation.rs, evaporations.rs): block, valve and controller are shell
# blocks with a menu (data: input 3, input capacity 3, input kind, output, output kind, temperature, gain 3,
# height, formed). Upstream's controller blockstate picks the model by `facing` and `active` (formed).
for mid in ('thermal_evaporation_block', 'thermal_evaporation_valve'):
    block(mid, 'minecraft:barrel', 5.0, 9.0, extra=MULTIBLOCK_STATE)
block('thermal_evaporation_controller', 'minecraft:barrel', 5.0, 9.0, extra={
    'state_properties': {'formed': {'type': 'boolean'}, 'active': {'type': 'boolean'}},
    'default_state': {'facing': 'north', 'formed': 'false', 'active': 'false'}})
for mid in ('thermal_evaporation_block', 'thermal_evaporation_valve', 'thermal_evaporation_controller'):
    put(f'data/{NS}/horizon/menu/{mid}.json', {'slots': 1, 'data_slots': 15, 'results': [0]})
# Thermoelectric Boiler (native/.../boiler.rs, boilers.rs): casing and valve are shell blocks with a menu (data:
# water, water capacity, steam, steam capacity, temperature, boil rate, max boil (3 each), elements, valve mode,
# formed = boiler.rs DATA_LEN 24). The valve's `active` is its mode (false input, true output steam); upstream's
# `mode` blockstate is mapped to it by import_upstream.py. Dispersers and elements sit inside and need no block
# entity; an element's `active` (its glowing model) is set while the boiler is at boiling temperature.
block('boiler_casing', 'minecraft:barrel', 5.0, 9.0, extra=MULTIBLOCK_STATE)
block('boiler_valve', 'minecraft:barrel', 5.0, 9.0, extra={
    'state_properties': {'formed': {'type': 'boolean'}, 'active': {'type': 'boolean'}},
    'default_state': {'facing': 'north', 'formed': 'false', 'active': 'false'}})
for mid in ('boiler_casing', 'boiler_valve'):
    put(f'data/{NS}/horizon/menu/{mid}.json', {'slots': 1, 'data_slots': 24, 'results': [0]})
block('pressure_disperser', 'minecraft:iron_block', 3.5, 16.0, sounds=STONE)
block('superheating_element', 'minecraft:iron_block', 3.5, 16.0, sounds=STONE, extra={
    'state_properties': {'active': {'type': 'boolean'}}, 'default_state': {'active': 'false'}})

# --- radiation (M10): doses, sources and the barrel's decay live in native/.../radiation.rs and radiations.rs ---
# Dosimeter and Geiger Counter (`ItemDosimeter`, `ItemGeigerCounter`: stack 1, uncommon); a right click reads
# the dose or the level here, written by the native mod.
# `useCooldown(0.5F)` as upstream. Upstream's Geiger Counter item definition selects its model by the client's
# radiation (`mekanism:client_radiation`), which Horizon does not know: the plain model here (import ITEM_SKIP).
item('dosimeter', 'minecraft:stick', stack=1, components={'minecraft:use_cooldown': {'seconds': 0.5}})
item('geiger_counter', 'minecraft:stick', stack=1, components={'minecraft:use_cooldown': {'seconds': 0.5}})
put(f'assets/{NS}/items/geiger_counter.json',
    {'model': {'type': 'minecraft:model', 'model': f'{NS}:item/geiger_counter'}})
# Hazmat Suit (`ItemHazmatSuitArmor`): no armour points or durability, only radiation shielding (native);
# worn with upstream's `mekanism:hazmat` equipment asset (copied by import_upstream.py).
for hid, slot in (('hazmat_mask', 'head'), ('hazmat_gown', 'chest'), ('hazmat_pants', 'legs'), ('hazmat_boots', 'feet')):
    item(hid, 'minecraft:stick', stack=1,
         components={'minecraft:equippable': {'slot': slot, 'asset_id': f'{NS}:hazmat'}})
# Radioactive Waste Barrel (`BlockRadioactiveWasteBarrel`): BlockTile strength 3.5 / 16, `facing` toward the placer
# (horizontal), no menu. Its chemical tank is a Horizon block-entity tank kept by the native mod.
block('radioactive_waste_barrel', 'minecraft:iron_block', 3.5, 16.0, occludes=False, extra={
    'state_properties': {'facing': {'type': 'enum', 'values': ['north', 'south', 'east', 'west']}},
    'default_state': {'facing': 'north'}})
# Nuclear fuel chain (M10): Yellow Cake Uranium (Enrichment Chamber from uranium ingots) is the Chemical Oxidizer's
# input for uranium oxide; upstream's recipes `processing/uranium/yellow_cake_uranium` and `.../uranium_oxide` are
# imported once the item exists. Uranium oxide + hydrofluoric acid make uranium hexafluoride (Chemical Infuser), the
# Isotopic Centrifuge makes fissile fuel from it; those recipes were already here.
item('yellow_cake_uranium', 'minecraft:sugar')
# The radiation damage type (`MekanismDamageTypes.RADIATION`) and its vanilla tags, as upstream's datagen has them.
put(f'data/{NS}/damage_type/radiation.json',
    {'exhaustion': 0.0, 'message_id': 'mekanism.radiation', 'scaling': 'when_caused_by_living_non_player'})
for tag in ('bypasses_armor', 'bypasses_effects', 'bypasses_enchantments', 'always_hurts_ender_dragons'):
    put(f'data/minecraft/tags/damage_type/{tag}.json', {'values': [f'{NS}:radiation']})
# The laser damage type (`MekanismDamageTypes.LASER`, M10 lasers); import_upstream.py merges its vanilla tags.
put(f'data/{NS}/damage_type/laser.json',
    {'exhaustion': 0.1, 'message_id': 'mekanism.laser', 'scaling': 'when_caused_by_living_non_player'})
# Pushes nuclear waste into neighbouring tanks (native `radiation::DEBUG_SOURCE`), for testing radiation until a
# machine here makes a radioactive chemical (not in Mekanism).
block('debug_radioactive_source', 'minecraft:iron_block', 1.0, 1.0, requires_tool=False)
put(f'assets/{NS}/models/block/debug_radioactive_source.json',
    {'parent': 'minecraft:block/cube_all', 'textures': {'all': 'minecraft:block/emerald_block'}})
put(f'assets/{NS}/blockstates/debug_radioactive_source.json',
    {'variants': {'': {'model': f'{NS}:block/debug_radioactive_source'}}})
put(f'assets/{NS}/items/debug_radioactive_source.json',
    {'model': {'type': 'minecraft:model', 'model': f'{NS}:block/debug_radioactive_source'}})

# --- W5 nuclear chain (M10, session w5-nuclear-chain) ---
# Pellets and the Reprocessed Fissile Fragment (`MekanismItems`: the pellets are plain items with a coloured name,
# the fragment `Rarity.RARE`). Their recipes (Pressurized Reaction Chamber, Chemical Injection Chamber, Chemical
# Oxidizer, Chemical Crystallizer) and the `c:pellets/*` tags are upstream's, brought by import_upstream.py.
for pellet in ('pellet_antimatter', 'pellet_plutonium', 'pellet_polonium'):
    item(pellet)
item('reprocessed_fissile_fragment', rarity='rare')
# Supercritical Phase Shifter (native/.../sps.rs, spss.rs): casing and port are shell blocks with a menu
# (BlockBasicMultiblock 5 / 9; data = sps.rs DATA_LEN 12); the port's `active` is its mode (false input, true output),
# as upstream's blockstate. The Supercharged Coil (BlockTile 3.5 / 16, not a full cube) sits inside behind a port and
# has no block entity; its `facing` (upstream: the clicked face) is turned toward its port when the SPS forms.
SPS_DATA_SLOTS = 12
block('sps_casing', 'minecraft:barrel', 5.0, 9.0, extra=MULTIBLOCK_STATE)
block('sps_port', 'minecraft:barrel', 5.0, 9.0, extra={
    'state_properties': {'formed': {'type': 'boolean'}, 'active': {'type': 'boolean'}},
    'default_state': {'facing': 'north', 'formed': 'false', 'active': 'false'}})
for mid in ('sps_casing', 'sps_port'):
    put(f'data/{NS}/horizon/menu/{mid}.json', {'slots': 1, 'data_slots': SPS_DATA_SLOTS, 'results': [0]})
block('supercharged_coil', 'minecraft:iron_block', 3.5, 16.0, sounds=STONE, occludes=False, extra={
    'state_properties': {'facing': {'type': 'enum', 'values': ['down', 'up', 'north', 'south', 'west', 'east']}},
    'default_state': {'facing': 'up'}})
# --- end W5 nuclear chain ---

# --- W6 content parity (session w6-content-parity) ---
# Dirty Netherite Scrap (`MekanismItems.DIRTY_NETHERITE_SCRAP`, `Properties::fireResistant`): the Crusher's
# output from ancient debris, enriched into netherite scrap. Model, texture, name and its two
# `processing/netherite` recipes are upstream's, brought by import_upstream.py.
item('dirty_netherite_scrap', 'minecraft:netherite_scrap', components={'minecraft:damage_resistant': {'types': '#minecraft:is_fire'}})
# --- end W6 content parity ---

# Hand-written content stays declared too, so the importer covers it.
for ns, reg in registry.items():
    for kind in ('item', 'block'):
        for f in (ROOT / 'content' / ns / f'data/{ns}/horizon/{kind}').glob('*.json'):
            if f.stem not in reg[f'{kind}s']:
                reg[f'{kind}s'].append(f.stem)
    # World fluids (written by scripts/gen_chemicals.py, session w4-mod-fluids): Horizon makes the block
    # `<id>` and the bucket `<id>_bucket` from the fluid file itself, so they get no block or item file
    # here (a second declaration is refused); they are listed so the importer brings their blockstate,
    # item definition, model, textures and tags.
    for f in sorted((ROOT / 'content' / ns / f'data/{ns}/horizon/fluid').glob('*.json')):
        world = json.loads(f.read_text(encoding='utf-8')).get('world')
        if world is not None:
            reg['blocks'].append(f.stem)
            if world.get('bucket', True):
                reg['items'].append(f'{f.stem}_bucket')
REGISTRY.write_text(json.dumps({ns: {k: sorted(v) for k, v in reg.items()} for ns, reg in registry.items()},
                               indent=2) + '\n', encoding='utf-8')
for ns, reg in registry.items():
    print(f'{ns}: {len(reg["items"])} items, {len(reg["blocks"])} blocks declared')
