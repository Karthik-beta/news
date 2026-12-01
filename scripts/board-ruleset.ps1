<#
.SYNOPSIS
  K4 (ADR 0019 section 5): protects main and the board-release environment. Karthik runs it himself, unelevated,
  with his own gh login (the repository admin). Agents never run it.

.DESCRIPTION
  Brings Karthik-beta/news to this state, changing only what differs. It prints every change first, then asks before
  applying (-DryRun only prints). Running it again changes nothing.
  - Ruleset "main: code owners" on refs/heads/main: a pull request that touches a path in .github/CODEOWNERS needs
    the code owner's approval, a new push dismisses earlier approvals, and nobody (admins included) can bypass it.
  - main's branch protection keeps "Board" among its required checks.
  - Environment board-release: you as the required reviewer, prevent self-review on, deployment branches main only,
    admins cannot bypass.

.EXAMPLE
  pwsh scripts\board-ruleset.ps1 -DryRun
.EXAMPLE
  pwsh scripts\board-ruleset.ps1
#>
[CmdletBinding()]
param(
    # Print the changes; apply nothing.
    [switch]$DryRun
)
#Requires -Version 7
$ErrorActionPreference = 'Stop'
$repo = 'Karthik-beta/news'
$owner = 'Karthik-beta'
$rulesetName = 'main: code owners'
$environment = 'board-release'

# The ruleset as it must be (the body of POST/PUT /repos/{repo}/rulesets).
function New-RulesetBody {
    @{
        name         = $rulesetName
        target       = 'branch'
        enforcement  = 'active'
        bypass_actors = @()
        conditions   = @{ ref_name = @{ include = @('refs/heads/main'); exclude = @() } }
        rules        = @(@{
                type       = 'pull_request'
                parameters = @{
                    required_approving_review_count   = 0
                    dismiss_stale_reviews_on_push     = $true
                    require_code_owner_review         = $true
                    require_last_push_approval        = $false
                    required_review_thread_resolution = $false
                }
            })
    }
}

# What differs between the current ruleset (GET /rulesets/{id}, or $null) and New-RulesetBody.
function Get-RulesetChange($Current) {
    if (-not $Current) { return @("create ruleset '$rulesetName': code-owner review on main, approvals dismissed by a new push, no bypass") }
    $out = @()
    if ($Current.enforcement -ne 'active') { $out += "ruleset '$rulesetName': enforcement $($Current.enforcement) -> active" }
    if (@($Current.bypass_actors).Count) { $out += "ruleset '$rulesetName': remove $(@($Current.bypass_actors).Count) bypass actor(s)" }
    if ((@($Current.conditions.ref_name.include) -join ',') -ne 'refs/heads/main' -or @($Current.conditions.ref_name.exclude).Count) {
        $out += "ruleset '$rulesetName': target refs/heads/main only"
    }
    $pr = @($Current.rules | Where-Object type -EQ 'pull_request')[0]
    $want = (New-RulesetBody).rules[0].parameters
    foreach ($k in $want.Keys | Sort-Object) {
        if (-not $pr -or $pr.parameters.$k -ne $want[$k]) { $out += "ruleset '$rulesetName': $k -> $($want[$k])" }
    }
    $out
}

# What differs between the current environment (GET /environments/{name}, or $null) and the one wanted.
function Get-EnvironmentChange($Current, [long] $ReviewerId) {
    if (-not $Current) { return @("create environment ${environment}: you as required reviewer, prevent self-review, main only, no admin bypass") }
    $out = @()
    $rule = @($Current.protection_rules | Where-Object type -EQ 'required_reviewers')[0]
    $ids = @($rule.reviewers | ForEach-Object { $_.reviewer.id })
    if ($ids.Count -ne 1 -or $ids[0] -ne $ReviewerId -or @($rule.reviewers)[0].type -ne 'User') { $out += "${environment}: required reviewer -> you only" }
    if ($rule.prevent_self_review -ne $true) { $out += "${environment}: prevent self-review -> on" }
    $policy = $Current.deployment_branch_policy
    if (-not $policy -or $policy.protected_branches -ne $false -or $policy.custom_branch_policies -ne $true) {
        $out += "${environment}: deployment branches -> selected branches"
    }
    if ($Current.can_admins_bypass -ne $false) { $out += "${environment}: admins can bypass -> off" }
    $out
}

# The branch policies to add and remove so that only main can deploy (GET .../deployment-branch-policies).
function Get-BranchPolicyChange($Policies) {
    $all = @($Policies | Where-Object { $_ })
    [pscustomobject]@{
        Add    = -not ($all | Where-Object { $_.name -ceq 'main' -and $_.type -eq 'branch' })
        Remove = @($all | Where-Object { -not ($_.name -ceq 'main' -and $_.type -eq 'branch') })
    }
}

# Dot-sourced (by scripts/tests): define the functions only.
if ($MyInvocation.InvocationName -eq '.') { return }

function Invoke-Gh([string[]] $Arguments, $Body) {
    $out = if ($null -ne $Body) { $Body | ConvertTo-Json -Depth 10 | gh api @Arguments --input - } else { gh api @Arguments }
    if ($LASTEXITCODE -ne 0) { throw "gh api $($Arguments -join ' ') failed (exit $LASTEXITCODE)." }
    if ($out) { $out | ConvertFrom-Json }
}

# Read without failing on a 404 (the thing does not exist yet).
function Get-Gh([string] $Path) {
    $out = gh api $Path 2>$null
    if ($LASTEXITCODE -ne 0) { return $null }
    $out | ConvertFrom-Json
}

$me = Invoke-Gh @('user')
if ($me.login -cne $owner) { throw "Run this with your own GitHub login ($owner); gh is signed in as $($me.login). Agents never run it." }
if (-not (Invoke-Gh @("repos/$repo")).permissions.admin) { throw "$owner has no admin rights on $repo through this gh login." }
if (-not (Get-Gh "repos/$repo/contents/.github/CODEOWNERS?ref=main")) {
    throw '.github/CODEOWNERS is not on main yet: merge the pull request that adds it first, or code-owner review has nothing to enforce.'
}

$summary = Get-Gh "repos/$repo/rulesets"
$id = @($summary | Where-Object name -CEQ $rulesetName)[0].id
$ruleset = if ($id) { Invoke-Gh @("repos/$repo/rulesets/$id") }
$changes = @(Get-RulesetChange $ruleset)

$protection = Invoke-Gh @("repos/$repo/branches/main/protection")
$addBoard = 'Board' -cnotin @($protection.required_status_checks.contexts)
if ($addBoard) { $changes += "main's branch protection: add the required check 'Board'" }

$envNow = Get-Gh "repos/$repo/environments/$environment"
$envChanges = @(Get-EnvironmentChange $envNow $me.id)
$changes += $envChanges
$policies = Get-BranchPolicyChange (Get-Gh "repos/$repo/environments/$environment/deployment-branch-policies").branch_policies
if ($policies.Add) { $changes += "${environment}: allow deployments from main" }
foreach ($p in $policies.Remove) { $changes += "${environment}: stop deployments from $($p.type) '$($p.name)'" }

if (-not $changes) { Write-Host 'Nothing to change: main and board-release are already protected.'; return }
Write-Host "Changes to ${repo}:"
$changes | ForEach-Object { Write-Host "  - $_" }
if ($DryRun) { Write-Host 'Dry run: nothing applied.'; return }
if ((Read-Host 'Apply these changes? (y/N)') -notmatch '^(y|yes)$') { Write-Host 'Nothing applied.'; return }

if (@(Get-RulesetChange $ruleset).Count) {
    if ($id) { Invoke-Gh @('--method', 'PUT', "repos/$repo/rulesets/$id") (New-RulesetBody) | Out-Null }
    else { Invoke-Gh @('--method', 'POST', "repos/$repo/rulesets") (New-RulesetBody) | Out-Null }
    Write-Host "Applied: ruleset '$rulesetName'."
}
if ($addBoard) {
    Invoke-Gh @('--method', 'POST', "repos/$repo/branches/main/protection/required_status_checks/contexts") @{ contexts = @('Board') } | Out-Null
    Write-Host "Applied: 'Board' is a required check."
}
if ($envChanges) {
    Invoke-Gh @('--method', 'PUT', "repos/$repo/environments/$environment") @{
        wait_timer               = 0
        prevent_self_review      = $true
        reviewers                = @(@{ type = 'User'; id = $me.id })
        deployment_branch_policy = @{ protected_branches = $false; custom_branch_policies = $true }
        can_admins_bypass        = $false
    } | Out-Null
    Write-Host "Applied: environment $environment."
}
foreach ($p in $policies.Remove) {
    Invoke-Gh @('--method', 'DELETE', "repos/$repo/environments/$environment/deployment-branch-policies/$($p.id)") | Out-Null
}
if ($policies.Add) {
    Invoke-Gh @('--method', 'POST', "repos/$repo/environments/$environment/deployment-branch-policies") @{ name = 'main'; type = 'branch' } | Out-Null
}
if ($policies.Add -or $policies.Remove) { Write-Host "Applied: only main deploys to $environment." }
Write-Host 'Done. Run it again to check: it should say there is nothing to change.'
