// The detection, parsing and removal parts of scripts/agent-identity.ps1 (K5, ADR 0019 section 5). The script is
// dot-sourced, which defines its functions and runs nothing: no gh, no Credential Manager, no network. Every
// credential here is a fake in a temporary folder; the "tokens" are made up at run time so no scanner sees one.
import { afterAll, beforeAll, describe, expect, setDefaultTimeout, test } from "bun:test";
import { mkdirSync, mkdtempSync, readdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { root } from "../lib";

// Each case starts pwsh (about a second).
setDefaultTimeout(60_000);
const pwsh = Bun.which("pwsh");
const script = join(root, "scripts", "agent-identity.ps1");

/** Runs `body` after dot-sourcing the script; returns stdout, or "ERR: ..." when it throws. */
function ps(body: string): string {
  const r = Bun.spawnSync([
    pwsh ?? "pwsh",
    "-NoProfile",
    "-NonInteractive",
    "-Command",
    `$ErrorActionPreference = 'Stop'; . '${script.replaceAll("'", "''")}'; try { ${body} } catch { Write-Output "ERR: $($_.Exception.Message)" }`,
  ]);
  return r.stdout.toString().trim();
}
const q = (s: string) => `'${s.replaceAll("'", "''")}'`;
const fake = (n: string) => `gh${"p_"}FAKE${n.repeat(14)}`;
const T = {
  karthikLine: fake("a"),
  agentLine: fake("b"),
  netrc: fake("c"),
  bearer: fake("d"),
  userField: fake("e"),
  shaped: fake("f"),
  app: fake("g"),
  netrcLogin: fake("h"),
};
const KEYED = "fake-keyed-value-e";

let home = "";
beforeAll(() => {
  home = mkdtempSync(join(tmpdir(), "agent-identity-test-"));
  mkdirSync(join(home, "gh"));
  writeFileSync(
    join(home, ".git-credentials"),
    [
      `https://Karthik-beta:${T.karthikLine}@github.com`,
      `https://agent-bot:${T.agentLine}@github.com`,
      "https://someone:pw@gitlab.com",
      "",
    ].join("\r\n"),
  );
  writeFileSync(
    join(home, "_netrc"),
    `machine gitlab.com login a password b\nmachine github.com\n  login Karthik-beta\n  password ${T.netrc}\nmachine example.com login c password d\n`,
  );
  writeFileSync(
    join(home, ".claude.json"),
    JSON.stringify({
      mcpServers: {
        github: { type: "http", headers: { Authorization: `Bearer ${T.bearer}` } },
        referenced: { env: { GITHUB_PERSONAL_ACCESS_TOKEN: "${GITHUB_PERSONAL_ACCESS_TOKEN}" } },
        keyed: { env: { GH_TOKEN: KEYED, OTHER: "kept" } },
      },
    }),
  );
});
afterAll(() => rmSync(home, { recursive: true, force: true }));

describe.skipIf(!pwsh)("agent-identity.ps1 detection", () => {
  test("gh hosts.yml: users, active user, plaintext token", () => {
    const keyring =
      "github.com:\n    git_protocol: https\n    users:\n        Karthik-beta:\n        agent-bot:\n    user: Karthik-beta\n";
    const legacy =
      "github.com:\n    oauth_token: abc\n    user: Karthik-beta\n    git_protocol: https\nghe.example.com:\n    user: other\n";
    const run = (t: string) => ps(`Get-GhHostsInfo ${q(t)} | ConvertTo-Json -Compress`);
    expect(JSON.parse(run(keyring))).toEqual({
      Users: ["Karthik-beta", "agent-bot"],
      Active: "Karthik-beta",
      PlainToken: false,
    });
    expect(JSON.parse(run(legacy))).toEqual({ Users: ["Karthik-beta"], Active: "Karthik-beta", PlainToken: true });
    expect(JSON.parse(run(""))).toEqual({ Users: [], Active: null, PlainToken: false });
  });

  test("Credential Manager: GCM entries and gh's keyring entry, nothing else", () => {
    const list = [
      "Currently stored credentials:",
      "",
      "    Target: LegacyGeneric:target=git:https://github.com",
      "    Type: Generic",
      "    User: Karthik-beta",
      "",
      "    Target: LegacyGeneric:target=git:https://agent-bot@github.com",
      "    Type: Generic",
      "    User: agent-bot",
      "",
      "    Target: LegacyGeneric:target=git:https://gitlab.com",
      "    User: x",
      "",
      "    Target: LegacyGeneric:target=gh:github.com:Karthik-beta",
      "    User: Karthik-beta",
      "",
      "    Target: LegacyGeneric:target=gh:github.com:orphan",
      "    User: orphan",
    ].join("\r\n");
    const out = ps(
      `Get-CmdkeyFindings ${q(list)} @('Karthik-beta') | ForEach-Object { "$($_.Source)|$($_.NameLogin)|$($_.Plan)" }`,
    ).split(/\r?\n/);
    expect(out).toEqual([
      "Git Credential Manager|Karthik-beta|cmdkey /delete:git:https://github.com",
      "Git Credential Manager|agent-bot|cmdkey /delete:git:https://agent-bot@github.com",
      "gh keyring|orphan|cmdkey /delete:gh:github.com:orphan",
    ]);
  });

  test("files: every credential is found with its login, and no token value is shown", () => {
    const out = ps(
      `Get-FileFindings ${q(home)} | ForEach-Object { "$($_.Source)|$($_.NameLogin)" }; ` +
        `Get-FileFindings ${q(home)} | Out-String; Get-FileFindings ${q(home)} | ConvertTo-Json -Depth 3 -WarningAction SilentlyContinue`,
    );
    expect(out.split(/\r?\n/).slice(0, 5)).toEqual([
      "git-credentials file|Karthik-beta",
      "git-credentials file|agent-bot",
      "netrc file|Karthik-beta",
      "Claude config token|",
      "Claude config token|",
    ]);
    for (const secret of [...Object.values(T), KEYED]) expect(out).not.toContain(secret);
    expect(out).toContain("<hidden>");
  });

  test("a token in the claude config is found by name or shape, but not an ${ENV} reference", () => {
    const paths = ps(
      `Get-ClaudeJsonTokens ([IO.File]::ReadAllText(${q(join(home, ".claude.json"))})) | ForEach-Object { $_.Path }`,
    );
    expect(paths.split(/\r?\n/).sort()).toEqual([
      ".mcpServers.github.headers.Authorization",
      ".mcpServers.keyed.env.GH_TOKEN",
    ]);
  });

  test("covers what trust-board's K5 reads: api.github.com, a netrc default block, targets with a path", () => {
    const netrc =
      "machine gitlab.com login a password b\ndefault login dflt password dpw\nmachine api.github.com login g password gpw\n";
    expect(ps(`Get-NetrcEntries ${q(netrc)} | ForEach-Object { $_.Login }`).split(/\r?\n/)).toEqual(["dflt", "g"]);
    const creds = "HTTPS://u:p@GitHub.com\nhttps://v:q@api.github.com/x\nhttps://w:r@github.com.evil.example\n";
    expect(ps(`Get-GitCredentialsEntries ${q(creds)} | ForEach-Object { $_.User }`).split(/\r?\n/)).toEqual(["u", "v"]);
    const cm =
      "Target: LegacyGeneric:target=git:https://github.com/\nUser: a\nTarget: LegacyGeneric:target=gh:github.com:\nUser: b\n";
    expect(ps(`Get-CmdkeyFindings ${q(cm)} | ForEach-Object { $_.NameLogin }`).split(/\r?\n/)).toEqual(["a", "b"]);
  });

  test("environment tokens are read per scope through the reader", () => {
    const out = ps(
      `$r = { param($n, $s) if ($n -eq 'GH_TOKEN' -and $s -eq 'User') { 'x1' } elseif ($n -eq 'GITHUB_PERSONAL_ACCESS_TOKEN' -and $s -eq 'Machine') { 'x2' } }; ` +
        `Get-EnvFindings $r | ForEach-Object { "$($_.Source)|$($_.Detail)|$($_.Manual)" }`,
    ).split(/\r?\n/);
    expect(out).toEqual([
      "environment (user, HKCU)|GH_TOKEN in HKCU\\Environment|False",
      "environment (machine, HKLM)|GITHUB_PERSONAL_ACCESS_TOKEN in HKLM\\...\\Session Manager\\Environment|True",
    ]);
  });

  test("a token in the user field is the secret, with no user name", () => {
    const creds = `https://${T.userField}:x-oauth-basic@github.com\nhttps://${T.shaped}:pw@github.com\nhttps://x-access-token:${T.app}@github.com\n`;
    expect(
      ps(`Get-GitCredentialsEntries ${q(creds)} | ForEach-Object { "$($_.User)|$($_.Secret.Reveal())" }`).split(
        /\r?\n/,
      ),
    ).toEqual([`|${T.userField}`, `|${T.shaped}`, `|${T.app}`]);
    const netrc = `machine github.com login ${T.netrcLogin} password x-oauth-basic\nmachine gitlab.com login a password b\n`;
    expect(ps(`Get-NetrcEntries ${q(netrc)} | ForEach-Object { "$($_.Login)|$($_.Secret.Reveal())" }`)).toBe(
      `|${T.netrcLogin}`,
    );
  });

  test("in a netrc, default counts only as the keyword that starts a block, never as a value", () => {
    const netrc =
      "machine gitlab.com login default password b\nmachine example.com account default login c password d\n";
    expect(ps(`@(Get-NetrcEntries ${q(netrc)}).Count`)).toBe("0");
    expect(ps(`@(Get-NetrcEntries ${q(`${netrc}default login z password dflt\n`)}).Count`)).toBe("1");
  });

  test("a token only in this process is a manual step, never removed", () => {
    const out = ps(
      `$r = { param($n, $s) if ($n -eq 'GH_TOKEN' -and $s -eq 'Process') { 'x1' } elseif ($n -eq 'GITHUB_TOKEN' -and $s -ne 'Machine') { 'x2' } };` +
        `Get-EnvFindings $r | ForEach-Object { "$($_.Manual)|$($_.Plan)" }`,
    ).split(/\r?\n/);
    expect(out).toEqual([
      "True|close this terminal and check your PowerShell profile for GH_TOKEN (and for whatever started this terminal)",
      "True|an inherited copy of the user or machine variable GITHUB_TOKEN; it is gone in a new terminal once that one is removed",
      "False|[Environment]::SetEnvironmentVariable('GITHUB_TOKEN', $null, 'User')",
    ]);
  });

  test("every gh config folder gets its own finding; an extra one is reached through GH_CONFIG_DIR", () => {
    const a = join(home, "gh");
    const b = join(home, "gh2");
    mkdirSync(b, { recursive: true });
    writeFileSync(join(b, "hosts.yml"), "github.com:\n    users:\n        Karthik-beta:\n    user: Karthik-beta\n");
    writeFileSync(join(a, "hosts.yml"), "github.com:\n    users:\n        Karthik-beta:\n    user: Karthik-beta\n");
    const plans = ps(`Get-GhFindings @(${q(a)}, ${q(b)}) | ForEach-Object { $_.Plan }`).split(/\r?\n/);
    expect(plans).toEqual([
      "gh auth logout --hostname github.com --user Karthik-beta",
      `$env:GH_CONFIG_DIR='${b}'; gh auth logout --hostname github.com --user Karthik-beta`,
    ]);
  });

  test("a Credential Manager blob is read as UTF-8 or UTF-16", () => {
    expect(ps(`(ConvertFrom-CredBlob ([Text.Encoding]::UTF8.GetBytes('tok-8'))).Reveal()`)).toBe("tok-8");
    expect(ps(`(ConvertFrom-CredBlob ([Text.Encoding]::Unicode.GetBytes('tok-16'))).Reveal()`)).toBe("tok-16");
    expect(ps(`$null -eq (ConvertFrom-CredBlob ([byte[]]@()))`)).toBe("True");
  });

  test("the repository role comes from the permissions object", () => {
    const role = (p: string) => ps(`Get-RepoRole ('${p}' | ConvertFrom-Json)`);
    expect(role('{"admin":true,"maintain":true,"push":true,"triage":true,"pull":true}')).toBe("admin");
    expect(role('{"admin":false,"maintain":true,"push":true,"triage":true,"pull":true}')).toBe("maintain");
    expect(role('{"admin":false,"maintain":false,"push":true,"triage":true,"pull":true}')).toBe("write");
    expect(role('{"admin":false,"maintain":false,"push":false,"triage":false,"pull":true}')).toBe("read");
  });

  test("a Secret never prints", () => {
    expect(ps(`$s = [Secret]::new('shh'); "$s|$($s.ToString())|$($s.Reveal())"`)).toBe("<hidden>|<hidden>|shh");
  });
});

describe.skipIf(!pwsh)("agent-identity.ps1 removal", () => {
  test("removes only the given secret's entries and leaves the rest of each file", () => {
    const dir = mkdtempSync(join(tmpdir(), "agent-identity-rm-"));
    try {
      for (const f of [".git-credentials", "_netrc", ".claude.json"]) {
        writeFileSync(join(dir, f), readFileSync(join(home, f)));
      }
      // Run every Remove that belongs to Karthik-beta (the claude config ones carry no name, so all of them).
      ps(
        `Get-FileFindings ${q(dir)} | Where-Object { -not $_.NameLogin -or $_.NameLogin -eq 'Karthik-beta' } | ForEach-Object { & $_.Remove }`,
      );
      const creds = readFileSync(join(dir, ".git-credentials"), "utf8");
      expect(creds).not.toContain(T.karthikLine);
      expect(creds).toContain(`https://agent-bot:${T.agentLine}@github.com`);
      expect(creds).toContain("https://someone:pw@gitlab.com");
      const netrc = readFileSync(join(dir, "_netrc"), "utf8");
      expect(netrc).not.toContain(T.netrc);
      expect(netrc).not.toContain("Karthik-beta");
      expect(netrc).toContain("machine gitlab.com login a password b");
      expect(netrc).toContain("machine example.com login c password d");
      const claude = readFileSync(join(dir, ".claude.json"), "utf8");
      expect(claude).not.toContain(T.bearer);
      expect(claude).not.toContain(KEYED);
      const json = JSON.parse(claude);
      expect(json.mcpServers.keyed.env.OTHER).toBe("kept");
      expect(json.mcpServers.referenced.env.GITHUB_PERSONAL_ACCESS_TOKEN).toBe("${GITHUB_PERSONAL_ACCESS_TOKEN}");
      // Second pass: nothing of ours is left, so a re-run finds only the agent's line.
      const again = ps(`Get-FileFindings ${q(dir)} | ForEach-Object { "$($_.Source)|$($_.NameLogin)" }`);
      expect(again).toBe("git-credentials file|agent-bot");
    } finally {
      rmSync(dir, { recursive: true, force: true });
    }
  });

  test("a token in the user field is hidden, matched by its token and removed, leaving no temp file", () => {
    const dir = mkdtempSync(join(tmpdir(), "agent-identity-rm2-"));
    try {
      writeFileSync(
        join(dir, ".git-credentials"),
        `https://${T.userField}:x-oauth-basic@github.com\r\nhttps://agent-bot:${T.agentLine}@github.com\r\n`,
      );
      writeFileSync(
        join(dir, "_netrc"),
        `machine github.com login ${T.netrcLogin} password x-oauth-basic\nmachine gitlab.com login a password b\n`,
      );
      const shown = ps(`Get-FileFindings ${q(dir)} | Out-String`);
      expect(shown).toContain("<hidden>");
      for (const secret of [T.userField, T.netrcLogin]) expect(shown).not.toContain(secret);
      // Each finding carries a token (so `gh api user` can name its owner) and no user name.
      expect(
        ps(`Get-FileFindings ${q(dir)} | ForEach-Object { "$([bool]$_.GetToken)|$($_.NameLogin)" }`).split(/\r?\n/),
      ).toEqual(["True|", "True|agent-bot", "True|"]);
      ps(`Get-FileFindings ${q(dir)} | Where-Object { -not $_.NameLogin } | ForEach-Object { & $_.Remove }`);
      expect(readFileSync(join(dir, ".git-credentials"), "utf8")).toBe(
        `https://agent-bot:${T.agentLine}@github.com\r\n`,
      );
      expect(readFileSync(join(dir, "_netrc"), "utf8")).toBe("machine gitlab.com login a password b\n");
      expect(readdirSync(dir).sort()).toEqual([".git-credentials", "_netrc"]);
    } finally {
      rmSync(dir, { recursive: true, force: true });
    }
  });
});
