# Run from any current directory: .\scripts\Build-Content.ps1
# Builds the content-only mods (mekanismtools; the list is in scripts/package_layout.py)
# and installs them into horizon-mods/. The native + content package mekanism is built by
# scripts/Build-Native.ps1. It is assembled from content/mekanism, content/mekanismgenerators,
# content/mekanismadditions and
# native/mekanism_native by scripts/assemble_mekanism.py.
$ErrorActionPreference = 'Stop'
# Horizon Launcher on Windows
$LauncherDir = "F:\Games\Horizon Launcher"

if (Test-Path "$LauncherDir\horizon-launcher.exe") {
    $env:PATH = "$LauncherDir;$env:PATH"
}
$Root = (Resolve-Path (Join-Path $PSScriptRoot '..')).Path
if (-not (Get-Command cargo -ErrorAction SilentlyContinue)) {
    throw 'Cargo is missing. Install Rust (https://rustup.rs/) first.'
}

$ConfigFile = Join-Path $Root 'scripts\horizon-game-dir.txt'
if (-not (Test-Path -LiteralPath $ConfigFile)) {
    throw "Horizon game folder missing: $ConfigFile"
}
$GameDir = (Get-Content -LiteralPath $ConfigFile -Raw).Trim().Trim('"')
if (-not (Test-Path -LiteralPath (Join-Path $GameDir 'options.txt'))) {
    throw "Invalid game folder: $GameDir (options.txt missing)"
}
$ModFolder = Join-Path $GameDir 'horizon-mods'
New-Item -ItemType Directory -Force -Path $ModFolder | Out-Null

$Python = (Get-Command python -ErrorAction Stop).Source
# Only the content-only mods go to horizon-mods/. The mekanism package carries native code: the launcher
# builds it and installs it into horizon-native-mods/ (scripts/Build-Native.ps1). A copy in horizon-mods/
# would claim the namespaces mekanism, mekanismgenerators and mekanismadditions a second time.
$Packages = [ordered]@{}
foreach ($Mod in (& $Python -c "import sys; sys.path.insert(0, r'$Root\scripts'); import package_layout as p; print(' '.join(p.CONTENT_MODS))").Split(' ')) {
    $Packages[$Mod] = Join-Path $Root "content\$Mod"
}
# The content packages mekanism and mekanismgenerators from before Horizon 8a268c6, and mekanismadditions from
# before Wave 6, clash with the native package, which owns their namespaces now.
foreach ($Old in 'mekanism.hmod', 'mekanismgenerators.hmod', 'mekanismadditions.hmod') {
    Remove-Item -LiteralPath (Join-Path $ModFolder $Old) -ErrorAction SilentlyContinue
}

foreach ($Mod in $Packages.Keys) {
    $Content = $Packages[$Mod]
    Push-Location $Content
    try {
        & cargo horizon-mod build
        if ($LASTEXITCODE -ne 0) { throw "Horizon content build failed: $Mod" }
        $Bundle = Join-Path $Content "target\horizon-mod\$Mod.hmod"
        if (-not (Test-Path -LiteralPath $Bundle)) { throw "Package not found: $Bundle" }
        & cargo horizon-mod check $Bundle
        if ($LASTEXITCODE -ne 0) { throw "Official Horizon package check failed: $Mod" }
        Write-Host "Mod built: $Bundle" -ForegroundColor Green

        # Install into Horizon automatically
        $Destination = Join-Path $ModFolder "$Mod.hmod"
        Copy-Item -LiteralPath $Bundle -Destination $Destination -Force
        Write-Host "$Mod installed automatically:" -ForegroundColor Green
        Write-Host $Destination
    } finally {
        Pop-Location
    }
}
