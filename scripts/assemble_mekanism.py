"""Assemble the native + content package `mekanism` into target/package/mekanism (see package_layout.py).

    python scripts/assemble_mekanism.py           # prints the assembled folder

Copies `content/mekanism` (manifest, assets, data), the `assets/` and `data/` of the other namespaces of
the package (`content/mekanismgenerators`, `content/mekanismadditions`), and the native crate (`Cargo.toml`, `src/`). Files two parts
both have must be equal, except tag files (`data/<ns>/tags/**.json`), whose `values` are merged in order
(both must leave `replace` off). The output folder is emptied first, apart from `.horizon/` and `target/`,
which the launcher and `cargo horizon-mod` keep there.
"""
import json
import shutil
import sys

from package_layout import NATIVE, PACKAGE_NAMESPACES, PACKAGE_OUT, content_dir

KEEP = {'.horizon', 'target'}


def is_tag(rel):
    parts = rel.split('/')
    return len(parts) > 3 and parts[0] == 'data' and parts[2] == 'tags' and rel.endswith('.json')


def merge_tag(path, rel, extra):
    have = json.loads(path.read_text(encoding='utf-8'))
    add = json.loads(extra.read_text(encoding='utf-8'))
    if have.get('replace') or add.get('replace'):
        raise SystemExit(f'{rel}: two parts of the package set replace on one tag')
    values = list(have.get('values', []))
    values += [v for v in add.get('values', []) if v not in values]
    have['values'] = values
    remove = list(have.get('remove', []))
    remove += [v for v in add.get('remove', []) if v not in remove]
    if remove:
        have['remove'] = remove
    path.write_text(json.dumps(have, indent=2, ensure_ascii=False) + '\n', encoding='utf-8')


def copy_tree(src, out, rel_root):
    for f in sorted(p for p in src.rglob('*') if p.is_file()):
        rel = (rel_root + '/' + f.relative_to(src).as_posix()).lstrip('/')
        to = out / rel
        if to.exists():
            if is_tag(rel):
                merge_tag(to, rel, f)
            elif to.read_bytes() != f.read_bytes():
                raise SystemExit(f'{rel}: two parts of the package have different files')
            continue
        to.parent.mkdir(parents=True, exist_ok=True)
        shutil.copyfile(f, to)


def main():
    out = PACKAGE_OUT
    out.mkdir(parents=True, exist_ok=True)
    for entry in out.iterdir():
        if entry.name in KEEP:
            continue
        shutil.rmtree(entry) if entry.is_dir() else entry.unlink()
    main_ns, *others = PACKAGE_NAMESPACES
    base = content_dir(main_ns)
    for entry in sorted(base.iterdir()):
        if entry.name in KEEP:
            continue
        if entry.is_dir():
            copy_tree(entry, out, entry.name)
        else:
            shutil.copyfile(entry, out / entry.name)
    for ns in others:
        for top in ('assets', 'data'):
            if (content_dir(ns) / top).is_dir():
                copy_tree(content_dir(ns) / top, out, top)
    shutil.copyfile(NATIVE / 'Cargo.toml', out / 'Cargo.toml')
    copy_tree(NATIVE / 'src', out, 'src')
    print(out)


if __name__ == '__main__':
    sys.exit(main())
