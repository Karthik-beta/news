// The checks in scripts/update-bureau.ps1 -Board (K11) and scripts/board-ruleset.ps1 (K4), ADR 0019 sections 5,
// 10.1 and 12. The scripts are dot-sourced, which defines their functions and runs nothing: no gh, no network,
// no install.
import { describe, expect, setDefaultTimeout, test } from "bun:test";
import { join } from "node:path";
import { root } from "../lib";

// Each case starts pwsh (about a second).
setDefaultTimeout(60_000);
const pwsh = Bun.which("pwsh");
const update = join(root, "scripts", "update-bureau.ps1");
const ruleset = join(root, "scripts", "board-ruleset.ps1");

/** Runs `body` after dot-sourcing `script`; returns stdout, or the error message when it throws. */
function ps(script: string, body: string): { ok: boolean; out: string } {
  const r = Bun.spawnSync([
    pwsh ?? "pwsh",
    "-NoProfile",
    "-NonInteractive",
    "-Command",
    `$ErrorActionPreference = 'Stop'; . '${script.replaceAll("'", "''")}'; try { ${body} } catch { Write-Output "ERR: $($_.Exception.Message)" }`,
  ]);
  const out = r.stdout.toString().trim();
  return { ok: !out.includes("ERR:"), out };
}

const repo = "Karthik-beta/news";
const base = `https://github.com/${repo}/releases/download`;
// The file board-release.yml publishes, for version 1.0.42.0.
const channel = (main = `Uri="${base}/board-v1.0.42.0/NewsBoard_1.0.42.0_x64.msix"`, extra = "", force = "false") =>
  `<?xml version="1.0" encoding="utf-8"?>
<AppInstaller xmlns="http://schemas.microsoft.com/appx/appinstaller/2021" Version="1.0.42.0" Uri="${base}/board-channel/NewsBoard.appinstaller">
  <MainPackage Name="News.Board" Publisher="CN=News Board Signing" Version="1.0.42.0" ProcessorArchitecture="x64" ${main} />
  ${extra}
  <UpdateSettings>
    <OnLaunch HoursBetweenUpdateChecks="0" ShowPrompt="false" UpdateBlocksActivation="false" />
    <AutomaticBackgroundTask />
    <ForceUpdateFromAnyVersion>${force}</ForceUpdateFromAnyVersion>
  </UpdateSettings>
</AppInstaller>`;
const here = (s: string) => `@'\n${s}\n'@`;
const A = "a".repeat(64);
const B = "B".repeat(64);

describe.skipIf(!pwsh)("update-bureau.ps1 -Board", () => {
  test("reads the release's own package from board-channel", () => {
    const r = ps(update, `Get-BoardChannelPackage ${here(channel())} '${repo}' | ConvertTo-Json -Compress`);
    expect(JSON.parse(r.out)).toEqual({
      Version: "1.0.42.0",
      Tag: "board-v1.0.42.0",
      Msix: "NewsBoard_1.0.42.0_x64.msix",
    });
  });

  test.each([
    ["another host", channel(`Uri="https://example.com/NewsBoard_1.0.42.0_x64.msix"`)],
    ["another release", channel(`Uri="${base}/board-v1.0.41.0/NewsBoard_1.0.42.0_x64.msix"`)],
    [
      "another repository",
      channel(`Uri="https://github.com/x/news/releases/download/board-v1.0.42.0/NewsBoard_1.0.42.0_x64.msix"`),
    ],
    [
      "an extra package",
      channel(
        undefined,
        `<OptionalPackages><Package Name="X" Publisher="CN=X" Version="1.0.0.0" Uri="${base}/x.msix" /></OptionalPackages>`,
      ),
    ],
    ["a forced downgrade", channel(undefined, "", "true")],
    ["not an App Installer file", "<Other />"],
  ])("refuses %s", (_, xml) => {
    const r = ps(update, `Get-BoardChannelPackage ${here(xml)} '${repo}'`);
    expect(r.out).toStartWith("ERR: Refusing");
  });

  test("reads the pins and refuses a missing or wrong pin file", () => {
    const pin = (json: string) =>
      `$f = Join-Path ([IO.Path]::GetTempPath()) "board-trust-$PID.json"; Set-Content -LiteralPath $f -Value '${json}'; ` +
      `try { (Get-BoardPins $f) -join ',' } finally { Remove-Item -LiteralPath $f }`;
    expect(ps(update, pin(`{"family": "News.Board_zm4e8vt6d8a7c", "signers_sha256": ["${A}", "${B}"]}`)).out).toBe(
      `${A},${B.toLowerCase()}`,
    );
    expect(ps(update, pin(`{"family": "Other_zm4e8vt6d8a7c", "signers_sha256": ["${A}"]}`)).out).toStartWith(
      "ERR: Refusing",
    );
    expect(ps(update, pin(`{"family": "News.Board_zm4e8vt6d8a7c", "signers_sha256": ["${A}", "zz"]}`)).out).toStartWith(
      "ERR: Refusing",
    );
    expect(ps(update, pin(`not json`)).out).toStartWith("ERR: Refusing");
    expect(ps(update, `Get-BoardPins (Join-Path ([IO.Path]::GetTempPath()) 'no-such-board-trust.json')`).out).toContain(
      "K9",
    );
  });

  test("installs only a valid signature by a pinned signer", () => {
    expect(ps(update, `Assert-BoardSigner '${A.toUpperCase()}' 'Valid' @('${A}'); 'ok'`).out).toBe("ok");
    expect(ps(update, `Assert-BoardSigner '${B}' 'Valid' @('${A}')`).out).toContain("has not pinned");
    expect(ps(update, `Assert-BoardSigner '${A}' 'HashMismatch' @('${A}')`).out).toContain("HashMismatch");
    expect(ps(update, `Assert-BoardSigner '' 'NotSigned' @('${A}')`).out).toContain("not signed");
  });
});

describe.skipIf(!pwsh)("board-ruleset.ps1", () => {
  test("a ruleset as wanted is unchanged, so a second run changes nothing", () => {
    // GitHub's reply carries more fields than the body sent; only the ones the script sets are compared.
    const r = ps(
      ruleset,
      `$cur = New-RulesetBody | ConvertTo-Json -Depth 10 | ConvertFrom-Json; ` +
        `$cur | Add-Member id 7; $cur | Add-Member source_type Repository; @(Get-RulesetChange $cur).Count`,
    );
    expect(r.out).toBe("0");
    expect(ps(ruleset, `@(Get-RulesetChange $null)[0]`).out).toStartWith("create ruleset");
  });

  test("a weakened ruleset is put back", () => {
    const r = ps(
      ruleset,
      `$cur = New-RulesetBody | ConvertTo-Json -Depth 10 | ConvertFrom-Json; ` +
        `$cur.bypass_actors = @([pscustomobject]@{ actor_id = 5; actor_type = 'RepositoryRole' }); ` +
        `$cur.rules[0].parameters.require_code_owner_review = $false; (Get-RulesetChange $cur) -join '|'`,
    );
    expect(r.out).toContain("bypass actor");
    expect(r.out).toContain("require_code_owner_review -> True");
  });

  test("the environment as GitHub reports it today needs every setting; as wanted, none", () => {
    // board-release as #172's first run left it (GET /environments/board-release, 1 Dec 2026).
    const today = `{"name":"board-release","can_admins_bypass":true,"protection_rules":[],"deployment_branch_policy":null}`;
    const done = JSON.stringify({
      name: "board-release",
      can_admins_bypass: false,
      protection_rules: [
        {
          type: "required_reviewers",
          prevent_self_review: true,
          reviewers: [{ type: "User", reviewer: { id: 80052122 } }],
        },
      ],
      deployment_branch_policy: { protected_branches: false, custom_branch_policies: true },
    });
    expect(ps(ruleset, `@(Get-EnvironmentChange ('${today}' | ConvertFrom-Json) 80052122).Count`).out).toBe("4");
    expect(ps(ruleset, `@(Get-EnvironmentChange ('${done}' | ConvertFrom-Json) 80052122).Count`).out).toBe("0");
    expect(ps(ruleset, `(Get-EnvironmentChange ('${done}' | ConvertFrom-Json) 1) -join '|'`).out).toContain("you only");
  });

  test("only main may deploy", () => {
    const change = (json: string) =>
      ps(ruleset, `$c = Get-BranchPolicyChange ('${json}' | ConvertFrom-Json); "$($c.Add) $(@($c.Remove).Count)"`).out;
    expect(change(`[]`)).toBe("True 0");
    expect(change(`[{"id":1,"name":"main","type":"branch"}]`)).toBe("False 0");
    expect(change(`[{"id":1,"name":"main","type":"branch"},{"id":2,"name":"*","type":"branch"}]`)).toBe("False 1");
  });
});
