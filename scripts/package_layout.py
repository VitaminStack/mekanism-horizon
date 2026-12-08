"""Where the mods' sources live and how they become packages: the one place scripts read these paths.

Since the move to Horizon 8a268c6 (docs/sessions/w3-pin-move.md) the native code and the content of the
namespaces `mekanism` and `mekanismgenerators` ship as ONE native package with id `mekanism`: a block
entity type's save id must be in a namespace its declaring mod owns, and no two mods may own one namespace.
Since Wave 6 `mekanismadditions` ships in it too (docs/sessions/w6-additions-fold.md): its entity types
(balloon, baby mobs) are declared by the native code, and an entity type's id must also be in an owned namespace.
The sources stay split by namespace (`content/<ns>/`, which the generators write) plus the native crate;
`scripts/assemble_mekanism.py` merges them into `PACKAGE_OUT`, the folder the launcher builds.
"""
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
CONTENT = ROOT / 'content'

# The native + content package: its id, the namespace folders it is assembled from (the first holds
# `horizon-mod.toml`), the native crate, and where the assembled folder goes.
PACKAGE = 'mekanism'
PACKAGE_NAMESPACES = ['mekanism', 'mekanismgenerators', 'mekanismadditions']
NATIVE = ROOT / 'native' / 'mekanism_native'
PACKAGE_OUT = ROOT / 'target' / 'package' / PACKAGE

# Content-only mods, each its own package built from its folder.
CONTENT_MODS = ['mekanismtools']


def content_dir(ns):
    """The source folder of namespace `ns` (`content/<ns>`), whether it is a mod of its own or part of `PACKAGE`."""
    return CONTENT / ns


def package_of(ns):
    """The id of the package that ships namespace `ns`."""
    return PACKAGE if ns in PACKAGE_NAMESPACES else ns
