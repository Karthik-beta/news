<#
.SYNOPSIS
  Stages the latest news.exe built by CI on main for the Bureau service, without compiling anything on this laptop.
  Then press Update in Board (Settings, Service) to swap it in and restart.

.DESCRIPTION
  1. Finds the latest successful "Release exe" run for main (.github/workflows/release-exe.yml).
  2. Downloads its news-exe artifact into a new, randomly named folder under D:\caches\news-release\.
  3. Refuses the file unless its SHA-256 matches the one CI recorded AND `gh attestation verify` proves it was built by
     that workflow from refs/heads/main of Karthik-beta/news, at that run's own commit, on a GitHub-hosted runner.
  4. Stages it through the INSTALLED news.exe (`service stage`, one UAC prompt). The elevated process copies it into
     the admin-only install folder and hashes that copy; the script refuses unless that hash is the verified one.
     The downloaded file itself is never run elevated, so swapping it after the check gains nothing.

  Limit: a process running as you could still edit this script or put a fake `gh` on PATH. The boundary is the UAC
  prompt plus the admin-only install folder, so only run this from your own terminal.

  First install on a new machine: build or download once and run `news service install` yourself; this script only
  updates an existing install.

.EXAMPLE
  pwsh -ExecutionPolicy Bypass -File scripts\update-bureau.ps1
#>
[CmdletBinding()]
param(
    # Download and verify only; don't stage.
    [switch]$VerifyOnly
)
#Requires -Version 7
$ErrorActionPreference = 'Stop'
$repo = 'Karthik-beta/news'
$workflow = "$repo/.github/workflows/release-exe.yml"

$run = gh run list --repo $repo --workflow release-exe.yml --branch main --status success --limit 20 `
    --json databaseId,headSha,createdAt,event | ConvertFrom-Json |
    Where-Object { $_.event -in 'workflow_run', 'workflow_dispatch' } | Select-Object -First 1
if (-not $run) { throw "No successful 'Release exe' run for main yet. It runs after CI passes on a push to main." }
if ($run.headSha -notmatch '^[0-9a-f]{40}$') { throw "Refusing: unexpected commit id '$($run.headSha)'." }
Write-Host "Latest build: run $($run.databaseId), commit $($run.headSha.Substring(0, 7)), $($run.createdAt)"

$base = 'D:\caches\news-release'
New-Item -ItemType Directory -Force $base | Out-Null
$dir = Join-Path $base ("{0}-{1}" -f $run.headSha.Substring(0, 12), [guid]::NewGuid().ToString('N').Substring(0, 8))
New-Item -ItemType Directory $dir | Out-Null
gh run download $run.databaseId --repo $repo --name news-exe --dir $dir
if ($LASTEXITCODE -ne 0) { throw 'Download failed.' }
$exe = Join-Path $dir 'news.exe'

$want = (Get-Content (Join-Path $dir 'news.exe.sha256') -Raw).Trim().ToLower()
$got = (Get-FileHash $exe -Algorithm SHA256).Hash.ToLower()
if ($got -ne $want) { throw "Refusing: news.exe hash $got does not match the hash CI recorded ($want)." }

gh attestation verify $exe --repo $repo --signer-workflow $workflow --source-ref refs/heads/main `
    --source-digest $run.headSha --deny-self-hosted-runners
if ($LASTEXITCODE -ne 0) { throw 'Refusing: the build-provenance attestation did not verify.' }
Write-Host "Verified: built by $workflow from main at $($run.headSha.Substring(0, 7)), SHA-256 $($got.Substring(0, 12))..."
if ($VerifyOnly) { Write-Host "Verified copy (not staged): $exe"; return }

$installed = Join-Path $env:ProgramFiles 'News\news.exe'
if (-not (Test-Path $installed)) { throw 'The Bureau service is not installed yet: run `news service install` from a build you trust, once.' }
$out = & $installed service stage $exe
if ($LASTEXITCODE -ne 0) { throw "Staging failed (exit $LASTEXITCODE): $out" }
# The reply is the last line (an elevation notice comes first); its hash is the one the elevated copy wrote beside
# the staged file in the admin-only folder.
$staged = (($out | Select-Object -Last 1) | ConvertFrom-Json).data.sha256
if ($staged -ne $got) {
    throw "Refusing: the staged copy ($staged) is not the verified build ($got). Do NOT press Update in Board; run this script again."
}
Write-Host "Verified build staged. In Board, open Settings and press Update under Service; it swaps the build in and restarts the service. Then restart Board."
