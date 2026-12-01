# Packs the unsigned Board MSIX (ADR 0019 sections 4 and 11.3): locked restore, Release, Native AOT, single-project
# MSIX with no Visual Studio, version Major.Minor.<BuildNumber>.0 (Major.Minor in board/Directory.Build.props). Then
# checks the package's own manifest: identity, version, x64, NewsBoard.exe, and the StartupTask shipped off.
# CI only (there is no .NET SDK on the laptop): board-release.yml's build job and ci.yml's MSIX probe.
# Its only output is the path of <Out>\NewsBoard_<version>_x64.msix.
param(
    [Parameter(Mandatory)] [ValidateRange(0, 65535)] [int] $BuildNumber,
    [Parameter(Mandatory)] [string] $Out
)
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version 3

$board = Split-Path -Parent $PSScriptRoot
$staging = Join-Path $Out 'staging'
New-Item -ItemType Directory -Force $staging | Out-Null

dotnet restore (Join-Path $board 'NewsBoard.slnx') --locked-mode | Out-Host
if ($LASTEXITCODE -ne 0) { throw "dotnet restore exited $LASTEXITCODE" }
# DebugType=None is set in the project: with AOT the managed and native PDBs collide in the package (APPX1101).
dotnet publish (Join-Path $board 'src/NewsBoard.App/NewsBoard.App.csproj') --configuration Release --no-restore `
    -p:WindowsPackageType=MSIX -p:GenerateAppxPackageOnBuild=true -p:AppxPackageSigningEnabled=false `
    -p:AppxBundle=Never "-p:AppxPackageDir=$staging/" "-p:BoardBuildNumber=$BuildNumber" | Out-Host
if ($LASTEXITCODE -ne 0) { throw "dotnet publish exited $LASTEXITCODE" }

$found = @(Get-ChildItem $staging -Recurse -Filter '*.msix')
if ($found.Count -ne 1) { throw "Expected one .msix under $staging, found $($found.Count)." }

Add-Type -AssemblyName System.IO.Compression.FileSystem
$zip = [IO.Compression.ZipFile]::OpenRead($found[0].FullName)
try {
    $reader = New-Object IO.StreamReader ($zip.GetEntry('AppxManifest.xml').Open())
    [xml] $manifest = $reader.ReadToEnd()
    $reader.Dispose()
} finally { $zip.Dispose() }
$ns = New-Object Xml.XmlNamespaceManager $manifest.NameTable
$ns.AddNamespace('m', 'http://schemas.microsoft.com/appx/manifest/foundation/windows10')
$ns.AddNamespace('desktop', 'http://schemas.microsoft.com/appx/manifest/desktop/windows10')
$id = $manifest.SelectSingleNode('/m:Package/m:Identity', $ns)
$version = $id.GetAttribute('Version')
$startup = $manifest.SelectSingleNode('//desktop:StartupTask', $ns)
$problems = @(
    if ($id.GetAttribute('Name') -ne 'News.Board') { "Name is $($id.GetAttribute('Name'))" }
    if ($id.GetAttribute('Publisher') -cne 'CN=News Board Signing') { "Publisher is $($id.GetAttribute('Publisher'))" }
    if ($id.GetAttribute('ProcessorArchitecture') -ne 'x64') { "ProcessorArchitecture is $($id.GetAttribute('ProcessorArchitecture'))" }
    if ($version -notmatch "^\d+\.\d+\.$BuildNumber\.0$") { "Version is $version, not *.*.$BuildNumber.0" }
    if ($manifest.SelectSingleNode('//m:Application[@Id="Board"]', $ns).GetAttribute('Executable') -ne 'NewsBoard.exe') { 'the Board application is not NewsBoard.exe' }
    if (-not $startup -or $startup.GetAttribute('TaskId') -ne 'BoardAtSignIn' -or $startup.GetAttribute('Enabled') -ne 'false') { 'the StartupTask BoardAtSignIn is missing or not Enabled="false"' }
)
if ($problems) { throw "The package manifest is wrong: $($problems -join '; ')." }

$msix = Join-Path $Out "NewsBoard_${version}_x64.msix"
Move-Item -LiteralPath $found[0].FullName $msix -Force
Remove-Item -Recurse -Force $staging
Write-Host "Packed $msix ($([math]::Round((Get-Item $msix).Length / 1MB, 1)) MB), version $version, StartupTask off."
$msix
