<#
.SYNOPSIS
  Stages the latest news.exe built by CI on main for the Bureau service, without compiling anything on this laptop.
  Then press Update the service in Board (Settings, Updates) to swap it in and restart. Board can also do all of this
  itself from bureau-channel (Settings, Updates); this script stays for a first install of Board and for when Board cannot.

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

  -Board installs or updates the WinUI Board instead (ADR 0019 section 10.1, K11), unelevated:
  1. Reads the service's signer pins from %ProgramFiles%\News\board-trust.json (written by
     `news service trust-board`, K9); refuses when there is none.
  2. Finds the latest board-v* release (refuses when there is none) and downloads board-channel's
     NewsBoard.appinstaller, which must name exactly that release's package of this repository.
  3. Downloads that .msix and refuses it unless its SHA-256 matches the release's, `gh attestation verify` proves
     board-release.yml built it from refs/heads/main at the release's commit on a GitHub-hosted runner, Windows
     reports its signature valid, and its signer's SHA-256 is one the service pinned.
  4. Runs Add-AppxPackage -AppInstallerFile, so Windows keeps the Board updated from board-channel. Windows itself
     fetches the package again from the same release and installs it only if it is signed by a certificate this
     machine trusts for sideloading; the service checks the pin again at every connection.

.EXAMPLE
  pwsh -ExecutionPolicy Bypass -File scripts\update-bureau.ps1
.EXAMPLE
  pwsh -ExecutionPolicy Bypass -File scripts\update-bureau.ps1 -Board
#>
[CmdletBinding()]
param(
    # Download and verify only; don't stage (or, with -Board, don't install).
    [switch]$VerifyOnly,
    # Install or update the WinUI Board from its latest release instead of staging news.exe.
    [switch]$Board
)
#Requires -Version 7
$ErrorActionPreference = 'Stop'
$repo = 'Karthik-beta/news'
$workflow = "$repo/.github/workflows/release-exe.yml"
# The Board's package family (ADR 0019 section 4).
$boardFamily = 'News.Board_zm4e8vt6d8a7c'

# The signer pins (lower-case SHA-256 hex) in the service's board-trust.json.
function Get-BoardPins([string] $Path) {
    if (-not (Test-Path -LiteralPath $Path -PathType Leaf)) {
        throw "Refusing: the service has no Board signing pin yet ($Path). Create the signing key first (K9: news service trust-board), then run this again."
    }
    try { $pin = Get-Content -LiteralPath $Path -Raw | ConvertFrom-Json }
    catch { throw "Refusing: cannot read the Board signing pin $Path ($($_.Exception.Message))." }
    if ($pin.family -cne $boardFamily) { throw "Refusing: the pin $Path is for '$($pin.family)', not $boardFamily." }
    $all = @($pin.signers_sha256)
    $signers = @($all | Where-Object { "$_" -match '^[0-9a-fA-F]{64}$' } | ForEach-Object { "$_".ToLowerInvariant() })
    if ($signers.Count -eq 0 -or $signers.Count -ne $all.Count) { throw "Refusing: the pin $Path has no valid signer list." }
    $signers
}

# The package board-channel's App Installer file names. It must be this repository's board-v<version> release
# asset, follow board-channel for updates, add no other package and never force a downgrade.
function Get-BoardChannelPackage([string] $Xml, [string] $Repo) {
    $root = ([xml]$Xml).DocumentElement
    $base = "https://github.com/$Repo/releases/download"
    $refuse = { param($why) throw "Refusing: board-channel's NewsBoard.appinstaller $why." }
    if ($root.LocalName -cne 'AppInstaller' -or $root.NamespaceURI -cne 'http://schemas.microsoft.com/appx/appinstaller/2021') { & $refuse 'is not an App Installer file' }
    if ($root.Uri -cne "$base/board-channel/NewsBoard.appinstaller") { & $refuse "updates from $($root.Uri)" }
    $children = @($root.ChildNodes | Where-Object NodeType -EQ 'Element')
    if (@($children | Where-Object LocalName -NotIn 'MainPackage', 'UpdateSettings').Count -or
        @($children | Where-Object LocalName -EQ 'MainPackage').Count -ne 1) { & $refuse 'is not one main package and its update settings' }
    if ("$($root.UpdateSettings.ForceUpdateFromAnyVersion)".Trim() -eq 'true') { & $refuse 'forces a downgrade' }
    $main = $root.MainPackage
    $v = $main.Version
    if ($v -notmatch '^1\.0\.\d{1,5}\.0$') { & $refuse "names version '$v'" }
    if ($main.Name -cne 'News.Board' -or $main.Publisher -cne 'CN=News Board Signing' -or $main.ProcessorArchitecture -cne 'x64') {
        & $refuse "names $($main.Name) by $($main.Publisher) for $($main.ProcessorArchitecture)"
    }
    $msix = "NewsBoard_${v}_x64.msix"
    if ($main.Uri -cne "$base/board-v$v/$msix") { & $refuse "downloads from $($main.Uri)" }
    [pscustomobject]@{ Version = $v; Tag = "board-v$v"; Msix = $msix }
}

# The package's signer must be one the service pinned, and Windows must call the signature valid.
function Assert-BoardSigner([string] $Leaf, [string] $Status, [string[]] $Signers) {
    if (-not $Leaf) { throw 'Refusing: the package is not signed.' }
    if ($Leaf.ToLowerInvariant() -notin $Signers) {
        throw "Refusing: the package is signed by $Leaf, which the service has not pinned ($($Signers -join ', '))."
    }
    if ($Status -ne 'Valid') { throw "Refusing: Windows reports the package's signature as $Status." }
}

# Dot-sourced (by scripts/tests): define the functions only.
if ($MyInvocation.InvocationName -eq '.') { return }

if ($Board) {
    $signers = @(Get-BoardPins (Join-Path ([Environment]::GetFolderPath('ProgramFiles')) 'News\board-trust.json'))
    $releases = gh release list --repo $repo --exclude-drafts --limit 100 --json tagName
    if ($LASTEXITCODE -ne 0) { throw 'Cannot list the releases (gh release list failed).' }
    $latest = @($releases | ConvertFrom-Json | Where-Object { $_.tagName -match '^board-v1\.0\.\d{1,5}\.0$' } |
        Sort-Object { [version]$_.tagName.Substring(7) } -Descending)[0]
    if (-not $latest) { throw 'Refusing: there is no board-v* release yet. Approve the first Board release (K10), wait for it to publish, then run this again.' }

    $dir = Join-Path 'D:\caches\news-release' ("{0}-{1}" -f $latest.tagName, [guid]::NewGuid().ToString('N').Substring(0, 8))
    New-Item -ItemType Directory -Force $dir | Out-Null
    gh release download board-channel --repo $repo --pattern NewsBoard.appinstaller --dir $dir
    if ($LASTEXITCODE -ne 0) { throw 'Cannot download board-channel''s NewsBoard.appinstaller.' }
    $appinstaller = Join-Path $dir 'NewsBoard.appinstaller'
    $pkg = Get-BoardChannelPackage (Get-Content -LiteralPath $appinstaller -Raw) $repo
    if ($pkg.Tag -ne $latest.tagName) {
        throw "Refusing: board-channel names $($pkg.Tag), but the latest release is $($latest.tagName). If a release is publishing now, run this again in a few minutes."
    }
    gh release download $pkg.Tag --repo $repo --pattern $pkg.Msix --pattern "$($pkg.Msix).sha256" --dir $dir
    if ($LASTEXITCODE -ne 0) { throw "Cannot download $($pkg.Msix) from $($pkg.Tag)." }
    $msix = Join-Path $dir $pkg.Msix
    $want = (Get-Content -LiteralPath "$msix.sha256" -Raw).Trim().ToLower()
    $got = (Get-FileHash -LiteralPath $msix -Algorithm SHA256).Hash.ToLower()
    if ($got -ne $want) { throw "Refusing: $($pkg.Msix) hash $got does not match the release's ($want)." }
    $commit = gh api "repos/$repo/commits/$($pkg.Tag)" --jq .sha
    if ($LASTEXITCODE -ne 0 -or $commit -notmatch '^[0-9a-f]{40}$') { throw "Refusing: cannot resolve $($pkg.Tag) to a commit." }
    gh attestation verify $msix --repo $repo --signer-workflow "$repo/.github/workflows/board-release.yml" `
        --source-ref refs/heads/main --source-digest $commit --deny-self-hosted-runners
    if ($LASTEXITCODE -ne 0) { throw 'Refusing: the build-provenance attestation did not verify.' }
    $sig = Get-AuthenticodeSignature -LiteralPath $msix
    $leaf = if ($sig.SignerCertificate) { [Convert]::ToHexString([Security.Cryptography.SHA256]::HashData($sig.SignerCertificate.RawData)) }
    Assert-BoardSigner -Leaf $leaf -Status "$($sig.Status)" -Signers $signers
    Write-Host "Verified: News Board $($pkg.Version), built by board-release.yml from main at $($commit.Substring(0, 7)), signed by the pinned key $($leaf.Substring(0, 12).ToLower())..."
    if ($VerifyOnly) { Write-Host "Verified copy (not installed): $msix"; return }

    # The Appx cmdlets load in Windows PowerShell only.
    Import-Module Appx -UseWindowsPowerShell -WarningAction SilentlyContinue
    # Install the exact copy verified above first; -AppInstallerFile would download it again. Then register the channel for updates.
    Add-AppxPackage -Path $msix
    # Registering the channel makes Windows fetch the package again from GitHub; on a slow link it times out
    # (0x80072EE2). The verified copy is already installed, so that only costs automatic updates.
    $channel = $true
    try { Add-AppxPackage -AppInstallerFile $appinstaller -ErrorAction Stop }
    catch { $channel = $false; Write-Warning "Automatic Board updates are not set up ($($_.Exception.Message.Split([char]10)[0].Trim())). Board works; update it with this script, or run it again later." }
    $installed = Get-AppxPackage -Name News.Board | Where-Object PackageFamilyName -EQ $boardFamily
    if (-not $installed) { throw 'Add-AppxPackage finished, but News Board is not installed.' }
    Write-Host "News Board $($installed.Version) is installed$(if ($channel) { '; Windows keeps it updated' }). Open it from Start. The Bureau service removes the old egui Board's log-on entry and Start shortcuts once, at its next start."
    return
}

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
    throw "Refusing: the staged copy ($staged) is not the verified build ($got). Do NOT press Update the service in Board; run this script again."
}
Write-Host "Verified build staged. In Board, open Settings, Updates and press Update the service; it swaps the build in and restarts the service. Then restart Board."
