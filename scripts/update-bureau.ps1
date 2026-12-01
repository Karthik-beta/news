<#
.SYNOPSIS
  Updates the installed Bureau service and Board to the latest news.exe built by CI on main, without compiling
  anything on this laptop.

.DESCRIPTION
  1. Finds the latest successful "Release exe" run on main (.github/workflows/release-exe.yml).
  2. Downloads its news-exe artifact into a fresh folder under D:\caches\news-release\.
  3. Refuses the file unless its SHA-256 matches the one CI recorded AND `gh attestation verify` proves it was built
     by that workflow, from refs/heads/main of Karthik-beta/news, on a GitHub-hosted runner.
  4. Runs `news.exe service install` (one UAC prompt; the stored password is kept), then restarts the service so the
     new build runs.
  Close every Board window first: install can't replace a news.exe that a Board window is still running from.

.EXAMPLE
  powershell -ExecutionPolicy Bypass -File scripts\update-bureau.ps1
#>
[CmdletBinding()]
param(
    # Download and verify only; don't install.
    [switch]$VerifyOnly
)
$ErrorActionPreference = 'Stop'
$repo = 'Karthik-beta/news'
$workflow = "$repo/.github/workflows/release-exe.yml"
$root = Split-Path -Parent $PSScriptRoot

$run = gh run list --repo $repo --workflow release-exe.yml --branch main --status success --limit 1 `
    --json databaseId,headSha,createdAt | ConvertFrom-Json | Select-Object -First 1
if (-not $run) { throw "No successful 'Release exe' run on main yet. It runs after CI passes on a push to main." }
Write-Host "Latest build: run $($run.databaseId), commit $($run.headSha.Substring(0, 7)), $($run.createdAt)"

$dir = Join-Path 'D:\caches\news-release' $run.headSha
if (Test-Path $dir) { Remove-Item -Recurse -Force $dir }
New-Item -ItemType Directory -Force $dir | Out-Null
gh run download $run.databaseId --repo $repo --name news-exe --dir $dir
if ($LASTEXITCODE -ne 0) { throw 'Download failed.' }
$exe = Join-Path $dir 'news.exe'

$want = (Get-Content (Join-Path $dir 'news.exe.sha256') -Raw).Trim()
$got = (Get-FileHash $exe -Algorithm SHA256).Hash.ToLower()
if ($got -ne $want) { throw "Refusing: news.exe hash $got does not match the hash CI recorded ($want)." }

gh attestation verify $exe --repo $repo --signer-workflow $workflow --source-ref refs/heads/main --deny-self-hosted-runners
if ($LASTEXITCODE -ne 0) { throw 'Refusing: the build-provenance attestation did not verify.' }
Write-Host "Verified: built by $workflow from main, SHA-256 $($got.Substring(0, 12))..."
if ($VerifyOnly) { Write-Host "Verified copy: $exe"; return }

$board = Get-CimInstance Win32_Process -Filter "Name='news.exe'" | Where-Object { $_.CommandLine -match '\bboard\b' }
if ($board) { throw "Close Board first (pid $(($board.ProcessId) -join ', ')): install can't replace news.exe while it runs." }

& $exe service install --root $root
if ($LASTEXITCODE -ne 0) { throw "Install failed (exit $LASTEXITCODE); the window it opened says why." }

$installed = Join-Path $env:ProgramFiles 'News\news.exe'
& $installed service stop | Out-Null
for ($i = 0; $i -lt 30; $i++) {
    $s = & $installed service status | ConvertFrom-Json
    if (-not $s.data.running) { break }
    Start-Sleep -Seconds 2
}
& $installed service start | Out-Null
Start-Sleep -Seconds 8
& $installed service status
Write-Host 'Open Board again from the Start menu (or `news board`).'
