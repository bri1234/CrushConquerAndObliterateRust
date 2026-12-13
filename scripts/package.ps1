# Build a portable Windows candidate from locked dependencies and the reviewed model manifest.
# Requires PowerShell 7 and the stable x86-64 MSVC Rust toolchain.
[CmdletBinding()]
param([string]$Destination)
$ErrorActionPreference = 'Stop'
Push-Location (Join-Path $PSScriptRoot '..')
try {
    if (!$IsWindows -or (rustc -vV) -notcontains 'host: x86_64-pc-windows-msvc') {
        throw 'Use an x86_64-pc-windows-msvc host'
    }
    cargo build --locked --release --workspace
    if ($LASTEXITCODE) {throw 'Release build failed'}
    $meta = cargo metadata --format-version 1 --locked --filter-platform x86_64-pc-windows-msvc | ConvertFrom-Json
    if ($LASTEXITCODE) {throw 'Cannot enumerate locked packages'}
    $version = ($meta.packages | Where-Object name -eq 'cco_game').version
    $name = "CCO-$version-windows-x86_64"
    if (!$Destination) {
        $Destination = Join-Path $meta.target_directory "dist/$name-$(Get-Date -Format yyyyMMdd-HHmmss)"
    }
    $stage = (New-Item -ItemType Directory -Path $Destination).FullName
    $bundle = (New-Item -ItemType Directory -Path (Join-Path $stage $name)).FullName
    $bin = Join-Path $meta.target_directory 'release'
    foreach ($exe in 'cco_game.exe','cco_headless.exe') {
        Copy-Item -LiteralPath (Join-Path $bin $exe) -Destination $bundle
    }
    foreach ($folder in 'docs','fixtures','assets','local-maps') {
        New-Item -ItemType Directory -Path (Join-Path $bundle $folder) | Out-Null
    }
    foreach ($file in 'README.md','LICENSE','RUST_IMPLEMENTATION_PLAN.md','crates/cco_game/assets.sha256','scripts/verify-release.ps1') {
        Copy-Item -LiteralPath $file -Destination $bundle
    }
    Copy-Item -LiteralPath docs/release.md -Destination (Join-Path $bundle 'START-HERE.md')
    Copy-Item -Path docs/*.md,docs/*.png,docs/FONT-LICENSE.txt -Destination (Join-Path $bundle 'docs')
    # Only the synthetic example belongs in the portable distribution.
    Copy-Item -LiteralPath examples/ford.json -Destination (Join-Path $bundle 'local-maps/ford.json')
    Copy-Item -Path fixtures/*.json -Destination (Join-Path $bundle 'fixtures')
    foreach ($line in Get-Content crates/cco_game/assets.sha256) {
        if ($line -cnotmatch '^([a-f0-9]{64}) ([a-z0-9_]+/[a-z0-9_]+\.glb) ([A-Za-z0-9_]+/\S+)$') {throw "Invalid manifest entry $line"}
        $hash,$file = $Matches[1],$Matches[2]
        $source = Join-Path 'crates/cco_game/assets' $file
        if ((Get-FileHash -LiteralPath $source).Hash -ne $hash) {throw "Unreviewed asset $file"}
        $target = Join-Path $bundle "assets/$file"
        [IO.Directory]::CreateDirectory((Split-Path -Parent $target)) | Out-Null
        Copy-Item -LiteralPath $source -Destination $target
    }

    # Optional project textures. Do not copy arbitrary files from the art directory.
    $terrain = Join-Path $bundle 'assets/terrain'
    [IO.Directory]::CreateDirectory($terrain) | Out-Null
    foreach ($material in 'sand','dirt','rock','cliff','trees','grass','road','swamp','shallow','water','deep','slope','tunnel','oil') {
        $path = "crates/cco_game/assets/terrain/$material.png"
        if (Test-Path -LiteralPath $path -PathType Leaf) {
            Copy-Item -LiteralPath $path -Destination $terrain
        }
    }

    # Include build dependencies as well as runtime dependencies. Index packages
    # without bundled license files explicitly for follow-up before distribution.
    $notices = Join-Path $bundle 'THIRD-PARTY.txt'
    $text = [Text.StringBuilder]::new()
    $licenses = foreach ($pkg in $meta.packages | Where-Object source | Sort-Object name,version) {
        $root = Split-Path $pkg.manifest_path
        $files = @(Get-ChildItem -LiteralPath $root -File | Where-Object Name -Match '^(LICEN[CS]E|COPYING|NOTICE)(\b|[-_.])')
        if ($pkg.license_file) {
            $files += Get-Item -LiteralPath (Join-Path $root $pkg.license_file)
        }
        $heading = "$($pkg.name) $($pkg.version)   $($pkg.license)"
        $null = $text.AppendLine("=== $heading ===")
        foreach ($file in $files | Sort-Object FullName -Unique) {
            $null = $text.AppendLine($file.Name)
            $null = $text.AppendLine([IO.File]::ReadAllText($file.FullName))
        }
        [PSCustomObject]@{package=$pkg.name;version=$pkg.version;license=$pkg.license;repository=$pkg.repository;files=($files.Name -join '|')}
    }
    [IO.File]::WriteAllText($notices,$text.ToString())
    $licenses | Export-Csv -LiteralPath (Join-Path $bundle 'dependencies.csv') -Encoding utf8
    $checksums = foreach ($file in Get-ChildItem -LiteralPath $bundle -File -Recurse | Sort-Object FullName) {
        $relative = [IO.Path]::GetRelativePath($bundle,$file.FullName).Replace('\','/')
        "$((Get-FileHash -LiteralPath $file.FullName).Hash)  $relative"
    }
    $checksums | Set-Content -LiteralPath (Join-Path $bundle 'SHA256SUMS') -Encoding ascii
    $zip = Join-Path $stage "$name.zip"
    [IO.Compression.ZipFile]::CreateFromDirectory($bundle,$zip,[IO.Compression.CompressionLevel]::Optimal,$true)
    "$((Get-FileHash -LiteralPath $zip).Hash)  $name.zip" | Set-Content -LiteralPath "$zip.sha256" -Encoding ascii
    Write-Output $zip
} finally {
    Pop-Location
}
