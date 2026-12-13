# Run from the extracted bundle. Windows PowerShell 5.1 or PowerShell 7.
# Test processes get a fresh working directory and system-only executable search path.
[CmdletBinding()]
param([string]$BundlePath)
if (!$BundlePath) { $BundlePath = Split-Path -Parent $MyInvocation.MyCommand.Path }
$ErrorActionPreference = 'Stop'
$root = (Resolve-Path -LiteralPath $BundlePath).Path
foreach ($line in Get-Content -LiteralPath (Join-Path $root 'SHA256SUMS')) {
    if ($line -notmatch '^([a-f0-9]{64})  (.+)$') { throw 'Malformed checksum record' }
    $digest,$name = $Matches[1],$Matches[2]
    if ((Get-FileHash -LiteralPath (Join-Path $root $name) -Algorithm SHA256).Hash -ne $digest) {
        throw "Checksum mismatch for $name"
    }
}
$work = Join-Path ([IO.Path]::GetTempPath()) ("CCO check " + [guid]::NewGuid())
New-Item -ItemType Directory -Path $work | Out-Null
Write-Output "Evidence directory $work"

function Start-CcoCheck([string]$Label,[string]$Arguments,[string]$Mode,[string]$Exe = 'cco_game.exe') {
    $psi = New-Object Diagnostics.ProcessStartInfo
    $psi.FileName = Join-Path $root $Exe
    $psi.Arguments = $Arguments
    $psi.WorkingDirectory = $work
    $psi.UseShellExecute = $false
    $psi.RedirectStandardOutput = $true
    $psi.RedirectStandardError = $true
    $psi.CreateNoWindow = $true
    $psi.WindowStyle = 'Hidden'
    $psi.EnvironmentVariables.Clear()
    foreach ($key in 'SYSTEMROOT','WINDIR','TEMP','TMP','APPDATA','LOCALAPPDATA','USERPROFILE','PROGRAMDATA','SystemDrive','COMSPEC','PROCESSOR_ARCHITECTURE','NUMBER_OF_PROCESSORS') {
        $psi.EnvironmentVariables[$key] = [Environment]::GetEnvironmentVariable($key)
    }
    $psi.EnvironmentVariables['PATH'] = "$env:SystemRoot\System32;$env:SystemRoot"
    $psi.EnvironmentVariables['CCO_SMOKE'] = $Mode
    $proc = [Diagnostics.Process]::Start($psi)
    [PSCustomObject]@{Label=$Label;Proc=$proc;Output=$proc.StandardOutput.ReadToEndAsync();Errors=$proc.StandardError.ReadToEndAsync()}
}

function Complete-CcoCheck($Run) {
    $log = Join-Path $work "$($Run.Label).log"
    $proc = $Run.Proc
    try {
        if (!$proc.WaitForExit(90000)) {
            $proc.Kill()
            throw "Timeout in $($Run.Label)"
        }
        $text = $Run.Output.Result + $Run.Errors.Result
        Set-Content -LiteralPath $log -Value $text -Encoding utf8
        if ($proc.ExitCode -ne 0 -or $text -match 'ERROR bevy_asset|panicked at') {throw "Failure in $log"}
        return $text
    } finally { $proc.Dispose() }
}

$live = Complete-CcoCheck (Start-CcoCheck 'live' '' 'release')
if (!$live.Contains('RESUMED tick=70')) {throw 'Quick save did not resume'}
if ($live -notmatch 'VERIFIED blue tick=(\d+) hash=([a-f0-9]{16})') {throw 'No live victory'}
$tick,$hash = $Matches[1],$Matches[2]
$replay = Complete-CcoCheck (Start-CcoCheck 'replay' 'target/skirmish.json' 'release')
if (!$replay.Contains('REVIEW tick=99 speed=2')) {throw 'Replay transport failed'}
if (!$replay.Contains("VERIFIED blue tick=$tick hash=$hash")) {throw 'Playback mismatch'}
$trace = Complete-CcoCheck (Start-CcoCheck 'headless' 'target/skirmish.json' 'release' 'cco_headless.exe')
if ($trace -notmatch "(?m)^$tick $hash ") {throw 'Headless mismatch'}
Write-Output "Verified live victory, replay and headless result at tick $tick with hash $hash"

# Obtain an ephemeral local port. Only the two packaged processes participate.
$listener = [Net.Sockets.TcpListener]::new([Net.IPAddress]::Loopback,0)
$listener.Start()
$address = $listener.LocalEndpoint.ToString()
$listener.Stop()
$server = Start-CcoCheck 'host' "--host $address" 'network'
try {
    Start-Sleep -Seconds 2
    $client = Start-CcoCheck 'guest' "--join $address" 'network'
    $null = Complete-CcoCheck $client
} finally {
    $null = Complete-CcoCheck $server
}
$reference = (Get-FileHash -LiteralPath (Join-Path $root 'fixtures/v4-network.json')).Hash
foreach ($role in 'Host','Guest') {
    $dirs = @(Get-ChildItem -LiteralPath (Join-Path $work 'target') -Directory -Filter "net-$role-*")
    if ($dirs.Count -ne 1) {throw "Missing $role archive"}
    $report = Get-Content -LiteralPath (Join-Path $dirs[0].FullName 'sync.json') -Raw | ConvertFrom-Json
    if (!$report.complete -or $report.comparisons.Count -ne 196 -or $null -ne $report.first_divergence) {throw "Incomplete $role sync"}
    if ((Get-FileHash -LiteralPath (Join-Path $dirs[0].FullName 'match.json')).Hash -ne $reference) {throw "Different $role recording"}
}
foreach ($image in 'live','replay','Host','Guest') {
    if ((Get-Item -LiteralPath (Join-Path $work "target/$image.png")).Length -lt 1024) {throw "Missing $image capture"}
}
Write-Output 'Verified both graphical peers, 196 boundaries, reference recordings and four captures.'

# Recreate a mixed-roster fixture using the packaged AI, then play it graphically.
$null = Complete-CcoCheck (Start-CcoCheck 'duel' '--factions relay series9 --duel neon argon 9 normal target/duel' 'release' 'cco_headless.exe')
$reference = (Get-FileHash -LiteralPath (Join-Path $root 'fixtures/v4-relay.json')).Hash
if ((Get-FileHash -LiteralPath (Join-Path $work 'target/duel/match.json')).Hash -ne $reference) {throw 'Faction duel mismatch'}
$mixed = Complete-CcoCheck (Start-CcoCheck 'mixed' 'target/duel/match.json' '1')
if ($mixed -notmatch '(?m)^270 7919d86f790be614 ') {throw 'Mixed replay mismatch'}
Write-Output 'Verified Relay versus Series 9 and graphical playback at tick 270.'

# Generate a standalone map and reproduce the skirmish from the exported document.
$null = Complete-CcoCheck (Start-CcoCheck 'generate' '--generate 42 target/arena.json' 'release' 'cco_headless.exe')
$null = Complete-CcoCheck (Start-CcoCheck 'arena' '--factions survivors mutants --duel neon argon 42 normal target/arena target/arena.json' 'release' 'cco_headless.exe')
$reference = (Get-FileHash -LiteralPath (Join-Path $root 'fixtures/v4-arena42.json')).Hash
if ((Get-FileHash -LiteralPath (Join-Path $work 'target/arena/match.json')).Hash -ne $reference) {throw 'Generated duel mismatch'}
Write-Output 'Verified generated map export and the Survivors versus Mutants recording for seed 42.'

# Exercise the editor and terrain connectivity with no converter or source archive.
$layout = '{"version":2,"width":3,"height":2,"rows":[["road","shallow_water","road"],["open","cliff_east","open"]],"landmarks":[{"kind":"oil","at":[640,384]}]}'
Set-Content -LiteralPath (Join-Path $work 'target/terrain.json') -Value $layout -Encoding ascii
$stats = Complete-CcoCheck (Start-CcoCheck 'terrain' '--map target/terrain.json' '1' 'cco_headless.exe')
if ($stats -notmatch '3 x 2  starts=0  oil=1  ground_regions=1  traversable_cells=5') {throw 'Unexpected terrain connectivity'}
$null = Complete-CcoCheck (Start-CcoCheck 'editor' '--editor target/terrain.json' '1')
if ((Get-Item -LiteralPath (Join-Path $work 'target/editor.png')).Length -lt 1024) {throw 'Missing editor capture'}
Write-Output 'Verified standalone version 2 terrain, editor save and reload.'


# Exercise manual placement, advanced production and formation orders in the bundle.
Copy-Item -LiteralPath (Join-Path $root 'fixtures/series9.json') -Destination (Join-Path $work 'target/series9.json')
$roster = Complete-CcoCheck (Start-CcoCheck 'roster' 'target/series9.json' 'roster')
if ($roster -notmatch '(?m)^185 d6407ed345079ef7 ') {throw 'Advanced roster replay mismatch'}
if ((Get-Item -LiteralPath (Join-Path $work 'target/roster.png')).Length -lt 1024) {throw 'Missing roster capture'}
Write-Output 'Verified Series 9 expansion at tick 185 and captured the four advanced roles.'

Copy-Item -LiteralPath (Join-Path $root 'fixtures/industry.json') -Destination (Join-Path $work 'target/industry.json')
$industry = Complete-CcoCheck (Start-CcoCheck 'industry' 'target/industry.json' 'industry')
if ($industry -notmatch '(?m)^220 6e7b5ba03418c5ef ') {throw 'Industry replay mismatch'}
if ((Get-Item -LiteralPath (Join-Path $work 'target/industry.png')).Length -lt 1024) {throw 'Missing industry capture'}
Write-Output 'Verified both factories and all three additional mobile roles.'

Copy-Item -LiteralPath (Join-Path $root 'fixtures/research.json') -Destination (Join-Path $work 'target/research.json')
$research = Complete-CcoCheck (Start-CcoCheck 'research' 'target/research.json' 'release' 'cco_headless.exe')
if ($research -notmatch '(?m)^210 50551f0a7a748a6d ') {throw 'Research replay mismatch'}
Copy-Item -LiteralPath (Join-Path $root 'fixtures/defenses.json') -Destination (Join-Path $work 'target/defenses.json')
$defenses = Complete-CcoCheck (Start-CcoCheck 'defenses' 'target/defenses.json' 'defenses')
if ($defenses -notmatch '(?m)^215 d72f62c6bebfe65f ') {throw 'Defense replay mismatch'}
if ((Get-Item -LiteralPath (Join-Path $work 'target/defenses.png')).Length -lt 1024) {throw 'Missing defense capture'}
Write-Output 'Verified lab upgrades, four wall segments and two towers.'

# Verify queued movement in the simulator and a complete flight in the graphical client.
Copy-Item -LiteralPath (Join-Path $root 'fixtures/waypoints.json') -Destination (Join-Path $work 'target/waypoints.json')
$route = Complete-CcoCheck (Start-CcoCheck 'waypoints' 'target/waypoints.json' 'release' 'cco_headless.exe')
if ($route -notmatch '(?m)^13 8097aed3b5eeebf6 ') {throw 'Waypoint replay mismatch'}
Copy-Item -LiteralPath (Join-Path $root 'fixtures/airlift.json') -Destination (Join-Path $work 'target/airlift.json')
$airlift = Complete-CcoCheck (Start-CcoCheck 'airlift' 'target/airlift.json' 'airlift')
if ($airlift -notmatch '(?m)^58 .*Boarded\(0, 1, 3\)' -or
    $airlift -notmatch '(?m)^75 .*Unloaded\(0, 1, 3, Tile\(13, 16\)\)' -or
    $airlift -notmatch '(?m)^100 99564423bdf4819f ') {throw 'Airlift replay mismatch'}
if ((Get-Item -LiteralPath (Join-Path $work 'target/airlift.png')).Length -lt 1024) {throw 'Missing airlift capture'}
Write-Output 'Verified queued waypoints, boarding, flight and unloading.'

# Prepare a v2 landscape, then play the resolved v3 map independently.
Copy-Item -LiteralPath (Join-Path $root 'local-maps/ford.json') -Destination (Join-Path $work 'target/ford.json')
$sites = Complete-CcoCheck (Start-CcoCheck 'prepare' '--prepare target/ford.json target/resolved.json' 'release' 'cco_headless.exe')
if ($sites -notmatch 'Prepared 36 x 20 .*ground_distance=23  added_wells=0') {throw 'Unexpected deployment on the ford'}
$null = Complete-CcoCheck (Start-CcoCheck 'ford-duel' '--duel neon argon 42 normal target/ford target/resolved.json' 'release' 'cco_headless.exe')
$reference = (Get-FileHash -LiteralPath (Join-Path $root 'fixtures/v4-ford.json')).Hash
if ((Get-FileHash -LiteralPath (Join-Path $work 'target/ford/match.json')).Hash -ne $reference) {throw 'Resolved terrain duel mismatch'}
$ford = Complete-CcoCheck (Start-CcoCheck 'ford-replay' 'target/ford/match.json' '1')
if ($ford -notmatch '(?m)^365 59072b9a75567785 ') {throw 'Graphical ford replay mismatch'}
Write-Output 'Verified rectangular layout resolution, economy, AI duel and graphical replay.'
