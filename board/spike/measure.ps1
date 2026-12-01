# Launches the app N times with `--measure` and prints first-frame time and idle memory. CI only (board-spike.yml).
param([Parameter(Mandatory)][string]$Exe, [Parameter(Mandatory)][string]$Label, [int]$Runs = 6)
$ErrorActionPreference = 'Stop'

$rows = foreach ($i in 1..$Runs) {
    $out = Join-Path $env:RUNNER_TEMP "probe-$Label-$i.txt"
    Remove-Item $out -ErrorAction Ignore
    $p = Start-Process $Exe -ArgumentList '--measure', "`"$out`"" -PassThru
    $null = $p.WaitForExit(60000)
    if (-not (Test-Path $out)) {
        if (-not $p.HasExited) { $p.Kill() }
        Get-WinEvent -FilterHashtable @{ LogName = 'Application'; Level = 2 } -MaxEvents 3 -ErrorAction Ignore |
            ForEach-Object { $_.Message }
        Get-Content (Join-Path ([IO.Path]::GetTempPath()) 'boardspike-crash.txt') -ErrorAction Ignore
        throw "$Label run $i wrote no result (exit code $($p.ExitCode))"
    }
    $f = (Get-Content $out -Raw).Trim() -split ' '
    [pscustomobject]@{
        Run = $i; FirstFrameMs = [int]$f[0]; ActivatedMs = [int]$f[1]
        WorkingSetMB = [math]::Round([double]$f[2] / 1MB, 1); PrivateMB = [math]::Round([double]$f[3] / 1MB, 1)
    }
}
$rows | Format-Table | Out-String | Write-Host
Get-Content (Join-Path $env:RUNNER_TEMP "probe-$Label-1.txt.diag.txt") -ErrorAction Ignore |
    Tee-Object (Join-Path $env:RUNNER_TEMP "diag-$Label.txt") | Write-Host

$warm = $rows | Select-Object -Skip 1 | Sort-Object FirstFrameMs
$median = $warm[[int][math]::Floor($warm.Count / 2)]
$line = "| $Label | $($rows[0].FirstFrameMs) | $($median.FirstFrameMs) | $(($warm | Measure-Object FirstFrameMs -Minimum).Minimum) | $(($rows | Measure-Object WorkingSetMB -Average).Average.ToString('F1')) | $(($rows | Measure-Object PrivateMB -Average).Average.ToString('F1')) |"
Write-Host $line
Add-Content $env:GITHUB_STEP_SUMMARY $line
