# Board screenshots against the fake Bureau (ADR 0019 sections 7.4 and 11.2), run by CI's Board (Windows) job.
# For each scenario: start news-fake-bureau on its own news-hotline-test-* pipe with --exit-with-stdin, launch the
# Fixture build of NewsBoard.exe against it once per screen, theme and size with --screen and --screenshot, then close
# the fake's stdin. $Plan says which screens each scenario shoots: every screen in needs-you, the Desk in every
# scenario, and the empty or failed states of the screens that have one.
# Writes <out>/<screen>-<scenario>-<theme>-<size>.png and a perf.json. Fails when a warm screen switch takes more than
# twice the 100 ms budget, when a screen looks empty in needs-you (no page, no words, or a list that drew no rows), or
# when the smallest window shows fewer than three whole rows of a loaded list (all of them when it has fewer): the
# Desk's inbox and each list screen's table (design/board.md W8, W9, D8 and V7), when Desk strip labels overlap or are
# cut in any scenario, and, before any shot, when the display is smaller than $Display in effective pixels (physical
# pixels over the display scale). The log says the window's size.
# Start a run is shot twice in needs-you: as the window first shows it (the list scrolled to Huddle), and with
# --open-form, which drills in where the layout is stacked, so the Huddle questions show at 720 too (fails when the form
# is not in view). Settings is shot with a live theme switch each way (--switch-theme, through the Theme bar), with
# Windows' own app theme set to the other one (light Board under dark Windows, dark under light), and fails when the
# paper colour after the switch is not the new theme's token, or when the caption buttons' colours are not the new
# theme's ink, ink-2, wash and rule on a transparent background. Those two also get <name>-window.png: the window
# copied off the screen, with the caption buttons and the backdrop that the in-app PNG cannot hold. Settings, Updates
# is shot in each canned update state (--updates available, current, failed), and the Desk with its update line, which
# must keep three inbox rows. The Frontpage gate's four screenshots (ADR 0010, section 6) are shot twice: scenario
# home-preview serves a stand-in page on the gate's loopback URL with X-News-Preview equal to the gate's draft hash (the
# screenshots show and Approve is on), and home-preview-stale serves the same page with another hash (no screenshots, a
# plain message, Approve off). Both run the fake Bureau's home-preview scenario; Board's own headless Edge takes the shots.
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
    'empty-plan'   = @('desk')
    'home-preview' = @('desk')
    'home-preview-stale' = @('desk')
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
  [string]$Display = '1920x1080',
  # Screens that also get an --open-form shot (in $FullScenario).
  [string[]]$FormScreens = @('start'),
  # The window size of the live theme switch shots (in $FullScenario).
  [string]$LiveThemeSize = '1280x800',
  # Settings, Updates states shot in $FullScenario (--updates), every theme and size.
  [string[]]$UpdateStates = @('available', 'current', 'failed')
)
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Windows.Forms
# A window is sized in effective pixels (epx), physical pixels over the display scale: a 1920x1080 display at 150% is
# 1280x720 epx and would clamp the 1280x800 window. Made DPI aware first, this process sees physical pixels and the real scale.
Add-Type -Namespace News -Name Dpi -MemberDefinition '[DllImport("user32.dll")] public static extern bool SetProcessDPIAware(); [DllImport("user32.dll")] public static extern uint GetDpiForSystem();'
$null = [News.Dpi]::SetProcessDPIAware()
$scale = [News.Dpi]::GetDpiForSystem() / 96
$bounds = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds
$effective = @([int][Math]::Floor($bounds.Width / $scale), [int][Math]::Floor($bounds.Height / $scale))
$need = $Display -split 'x' | ForEach-Object { [int]$_ }
$percent = [Math]::Round($scale * 100)
Write-Host "Display $($bounds.Width)x$($bounds.Height) at $percent%: $($effective[0])x$($effective[1]) effective pixels"
if ($effective[0] -lt $need[0] -or $effective[1] -lt $need[1]) {
  throw "The display is $($bounds.Width)x$($bounds.Height) at $percent%, which is $($effective[0])x$($effective[1]) effective pixels, under ${Display}: the resolution change did not take or the display is scaled, so the shots would shrink. Set the scale to 100%, or pass -Display with the effective size you accept."
}
# A colour token of a theme as the app reports it (#AARRGGBB), from the design tokens.
$colours = (Get-Content (Join-Path $PSScriptRoot '../../design/tokens/tokens.json') -Raw | ConvertFrom-Json).color
function Get-Token([string]$Token, [string]$Theme) {
  $t = $colours.$Token
  '#FF' + $(if ($Theme -eq 'dark') { $t.'$extensions'.'news.dark' } else { $t.'$value' }).TrimStart('#').ToUpper()
}

# Windows' own app theme for the next launches, announced as the Settings app does (WM_SETTINGCHANGE "ImmersiveColorSet").
Add-Type -Namespace News -Name Theme -MemberDefinition '[DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern IntPtr SendMessageTimeout(IntPtr hWnd, uint msg, UIntPtr wParam, string lParam, uint flags, uint timeout, out UIntPtr result);'
$personalize = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Themes\Personalize'
function Set-WindowsTheme([int]$Light) {
  if (-not (Test-Path $personalize)) { New-Item $personalize -Force | Out-Null }
  Set-ItemProperty $personalize -Name AppsUseLightTheme -Value $Light -Type DWord
  Set-ItemProperty $personalize -Name SystemUsesLightTheme -Value $Light -Type DWord
  $result = [UIntPtr]::Zero
  $null = [News.Theme]::SendMessageTimeout([IntPtr]0xffff, 0x1A, [UIntPtr]::Zero, 'ImmersiveColorSet', 2, 5000, [ref]$result)
}
$windowsLight = Get-ItemProperty $personalize -Name AppsUseLightTheme -ErrorAction Ignore
$windowsLight = if ($windowsLight) { [int]$windowsLight.AppsUseLightTheme } else { 1 }

# A rectangle of the screen (physical pixels: this process is DPI aware) to a PNG.
Add-Type -AssemblyName System.Drawing
function Save-Screen([int[]]$Rect, [string]$Png) {
  $bitmap = [System.Drawing.Bitmap]::new($Rect[2], $Rect[3])
  $graphics = [System.Drawing.Graphics]::FromImage($bitmap)
  try {
    $graphics.CopyFromScreen($Rect[0], $Rect[1], 0, 0, $bitmap.Size)
    $bitmap.Save($Png, [System.Drawing.Imaging.ImageFormat]::Png)
  }
  finally { $graphics.Dispose(); $bitmap.Dispose() }
}
New-Item -ItemType Directory -Force $Out | Out-Null
$switches = @()
$problems = @()

# One launch of the Fixture Board on this scenario's pipe: waits for it, shows its log, returns the log's path.
# -Window: also copies the window off the screen to <name>-window.png once Board prints its rectangle.
function Invoke-Shot([string]$Name, [string[]]$ShotArgs, [switch]$Window) {
  $png = Join-Path $Out "$Name.png"
  $log = Join-Path $Out "$Name.log"
  $p = Start-Process $Board -ArgumentList (@('--pipe', $pipe) + $ShotArgs + @('--screenshot', $png) + @(if ($Window) { '--window-shot' })) `
    -PassThru -RedirectStandardOutput $log -RedirectStandardError "$log.err"
  $null = $p.Handle # keeps the exit code readable after exit
  if ($Window) {
    $deadline = (Get-Date).AddSeconds(120)
    while (-not $p.HasExited -and (Get-Date) -lt $deadline) {
      $m = Select-String -Path $log -Pattern '^window-rect (-?\d+) (-?\d+) (\d+) (\d+)' -ErrorAction Ignore | Select-Object -First 1
      if ($m) { Save-Screen @(1..4 | ForEach-Object { [int]$m.Matches[0].Groups[$_].Value }) (Join-Path $Out "$Name-window.png"); break }
      Start-Sleep -Milliseconds 100
    }
  }
  if (-not $p.WaitForExit(120000)) { $p.Kill(); throw "$Name did not finish within 120 s" }
  Get-Content $log, "$log.err" -ErrorAction Ignore | Out-Host
  if ($p.ExitCode -ne 0) { throw "$Name exited $($p.ExitCode)" }
  if (-not (Test-Path $png)) { throw "$Name wrote no screenshot" }
  if ($Window -and -not (Test-Path (Join-Path $Out "$Name-window.png"))) { throw "$Name gave no window rectangle to copy" }
  return $log
}

# The home-preview scenarios' stand-in for the preview server: a page on the gate's own loopback URL that answers
# X-News-Preview with the header it is given, one request at a time. A browser may open a connection and send nothing, so
# a read gives up after 0.3 s. It runs as its own process (a job cannot be stopped while it waits for a connection).
$previewGate = ((Get-Content (Join-Path $PSScriptRoot '../../contracts/hotline/fixtures/status.json') -Raw | ConvertFrom-Json).cases |
    Where-Object { $_.name -eq 'a_frontpage_gate_with_the_four_views' }).reply.envelope.data.waiting[0].gate.preview
$servePreview = {
  param([int]$Port, [string]$Header)
  $listener = [Net.Sockets.TcpListener]::new([Net.IPAddress]::Loopback, $Port)
  $listener.Start()
  $page = '<!doctype html><meta charset="utf-8"><title>Home page preview</title><style>body{margin:0;padding:24px;font:20px sans-serif;background:#fbfaf5;color:#1a1a1a}@media (prefers-color-scheme:dark){body{background:#16161a;color:#eeeae0}}h1{font-size:40px;margin:0 0 12px}</style><h1>The home page with this draft</h1><p>A stand-in for the preview server, with the colour scheme and the width the browser was given.</p><p id="size"></p><script>size.textContent=innerWidth+" by "+innerHeight+(matchMedia("(prefers-color-scheme:dark)").matches?", dark":", light")</script>'
  $body = [Text.Encoding]::UTF8.GetBytes($page)
  $head = [Text.Encoding]::ASCII.GetBytes("HTTP/1.1 200 OK`r`nContent-Type: text/html; charset=utf-8`r`nCache-Control: no-store`r`nX-News-Preview: $Header`r`nContent-Length: $($body.Length)`r`nConnection: close`r`n`r`n")
  while ($true) {
    $client = $listener.AcceptTcpClient()
    try {
      $stream = $client.GetStream()
      $stream.ReadTimeout = 300
      $buffer = [byte[]]::new(4096)
      $seen = ''
      while (-not $seen.Contains("`r`n`r`n")) {
        $n = $stream.Read($buffer, 0, $buffer.Length)
        if ($n -eq 0) { break }
        $seen += [Text.Encoding]::ASCII.GetString($buffer, 0, $n)
      }
      if ($seen.Contains("`r`n`r`n")) { $stream.Write($head, 0, $head.Length); $stream.Write($body, 0, $body.Length) }
    }
    catch { }
    finally { $client.Close() }
  }
}

foreach ($scenario in $Plan.Keys) {
  $pipe = 'news-hotline-test-' + [guid]::NewGuid().ToString('N')
  $fakeScenario = $scenario -replace '-stale$', ''
  $previewJob = $null
  if ($fakeScenario -eq 'home-preview') {
    $header = if ($scenario -like '*-stale') { 'a' * 64 } else { $previewGate.sha256 }
    $port = ([Uri]$previewGate.url).Port
    $serverScript = Join-Path $Out 'preview-server.ps1'
    Set-Content $serverScript $servePreview.ToString()
    $previewJob = Start-Process (Get-Process -Id $PID).Path -ArgumentList @('-NoProfile', '-File', $serverScript, '-Port', $port, '-Header', $header) -PassThru -WindowStyle Hidden
    $deadline = (Get-Date).AddSeconds(20)
    while ((Get-Date) -lt $deadline) {
      try { [Net.Sockets.TcpClient]::new('127.0.0.1', $port).Close(); break } catch { Start-Sleep -Milliseconds 200 }
    }
  }
  $start = [Diagnostics.ProcessStartInfo]::new($Fake)
  foreach ($arg in '--pipe', $pipe, '--scenario', $fakeScenario, '--exit-with-stdin') { $start.ArgumentList.Add($arg) }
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
         foreach ($form in $(if ($scenario -eq $FullScenario -and $FormScreens -contains $screen) { $false, $true } else { $false })) {
          $name = "$screen$(if ($form) { '-form' })-$scenario-$theme-$size"
          $log = Invoke-Shot $name (@('--screen', $screen, '--theme', $theme, '--size', $size) + @(if ($form) { '--open-form' }))
          if ($form -and -not (Select-String -Path $log -Pattern '^form-in-view yes' -Quiet)) { $problems += "$name does not show the form's questions" }
          if ($fakeScenario -eq 'home-preview') {
            $want = if ($scenario -like '*-stale') { 'preview refused approve off' } else { 'preview ready approve on' }
            if (-not (Select-String -Path $log -Pattern "^$want" -Quiet)) { $problems += "$name did not end as '$want'" }
            # design/board.md: Approve is in view without scrolling at the common laptop size, whatever the preview shows.
            if ($size -ne $MinimumSize -and -not (Select-String -Path $log -Pattern '^approve-in-view yes' -Quiet)) { $problems += "$name does not keep Approve in view" }
          }
          $match = Select-String -Path $log -Pattern 'switch-ms \S+ ([\d.]+)' | Select-Object -First 1
          if ($match) {
            $switches += [pscustomobject]@{ shot = $name; screen = $screen; switch_ms = [double]$match.Matches[0].Groups[1].Value }
          }
          $check = Select-String -Path $log -Pattern 'screen-check (.+)' | Select-Object -First 1
          $verdict = if ($check) { $check.Matches[0].Groups[1].Value } else { 'not reported' }
          # Strip labels that overlap or are cut are wrong in every scenario (D8).
          if (($scenario -eq $FullScenario -or $verdict -like 'strip label*') -and $verdict -ne 'ok') { $problems += "$name $verdict" }
          if (-not $form -and $screen -eq 'desk' -and $size -eq $MinimumSize -and $LoadedScenarios -contains $scenario) {
            $rows = Select-String -Path $log -Pattern 'desk-rows-in-view (\d+)' | Select-Object -First 1
            $inView = if ($rows) { [int]$rows.Matches[0].Groups[1].Value } else { 0 }
            if ($inView -lt $MinimumRows) { $problems += "$name shows $inView inbox rows, fewer than $MinimumRows" }
          }
          if (-not $form -and $RowScreens -contains $screen -and $size -eq $MinimumSize -and $LoadedScenarios -contains $scenario) {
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

    # The live theme switch, each way, on Settings, with Windows in the other theme: the window's paper after it must
    # be the new theme's token, and so must the caption buttons' colours (design/board.md, title bar).
    if ($scenario -eq $FullScenario) {
      foreach ($to in 'dark', 'light') {
        $from = if ($to -eq 'dark') { 'light' } else { 'dark' }
        $name = "settings-live-$from-to-$to-under-$from-windows-$scenario-$LiveThemeSize"
        Set-WindowsTheme ([int]($from -eq 'light'))
        try { $log = Invoke-Shot $name @('--screen', 'settings', '--theme', $from, '--size', $LiveThemeSize, '--switch-theme', $to) -Window }
        finally { Set-WindowsTheme $windowsLight }
        $m = Select-String -Path $log -Pattern '^theme-switch (\S+) paper (\S+) (\S+)' | Select-Object -First 1
        if (-not $m) { $problems += "$name did not report the paper colour"; continue }
        $before, $after = $m.Matches[0].Groups[2].Value, $m.Matches[0].Groups[3].Value
        if ($before -ne (Get-Token paper $from)) { $problems += "$name started on paper $before, not the $from theme's $(Get-Token paper $from)" }
        if ($after -ne (Get-Token paper $to)) { $problems += "$name has paper $after after the switch to $to, not $(Get-Token paper $to)" }
        $c = Select-String -Path $log -Pattern '^caption (.+)' | Select-Object -First 1
        if (-not $c) { $problems += "$name did not report the caption buttons' colours"; continue }
        $said = @{}
        $words = $c.Matches[0].Groups[1].Value -split ' '
        for ($i = 0; $i + 1 -lt $words.Count; $i += 2) { $said[$words[$i]] = $words[$i + 1] }
        $want = [ordered]@{ 'fg' = 'ink'; 'hover-fg' = 'ink'; 'hover-bg' = 'wash'; 'pressed-fg' = 'ink'; 'pressed-bg' = 'rule'; 'inactive-fg' = 'ink-2' }
        foreach ($part in $want.Keys) {
          $expected = Get-Token $want[$part] $to
          if ($said[$part] -ne $expected) { $problems += "$name caption $part is $($said[$part]), not the $to theme's $($want[$part]) $expected" }
        }
        foreach ($part in 'bg', 'inactive-bg') {
          if ($said[$part] -notlike '#00*') { $problems += "$name caption $part is $($said[$part]), not transparent" }
        }
      }

      # Settings, Updates in each canned state (--updates: the Fixture build's update host, which never reaches
      # GitHub), and the Desk's update line, with which the smallest window must still keep $MinimumRows inbox rows.
      foreach ($state in $UpdateStates) {
        foreach ($theme in $Themes) {
          foreach ($size in $Sizes) {
            $name = "settings-updates-$state-$scenario-$theme-$size"
            $log = Invoke-Shot $name @('--screen', 'settings', '--theme', $theme, '--size', $size, '--updates', $state)
            if (-not (Select-String -Path $log -Pattern '^screen-check ok' -Quiet)) { $problems += "$name does not look whole" }
          }
        }
      }
      foreach ($size in $Sizes) {
        $name = "desk-updates-available-$scenario-light-$size"
        $log = Invoke-Shot $name @('--screen', 'desk', '--theme', 'light', '--size', $size, '--updates', 'available')
        $rows = Select-String -Path $log -Pattern 'desk-rows-in-view (\d+)' | Select-Object -First 1
        $inView = if ($rows) { [int]$rows.Matches[0].Groups[1].Value } else { 0 }
        if ($inView -lt $MinimumRows) { $problems += "$name shows $inView inbox rows, fewer than $MinimumRows" }
      }
    }
  }
  finally {
    $fakeProcess.StandardInput.Close()
    if (-not $fakeProcess.WaitForExit(10000)) { $fakeProcess.Kill() }
    if ($previewJob) { Stop-Process -Id $previewJob.Id -Force -ErrorAction Ignore }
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
