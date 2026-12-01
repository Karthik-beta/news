# The MSIX probe (ADR 0019 section 6.2 and spike S3), run by ci.yml's "Board MSIX probe (Windows)" job in Windows
# PowerShell 5.1 (the Appx cmdlets). Signs the unsigned package exactly as board-release.yml's sign job does (unpack,
# sign NewsBoard.exe, repack, sign the package, from a PFX), but with a throwaway certificate made here and no
# timestamp (a public server must not gate PRs); trusts it in LocalMachine\TrustedPeople only; installs the package;
# launches it packaged with --self-test; then asks the service's own classifier (cli/crates/news-service/examples/
# msix_probe.rs) about real clients and about files that cannot be installed. Every case, and what a runner cannot do,
# goes to the job summary. Never run on the laptop: it installs a package, trusts a certificate machine-wide and turns
# Developer Mode on.
param(
    [Parameter(Mandatory)] [string] $Msix,
    [Parameter(Mandatory)] [string] $Probe,
    [Parameter(Mandatory)] [string] $Work
)
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version 3

$family = 'News.Board_zm4e8vt6d8a7c'
$subject = 'CN=News Board Signing'
$untrustedRoot = '0x800b0109' # CERT_E_UNTRUSTEDROOT
$badDigest = '0x80096010'     # TRUST_E_BAD_DIGEST
New-Item -ItemType Directory -Force $Work | Out-Null
$rows = New-Object System.Collections.Generic.List[string]
$failures = New-Object System.Collections.Generic.List[string]

function Find-SdkTool([string] $name) {
    $tool = Get-ChildItem "${env:ProgramFiles(x86)}\Windows Kits\10\bin\10.*\x64\$name" |
        Sort-Object { [version] $_.Directory.Parent.Name } | Select-Object -Last 1
    if (-not $tool) { throw "No $name in the Windows SDK." }
    $tool.FullName
}
$signtool = Find-SdkTool 'signtool.exe'
$makeappx = Find-SdkTool 'makeappx.exe'

function Invoke-Tool([string] $exe, [string[]] $arguments) {
    & $exe @arguments | Out-Host
    if ($LASTEXITCODE -ne 0) { throw "$(Split-Path -Leaf $exe) $($arguments[0]) exited $LASTEXITCODE" }
}

function Get-Sha256Hex([byte[]] $bytes) {
    -join ([Security.Cryptography.SHA256]::Create().ComputeHash($bytes) | ForEach-Object { $_.ToString('x2') })
}

# The Board key's shape (section 5) with the real subject, so the package family is the real one; one day, then gone.
function New-ThrowawayCert {
    New-SelfSignedCertificate -Type Custom -Subject $subject -KeyUsage DigitalSignature -KeyAlgorithm RSA `
        -KeyLength 3072 -HashAlgorithm SHA256 -KeyExportPolicy Exportable -CertStoreLocation Cert:\CurrentUser\My `
        -TextExtension @('2.5.29.37={text}1.3.6.1.5.5.7.3.3', '2.5.29.19={text}') -NotAfter (Get-Date).AddDays(1)
}

# A PFX under a random name with a random password, as the sign job decodes BOARD_SIGNING_PFX.
function Export-Pfx($cert) {
    $password = [guid]::NewGuid().ToString('N')
    $path = Join-Path $Work ('{0}.pfx' -f [guid]::NewGuid().ToString('N'))
    Export-PfxCertificate -Cert $cert -FilePath $path -Password (ConvertTo-SecureString $password -AsPlainText -Force) | Out-Null
    @{ Path = $path; Password = $password }
}

function Invoke-Sign([string] $file, $pfx, [switch] $Append) {
    $arguments = @('sign', '/fd', 'SHA256', '/f', $pfx.Path, '/p', $pfx.Password)
    if ($Append) { $arguments += '/as' }
    Invoke-Tool $signtool ($arguments + $file)
}

# makeappx regenerates these when it packs; a stale copy in the folder would be refused or packed as content.
function Remove-Footprint([string] $dir) {
    foreach ($name in 'AppxBlockMap.xml', '[Content_Types].xml', 'AppxSignature.p7x', 'AppxMetadata') {
        Remove-Item -LiteralPath (Join-Path $dir $name) -Recurse -Force -ErrorAction SilentlyContinue
    }
}

function New-PinDir([string] $name, [string[]] $pins) {
    $dir = Join-Path $Work $name
    New-Item -ItemType Directory -Force $dir | Out-Null
    if ($pins) {
        $json = '{"family": "' + $family + '", "signers_sha256": ["' + ($pins -join '", "') + '"]}'
        [IO.File]::WriteAllText((Join-Path $dir 'board-trust.json'), $json) # UTF-8 without a BOM
    }
    $dir
}

function Start-Exe([string] $exe, [string] $arguments) {
    $info = New-Object Diagnostics.ProcessStartInfo $exe, $arguments
    $info.UseShellExecute = $false
    [Diagnostics.Process]::Start($info)
}

function Stop-Board {
    Get-Process NewsBoard -ErrorAction SilentlyContinue | Stop-Process -Force
    $deadline = (Get-Date).AddSeconds(20)
    while (Get-Process NewsBoard -ErrorAction SilentlyContinue) {
        if ((Get-Date) -gt $deadline) { throw 'NewsBoard.exe did not stop' }
        Start-Sleep -Milliseconds 200
    }
}

# One row per case; a probe exit other than 0 is a failed case (1: a verdict differs, 2: the probe failed).
function Add-Result([string] $case, [string] $expect, [string] $out, $exit, [string] $err) {
    $r = if (Test-Path $out) { Get-Content $out -Raw } else { '' }
    Write-Host "== $case (expect $expect): exit $exit`n$r$err"
    $j = if ($r) { $r | ConvertFrom-Json } else { $null }
    if (-not $j -or $j.classify -ne $expect) { $exit = 1 } # never pass on a missing exit code
    $a = if ($j -and $j.authenticode) { $j.authenticode } else { $null }
    $sig = if ($a -and ($a.PSObject.Properties.Name -contains 'status')) { "$($a.status), $($a.signatures) signature(s)" } elseif ($a) { $a.error } else { '' }
    $cells = if ($j) { @($j.classify, $j.admit_h, $j.integrity_rid, "``$($j.package_family)``", "``$($j.image)``", $sig) } else { @('', '', '', '', '', '') }
    $rows.Add("| $(if ($exit -eq 0) { 'pass' } else { '**FAIL**' }) | $case | ``$expect`` | $($cells -join ' | ') |")
    if ($exit -ne 0) { $failures.Add($case) }
    $j
}

function Invoke-File([string] $case, [string] $exe, [string] $pins, [string] $expect) {
    $out = Join-Path $Work ('{0}.json' -f [guid]::NewGuid().ToString('N'))
    $tree = Join-Path $Work ('pf-{0}' -f [guid]::NewGuid().ToString('N'))
    $p = Start-Process $Probe -ArgumentList "file --exe `"$exe`" --full-name $script:full --work `"$tree`" --pins `"$pins`" --expect $expect --expect-admit $expect" `
        -NoNewWindow -PassThru -RedirectStandardOutput $out -RedirectStandardError "$out.err"
    $null = $p.Handle # keeps the exit code readable
    if (-not $p.WaitForExit(60000)) { $p.Kill(); throw "The probe did not finish '$case'" }
    Add-Result "file: $case" $expect $out $p.ExitCode (Get-Content "$out.err" -Raw -ErrorAction SilentlyContinue)
}

function Invoke-Served([string] $case, [string] $pins, [string] $expect, [string] $expectAdmit, [scriptblock] $client) {
    $out = Join-Path $Work ('{0}.json' -f [guid]::NewGuid().ToString('N'))
    $a = "serve --pins `"$pins`" --expect $expect"
    if ($expectAdmit) { $a += " --expect-admit $expectAdmit" }
    $p = Start-Process $Probe -ArgumentList $a -NoNewWindow -PassThru -RedirectStandardOutput $out -RedirectStandardError "$out.err"
    $null = $p.Handle # keeps the exit code readable
    $deadline = (Get-Date).AddSeconds(30)
    while (-not ([IO.Directory]::GetFiles('\\.\pipe\') -contains '\\.\pipe\news-hotline')) {
        if ($p.HasExited -or (Get-Date) -gt $deadline) { throw "The probe did not serve the pipe for '$case': $(Get-Content "$out.err" -Raw -ErrorAction SilentlyContinue)" }
        Start-Sleep -Milliseconds 100
    }
    & $client
    if (-not $p.WaitForExit(100000)) { $p.Kill(); throw "The probe did not finish '$case'" }
    Stop-Board
    Add-Result "served: $case" $expect $out $p.ExitCode (Get-Content "$out.err" -Raw -ErrorAction SilentlyContinue)
}

# --- Sign as the release does ---------------------------------------------------------------------------------------
$certA = New-ThrowawayCert
$certB = New-ThrowawayCert # another key with the same subject: the same package family
$pfxA = Export-Pfx $certA
$pfxB = Export-Pfx $certB
$pinA = Get-Sha256Hex $certA.RawData
$pinB = Get-Sha256Hex $certB.RawData

$layout = Join-Path $Work 'layout'
Invoke-Tool $makeappx @('unpack', '/p', $Msix, '/d', $layout, '/o')
Remove-Footprint $layout
$unsignedExe = Join-Path $Work 'NewsBoard-unsigned.exe'
Copy-Item -LiteralPath (Join-Path $layout 'NewsBoard.exe') $unsignedExe
Invoke-Sign (Join-Path $layout 'NewsBoard.exe') $pfxA
$signedExe = Join-Path $Work 'NewsBoard-signed.exe'
Copy-Item -LiteralPath (Join-Path $layout 'NewsBoard.exe') $signedExe
$signed = Join-Path $Work 'NewsBoard-signed.msix'
Invoke-Tool $makeappx @('pack', '/d', $layout, '/p', $signed, '/o')
Invoke-Sign $signed $pfxA
foreach ($f in $signedExe, $signed) {
    $leaf = (Get-AuthenticodeSignature -LiteralPath $f).SignerCertificate
    if (-not $leaf -or (Get-Sha256Hex $leaf.RawData) -ne $pinA) { throw "$f is not signed by the throwaway key" }
}
Remove-Item -LiteralPath $pfxA.Path, $pfxB.Path -Force

# --- Trust in TrustedPeople only, install, launch packaged ----------------------------------------------------------
$cer = Join-Path $Work 'a.cer'
Export-Certificate -Cert $certA -FilePath $cer | Out-Null
Import-Certificate -FilePath $cer -CertStoreLocation Cert:\LocalMachine\TrustedPeople | Out-Null
foreach ($store in 'Cert:\LocalMachine\Root', 'Cert:\CurrentUser\Root', 'Cert:\LocalMachine\AuthRoot') {
    if (Get-ChildItem $store | Where-Object Thumbprint -eq $certA.Thumbprint) { throw "The throwaway certificate is in $store" }
}
Add-AppxPackage -Path $signed
$pkg = Get-AppxPackage -Name News.Board
if ($pkg.PackageFamilyName -ne $family) { throw "Installed family $($pkg.PackageFamilyName), expected $family" }
$script:full = $pkg.PackageFullName
$alias = Join-Path $env:LOCALAPPDATA 'Microsoft\WindowsApps\newsboard.exe'

$selfTest = Start-Exe $alias '--self-test'
if (-not $selfTest.WaitForExit(60000)) { $selfTest.Kill(); throw 'Packaged NewsBoard.exe --self-test did not exit within 60 s' }
if ($selfTest.ExitCode -ne 0) { throw "Packaged NewsBoard.exe --self-test exited $($selfTest.ExitCode)" }

$high = [bool] ((whoami /groups) -match 'S-1-16-12288')
# A process started from a High shell is High too, so the real Board here is an elevated Board (section 6.2 i).
$boardAdmit = if ($high) { 'elevated' } else { 'ok' }
$pinsA = New-PinDir 'pins-a' @($pinA)
$pinsB = New-PinDir 'pins-b' @($pinB)
$noPins = New-PinDir 'pins-none' @()

# --- The installed Board and borrowed identities, from the kernel's facts -------------------------------------------
$j = Invoke-Served 'installed Board, pinned' $pinsA 'ok' $boardAdmit { $null = Start-Exe $alias '' }
if ($j) {
    if ($j.package_family -ne $family -or $j.package_full_name -ne $full) { $failures.Add('the token does not carry the installed package''s names') }
    # Found by this probe (1 Dec 2026): with the certificate in LocalMachine\TrustedPeople only, WinVerifyTrust returns
    # ERROR_SUCCESS, not CERT_E_UNTRUSTEDROOT; a key in no store gives CERT_E_UNTRUSTEDROOT. The rule accepts both.
    if ($j.authenticode.status -notin '0x00000000', $untrustedRoot) { $failures.Add("WinVerifyTrust on the installed NewsBoard.exe gave $($j.authenticode.status)") }
}
$null = Invoke-Served 'installed Board, no pin file' $noPins 'board_not_trusted' '' { $null = Start-Exe $alias '' }
$null = Invoke-Served 'installed Board, another key pinned' $pinsB 'unpinned_signer' '' { $null = Start-Exe $alias '' }
$ps = Join-Path $env:SystemRoot 'System32\WindowsPowerShell\v1.0\powershell.exe'
$connect = [Convert]::ToBase64String([Text.Encoding]::Unicode.GetBytes(
        '$p = New-Object IO.Pipes.NamedPipeClientStream ''.'', ''news-hotline''; $p.Connect(30000); Start-Sleep 5'))
$null = Invoke-Served 'Invoke-CommandInDesktopPackage with powershell.exe' $pinsA 'not_installed_package' '' {
    Invoke-CommandInDesktopPackage -PackageFamilyName $family -AppId Board -Command $ps -Args "-NoProfile -EncodedCommand $connect"
}

# --- Files that cannot be installed: the signature rule through the real WinVerifyTrust -----------------------------
$null = Invoke-File 'signed copy, pinned' $signedExe $pinsA 'ok'
# A copy of $source with one byte changed in the middle of its code section (.text).
function New-Tampered([string] $source, [string] $name) {
    $bytes = [IO.File]::ReadAllBytes($source)
    $pe = [BitConverter]::ToInt32($bytes, 0x3C)
    $sections = $pe + 24 + [BitConverter]::ToUInt16($bytes, $pe + 20)
    $text = 0..([BitConverter]::ToUInt16($bytes, $pe + 6) - 1) | ForEach-Object { $sections + 40 * $_ } |
        Where-Object { [Text.Encoding]::ASCII.GetString($bytes, $_, 8).TrimEnd([char] 0) -eq '.text' } | Select-Object -First 1
    if ($null -eq $text) { throw "$source has no .text section" }
    $offset = [BitConverter]::ToInt32($bytes, $text + 20) + [int] ([BitConverter]::ToInt32($bytes, $text + 16) / 2)
    $bytes[$offset] = $bytes[$offset] -bxor 0xff
    $path = Join-Path $Work $name
    [IO.File]::WriteAllBytes($path, $bytes)
    $path
}
function Test-BadDigest([string] $case, [string] $file, [string] $pins) {
    $j = Invoke-File $case $file $pins 'bad_signature'
    if ($j -and $j.authenticode.status -ne $badDigest) { $failures.Add("$case gave $($j.authenticode.status), not $badDigest (the chain was reported before the digest)") }
}
Test-BadDigest 'one code byte changed after signing (key in TrustedPeople)' (New-Tampered $signedExe 'NewsBoard-tampered.exe') $pinsA
$twice = Join-Path $Work 'NewsBoard-twice.exe'
Copy-Item -LiteralPath $signedExe $twice
$pfxA = Export-Pfx $certA
Invoke-Sign $twice $pfxA -Append
Remove-Item -LiteralPath $pfxA.Path -Force
$j = Invoke-File 'two signatures' $twice $pinsA 'bad_signature'
if ($j -and $j.authenticode.signatures -ne 2) { $failures.Add("the twice-signed copy reported $($j.authenticode.signatures) signature(s)") }
$other = Join-Path $Work 'NewsBoard-other-key.exe'
Copy-Item -LiteralPath $unsignedExe $other
$pfxB = Export-Pfx $certB
Invoke-Sign $other $pfxB
Remove-Item -LiteralPath $pfxB.Path -Force
$null = Invoke-File 'signed by another key (same subject)' $other $pinsA 'unpinned_signer'
# The ordering S3 asks about: a tampered file whose signer is in no store (an untrusted root) and is pinned.
Test-BadDigest 'one code byte changed after signing (key in no store, pinned)' (New-Tampered $other 'NewsBoard-other-tampered.exe') $pinsB
$null = Invoke-File 'unsigned' $unsignedExe $pinsA 'bad_signature'

# --- A loose-registered look-alike (Developer Mode), same name and publisher, files outside WindowsApps --------------
Remove-AppxPackage -Package $full
$unlock = 'HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\AppModelUnlock'
New-Item -Path $unlock -Force | Out-Null
New-ItemProperty -Path $unlock -Name AllowDevelopmentWithoutDevLicense -PropertyType DWord -Value 1 -Force | Out-Null
$loose = Join-Path $Work 'lookalike'
Invoke-Tool $makeappx @('unpack', '/p', $signed, '/d', $loose, '/o')
Remove-Footprint $loose
Add-AppxPackage -Register (Join-Path $loose 'AppxManifest.xml')
$lookalike = Get-AppxPackage -Name News.Board
Write-Host "Look-alike registered: $($lookalike.PackageFullName) from $($lookalike.InstallLocation)"
$null = Invoke-Served 'loose-registered look-alike' $pinsA 'not_installed_package' '' { $null = Start-Exe $alias '' }
Remove-AppxPackage -Package $lookalike.PackageFullName

# --- Summary --------------------------------------------------------------------------------------------------------
$sdk = Split-Path -Leaf (Split-Path -Parent (Split-Path -Parent $signtool))
$summary = @(
    '### Board MSIX probe (ADR 0019 section 6.2)', '',
    "Package ``$full``, family ``$($pkg.PackageFamilyName)``; Windows SDK $sdk; runner shell integrity $(if ($high) { 'High' } else { 'not High' }).", '',
    '| | Case | Expected | classify | admit (H) | integrity | token family | image | WinVerifyTrust |',
    '|---|---|---|---|---|---|---|---|---|'
) + $rows + @('',
    '"file:" cases copy the file to `<work>\WindowsApps\<full name>\NewsBoard.exe` and classify a Medium client with Board''s identity (synthetic facts), so only the signature rule decides.',
    'Not run on a runner: a Medium-integrity packaged client (the runner is elevated, so the real Board is refused `elevated` before the package rule; the Medium path is the "file:" rows) and the marker-job case (admit checks integrity first, so an elevated client never reaches it; admit''s table test covers `in_ai_job`).')
if ($env:GITHUB_STEP_SUMMARY) { [IO.File]::AppendAllText($env:GITHUB_STEP_SUMMARY, ($summary -join "`n") + "`n") }
$summary | Write-Host
if ($failures.Count) { throw "MSIX probe failed: $($failures -join '; ')" }
