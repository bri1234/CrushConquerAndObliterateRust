# Exercise all offline conversions against the actual game rules without legacy files.
[CmdletBinding()]
param([string]$Source = 'local-maps')
$ErrorActionPreference = 'Stop'
Push-Location (Join-Path $PSScriptRoot '..')
try {
    cargo build --locked --release -p cco_headless
    if ($LASTEXITCODE) {throw 'Headless build failed'}
    $target = (cargo metadata --locked --no-deps --format-version 1 | ConvertFrom-Json).target_directory
    $runner = Join-Path $target 'release/cco_headless.exe'
    $work = New-Item -ItemType Directory -Path (Join-Path $target ("layouts-" + [guid]::NewGuid()))
    $count = 0
    foreach ($set in 'singleplayer','multiplayer') {
        $dst = New-Item -ItemType Directory -Path (Join-Path $work.FullName $set)
        foreach ($file in Get-ChildItem -LiteralPath (Join-Path $Source $set) -File -Filter '*.json') {
            $inputHash = (Get-FileHash -LiteralPath $file.FullName).Hash
            $map = Join-Path $dst.FullName $file.Name
            $match = Join-Path $dst.FullName $file.BaseName
            $info = & $runner --prepare $file.FullName $map
            if ($LASTEXITCODE) {throw "Deployment failed on $file"}
            $result = & $runner --duel neon argon 42 normal $match $file.FullName
            if ($LASTEXITCODE) {throw "Duel failed on $file"}
            $game = $result | ConvertFrom-Json
            if ($game.delivered -contains 0) {throw "Missing delivery on $file"}
            $replay = Get-Content -LiteralPath (Join-Path $match 'match.json') -Raw | ConvertFrom-Json
            $resolved = Get-Content -LiteralPath $map -Raw | ConvertFrom-Json
            if (($replay.map | ConvertTo-Json -Compress -Depth 10) -cne ($resolved | ConvertTo-Json -Compress -Depth 10)) {throw "Map mismatch on $file"}
            if ((Get-FileHash -LiteralPath $file.FullName).Hash -ne $inputHash) {throw "Input changed on $file"}
            Write-Output "$($file.Name)  $info  ticks=$($game.ticks)  hash=$($game.hash)"
            $count++
        }
    }
    if (!$count) {throw 'No converted layouts found'}
    Write-Output "Verified $count layouts. Evidence in $($work.FullName)"
} finally {
    Pop-Location
}
