"""Generate `content/mekanismadditions` (M12, Mekanism: Additions): plastic blocks, glow panels, Obsidian TNT,
Walkie-Talkie.

Horizon block declarations (`data/mekanismadditions/horizon/block/`) are built here from Mekanism 26.3's
`AdditionsBlocks`; each block is a vanilla template (stairs, slab, fence, fence gate, glass, TNT, ...) plus
properties, so no native code is needed. Assets, loot tables, recipes, tags and names come from a Mekanism
26.3 checkout (sparse clone of `src/additions`, `src/datagen/generated/mekanismadditions`, `src/api/java/mekanism/api/text`).

Upstream tints the grey plastic textures per colour at render time (block/item colour handlers). Horizon
content has no block colour provider, so every colour gets its own pre-tinted copy of each texture and its
own models; the shared `colored/*` models are copied without `tintindex`.

Usage: python scripts/gen_additions.py <path to Mekanism checkout>
"""
from pathlib import Path
import json
import re
import shutil
import sys

from PIL import Image

ROOT = Path(__file__).resolve().parents[1]
NS = 'mekanismadditions'
OUT = ROOT / 'content' / NS

# Vanilla MapColor ids (0..61) used by upstream's EnumColor.
MAP = {'white': 8, 'orange': 15, 'magenta': 16, 'light_blue': 17, 'yellow': 18, 'lime': 19, 'pink': 20,
       'gray': 21, 'light_gray': 22, 'cyan': 23, 'purple': 24, 'blue': 25, 'brown': 26, 'green': 27,
       'red': 28, 'black': 29, 'dark_red': 35, 'aqua': 17}
STONE = 'minecraft:stone'
# Textures that upstream tints (plain file name under textures/block).
TINTED = ['plastic_block', 'slick_plastic_block', 'plastic_glow_block', 'reinforced_plastic_block',
          'plastic_road', 'transparent_plastic_block', 'plastic_fence', 'glow_panel']

# suffix -> (template, extra properties). `solid` kinds share hardness 5 / resistance 6 (AdditionsBlocks).
SOLID = {'hardness': 5.0, 'explosion_resistance': 6.0}
KINDS = {
    '_plastic': ('minecraft:stone', SOLID),
    '_slick_plastic': ('minecraft:stone', {**SOLID, 'friction': 0.98}),
    '_plastic_glow': ('minecraft:stone', {**SOLID, 'light': 10}),
    '_reinforced_plastic': ('minecraft:stone', {'hardness': 50.0, 'explosion_resistance': 1200.0}),
    '_plastic_road': ('minecraft:stone', SOLID),
    '_plastic_transparent': ('minecraft:glass', {**SOLID, 'occludes': False}),
    '_plastic_stairs': ('minecraft:stone_stairs', SOLID),
    '_plastic_slab': ('minecraft:stone_slab', SOLID),
    '_plastic_fence': ('minecraft:nether_brick_fence', SOLID),
    '_plastic_fence_gate': ('minecraft:oak_fence_gate', SOLID),
    '_plastic_glow_stairs': ('minecraft:stone_stairs', {**SOLID, 'light': 10}),
    '_plastic_glow_slab': ('minecraft:stone_slab', {**SOLID, 'light': 10}),
    '_plastic_transparent_stairs': ('minecraft:stone_stairs', {**SOLID, 'occludes': False}),
    '_plastic_transparent_slab': ('minecraft:stone_slab', {**SOLID, 'occludes': False}),
    '_glow_panel': ('minecraft:small_amethyst_bud', {'hardness': 1.0, 'explosion_resistance': 6.0, 'light': 15}),
}
# BlockShapes.GLOW_PANEL (rotateAllInitialDown): a base plate and a smaller glow plate, on the side opposite `facing`.
PANEL = {
    'down': [[4, 14, 4, 12, 16, 12], [5, 13.5, 5, 11, 14, 11]],
    'up': [[4, 0, 4, 12, 2, 12], [5, 2, 5, 11, 2.5, 11]],
    'north': [[4, 4, 14, 12, 12, 16], [5, 5, 13.5, 11, 11, 14]],
    'south': [[4, 4, 0, 12, 12, 2], [5, 5, 2, 11, 11, 2.5]],
    'east': [[0, 4, 4, 2, 12, 12], [2, 5, 5, 2.5, 11, 11]],
    'west': [[14, 4, 4, 16, 12, 12], [13.5, 5, 5, 14, 11, 11]],
}


def dump(path, obj):
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(json.dumps(obj, indent=2, ensure_ascii=False) + '\n', encoding='utf-8')


def load(path):
    return json.loads(path.read_text(encoding='utf-8'))


def strip_tint(obj):
    """Remove `tintindex` from every model face (tints are baked into the textures)."""
    if isinstance(obj, dict):
        return {k: strip_tint(v) for k, v in obj.items() if k != 'tintindex'}
    if isinstance(obj, list):
        return [strip_tint(v) for v in obj]
    return obj


def tint_png(src, dst, rgb):
    img = Image.open(src).convert('RGBA')
    px = [(r * rgb[0] // 255, g * rgb[1] // 255, b * rgb[2] // 255, a) for r, g, b, a in img.getdata()]
    img.putdata(px)
    dst.parent.mkdir(parents=True, exist_ok=True)
    img.save(dst)


def main(up):
    gen = up / 'src/datagen/generated/mekanismadditions'
    res = up / 'src/additions/resources/assets/mekanismadditions'
    if OUT.exists():
        shutil.rmtree(OUT)
    reg = load(ROOT / 'scripts/registry.json')
    known = {f'{ns}:{i}' for ns, r in reg.items() for i in r['items'] + r['blocks']}

    colors = sorted(f.name[:-len('_glow_panel.json')] for f in
                    (gen / 'data/mekanismadditions/loot_table/blocks').glob('*_glow_panel.json'))
    assert len(colors) == 18, colors
    tint = {}
    for c in colors:
        v = load(gen / f'assets/mekanismadditions/items/{c}_glow_panel.json')['model']['tints'][0]['value']
        tint[c] = ((v >> 16) & 255, (v >> 8) & 255, v & 255)

    ids = []

    def block(id_, template, props, extra=None):
        ids.append(id_)
        props = {'requires_tool': False, **props, 'sounds': STONE}
        dump(OUT / f'data/{NS}/horizon/block/{id_}.json',
             {'template': template, 'properties': props, **(extra or {}), 'item': True})

    for c in colors:
        for suffix, (template, props) in KINDS.items():
            props = {**props, 'map_color': MAP[c]}
            extra = None
            if suffix == '_glow_panel':
                # Horizon shape boxes are in blocks (0..1); PANEL is in pixels like upstream.
                blocks = {f: [[v / 16 for v in b] for b in boxes] for f, boxes in PANEL.items()}
                shapes = {'property': 'facing', 'values': blocks, 'default': blocks['up']}
                extra = {'shapes': shapes, 'collision_shapes': shapes}
            block(c + suffix, template, props, extra)
    # BlockObsidianTNT: vanilla TNT behaviour (see docs/ADDITIONS.md for the missing blast radius).
    block('obsidian_tnt', 'minecraft:tnt', {'hardness': 0.0, 'explosion_resistance': 0.0, 'map_color': 29})
    # ItemWalkieTalkie: a plain item that stacks to 1; on/off and the channel are the `mekanism` package's
    # (native/mekanism_native/src/walkie.rs), kept in `custom_data` (docs/ADDITIONS.md).
    items = ['walkie_talkie']
    dump(OUT / f'data/{NS}/horizon/item/walkie_talkie.json',
         {'template': 'minecraft:iron_ingot', 'rarity': 'common', 'max_stack_size': 1})
    # ItemBalloon (AdditionsItems.BALLOONS, one per EnumColor): a plain item (stack 64); launching and latching
    # are the `mekanism` package's (native/mekanism_native/src/balloon.rs), the entity `mekanismadditions:balloon`
    # its native general entity type (docs/sessions/w6-additions-fold.md).
    balloons = [f'{c}_balloon' for c in colors]
    for b in balloons:
        dump(OUT / f'data/{NS}/horizon/item/{b}.json', {'template': 'minecraft:iron_ingot', 'rarity': 'common'})
    items += balloons
    ids_set = {f'{NS}:{i}' for i in ids + items}

    # --- loot tables (copied verbatim) ---
    for id_ in ids:
        src = gen / f'data/mekanismadditions/loot_table/blocks/{id_}.json'
        dst = OUT / f'data/{NS}/loot_table/blocks/{id_}.json'
        dst.parent.mkdir(parents=True, exist_ok=True)
        shutil.copyfile(src, dst)

    # --- textures: one tinted copy per colour; models follow ---
    tex_root = res / 'textures/block'
    for c in colors:
        for t in TINTED:
            tint_png(tex_root / f'{t}.png', OUT / f'assets/{NS}/textures/block/{c}/{t}.png', tint[c])
    for rel in ('glow_panel.png', 'models/obsidian_tnt.png'):
        dst = OUT / f'assets/{NS}/textures/block/{rel}'
        dst.parent.mkdir(parents=True, exist_ok=True)
        shutil.copyfile(tex_root / rel, dst)

    models = res / 'models/block'
    # shared tint-free shape models and the cube parent
    for f in (models / 'colored').glob('*.json'):
        dump(OUT / f'assets/{NS}/models/block/colored/{f.name}', strip_tint(load(f)))
    # the grey base models (`plastic/*`, `glow_panel`) and their textures, kept as upstream ships them (the
    # per-colour models above are what the blocks use); CTM textures are unused here but part of the asset set
    for f in (models / 'plastic').glob('*.json'):
        dump(OUT / f'assets/{NS}/models/block/plastic/{f.name}', strip_tint(load(f)))
    dump(OUT / f'assets/{NS}/models/block/glow_panel.json', strip_tint(load(models / 'glow_panel.json')))
    for f in tex_root.glob('*.png'):
        shutil.copyfile(f, OUT / f'assets/{NS}/textures/block/{f.name}')
    for f in (res / 'textures/ctm').glob('*.png'):
        dst = OUT / f'assets/{NS}/textures/ctm/{f.name}'
        dst.parent.mkdir(parents=True, exist_ok=True)
        shutil.copyfile(f, dst)
    dump(OUT / f'assets/{NS}/models/block/colored_cube.json', {'parent': 'minecraft:block/cube_all'})
    shutil.copyfile(models / 'obsidian_tnt.json', dst := OUT / f'assets/{NS}/models/block/obsidian_tnt.json')

    made = set()

    def color_model(c, name):
        """Per-colour copy of upstream `block/plastic/<name>` (or `glow_panel`); returns its model id."""
        out_id = f'{NS}:block/{c}/{name}'
        if (c, name) in made:
            return out_id
        made.add((c, name))
        src = models / ('glow_panel.json' if name == 'glow_panel' else f'plastic/{name}.json')
        data = load(src)
        text = json.dumps(data)
        if name == 'glow_panel':
            # Only the centre plate is tinted: it gets its own tinted texture variable.
            for el in data['elements']:
                for face in el['faces'].values():
                    if 'tintindex' in face:
                        face['texture'] = '#tinted'
                        del face['tintindex']
            data['textures']['tinted'] = f'{NS}:block/{c}/glow_panel'
            data['textures']['particle'] = f'{NS}:block/glow_panel'
        else:
            data = json.loads(text.replace('mekanism:block/colored_cube', f'{NS}:block/colored_cube'))
            for k, v in data.get('textures', {}).items():
                m = re.fullmatch(rf'{NS}:block/(.+)', v)
                if m:
                    data['textures'][k] = f'{NS}:block/{c}/{m.group(1)}'
        dump(OUT / f'assets/{NS}/models/block/{c}/{name}.json', data)
        return out_id

    def redirect(c, obj):
        """Point every `model` ref in a blockstate/item definition at the colour's own model; drop tints."""
        if isinstance(obj, dict):
            out = {}
            for k, v in obj.items():
                if k == 'tints':
                    continue
                if k == 'model' and isinstance(v, str):
                    m = re.fullmatch(rf'{NS}:block/(?:plastic/)?([a-z_]+)', v)
                    out[k] = color_model(c, m.group(1)) if m else v
                else:
                    out[k] = redirect(c, v)
            return out
        if isinstance(obj, list):
            return [redirect(c, v) for v in obj]
        return obj

    for id_ in ids:
        c = next((c for c in colors if id_.startswith(c + '_')), None)
        for kind in ('blockstates', 'items'):
            src = gen / f'assets/mekanismadditions/{kind}/{id_}.json'
            data = load(src) if src.is_file() else load(res / f'{kind}/{id_}.json')
            dump(OUT / f'assets/{NS}/{kind}/{id_}.json', redirect(c, data) if c else data)

    # --- Walkie-Talkie: models and textures as upstream; the item definition selects the channel model by
    # `custom_model_data` string `ch<N>` (set by the native code while running) instead of upstream's
    # `mekanismadditions:walkie_data` component, which Horizon content cannot declare.
    for f in (gen / 'assets/mekanismadditions/models/item').glob('walkie_talkie*.json'):
        dump(OUT / f'assets/{NS}/models/item/{f.name}', load(f))
    for f in (res / 'textures/item').glob('walkie_talkie*.png'):
        dst = OUT / f'assets/{NS}/textures/item/{f.name}'
        dst.parent.mkdir(parents=True, exist_ok=True)
        shutil.copyfile(f, dst)
    walkie = load(gen / 'assets/mekanismadditions/items/walkie_talkie.json')['model']
    assert walkie['component'] == 'mekanismadditions:walkie_data', walkie
    cases = [{'when': f"ch{c['when']['channel']}", 'model': c['model']} for c in walkie['cases'] if c['when']['running']]
    dump(OUT / f'assets/{NS}/items/walkie_talkie.json',
         {'model': {'type': 'minecraft:select', 'property': 'minecraft:custom_model_data', 'index': 0,
                    'cases': cases, 'fallback': walkie['fallback']}})

    # --- Balloons: item definitions (constant colour tint per item) and models as upstream; the entity draws
    # `item/balloon_latched` / `item/balloon_free` in the same tint (AdditionsModelCache, BalloonRenderer).
    for b in balloons:
        dump(OUT / f'assets/{NS}/items/{b}.json', load(gen / f'assets/mekanismadditions/items/{b}.json'))
    for f in (res / 'models/item').glob('balloon_*.json'):
        dump(OUT / f'assets/{NS}/models/item/{f.name}', load(f))
    # The pop sound (AdditionsSounds.POP, `mekanismadditions:entity.balloon.pop`).
    dump(OUT / f'assets/{NS}/sounds.json', load(gen / 'assets/mekanismadditions/sounds.json'))
    (OUT / f'assets/{NS}/sounds').mkdir(parents=True, exist_ok=True)
    shutil.copyfile(res / 'sounds/pop.ogg', OUT / f'assets/{NS}/sounds/pop.ogg')
    for f in (res / 'textures/entity').glob('balloon*.png'):
        dst = OUT / f'assets/{NS}/textures/entity/{f.name}'
        dst.parent.mkdir(parents=True, exist_ok=True)
        shutil.copyfile(f, dst)
    # The entity: a content living type on the parrot template (balloon.rs: a native general entity is not sent to
    # clients at Horizon 8a268c6). Upstream `EntityBalloon` is a plain `Entity` with no health: 1 here (a parrot
    # has 6), though every hit is cancelled and pops it; no shadow (`BalloonRenderer` keeps the renderer's 0).
    dump(OUT / f'data/{NS}/horizon/entity_type/balloon.json',
         {'template': 'minecraft:parrot', 'shadow_radius': 0.0, 'attributes': {'minecraft:max_health': 1.0}})
    # `AdditionsTags.DamageTypes.BALLOON_INVULNERABLE`; `#neoforge:is_magic` made optional (no NeoForge tags here) and
    # its vanilla members added. balloon.rs does not read the tag: it checks the same members.
    dump(OUT / f'data/{NS}/tags/damage_type/balloon_invulnerable.json',
         {'replace': False, 'values': ['#minecraft:is_fall', {'id': '#neoforge:is_magic', 'required': False},
                                       'minecraft:magic', 'minecraft:indirect_magic', 'minecraft:drown',
                                       'minecraft:fly_into_wall']})

    # --- recipes: every recipe whose Mekanism item ids are registered ---
    # Recolour recipes use NeoForge's `difference` ingredient (resolved by Horizon's crafting loader);
    # painting / pigment_extracting recipes belong to Mekanism's native machines. Chemical ids (pigments) are not items.
    skipped, n = [], 0
    for src in (gen / 'data/mekanismadditions/recipe').rglob('*.json'):
        rel = src.relative_to(gen / 'data/mekanismadditions/recipe')
        text = src.read_text(encoding='utf-8')
        recipe = json.loads(text)
        if recipe['type'] not in ('minecraft:crafting_shaped', 'minecraft:crafting_shapeless', 'mekanism:enriching',
                                  'mekanism:painting', 'mekanism:pigment_extracting'):
            continue
        chem = {'chemical_input'} | ({'output'} if recipe['type'] == 'mekanism:pigment_extracting' else set())
        scan = json.dumps({k: v for k, v in recipe.items() if k not in ('type', 'group') and k not in chem})
        refs = {f'{m.group(2)}:{m.group(3)}' for m in re.finditer(r'"(#?)(mekanism|mekanismadditions):([a-z0-9_/.]+)"', scan)
                if not m.group(1)}
        if not refs <= known | ids_set:
            skipped.append((str(rel), sorted(refs - known - ids_set)))
            continue
        dst = OUT / f'data/{NS}/recipe' / rel
        dst.parent.mkdir(parents=True, exist_ok=True)
        dst.write_text(text, encoding='utf-8')
        n += 1

    # --- tags (own, minecraft and c namespaces; only registered ids) ---
    # W6 content parity: Horizon's tag loader reads NeoForge's `remove` too (the plastic fence gates leave
    # `minecraft:mineable/axe`), so `remove`-only tags are kept.
    tags = 0

    def ours(values):
        values = [v for v in values if not isinstance(v, str) or v.startswith('#')
                  or not v.startswith(f'{NS}:') or v in ids_set]
        # drop a Mekanism-namespace item that is not ours (balloons, walkie-talkie, spawn eggs)
        return [v for v in values if not (isinstance(v, str) and v.startswith('mekanismadditions:')
                                          and v not in ids_set)]
    for d in (NS, 'minecraft', 'c'):
        for kind in ('block', 'item'):
            tag_dir = gen / 'data' / d / 'tags' / kind
            if not tag_dir.is_dir():
                continue
            for src in tag_dir.rglob('*.json'):
                up_tag = load(src)
                values, remove = ours(up_tag.get('values', [])), ours(up_tag.get('remove', []))
                if not values and not remove:
                    continue
                dump(OUT / f'data/{d}/tags/{kind}' / src.relative_to(tag_dir),
                     {'replace': False, 'values': values, **({'remove': remove} if remove else {})})
                tags += 1

    # --- names: every upstream key (blocks, items, tags, entities, tooltips, config), also for what is not ported yet ---
    for lang, src in (('en_us', gen / 'assets/mekanismadditions/lang/en_us.json'),
                      ('de_de', res / 'lang/de_de.json')):
        dump(OUT / f'assets/{NS}/lang/{lang}.json', dict(sorted(load(src).items())))

    shutil.copyfile(up / 'LICENSE', OUT / 'LICENSE-MEKANISM')
    # No manifest: the namespace ships in the native package `mekanism` (scripts/package_layout.py,
    # docs/sessions/w6-additions-fold.md).
    (OUT / 'horizon-mod.toml').unlink(missing_ok=True)
    print(f'blocks {len(ids)}, items {len(items)}, recipes {n}, tags {tags}, models {len(made)}')
    for rel, missing in skipped[:0]:
        print('  skipped', rel, missing)
    print(f'  skipped recipes: {len(skipped)}')
    for r in sorted({x for _, m in skipped for x in m if not x.endswith('_balloon')}):
        print('  unregistered:', r)
    print('  skipped balloon recipes:', sum(any(x.endswith('_balloon') for x in m) for _, m in skipped))


if __name__ == '__main__':
    main(Path(sys.argv[1]))
