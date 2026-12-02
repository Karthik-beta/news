<#
.SYNOPSIS
  K5 (ADR 0019 section 5): switches this laptop's GitHub credentials from Karthik's admin account to the agents'
  Write-only account, so `news service trust-board` passes its K5 check. Karthik runs it himself, once, unelevated,
  in his own terminal. Agents never run it, -DryRun included.

.DESCRIPTION
  1. Lists every GitHub credential the trust-board K5 sweep looks at, with the login it belongs to:
     gh logins (hosts.yml users and keyring), Git Credential Manager entries (git:https://github.com and
     git:https://<user>@github.com), ~/.git-credentials, _netrc/.netrc, GH_TOKEN / GITHUB_TOKEN / GH_ENTERPRISE_TOKEN /
     GITHUB_PERSONAL_ACCESS_TOKEN in the process, user (HKCU) and machine environment, and a GitHub token in
     ~/.claude.json. The login comes from `gh api user` with that token (read-only; the token goes to api.github.com
     through gh and is never printed), or from the entry's own user name when there is no readable token.
  2. For every one that belongs to Karthik-beta it prints exactly how it will be removed, and removes them all after
     you type "yes". Machine-wide variables need an elevated terminal: the script prints the command instead.
  3. Walks you through `gh auth login` for the agents' account (you type everything; the script never sees a
     password or token), then checks `gh api user` is not Karthik-beta and the repository role is write, not admin.
  4. Reminds you to reconnect the GitHub connector of Claude sessions and cloud sessions (manual).

  -DryRun lists and shows the plan; it removes nothing, signs nothing in and writes nothing. Running it again after
  a real run finds nothing of Karthik-beta's, skips the sign-in when the agents' account is already active, and
  repeats the check.

.EXAMPLE
  pwsh scripts\agent-identity.ps1 -DryRun
.EXAMPLE
  pwsh scripts\agent-identity.ps1
#>
[CmdletBinding()]
param(
    # List and plan only: remove nothing, sign nothing in.
    [switch]$DryRun
)
#Requires -Version 7
$ErrorActionPreference = 'Stop'
$owner = 'Karthik-beta'
$repo = 'Karthik-beta/news'
$tokenVars = 'GH_TOKEN', 'GITHUB_TOKEN', 'GH_ENTERPRISE_TOKEN', 'GITHUB_PERSONAL_ACCESS_TOKEN'
$tokenShape = '(gh[pousr]_[A-Za-z0-9]{16,}|github_pat_[A-Za-z0-9_]{16,})\s*$'
$script:LoginCache = @{}

# A token held in memory. Printing it, interpolating it or dumping it shows <hidden>; only Reveal() returns the value.
class Secret {
    hidden [string] $V
    Secret([string] $v) { $this.V = $v }
    [string] ToString() { return '<hidden>' }
    [string] Reveal() { return $this.V }
}

#region Parsing (pure: text in, findings out; used by scripts/tests/agent-identity.test.ts)

# gh's hosts.yml for one host: its users (hosts.yml, and the keyring behind them), the active user, a plaintext token.
function Get-GhHostsInfo([string] $Text, [string] $HostName = 'github.com') {
    $users = [System.Collections.Generic.List[string]]::new()
    $active = $null; $plain = $false; $inHost = $false; $usersIndent = -1; $childIndent = -1
    foreach ($line in ($Text -split "\r?\n")) {
        if ($line -match '^\s*(#|$)') { continue }
        $indent = $line.Length - $line.TrimStart().Length
        if ($indent -eq 0) { $inHost = $line -match "^$([regex]::Escape($HostName)):\s*$"; $usersIndent = -1; continue }
        if (-not $inHost) { continue }
        if ($usersIndent -ge 0 -and $indent -gt $usersIndent) {
            if ($childIndent -lt 0) { $childIndent = $indent }
            if ($indent -eq $childIndent -and $line -match '^\s*([^\s:#]+):') { $users.Add($Matches[1]) }
            elseif ($line -match '^\s*oauth_token:\s*\S') { $plain = $true }
            continue
        }
        $usersIndent = -1
        if ($line -match '^\s*users:\s*$') { $usersIndent = $indent; $childIndent = -1 }
        elseif ($line -match '^\s*user:\s*(\S+)') { $active = $Matches[1].Trim('"', "'") }
        elseif ($line -match '^\s*oauth_token:\s*\S') { $plain = $true }
    }
    if ($active -and $active -notin $users) { $users.Add($active) }
    [pscustomobject]@{ Users = @($users); Active = $active; PlainToken = $plain }
}

# `cmdkey /list` output: one object per stored credential (target without the "LegacyGeneric:target=" prefix, user).
function Get-CmdkeyEntries([string] $Text) {
    $cur = $null
    foreach ($line in ($Text -split "\r?\n")) {
        if ($line -match '^\s*Target:\s*(?:[A-Za-z]+:target=)?(\S.*?)\s*$') {
            if ($cur) { $cur }
            $cur = [pscustomobject]@{ Target = $Matches[1]; User = $null }
        }
        elseif ($cur -and $line -match '^\s*User:\s*(\S.*?)\s*$') { $cur.User = $Matches[1] }
    }
    if ($cur) { $cur }
}

# A value that looks like a GitHub token, and the fixed "password" git and curl use when the token is the user name.
function Test-TokenShaped([string] $s) { $s -match '^(gh[pousr]_[A-Za-z0-9]{16,}|github_pat_[A-Za-z0-9_]{16,}|[0-9a-f]{40})$' }
function Test-BasicMarker([string] $s) { $s -ieq 'x-oauth-basic' -or $s -ieq 'x-access-token' }

# Lines of a .git-credentials file for github.com. The token may sit in the user field (`<token>:x-oauth-basic@`,
# a token-shaped user, or no ':' at all); then it is the secret, there is no user name, and it is never shown.
function Get-GitCredentialsEntries([string] $Text) {
    $i = -1
    foreach ($line in ($Text -split "\r?\n")) {
        $i++
        if ($line -match '(?i)^\s*https?://([^@/\s]+)@(?:api\.)?github\.com(?:[:/]\S*)?\s*$') {
            $ui = $Matches[1]; $c = $ui.IndexOf(':')
            $first = [uri]::UnescapeDataString($(if ($c -ge 0) { $ui.Substring(0, $c) } else { $ui }))
            $second = if ($c -ge 0) { [uri]::UnescapeDataString($ui.Substring($c + 1)) }
            if ($null -eq $second -or (Test-BasicMarker $second) -or (Test-TokenShaped $first)) { $user = $null; $secret = $first }
            else { $user = $(if (Test-BasicMarker $first) { $null } else { $first }); $secret = $second }
            if ($secret) { [pscustomobject]@{ Line = $i + 1; User = $user; Secret = [Secret]::new($secret) } }
        }
    }
}

function Remove-GitCredentialsLines([string] $Text, [string] $SecretValue) {
    $keep = foreach ($line in ($Text -split "\r?\n")) {
        $e = @(Get-GitCredentialsEntries $line)[0]
        if (-not ($e -and $e.Secret.Reveal() -ceq $SecretValue)) { $line }
    }
    $keep -join $(if ($Text.Contains("`r`n")) { "`r`n" } else { "`n" })
}

# A _netrc split into blocks (`machine <host> ...` or `default ...`). Keywords are read as keywords and their values as
# values, so a value such as `login default` never starts a block; a macdef body is skipped.
function Get-NetrcBlocks([string] $Text) {
    $words = [regex]::Matches($Text, '\S+'); $macroEnd = -1; $cur = $null; $i = 0
    $blocks = [System.Collections.Generic.List[object]]::new()
    while ($i -lt $words.Count) {
        $w = $words[$i]; $i++
        if ($w.Index -lt $macroEnd) { continue }
        $k = $w.Value.ToLowerInvariant()
        if ($k -eq 'machine' -or $k -eq 'default') {
            if ($cur) { $cur.End = $w.Index }
            $hostName = 'default'
            if ($k -eq 'machine' -and $i -lt $words.Count) { $hostName = $words[$i].Value; $i++ }
            $cur = [pscustomobject]@{ Start = $w.Index; End = $Text.Length; Host = $hostName; Login = $null; Password = $null }
            $blocks.Add($cur)
        }
        elseif ($k -in 'login', 'password', 'account', 'port' -and $i -lt $words.Count) {
            $val = $words[$i].Value; $i++
            if ($cur -and $k -eq 'login') { $cur.Login = $val } elseif ($cur -and $k -eq 'password') { $cur.Password = $val }
        }
        elseif ($k -eq 'macdef' -and $i -lt $words.Count) {
            $name = $words[$i]; $i++
            $m = [regex]::Match($Text.Substring($name.Index + $name.Length), '\r?\n[ \t]*\r?\n')
            $macroEnd = if ($m.Success) { $name.Index + $name.Length + $m.Index + $m.Length } else { $Text.Length }
        }
    }
    $blocks
}

# github.com blocks (and the `default` block, which applies to github.com too) of a _netrc that hold a token: in the
# password, or in the login next to `x-oauth-basic` or as a token-shaped login.
function Get-NetrcEntries([string] $Text) {
    foreach ($b in (Get-NetrcBlocks $Text)) {
        if ($b.Host -notin 'default', 'github.com', 'api.github.com') { continue }
        if ($b.Password -and -not (Test-BasicMarker $b.Password) -and -not (Test-TokenShaped $b.Login)) { $login = $b.Login; $secret = $b.Password }
        elseif ($b.Login -and ((Test-BasicMarker $b.Password) -or (Test-TokenShaped $b.Login))) { $login = $null; $secret = $b.Login }
        else { continue }
        [pscustomobject]@{ Login = $login; Secret = [Secret]::new($secret); Start = $b.Start; End = $b.End }
    }
}

function Remove-NetrcGithub([string] $Text, [string] $SecretValue) {
    $hit = @(Get-NetrcEntries $Text | Where-Object { $_.Secret.Reveal() -ceq $SecretValue } | Sort-Object Start -Descending)
    foreach ($e in $hit) { $Text = $Text.Remove($e.Start, $e.End - $e.Start) }
    $Text
}

# Writes a file by writing a temp file in the same folder and swapping it in, so a crash never leaves it half-written.
function Set-FileAtomic([string] $Path, [string] $Text) {
    $tmp = Join-Path (Split-Path -Parent $Path) ('.' + [IO.Path]::GetFileName($Path) + '.' + [guid]::NewGuid().ToString('N') + '.tmp')
    try { [IO.File]::WriteAllText($tmp, $Text, [Text.UTF8Encoding]::new($false)); [IO.File]::Replace($tmp, $Path, [NullString]::Value) }
    catch { Remove-Item -LiteralPath $tmp -Force -ErrorAction SilentlyContinue; throw }
}

# A Credential Manager blob as text: UTF-8 (git, gh on some versions) or UTF-16LE (go-keyring, some GCM versions).
function ConvertFrom-CredBlob([byte[]] $Bytes) {
    if (-not $Bytes -or -not $Bytes.Length) { return $null }
    $text = if ($Bytes -notcontains 0) { [Text.Encoding]::UTF8.GetString($Bytes) } elseif ($Bytes.Length % 2 -eq 0) { [Text.Encoding]::Unicode.GetString($Bytes) }
    if ($text -and $text.Trim() -and $text -notmatch '\0') { [Secret]::new($text.Trim()) }
}

# GitHub tokens in a ~/.claude.json: a value under a token variable name, or any value shaped like a GitHub token.
function Find-JsonTokens($Node, [string] $Path) {
    if ($Node -is [System.Collections.IDictionary]) {
        foreach ($k in @($Node.Keys)) {
            $v = $Node[$k]
            if ($v -is [string]) {
                if ($v -match '^\s*\$\{?[A-Za-z_]+\}?\s*$') { continue }
                if ($v -match $tokenShape) { [pscustomobject]@{ Path = "$Path.$k"; Secret = [Secret]::new($Matches[1]) } }
                elseif ($k -in $tokenVars -and $v.Trim()) { [pscustomobject]@{ Path = "$Path.$k"; Secret = [Secret]::new($v.Trim()) } }
            }
            else { Find-JsonTokens $v "$Path.$k" }
        }
    }
    elseif ($Node -is [System.Collections.IEnumerable] -and $Node -isnot [string]) {
        $i = 0
        foreach ($item in $Node) { Find-JsonTokens $item "$Path[$i]"; $i++ }
    }
}

function Get-ClaudeJsonTokens([string] $Json) {
    Find-JsonTokens ($Json | ConvertFrom-Json -AsHashtable -Depth 100) ''
}

# Environment variables that hold a token, per scope (Process, User = HKCU, Machine = HKLM). The reader is injectable.
function Get-EnvTokenEntries([scriptblock] $Reader = { param($n, $s) [Environment]::GetEnvironmentVariable($n, $s) }) {
    foreach ($scope in 'Process', 'User', 'Machine') {
        foreach ($n in $tokenVars) {
            $v = & $Reader $n $scope
            if ($v) { [pscustomobject]@{ Name = $n; Scope = $scope; Secret = [Secret]::new($v) } }
        }
    }
}

# GitHub's `permissions` object for a repository -> the role it means.
function Get-RepoRole($Permissions) {
    if ($Permissions.admin) { 'admin' } elseif ($Permissions.maintain) { 'maintain' }
    elseif ($Permissions.push) { 'write' } elseif ($Permissions.triage) { 'triage' }
    elseif ($Permissions.pull) { 'read' } else { 'none' }
}

#endregion

#region Findings (what the sweep sees, and how each one is removed)

# Runs $Body with the token variables unset in this process (gh refuses to log out, and prefers them to its store).
function Invoke-WithoutTokenEnv([scriptblock] $Body) {
    $saved = @{}
    foreach ($n in $tokenVars) { $saved[$n] = [Environment]::GetEnvironmentVariable($n, 'Process'); [Environment]::SetEnvironmentVariable($n, $null, 'Process') }
    try { & $Body } finally { foreach ($n in $tokenVars) { [Environment]::SetEnvironmentVariable($n, $saved[$n], 'Process') } }
}

# The login a token belongs to (`gh api user`, read-only), or $null when GitHub rejects it. The token travels in
# GH_TOKEN of the child process only; it is never printed.
function Get-TokenLogin([Secret] $Token) {
    $key = $Token.Reveal()
    if ($script:LoginCache.ContainsKey($key)) { return $script:LoginCache[$key] }
    $login = Invoke-WithoutTokenEnv {
        $env:GH_TOKEN = $key
        $out = gh api user --jq .login 2>$null
        if ($LASTEXITCODE -eq 0 -and $out) { "$out".Trim() }
    }
    $script:LoginCache[$key] = $login
    $login
}

function New-Finding([string] $Source, [string] $Detail, [string] $NameLogin, [scriptblock] $Token, [string] $Plan, [scriptblock] $Remove, [switch] $Manual) {
    [pscustomobject]@{ Source = $Source; Detail = $Detail; NameLogin = $NameLogin; GetToken = $Token; Plan = $Plan
        Remove = $Remove; Manual = [bool]$Manual; Login = $null; Basis = ''; Warn = '' }
}

# Every place gh may keep hosts.yml (trust-board looks in all of them, not only the one gh would pick).
function Get-GhConfigDirs {
    @($env:GH_CONFIG_DIR
        $(if ($env:XDG_CONFIG_HOME) { Join-Path $env:XDG_CONFIG_HOME 'gh' })
        $(if ($env:APPDATA) { Join-Path $env:APPDATA 'GitHub CLI' })
        (Join-Path $HOME '.config/gh')) | Where-Object { $_ } | Select-Object -Unique
}

# Runs gh against one configuration folder (GH_CONFIG_DIR), with the token variables unset.
function Invoke-GhIn([string] $Dir, [string[]] $GhArgs) {
    $old = $env:GH_CONFIG_DIR
    try { $env:GH_CONFIG_DIR = $Dir; Invoke-WithoutTokenEnv { gh @GhArgs 2>$null } }
    finally { $env:GH_CONFIG_DIR = $old }
}

# One finding per gh user of github.com in each of these folders' hosts.yml. An extra folder (not the first) is
# reached with GH_CONFIG_DIR, both for reading the token and for the logout.
function Get-GhFindings([string[]] $GhDirs) {
    foreach ($dir in $GhDirs) {
        $p = Join-Path $dir 'hosts.yml'
        if (-not (Test-Path -LiteralPath $p)) { continue }
        $info = Get-GhHostsInfo (Get-Content -Raw -LiteralPath $p)
        $users = @($info.Users)
        if (-not $users -and $info.PlainToken) { $users = @('') }   # a token in the file and no user name
        foreach ($u in $users) {
            $who = if ($u) { @('--user', $u) } else { @() }
            $tok = { $t = Invoke-GhIn $dir (@('auth', 'token', '--hostname', 'github.com') + $who)
                if ($LASTEXITCODE -eq 0 -and $t) { [Secret]::new("$t".Trim()) } }.GetNewClosure()
            $cmd = "$(if ($dir -ne $GhDirs[0]) { "`$env:GH_CONFIG_DIR='$dir'; " })gh auth logout --hostname github.com $($who -join ' ')".TrimEnd()
            $rm = { Invoke-GhIn $dir (@('auth', 'logout', '--hostname', 'github.com') + $who) | Out-Null; if ($LASTEXITCODE -ne 0) { throw "$cmd failed (exit $LASTEXITCODE)" } }.GetNewClosure()
            $where = if ($info.PlainToken) { "hosts.yml (token stored in the file) in $dir" } else { "hosts.yml in $dir, token in the keyring" }
            New-Finding 'gh login' "$where, user $(if ($u) { $u } else { '<none>' })" $u $tok $cmd $rm
        }
    }
}

# The secret of a generic Credential Manager entry (CredReadW; what news-win does), or $null when it cannot be read.
function Get-CredentialSecret([string] $Target) {
    if (-not ('AgentIdentity.CredNative' -as [type])) {
        Add-Type -Namespace AgentIdentity -Name CredNative -UsingNamespace 'System.Runtime.InteropServices' -MemberDefinition @'
[DllImport("advapi32.dll", CharSet = CharSet.Unicode, SetLastError = true)] static extern bool CredReadW(string target, int type, int flags, out IntPtr cred);
[DllImport("advapi32.dll")] static extern void CredFree(IntPtr buf);
[StructLayout(LayoutKind.Sequential, CharSet = CharSet.Unicode)]
struct CREDENTIAL { public int Flags; public int Type; public string TargetName; public string Comment; public long LastWritten;
    public int BlobSize; public IntPtr Blob; public int Persist; public int AttributeCount; public IntPtr Attributes; public string TargetAlias; public string UserName; }
public static byte[] Read(string target) {
    IntPtr p;
    if (!CredReadW(target, 1, 0, out p)) return null;
    try {
        var c = (CREDENTIAL)Marshal.PtrToStructure(p, typeof(CREDENTIAL));
        var b = new byte[c.BlobSize];
        if (b.Length > 0) Marshal.Copy(c.Blob, b, 0, b.Length);
        return b;
    } finally { CredFree(p); }
}
'@
    }
    ConvertFrom-CredBlob ([AgentIdentity.CredNative]::Read($Target))
}

# Credential Manager: GCM's git:https://github.com and git:https://<user>@github.com, and gh's own keyring entries
# (gh:github.com:<user>, and gh:github.com:) that no hosts.yml user covers. Each secret is read with CredRead.
function Get-CmdkeyFindings([string] $CmdkeyText, [string[]] $KnownGhUsers = @()) {
    foreach ($e in (Get-CmdkeyEntries $CmdkeyText)) {
        $target = $e.Target
        $rm = { cmdkey /delete:$target | Out-Null; if ($LASTEXITCODE -ne 0) { throw "cmdkey /delete:$target failed (exit $LASTEXITCODE)" } }.GetNewClosure()
        $tok = { Get-CredentialSecret $target }.GetNewClosure()
        $plan = "cmdkey /delete:$target"
        if ($target -match '(?i)^git:https://(?:([^@/]+)@)?github\.com(?:/.*)?$') {
            $user = if ($Matches[1]) { $Matches[1] } else { $e.User }
            New-Finding 'Git Credential Manager' "Credential Manager entry $target" $user $tok $plan $rm
        }
        elseif ($target -match '(?i)^gh:github\.com(?::(.*))?$') {
            $user = if ($Matches[1]) { $Matches[1] } else { $e.User }
            if ($user -and $user -in $KnownGhUsers) { continue }   # covered by that user's `gh auth logout`
            New-Finding 'gh keyring' "Credential Manager entry $target (not in hosts.yml)" $user $tok $plan $rm
        }
    }
}

# ~/.git-credentials (and the XDG copy), _netrc / .netrc, and a token in ~/.claude.json: each edited in place.
function Get-FileFindings([string] $UserHome) {
    foreach ($rel in '.git-credentials', '.config/git/credentials') {
        $p = Join-Path $UserHome $rel
        if (-not (Test-Path -LiteralPath $p)) { continue }
        foreach ($e in (Get-GitCredentialsEntries (Get-Content -Raw -LiteralPath $p))) {
            $sv = $e.Secret.Reveal(); $sec = $e.Secret
            $rm = { Set-FileAtomic $p (Remove-GitCredentialsLines ([IO.File]::ReadAllText($p)) $sv) }.GetNewClosure()
            $tok = { $sec }.GetNewClosure()
            New-Finding 'git-credentials file' "$p line $($e.Line) (https://$(if ($e.User) { $e.User } else { '<hidden>' }):<hidden>@github.com)" $e.User $tok `
                "delete that github.com line from $p (other lines stay)" $rm
        }
    }
    foreach ($rel in '_netrc', '.netrc') {
        $p = Join-Path $UserHome $rel
        if (-not (Test-Path -LiteralPath $p)) { continue }
        foreach ($e in (Get-NetrcEntries (Get-Content -Raw -LiteralPath $p))) {
            $sv = $e.Secret.Reveal(); $sec = $e.Secret
            $rm = { Set-FileAtomic $p (Remove-NetrcGithub ([IO.File]::ReadAllText($p)) $sv) }.GetNewClosure()
            $tok = { $sec }.GetNewClosure()
            New-Finding 'netrc file' "$p, a github.com or default block, login $(if ($e.Login) { $e.Login } else { '<hidden>' }), password <hidden>" $e.Login $tok `
                "delete that 'machine github.com' block from $p (other machines stay)" $rm
        }
    }
    $cj = Join-Path $UserHome '.claude.json'
    if (Test-Path -LiteralPath $cj) {
        $json = [IO.File]::ReadAllText($cj)
        $found = try { @(Get-ClaudeJsonTokens $json) } catch { Write-Warning "Could not parse $cj ($($_.Exception.Message)); check it by hand for a GitHub token."; @() }
        foreach ($e in $found) {
            $sv = $e.Secret.Reveal(); $sec = $e.Secret
            $rm = { Set-FileAtomic $cj (([IO.File]::ReadAllText($cj)).Replace($sv, '')) }.GetNewClosure()
            $tok = { $sec }.GetNewClosure()
            New-Finding 'Claude config token' "$cj at $($e.Path)" $null $tok `
                "blank that value in $cj (rest of the file untouched; running Claude sessions rewrite this file, so it asks you to close them first, or prints the manual edit)" $rm
        }
    }
}

function Get-EnvFindings([scriptblock] $Reader) {
    $entries = @(if ($Reader) { Get-EnvTokenEntries $Reader } else { Get-EnvTokenEntries })
    $persistent = @($entries | Where-Object Scope -NE 'Process' | ForEach-Object Name)
    foreach ($e in $entries) {
        $n = $e.Name; $scope = $e.Scope; $sec = $e.Secret
        $tok = { $sec }.GetNewClosure()
        switch ($scope) {
            'Process' {
                # A process copy cannot be removed from the program that started this terminal, so it is never "removed".
                $plan = if ($n -in $persistent) { "an inherited copy of the user or machine variable $n; it is gone in a new terminal once that one is removed" }
                else { "close this terminal and check your PowerShell profile for $n (and for whatever started this terminal)" }
                New-Finding 'environment (process only)' "$n in this process's environment" $null $tok $plan $null -Manual
            }
            'User' {
                New-Finding 'environment (user, HKCU)' "$n in HKCU\Environment" $null $tok `
                    "[Environment]::SetEnvironmentVariable('$n', `$null, 'User')" `
                    { [Environment]::SetEnvironmentVariable($n, $null, 'User') }.GetNewClosure()
            }
            'Machine' {
                New-Finding 'environment (machine, HKLM)' "$n in HKLM\...\Session Manager\Environment" $null $tok `
                    "needs an administrator terminal: [Environment]::SetEnvironmentVariable('$n', `$null, 'Machine')" $null -Manual
            }
        }
    }
}

# Fills Login (from `gh api user` with the entry's token, else from the entry's own user name) and Basis.
function Resolve-Finding($F) {
    $tok = if ($F.GetToken) { & $F.GetToken }
    $viaApi = if ($tok) { Get-TokenLogin $tok }
    if ($viaApi) { $F.Login = $viaApi; $F.Basis = 'gh api user' }
    elseif ($F.NameLogin) { $F.Login = $F.NameLogin; $F.Basis = $(if ($tok) { "entry name only: GitHub rejected the token" } else { 'entry name only: the token could not be read' }) }
    else { $F.Basis = $(if ($tok) { 'GitHub rejected the token' } else { 'no login and the token could not be read' }) }
    if (-not $tok) { $F.Warn = 'could not read the token, so GitHub could not confirm who owns it; the login above is only the name on the entry. If in doubt, check it by hand.' }
    $F
}

function Get-AllFindings {
    $ghDirs = @(Get-GhConfigDirs)
    $ghUsers = @(foreach ($d in $ghDirs) { $p = Join-Path $d 'hosts.yml'; if (Test-Path -LiteralPath $p) { (Get-GhHostsInfo (Get-Content -Raw -LiteralPath $p)).Users } })
    $all = @()
    $all += Get-GhFindings $ghDirs
    $all += Get-CmdkeyFindings ((cmdkey /list 2>$null) | Out-String) $ghUsers
    $all += Get-FileFindings $HOME
    $all += Get-EnvFindings
    $all | ForEach-Object { Resolve-Finding $_ }
}

#endregion

# Dot-sourced (by scripts/tests): define the functions only.
if ($MyInvocation.InvocationName -eq '.') { return }

# No agent-shell check (ADR 0007): a real run needs a person to type yes and to sign in, so a non-interactive shell stops here.
if (-not $DryRun -and [Console]::IsInputRedirected) { throw 'Run this in an interactive terminal: it asks you to type yes and to sign in.' }
foreach ($tool in 'gh', 'cmdkey') { if (-not (Get-Command $tool -ErrorAction SilentlyContinue)) { throw "$tool is not on PATH." } }

function Get-AgentCheck {
    $login = gh api user --jq .login 2>$null
    if ($LASTEXITCODE -ne 0 -or -not $login) { return [pscustomobject]@{ Login = $null; Role = $null; Problem = 'gh is not signed in to github.com.' } }
    $login = "$login".Trim()
    $perm = (gh api "repos/$repo" --jq .permissions 2>$null) | ConvertFrom-Json
    $role = if ($perm) { Get-RepoRole $perm }
    $problem = if ($login -ieq $owner) { "gh is still signed in as $owner." }
    elseif (-not $role) { "$login cannot see ${repo}: accept the invitation from K3 in that account first." }
    elseif ($role -ne 'write') { "$login has the role '$role' on $repo; the agents' account must be 'write' (not maintain, not admin)." }
    [pscustomobject]@{ Login = $login; Role = $role; Problem = $problem }
}

Write-Host "K5: switch this laptop's GitHub credentials from $owner to the agents' account.$(if ($DryRun) { ' (dry run: nothing changes)' })"
Write-Host 'Looking up each credential (read-only; token values are never printed)...'
$findings = @(Get-AllFindings)
if (-not $findings) { Write-Host 'No GitHub credential found.' }
$n = 0
foreach ($f in $findings) {
    $n++
    $who = if ($f.Login) { $f.Login } else { 'unknown' }
    Write-Host ("  [{0}] {1}: {2}`n      login: {3} ({4})" -f $n, $f.Source, $f.Detail, $who, $f.Basis)
}
$mine = @($findings | Where-Object { $_.Login -ieq $owner })
$unknown = @($findings | Where-Object { -not $_.Login })
foreach ($u in $unknown) { Write-Warning "Login unknown for '$($u.Detail)': left alone; check it by hand." }
foreach ($w in @($findings | Where-Object { $_.Warn -and $_.Login })) { Write-Warning "$($w.Detail): $($w.Warn)" }

if ($mine) {
    Write-Host "`nBelonging to ${owner}; each is removed like this:"
    foreach ($f in $mine) { Write-Host "  - $($f.Detail)`n      $($f.Plan)" }
}
else { Write-Host "`nNothing of ${owner}'s is left on this laptop." }

if ($mine -and -not $DryRun) {
    $removable = @($mine | Where-Object { -not $_.Manual })
    if ($removable) {
        if ((Read-Host "`nType yes to remove the $($removable.Count) item(s) above (anything else cancels)") -ne 'yes') { Write-Host 'Nothing removed.'; exit 0 }
        # Running Claude sessions rewrite ~/.claude.json, so an edit made under them can be lost or can bring the token back.
        $cfg = @($removable | Where-Object Source -EQ 'Claude config token')
        if ($cfg) {
            $running = @(Get-Process -Name claude -ErrorAction SilentlyContinue).Count
            Write-Warning "Claude Code and the Claude desktop app rewrite ~/.claude.json while they run$(if ($running) { " ($running Claude process(es) are running now)" })."
            if ((Read-Host 'Close every Claude session, then type closed to edit that file now (anything else prints the manual edit instead)') -ne 'closed') {
                $skipClaude = $true
                foreach ($f in $cfg) { $f.Manual = $true; $f.Plan = "edit it yourself: open $($f.Detail -replace ' at .*$', ''), find the value at $($f.Detail -replace '^.* at ', ''), and delete the token text (keep the quotes)" }
                $removable = @($removable | Where-Object { $_ -notin $cfg })
            }
        }
        foreach ($f in $removable) {
            try { & $f.Remove; Write-Host "  removed: $($f.Detail)" }
            catch { Write-Warning "  FAILED: $($f.Detail): $($_.Exception.Message)" }
        }
    }
}
$manual = @($mine | Where-Object { $_.Manual })
if ($manual) {
    Write-Host "`nBy hand (this script does not, or cannot, change these; machine-wide variables need an administrator terminal):"
    foreach ($f in $manual) { Write-Host "  - $($f.Detail)`n      $($f.Plan)" }
}
if ($mine -and -not $DryRun) {
    $left = @(Get-AllFindings | Where-Object { $_.Login -ieq $owner -and -not $_.Manual -and -not ($skipClaude -and $_.Source -eq 'Claude config token') })
    if ($left) { Write-Warning "Still present: $($left.Detail -join '; ')"; exit 1 }
    Write-Host "Done: nothing of ${owner}'s is left, apart from anything listed above under 'By hand'."
}

Write-Host "`nSign in as the agents' account"
$now = Get-AgentCheck
if ($DryRun) {
    Write-Host "  Now: gh is $(if ($now.Login) { "signed in as $($now.Login) (role $($now.Role))" } else { 'not signed in' })."
    Write-Host '  A real run would start `gh auth login --hostname github.com` (you type everything), then check the account.'
}
else {
    if ($now.Login -and $now.Login -ine $owner) { Write-Host "  gh is already signed in as $($now.Login); skipping the sign-in." }
    else {
        Write-Host '  1. In your browser, sign in to github.com as the AGENTS'' account (a private window is easiest);'
        Write-Host '     the device or web step below signs in whichever account the browser shows.'
        Write-Host '  2. gh will ask questions: GitHub.com, HTTPS, "Login with a web browser". You type and approve everything.'
        Read-Host '  Press Enter to start gh auth login' | Out-Null
        gh auth login --hostname github.com
        if ($LASTEXITCODE -ne 0) { throw "gh auth login failed (exit $LASTEXITCODE)." }
        $now = Get-AgentCheck
    }
    if ($now.Problem) { Write-Warning $now.Problem; Write-Host 'Fix that and run this script again.'; exit 1 }
    Write-Host "  OK: gh is signed in as $($now.Login) with the role '$($now.Role)' on $repo."
}

Write-Host @"

Still by hand (the script cannot see or change these):
  - Claude sessions: reconnect the GitHub connector (claude.ai > Settings > Connectors > GitHub, and the GitHub
    plugin or MCP server in Claude Code, /mcp) while signed in to GitHub as the agents' account.
  - Cloud sessions (claude.ai/code): reconnect their GitHub access with the agents' account.
Then `news service trust-board` finds no admin credential on this laptop (its K5 check).
"@
