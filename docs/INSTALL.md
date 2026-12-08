# Installation Guide (Windows)

Mekanism Horizon consists of one **native package** `mekanism` (Rust machine logic plus the content of the namespaces `mekanism`, `mekanismgenerators` and `mekanismadditions`) and one **content mod** (`.hmod`, data only): `mekanismtools`.

> Experimental prototype. Use it only in test worlds and back up worlds first. Known limitations: [KNOWN_ISSUES.md](KNOWN_ISSUES.md).

## Horizon version

The native package is pinned to **Horizon commit [`8a268c6`](https://gitlab.com/horizon-rust/horizon/-/commit/8a268c679fad8e56e22221e895bdf254aba19bc3)** (2026-12-07, mod API `horizon-mod-api`). The pin is in one place: `[native] horizon` (and `mixins`) in `content/mekanism/horizon-mod.toml`. The launcher needs a Nightly of that commit installed. Until 0.3.0 the mod was pinned to `fdc87ae` (2026-11-08); see [sessions/w3-pin-move.md](sessions/w3-pin-move.md).

Other Horizon builds may run but are not tested. The native code depends on the mod API, so a version change may need code changes.

## Requirements

| What | Used for | Check |
|---|---|---|
| [Horizon Launcher](https://github.com/horizon-rust/horizon) with an instance | Starting the game, native build | `horizon-launcher` in the launcher folder |
| Rust (MSVC toolchain, [rustup](https://rustup.rs/)) | Content build, logic tests | `cargo --version` |
| `cargo-horizon-mod` | Build and check content | `scripts/Install-Horizon-Tool.ps1` |
| Python 3.11+ | Content validation, generators | `python --version` |
| Git | Clone the repository | `git --version` |

The native build uses the **toolchain managed by the launcher**, not your own. Visual Studio 2026 is optional.

## 1. Repository and game folder

```powershell
git clone https://github.com/VitaminStack/mekanism-horizon.git
cd .\mekanism-horizon
powershell.exe -NoProfile -ExecutionPolicy Bypass -File ".\scripts\Install-Horizon-Tool.ps1"
```

In the launcher, select the instance and open its **game folder** (it contains `options.txt`). Write the path into the local file `scripts/horizon-game-dir.txt`, one line, for example `C:\Pfad\zur\Horizon-Instanz`. Do not give `horizon-mods`, but the parent folder. The file is in `.gitignore`.

## 2. Build and install content

```powershell
powershell.exe -NoProfile -ExecutionPolicy Bypass -File ".\scripts\Test-Content.ps1"
powershell.exe -NoProfile -ExecutionPolicy Bypass -File ".\scripts\Build-Content.ps1"
```

`Build-Content.ps1` builds the content-only mods, checks each package with `cargo horizon-mod check` and copies it to `<game folder>\horizon-mods\`. It also removes the old `mekanism.hmod` and `mekanismgenerators.hmod` (content packages before 0.3.0) and `mekanismadditions.hmod` (content mod before Wave 6), which would clash with the native package:

| Mod | Content | Built by |
|---|---|---|
| `mekanism` | Core: ores, machines, Energy Cubes, chemistry, the generators (namespace `mekanismgenerators`) and the Additions: plastic blocks, Glow Panels, Obsidian TNT, Walkie-Talkie, balloons (namespace `mekanismadditions`) | `Build-Native.ps1` (native package) |
| `mekanismtools` | Tools, armor, Paxel | `Build-Content.ps1` |

The `mekanism` package is assembled from `content/mekanism`, `content/mekanismgenerators`, `content/mekanismadditions` and `native/mekanism_native` into `target/package/mekanism` by `python scripts/assemble_mekanism.py` (paths in `scripts/package_layout.py`). The folders `content/mekanism`, `content/mekanismgenerators` and `content/mekanismadditions` alone are not buildable packages any more.

**Upgrading from the content mod `mekanismadditions` (before Wave 6).** Mekanism: Additions now ships inside the native package `mekanism`; the ids stay the same (`mekanismadditions:<color>_plastic`, `mekanismadditions:obsidian_tnt`, `mekanismadditions:walkie_talkie`, ...), so placed blocks and items in existing worlds keep working. Remove the old `mekanismadditions.hmod` from `<game folder>\horizon-mods\` (`Build-Content.ps1` does it) and drop its `mod.mekanismadditions:true` line from `horizon-mods.txt`: two mods may not own one namespace, so Horizon will not load both ("mods mekanism and mekanismadditions both use the namespace mekanismadditions; turn one of them off", `horizon-mod-package/src/content.rs` `clash`). Back up the world first, as for every update of this prototype.

New mods start **off**. Enable them in `<game folder>\horizon-mods.txt` or in the launcher's mod list (line `mod.<id>:true`). Restart the game after registry changes.

The first start after a build is slow (content cache, about 46 s in the test), the second is fast.

## 3. Build the native mod (trust approval)

```powershell
powershell.exe -NoProfile -ExecutionPolicy Bypass -File ".\scripts\Build-Native.ps1" -TrustNativeCode
```

The script assembles `target/package/mekanism` and runs `horizon-launcher native-build target/package/mekanism --instance horizon --trust-native-code`, which builds the package and installs it into the instance's `horizon-native-mods/`. Enable it like any mod (`mod.mekanism:true`).

### What "trust native code" means

Horizon compiles the Rust code of the assembled package (`native/mekanism_native/`) into its own game version and runs it **inside the game process with your Windows user permissions**. It is not sandboxed: it could read and write files or open network connections. Therefore:

- The `-TrustNativeCode` switch is required. Without it, the script aborts.
- After that, the script asks you to type `BUILD`. `-Confirmed` skips this question. Use it only if you have checked the source code yourself.
- Check the code (at least `native/mekanism_native/src/`) before the first build and after every pull. Build only versions from sources you trust, including foreign pull requests.

The first full build took about 11 minutes on the test system. Later builds are faster. After success, the script selects the newest `native-*` version for the instance `horizon` and removes older ones (`-CleanupOnly` does only that).

Launcher not found? Give the path:

```powershell
$env:HORIZON_LAUNCHER = "F:\Games\Horizon Launcher\horizon-launcher.exe"
```

or `-Launcher <path>`. Search order: parameter/`HORIZON_LAUNCHER`, `PATH`, `%LOCALAPPDATA%\Programs\Horizon Launcher`, `F:\Games\Horizon Launcher`.

## 4. Start

Start Horizon through the launcher with the newly built `native-*` version, enable the content mods, open a test world.

```mcfunction
/give @s mekanism:basic_energy_cube 1
/give @s mekanism:enrichment_chamber 1
/give @s mekanism:osmium_ingot 64
```

## Common errors

| Message | Solution |
|---|---|
| `Horizon game folder missing` / `options.txt missing` | Create `scripts/horizon-game-dir.txt` or set it to the game folder instead of `horizon-mods` |
| `Cargo is missing` | Install Rust, restart PowerShell |
| `Horizon Launcher not found` | Set `HORIZON_LAUNCHER` or `-Launcher` |
| `Native code needs your explicit approval` | Add `-TrustNativeCode` (see above) |
| PowerShell blocks scripts | Start with `powershell.exe -NoProfile -ExecutionPolicy Bypass -File ...` |
| New mod missing in the game | Enable the mod in `horizon-mods.txt`, restart the game |
| Machines can be placed but do nothing | Native version not selected or not built |
| `... not removed (is Horizon still running?)` | Horizon is still running, close it and run `-CleanupOnly` |

More Windows details: [README-WINDOWS.md](../README-WINDOWS.md). Test results: [TESTLOG.md](TESTLOG.md).
