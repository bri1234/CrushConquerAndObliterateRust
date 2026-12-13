# Measure each scenario in a fresh process. Warm the renderer before sampling.
[CmdletBinding()]
param(
    [string]$Bin = (Join-Path $PSScriptRoot '../target/release'),
    [string[]]$Cases = @('base','group','battle','static'),
    [switch]$SkipCpu
)
$ErrorActionPreference = 'Stop'
$Bin = (Resolve-Path -LiteralPath $Bin).Path
if (!$SkipCpu) {
    & (Join-Path $Bin 'cco_headless.exe') --benchmark
    if ($LASTEXITCODE) {throw 'Simulation benchmark failed'}
}
foreach ($case in $Cases) {
    $start = [Diagnostics.ProcessStartInfo]::new((Join-Path $Bin 'cco_game.exe'))
    if (!(Test-Path -LiteralPath (Join-Path $Bin 'assets'))) {
        $start.Environment['BEVY_ASSET_ROOT'] = (Resolve-Path (Join-Path $PSScriptRoot '../crates/cco_game')).Path
    }
    $start.UseShellExecute = $false
    $start.RedirectStandardOutput = $true
    $start.RedirectStandardError = $true
    $start.CreateNoWindow = $true
    $start.WindowStyle = 'Hidden'
    $start.ArgumentList.Add('--benchmark')
    $start.ArgumentList.Add($case)
    $proc = [Diagnostics.Process]::Start($start)
    $out = $proc.StandardOutput.ReadToEndAsync()
    $err = $proc.StandardError.ReadToEndAsync()
    $peak = 0
    while (!$proc.WaitForExit(20)) {
        $proc.Refresh()
        if (!$proc.HasExited) { $peak = [Math]::Max([long]$peak,[long]$proc.WorkingSet64) }
    }
    $output = $out.Result + $err.Result
    if ($proc.ExitCode -or $output -notmatch 'BENCH frame_ms') {throw $output}
    $output -split "\r?\n" | Where-Object { $_ -match 'AdapterInfo|BENCH ' }
    "BENCH peak_sampled_rss_mib=$([Math]::Round($peak/1MB,1))"
    $proc.Dispose()
}
