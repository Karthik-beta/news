# Board screenshots against the fake Bureau (ADR 0019 sections 7.4 and 11.2), run by CI's Board (Windows) job.
# For each scenario: start news-fake-bureau on its own news-hotline-test-* pipe with --exit-with-stdin, launch the
# Fixture build of NewsBoard.exe against it once per theme and size with --screenshot, then close the fake's stdin.
# Writes <out>/desk-<scenario>-<theme>-<size>.png and a perf.json. Fails when a warm screen switch takes more than
# twice the 100 ms budget, or when the smallest window shows fewer than three whole inbox rows in a scenario where the
# Desk has loaded (design/board.md W9 and D8).
#
#   pwsh board/tools/screens.ps1 -Board <NewsBoard.exe> -Fake <news-fake-bureau.exe> -Out <folder>
param(
  [Parameter(Mandatory)][string]$Board,
  [Parameter(Mandatory)][string]$Fake,
  [Parameter(Mandatory)][string]$Out,
  [string[]]$Scenarios = @('needs-you', 'quiet', 'failures', 'service-down'),
  [string[]]$Themes = @('light', 'dark'),
  # design/board.md: a common laptop window and the 720 x 480 minimum.
  [string[]]$Sizes = @('1280x800', '720x480'),
  [double]$SwitchBudgetMs = 100,
  # The minimum window must keep this many inbox rows in view, in every scenario where the service answers.
  [string]$MinimumSize = '720x480',
  [int]$MinimumRows = 3,
  [string[]]$LoadedScenarios = @('needs-you', 'quiet', 'failures')
)
$ErrorActionPreference = 'Stop'
New-Item -ItemType Directory -Force $Out | Out-Null
$switches = @()
$short = @()

foreach ($scenario in $Scenarios) {
  $pipe = 'news-hotline-test-' + [guid]::NewGuid().ToString('N')
  $start = [Diagnostics.ProcessStartInfo]::new($Fake)
  foreach ($arg in '--pipe', $pipe, '--scenario', $scenario, '--exit-with-stdin') { $start.ArgumentList.Add($arg) }
  $start.UseShellExecute = $false
  $start.RedirectStandardInput = $true
  $start.RedirectStandardOutput = $true
  $fakeProcess = [Diagnostics.Process]::Start($start)
  try {
    # The first line comes once the pipe exists: "listening \\.\pipe\<name> <scenario>".
    $line = $fakeProcess.StandardOutput.ReadLine()
    if (-not $line -or -not $line.StartsWith('listening ')) { throw "news-fake-bureau ($scenario) did not start: $line" }
    Write-Host $line

    foreach ($theme in $Themes) {
      foreach ($size in $Sizes) {
        $name = "desk-$scenario-$theme-$size"
        $png = Join-Path $Out "$name.png"
        $log = Join-Path $Out "$name.log"
        $p = Start-Process $Board -ArgumentList '--pipe', $pipe, '--theme', $theme, '--size', $size, '--screenshot', $png `
          -PassThru -RedirectStandardOutput $log -RedirectStandardError "$log.err"
        $null = $p.Handle # keeps the exit code readable after exit
        if (-not $p.WaitForExit(120000)) { $p.Kill(); throw "$name did not finish within 120 s" }
        Get-Content $log, "$log.err" -ErrorAction Ignore
        if ($p.ExitCode -ne 0) { throw "$name exited $($p.ExitCode)" }
        if (-not (Test-Path $png)) { throw "$name wrote no screenshot" }
        $match = Select-String -Path $log -Pattern 'desk-switch-ms ([\d.]+)' | Select-Object -First 1
        if ($match) {
          $switches += [pscustomobject]@{ shot = $name; switch_ms = [double]$match.Matches[0].Groups[1].Value }
        }
        $rows = Select-String -Path $log -Pattern 'desk-rows-in-view (\d+)' | Select-Object -First 1
        $inView = if ($rows) { [int]$rows.Matches[0].Groups[1].Value } else { 0 }
        if ($size -eq $MinimumSize -and $LoadedScenarios -contains $scenario -and $inView -lt $MinimumRows) {
          $short += "$name shows $inView inbox rows"
        }
      }
    }
  }
  finally {
    $fakeProcess.StandardInput.Close()
    if (-not $fakeProcess.WaitForExit(10000)) { $fakeProcess.Kill() }
  }
}

$worst = ($switches | Measure-Object -Property switch_ms -Maximum).Maximum
[pscustomobject]@{ budget_ms = $SwitchBudgetMs; worst_switch_ms = $worst; shots = $switches } |
  ConvertTo-Json -Depth 4 | Set-Content (Join-Path $Out 'perf.json')
if ($env:GITHUB_STEP_SUMMARY) {
  "Desk screenshots: $((Get-ChildItem $Out -Filter *.png).Count). Warm switch to the Desk: worst $worst ms (budget $SwitchBudgetMs ms, fails at twice that)." >> $env:GITHUB_STEP_SUMMARY
}
if ($switches.Count -eq 0) { throw 'No screen-switch time was reported' }
if ($short.Count -gt 0) { throw "Fewer than $MinimumRows inbox rows in view at $($MinimumSize): $($short -join '; ')" }
if ($worst -gt 2 * $SwitchBudgetMs) { throw "A warm switch to the Desk took $worst ms, over twice the $SwitchBudgetMs ms budget" }
