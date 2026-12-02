# Board screenshots against the fake Bureau (ADR 0019 sections 7.4 and 11.2), run by CI's Board (Windows) job.
# For each scenario: start news-fake-bureau on its own news-hotline-test-* pipe with --exit-with-stdin, launch the
# Fixture build of NewsBoard.exe against it once per screen, theme and size with --screen and --screenshot, then close
# the fake's stdin. $Plan says which screens each scenario shoots: every screen in needs-you, the Desk in every
# scenario, and the empty or failed states of the screens that have one.
# Writes <out>/<screen>-<scenario>-<theme>-<size>.png and a perf.json. Fails when a warm screen switch takes more than
# twice the 100 ms budget, when a screen looks empty in needs-you (no page, no words, or a list that drew no rows), or
# when the smallest window shows fewer than three whole rows of a loaded list (all of them when it has fewer): the
# Desk's inbox and each list screen's table (design/board.md W8, W9, D8 and V7), when Desk strip labels overlap or are
# cut in any scenario, and, before any shot, when the display is smaller than $Display. The log says the window's size.
#
#   pwsh board/tools/screens.ps1 -Board <NewsBoard.exe> -Fake <news-fake-bureau.exe> -Out <folder>
param(
  [Parameter(Mandatory)][string]$Board,
  [Parameter(Mandatory)][string]$Fake,
  [Parameter(Mandatory)][string]$Out,
  [System.Collections.IDictionary]$Plan = [ordered]@{
    'needs-you'    = @('desk', 'runs', 'start', 'sources', 'usage', 'labelling', 'home', 'credentials', 'docker', 'settings')
    'quiet'        = @('desk', 'sources', 'usage', 'labelling', 'home')
    'failures'     = @('desk', 'runs')
    'service-down' = @('desk')
  },
  [string[]]$Themes = @('light', 'dark'),
  # design/board.md: a common laptop window and the 720 x 480 minimum.
  [string[]]$Sizes = @('1280x800', '720x480'),
  [double]$SwitchBudgetMs = 100,
  # Every screen must look whole in this scenario (the others show empty lists and refusals on purpose).
  [string]$FullScenario = 'needs-you',
  # The minimum window must keep this many inbox rows in view, in every scenario where the service answers.
  [string]$MinimumSize = '720x480',
  [int]$MinimumRows = 3,
  [string[]]$LoadedScenarios = @('needs-you', 'quiet', 'failures'),
  # List screens whose first list (the table, or Start a run's presets) must keep $MinimumRows rows in view. Usage
  # opens with its chart, not a list, and Labelling and Settings have none.
  [string[]]$RowScreens = @('runs', 'start', 'sources', 'home', 'credentials', 'docker'),
  # The display the shots need (CI's step before this sets it): a smaller one clamps the 1280 window, and the shots
  # would shrink without a word.
  [string]$Display = '1920x1080'
)
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Windows.Forms
$bounds = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds
$need = $Display -split 'x' | ForEach-Object { [int]$_ }
if ($bounds.Width -lt $need[0] -or $bounds.Height -lt $need[1]) {
  throw "The display is $($bounds.Width)x$($bounds.Height), not ${Display}; the resolution change did not take, so the shots would shrink"
}
New-Item -ItemType Directory -Force $Out | Out-Null
$switches = @()
$problems = @()

foreach ($scenario in $Plan.Keys) {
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

    foreach ($screen in $Plan[$scenario]) {
      foreach ($theme in $Themes) {
        foreach ($size in $Sizes) {
          $name = "$screen-$scenario-$theme-$size"
          $png = Join-Path $Out "$name.png"
          $log = Join-Path $Out "$name.log"
          $p = Start-Process $Board -ArgumentList '--pipe', $pipe, '--screen', $screen, '--theme', $theme, '--size', $size, '--screenshot', $png `
            -PassThru -RedirectStandardOutput $log -RedirectStandardError "$log.err"
          $null = $p.Handle # keeps the exit code readable after exit
          if (-not $p.WaitForExit(120000)) { $p.Kill(); throw "$name did not finish within 120 s" }
          Get-Content $log, "$log.err" -ErrorAction Ignore
          if ($p.ExitCode -ne 0) { throw "$name exited $($p.ExitCode)" }
          if (-not (Test-Path $png)) { throw "$name wrote no screenshot" }
          $match = Select-String -Path $log -Pattern 'switch-ms \S+ ([\d.]+)' | Select-Object -First 1
          if ($match) {
            $switches += [pscustomobject]@{ shot = $name; screen = $screen; switch_ms = [double]$match.Matches[0].Groups[1].Value }
          }
          $check = Select-String -Path $log -Pattern 'screen-check (.+)' | Select-Object -First 1
          $verdict = if ($check) { $check.Matches[0].Groups[1].Value } else { 'not reported' }
          # Strip labels that overlap or are cut are wrong in every scenario (D8).
          if (($scenario -eq $FullScenario -or $verdict -like 'strip label*') -and $verdict -ne 'ok') { $problems += "$name $verdict" }
          if ($screen -eq 'desk' -and $size -eq $MinimumSize -and $LoadedScenarios -contains $scenario) {
            $rows = Select-String -Path $log -Pattern 'desk-rows-in-view (\d+)' | Select-Object -First 1
            $inView = if ($rows) { [int]$rows.Matches[0].Groups[1].Value } else { 0 }
            if ($inView -lt $MinimumRows) { $problems += "$name shows $inView inbox rows, fewer than $MinimumRows" }
          }
          if ($RowScreens -contains $screen -and $size -eq $MinimumSize -and $LoadedScenarios -contains $scenario) {
            $rows = Select-String -Path $log -Pattern '^rows-in-view (\d+) (\d+)' | Select-Object -First 1
            if (-not $rows) { $problems += "$name did not report its rows in view" }
            else {
              $inView = [int]$rows.Matches[0].Groups[1].Value
              $need = [Math]::Min($MinimumRows, [int]$rows.Matches[0].Groups[2].Value)
              if ($inView -lt $need) { $problems += "$name shows $inView whole list rows, fewer than $need" }
            }
          }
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
$byScreen = $switches | Group-Object screen | ForEach-Object {
  [pscustomobject]@{ screen = $_.Name; worst_switch_ms = ($_.Group | Measure-Object -Property switch_ms -Maximum).Maximum }
}
[pscustomobject]@{ budget_ms = $SwitchBudgetMs; worst_switch_ms = $worst; screens = @($byScreen); shots = $switches } |
  ConvertTo-Json -Depth 4 | Set-Content (Join-Path $Out 'perf.json')
if ($env:GITHUB_STEP_SUMMARY) {
  $table = ($byScreen | ForEach-Object { "| $($_.screen) | $($_.worst_switch_ms) |" }) -join "`n"
  "Board screenshots (Fixture build, fake Bureau): $((Get-ChildItem $Out -Filter *.png).Count). Worst warm switch per screen (budget $SwitchBudgetMs ms, fails at twice that):`n`n| Screen | ms |`n|---|---|`n$table`n" >> $env:GITHUB_STEP_SUMMARY
}
if ($switches.Count -eq 0) { throw 'No screen-switch time was reported' }
if ($problems.Count -gt 0) { throw "Screens that look wrong: $($problems -join '; ')" }
if ($worst -gt 2 * $SwitchBudgetMs) { throw "A warm screen switch took $worst ms, over twice the $SwitchBudgetMs ms budget" }
