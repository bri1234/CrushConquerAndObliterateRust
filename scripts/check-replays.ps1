# Compare full traces from independent processes, including cross-profile recovery.
$ErrorActionPreference = 'Stop'
Push-Location (Join-Path $PSScriptRoot '..')
try {
    cargo build --locked -p cco_headless
    if ($LASTEXITCODE) { throw 'Debug build failed' }
    cargo build --locked --release -p cco_headless
    if ($LASTEXITCODE) { throw 'Release build failed' }

    $tree = cargo tree --locked -p cco_headless --prefix none
    if ($LASTEXITCODE -or ($tree -match '^(bevy|wgpu)')) { throw 'Invalid headless dependency tree' }

    $target = (cargo metadata --locked --no-deps --format-version 1 | ConvertFrom-Json).target_directory
    $debugRunner = Join-Path $target 'debug/cco_headless.exe'
    $releaseRunner = Join-Path $target 'release/cco_headless.exe'
    foreach ($fixture in Get-ChildItem -Path fixtures -Filter '*.json') {
        $path = $fixture.FullName
        $expected = @( & $debugRunner $path )
        if ($LASTEXITCODE -or $expected.Count -lt 2) { throw "Debug run failed for $path" }
        $release = @( & $releaseRunner $path )
        if ($LASTEXITCODE -or ($release -join "`n") -cne ($expected -join "`n")) { throw "Release mismatch for $path" }
        $save = Join-Path $target ("checkpoint-" + [guid]::NewGuid() + ".json")
        try {
            $prefix = @( & $debugRunner $path --save-at 1 $save )
            if ($LASTEXITCODE) { throw "Save failed for $path" }
            $suffix = @( & $releaseRunner $path --resume $save )
            if ($LASTEXITCODE -or (($prefix + $suffix) -join "`n") -cne ($expected -join "`n")) {
                throw "Resume mismatch for $path"
            }
        } finally {
            if (Test-Path -LiteralPath $save) { Remove-Item -LiteralPath $save }
        }
        Write-Output "Verified $($fixture.Name) across builds and checkpoint recovery"
    }
} finally {
    Pop-Location
}
