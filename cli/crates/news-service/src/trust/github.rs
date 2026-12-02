//! `trust-board`'s GitHub part (ADR 0019 §5 steps 1–3 and 5): Karthik's device-flow sign-in to the
//! "News signing setup" app, the app, K4 and K5 checks, and the upload of the sealed PFX, its
//! password and the pin to the `board-release` environment.
//!
//! Every request goes through [`Http`]; the real one ([`GitHubHttp`]) is the §9.5 client
//! (`keyed_client`: no proxy, bundled webpki roots, same-host https redirects only) behind a host
//! allow-list of `github.com` and `api.github.com`. Tokens live in [`Zeroizing`] buffers only.

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD as B64;
use news_core::NewsError;
use serde_json::{Value, json};
use std::time::Duration;
use zeroize::Zeroizing;

pub const OWNER: &str = "Karthik-beta";
pub const REPO: &str = "news";
pub const ENVIRONMENT: &str = "board-release";
pub const PFX_SECRET: &str = "BOARD_SIGNING_PFX";
pub const PASSWORD_SECRET: &str = "BOARD_SIGNING_PFX_PASSWORD";
pub const PIN_VARIABLE: &str = "BOARD_SIGNER_SHA256";
pub const K5_REFUSAL: &str = "switch the laptop to the agents' account first (K5)";

const API: &str = "https://api.github.com";
const DEVICE_CODE_URL: &str = "https://github.com/login/device/code";
const TOKEN_URL: &str = "https://github.com/login/oauth/access_token";
const DEVICE_GRANT: &str = "urn:ietf:params:oauth:grant-type:device_code";
const ALLOWED_HOSTS: [&str; 2] = ["github.com", "api.github.com"];

/// Exactly what the signing-setup app may do; `contents: read` is allowed beside them (§5 step 1,
/// "if S6 finds the CODEOWNERS read needs it").
const APP_PERMISSIONS: [(&str, &str); 3] = [
    ("environments", "write"),
    ("actions", "read"),
    ("metadata", "read"),
];
const OPTIONAL_PERMISSION: (&str, &str) = ("contents", "read");

/// What `.github/CODEOWNERS` on `main` must give to Karthik alone (§5, "The identity split"):
/// folders and files, without a leading `/`.
pub const OWNED_PATHS: [&str; 11] = [
    ".github",
    "board/signing",
    "board/packaging",
    "cli/crates/news-win",
    "cli/crates/news-hotline",
    "scripts/update-bureau.ps1",
    "cli/crates/news-service/src/trust.rs",
    "cli/crates/news-service/src/trust",
    "cli/crates/news-wire/src/runner.rs",
    "cli/crates/news-service/src/vault.rs",
    "cli/crates/news-service/src/install.rs",
];

/// The environment variables `gh`, git and the GitHub MCP server read a GitHub token from (K5).
pub const TOKEN_VARIABLES: [&str; 4] = [
    "GH_TOKEN",
    "GITHUB_TOKEN",
    "GH_ENTERPRISE_TOKEN",
    "GITHUB_PERSONAL_ACCESS_TOKEN",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Method {
    Get,
    Post,
    Put,
    Patch,
}

pub enum Body<'a> {
    Empty,
    Json(Value),
    Form(&'a [(&'a str, &'a str)]),
}

pub struct Reply {
    pub status: u16,
    /// Zeroed when dropped: the token response carries the token.
    pub body: Zeroizing<Vec<u8>>,
}

impl Reply {
    fn json(&self) -> Value {
        serde_json::from_slice(&self.body).unwrap_or(Value::Null)
    }
    fn ok(&self) -> bool {
        (200..300).contains(&self.status)
    }
}

/// One HTTP exchange with GitHub, and the pause between device-flow polls.
#[allow(async_fn_in_trait)]
pub trait Http {
    async fn send(
        &self,
        method: Method,
        url: &str,
        token: Option<&str>,
        body: Body<'_>,
    ) -> Result<Reply, String>;
    async fn wait(&self, seconds: u64);
}

/// The real client: the §9.5 builder, with GitHub's hosts as the allow-list.
pub struct GitHubHttp {
    client: reqwest::Client,
}

impl GitHubHttp {
    pub fn new() -> Result<Self, NewsError> {
        let client = news_wire::runner::keyed_client()
            .connect_timeout(Duration::from_secs(10))
            .timeout(Duration::from_secs(60))
            .build()
            .map_err(|e| NewsError::internal(format!("cannot build the GitHub client: {e}")))?;
        Ok(Self { client })
    }
}

/// `url` when it is https to an allowed host on the default port with no userinfo, else `None`.
/// Checked before every request; redirects are same-host only (`keyed_client`), so they stay inside.
pub fn allowed(url: &str) -> Option<reqwest::Url> {
    let u = reqwest::Url::parse(url).ok()?;
    let ok = u.scheme() == "https"
        && u.port().is_none()
        && u.username().is_empty()
        && u.password().is_none()
        && u.host_str().is_some_and(|h| ALLOWED_HOSTS.contains(&h));
    ok.then_some(u)
}

impl Http for GitHubHttp {
    async fn send(
        &self,
        method: Method,
        url: &str,
        token: Option<&str>,
        body: Body<'_>,
    ) -> Result<Reply, String> {
        let u = allowed(url).ok_or_else(|| {
            format!("refused a request to {url}: only https to github.com and api.github.com")
        })?;
        let api = u.host_str() == Some("api.github.com");
        let m = match method {
            Method::Get => reqwest::Method::GET,
            Method::Post => reqwest::Method::POST,
            Method::Put => reqwest::Method::PUT,
            Method::Patch => reqwest::Method::PATCH,
        };
        use reqwest::header::{ACCEPT, CONTENT_TYPE, USER_AGENT};
        let mut r = self
            .client
            .request(m, u)
            .header(USER_AGENT, "news-trust-board")
            .header(
                ACCEPT,
                if api {
                    "application/vnd.github+json"
                } else {
                    "application/json"
                },
            );
        if api {
            r = r.header("X-GitHub-Api-Version", "2022-11-28");
        }
        if let Some(t) = token {
            r = r.bearer_auth(t);
        }
        r = match body {
            Body::Empty => r,
            Body::Json(v) => r
                .header(CONTENT_TYPE, "application/json")
                .body(v.to_string()),
            Body::Form(f) => r
                .header(CONTENT_TYPE, "application/x-www-form-urlencoded")
                .body(form(f).as_bytes().to_vec()),
        };
        let resp = r.send().await.map_err(|e| e.without_url().to_string())?;
        let status = resp.status().as_u16();
        let bytes = resp
            .bytes()
            .await
            .map_err(|e| e.without_url().to_string())?;
        Ok(Reply {
            status,
            body: Zeroizing::new(bytes.to_vec()),
        })
    }

    async fn wait(&self, seconds: u64) {
        tokio::time::sleep(Duration::from_secs(seconds)).await;
    }
}

/// `application/x-www-form-urlencoded`, every byte outside the unreserved set percent-encoded.
fn form(pairs: &[(&str, &str)]) -> Zeroizing<String> {
    let enc = |s: &str| -> String {
        s.bytes()
            .map(|b| {
                if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.' | b'_' | b'~') {
                    (b as char).to_string()
                } else {
                    format!("%{b:02X}")
                }
            })
            .collect()
    };
    Zeroizing::new(
        pairs
            .iter()
            .map(|(k, v)| format!("{}={}", enc(k), enc(v)))
            .collect::<Vec<_>>()
            .join("&"),
    )
}

fn message(v: &Value) -> String {
    let m = v["message"]
        .as_str()
        .or(v["error_description"].as_str())
        .or(v["error"].as_str())
        .unwrap_or("no message");
    m.chars().take(200).collect()
}

fn net(what: &str) -> impl Fn(String) -> NewsError + '_ {
    move |e| NewsError::upstream(format!("GitHub ({what}): {e}"))
}

/// A GitHub login: letters, digits and `-`, at most 39 (so it is safe in a URL path).
fn is_login(s: &str) -> bool {
    (1..=39).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
}

async fn get_json<H: Http>(h: &H, token: &str, path: &str) -> Result<Option<Value>, NewsError> {
    let r = h
        .send(
            Method::Get,
            &format!("{API}{path}"),
            Some(token),
            Body::Empty,
        )
        .await
        .map_err(net(path))?;
    match r.status {
        200..=299 => Ok(Some(r.json())),
        404 => Ok(None),
        s => Err(NewsError::upstream(format!(
            "GitHub {path} answered {s}: {}",
            message(&r.json())
        ))),
    }
}

/// A string field moved out of a parsed reply (not copied), so the only copy is zeroized on drop.
fn take_str(v: &mut Value, key: &str) -> Option<Zeroizing<String>> {
    match v.as_object_mut()?.remove(key)? {
        Value::String(s) => Some(Zeroizing::new(s)),
        _ => None,
    }
}

// ---- 1. Device-flow sign-in --------------------------------------------------------------------

/// A GitHub App client ID (`Iv1.…`, `Iv23…`): letters, digits and `.`.
pub fn is_client_id(s: &str) -> bool {
    (1..=64).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'.')
}

/// Karthik's user token for the app, by the OAuth device flow. `say` shows him the code.
pub async fn sign_in<H: Http>(
    h: &H,
    client_id: &str,
    say: &mut dyn FnMut(&str),
) -> Result<Zeroizing<String>, NewsError> {
    if !is_client_id(client_id) {
        return Err(NewsError::usage(
            "--github-app takes the signing-setup app's Client ID (letters, digits and dots)",
        ));
    }
    let r = h
        .send(
            Method::Post,
            DEVICE_CODE_URL,
            None,
            Body::Form(&[("client_id", client_id)]),
        )
        .await
        .map_err(net("device code"))?;
    let mut v = r.json();
    let device_code = match take_str(&mut v, "device_code") {
        Some(s) if r.ok() && !s.is_empty() => s,
        _ => {
            return Err(NewsError::upstream(format!(
                "GitHub did not start the device flow ({}): {}",
                r.status,
                message(&v)
            ))
            .with_hint(
                "check the Client ID and that the app has \"Enable Device Flow\" ticked (K7)",
            ));
        }
    };
    // Shown in the terminal, so only the characters GitHub uses for it.
    let user_code = v["user_code"]
        .as_str()
        .filter(|c| {
            (1..=16).contains(&c.len()) && c.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
        })
        .ok_or_else(|| NewsError::upstream("GitHub sent no usable device code"))?;
    let mut interval = v["interval"].as_u64().unwrap_or(5).clamp(1, 60);
    let expires = v["expires_in"].as_u64().unwrap_or(900).min(900);
    say(&format!(
        "On your phone (not this laptop's browser), open https://github.com/login/device and enter \
         {user_code}. Approve it only for a trust-board run you started yourself."
    ));
    let mut waited = 0;
    loop {
        if waited >= expires {
            return Err(NewsError::precondition(
                "the device code expired before it was approved; run trust-board again",
            ));
        }
        h.wait(interval).await;
        waited += interval;
        let r = h
            .send(
                Method::Post,
                TOKEN_URL,
                None,
                Body::Form(&[
                    ("client_id", client_id),
                    ("device_code", device_code.as_str()),
                    ("grant_type", DEVICE_GRANT),
                ]),
            )
            .await
            .map_err(net("device token"))?;
        let mut v = r.json();
        drop(take_str(&mut v, "refresh_token"));
        if let Some(t) = take_str(&mut v, "access_token").filter(|t| !t.is_empty()) {
            return Ok(t);
        }
        match v["error"].as_str() {
            Some("authorization_pending") => {}
            Some("slow_down") => {
                interval = v["interval"].as_u64().unwrap_or(interval + 5).clamp(1, 60);
            }
            Some("expired_token") => {
                return Err(NewsError::precondition(
                    "the device code expired before it was approved; run trust-board again",
                ));
            }
            Some("access_denied") => {
                return Err(NewsError::precondition(
                    "the sign-in was declined on GitHub",
                ));
            }
            _ => {
                return Err(NewsError::upstream(format!(
                    "GitHub refused the device-flow token ({}): {}",
                    r.status,
                    message(&v)
                )));
            }
        }
    }
}

// ---- 2. The app ---------------------------------------------------------------------------------

/// The token is Karthik's, and the app is installed once, on `news` only, with exactly its
/// permissions.
pub async fn check_app<H: Http>(h: &H, token: &str, client_id: &str) -> Result<(), NewsError> {
    let app = |what: String| {
        NewsError::precondition(format!("the signing-setup app is not as K7 sets it up: {what}"))
            .with_hint("install it on your own account, Only select repositories › news, with Environments write, Actions read and Metadata read only")
    };
    let me = get_json(h, token, "/user").await?.unwrap_or_default();
    let login = me["login"].as_str().unwrap_or("");
    if !login.eq_ignore_ascii_case(OWNER) {
        return Err(NewsError::precondition(format!(
            "the device code was approved by {login:?}, not {OWNER}; sign in with your own account"
        )));
    }
    let v = get_json(h, token, "/user/installations")
        .await?
        .unwrap_or_default();
    let list = v["installations"].as_array().cloned().unwrap_or_default();
    let total = v["total_count"].as_u64().unwrap_or(list.len() as u64);
    let [i] = list.as_slice() else {
        return Err(app(format!("{} installations, not one", list.len())));
    };
    if total != 1 {
        return Err(app(format!("{total} installations, not one")));
    }
    if i["client_id"].as_str() != Some(client_id) {
        return Err(app(
            "the installation is not this app's (its client_id differs or is missing)".into(),
        ));
    }
    if !i["account"]["login"]
        .as_str()
        .is_some_and(|a| a.eq_ignore_ascii_case(OWNER))
    {
        return Err(app(format!("it is not installed on {OWNER}")));
    }
    if i["repository_selection"] != "selected" {
        return Err(app(
            "it is installed on all repositories, not selected ones".into(),
        ));
    }
    let perms = i["permissions"].as_object().cloned().unwrap_or_default();
    for (k, want) in APP_PERMISSIONS {
        if perms.get(k).and_then(Value::as_str) != Some(want) {
            return Err(app(format!("{k} is not {want}")));
        }
    }
    if let Some((k, v)) = perms.iter().find(|(k, v)| {
        let pair = (k.as_str(), v.as_str().unwrap_or(""));
        !APP_PERMISSIONS.contains(&pair) && pair != OPTIONAL_PERMISSION
    }) {
        return Err(app(format!(
            "it also has {k}: {}",
            v.as_str().unwrap_or("?")
        )));
    }
    let id = i["id"]
        .as_u64()
        .ok_or_else(|| app("no installation id".into()))?;
    let repos = get_json(h, token, &format!("/user/installations/{id}/repositories"))
        .await?
        .unwrap_or_default();
    let names: Vec<&str> = repos["repositories"]
        .as_array()
        .map(|a| a.iter().filter_map(|r| r["full_name"].as_str()).collect())
        .unwrap_or_default();
    let full = format!("{OWNER}/{REPO}");
    if names.len() != 1
        || repos["total_count"].as_u64().unwrap_or(1) != 1
        || !names[0].eq_ignore_ascii_case(&full)
    {
        return Err(app(format!(
            "it must reach {full} only, not {}",
            names.join(", ")
        )));
    }
    Ok(())
}

// ---- 3. K4 and K5 -------------------------------------------------------------------------------

/// The rules on `main`, CODEOWNERS and the `board-release` environment are as K4 sets them.
/// Returns the ids of the rulesets that require code-owner review, for [`confirm_no_bypass`].
pub async fn check_k4<H: Http>(h: &H, token: &str) -> Result<Vec<u64>, NewsError> {
    let k4 = |what: String| {
        NewsError::precondition(format!("K4 is not in force: {what}")).with_hint(
            "run `pwsh scripts/board-ruleset.ps1` with your own login (K4), then trust-board again",
        )
    };
    let repo = format!("/repos/{OWNER}/{REPO}");
    let rules = get_json(h, token, &format!("{repo}/rules/branches/main"))
        .await?
        .unwrap_or_default();
    let code_owner_rules: Vec<&Value> = rules
        .as_array()
        .map(|a| {
            a.iter()
                .filter(|r| {
                    r["type"] == "pull_request"
                        && r["parameters"]["require_code_owner_review"] == true
                })
                .collect()
        })
        .unwrap_or_default();
    if code_owner_rules.is_empty() {
        return Err(k4(
            "the rules on main do not require code-owner review".into()
        ));
    }
    let mut rulesets: Vec<u64> = code_owner_rules
        .iter()
        .map(|r| r["ruleset_id"].as_u64())
        .collect::<Option<_>>()
        .ok_or_else(|| k4("a code-owner rule on main names no ruleset".into()))?;
    rulesets.sort_unstable();
    rulesets.dedup();
    let c = get_json(
        h,
        token,
        &format!("{repo}/contents/.github/CODEOWNERS?ref=main"),
    )
    .await?
    .ok_or_else(|| k4(".github/CODEOWNERS is not on main".into()))?;
    let b64: String = c["content"]
        .as_str()
        .unwrap_or("")
        .chars()
        .filter(|ch| !ch.is_ascii_whitespace())
        .collect();
    let text = B64
        .decode(b64)
        .ok()
        .and_then(|b| String::from_utf8(b).ok())
        .ok_or_else(|| k4("cannot read .github/CODEOWNERS".into()))?;
    if let Some(p) = codeowners_gap(&text, OWNER) {
        return Err(k4(format!(
            ".github/CODEOWNERS does not give {p} to @{OWNER} alone"
        )));
    }
    let env = get_json(h, token, &format!("{repo}/environments/{ENVIRONMENT}"))
        .await?
        .ok_or_else(|| k4(format!("the {ENVIRONMENT} environment does not exist")))?;
    let rules = env["protection_rules"]
        .as_array()
        .cloned()
        .unwrap_or_default();
    let reviewers = rules.iter().find(|r| r["type"] == "required_reviewers");
    let only_karthik = reviewers.is_some_and(|r| {
        r["reviewers"].as_array().is_some_and(|a| {
            a.len() == 1
                && a[0]["type"] == "User"
                && a[0]["reviewer"]["login"]
                    .as_str()
                    .is_some_and(|l| l.eq_ignore_ascii_case(OWNER))
        })
    });
    if !only_karthik {
        return Err(k4(format!(
            "{ENVIRONMENT}'s required reviewer is not {OWNER} alone"
        )));
    }
    if !reviewers.is_some_and(|r| r["prevent_self_review"] == true) {
        return Err(k4(format!("{ENVIRONMENT} does not prevent self-review")));
    }
    if env["can_admins_bypass"] != false {
        return Err(k4(format!("admins can bypass {ENVIRONMENT}'s rules")));
    }
    let policy = &env["deployment_branch_policy"];
    let custom = policy["custom_branch_policies"] == true && policy["protected_branches"] == false;
    let main_only = custom && {
        let p = get_json(
            h,
            token,
            &format!("{repo}/environments/{ENVIRONMENT}/deployment-branch-policies"),
        )
        .await?
        .unwrap_or_default();
        p["branch_policies"]
            .as_array()
            .is_some_and(|a| a.len() == 1 && a[0]["name"] == "main" && a[0]["type"] != "tag")
    };
    if !main_only {
        return Err(k4(format!("{ENVIRONMENT} does not deploy from main only")));
    }
    Ok(rulesets)
}

/// The K4 condition trust-board cannot read with Karthik's app token (a ruleset's bypass list
/// needs Administration, which the app must not have): he checks it by hand and types `yes`.
pub fn confirm_no_bypass(
    rulesets: &[u64],
    say: &mut dyn FnMut(&str),
    answer: &mut dyn FnMut() -> std::io::Result<String>,
) -> Result<(), NewsError> {
    let links: Vec<String> = rulesets
        .iter()
        .map(|id| format!("  https://github.com/{OWNER}/{REPO}/settings/rules/{id}"))
        .collect();
    say(&format!(
        "K4, checked by you: open each ruleset that requires code-owner review on main\n{}\n\
         Its \"Bypass list\" must be empty: no role (not Write, Maintain or Repository admin), no \
         team, no user, no app (not Claude, not any bot) and no deploy key. Type yes if every one \
         is empty, anything else to stop:",
        links.join("\n")
    ));
    let reply = answer().map_err(|e| {
        NewsError::precondition(format!(
            "cannot read your answer ({e}); nothing was changed"
        ))
    })?;
    if reply.trim().eq_ignore_ascii_case("yes") {
        Ok(())
    } else {
        Err(NewsError::precondition(
            "K4 is not confirmed: nobody but you may bypass the main ruleset; nothing was changed",
        )
        .with_hint("empty the ruleset's bypass list (K4), then run trust-board again"))
    }
}

#[derive(Debug, PartialEq, Eq)]
enum Scope {
    /// The pattern matches all of the path's tree.
    Covers,
    /// It may match part of it.
    Overlaps,
    Apart,
}

/// How a CODEOWNERS pattern relates to `path` (a folder or file, no leading `/`). Plain paths,
/// `folder/` and `folder/**` are read exactly (anchored when they hold a `/`, gitignore's rule);
/// a pattern with a wildcard, or a bare name elsewhere in the tree, is taken to overlap.
fn scope(pattern: &str, path: &str) -> Scope {
    let core = pattern.strip_suffix('/').unwrap_or(pattern);
    let anchored = core.contains('/');
    let base = core.strip_suffix("/**").unwrap_or(core);
    let base = base.strip_prefix('/').unwrap_or(base);
    if matches!(base, "" | "*" | "**") {
        return Scope::Covers;
    }
    if base.contains(['*', '?', '[', '\\', '!']) {
        return Scope::Overlaps;
    }
    let under = |a: &str, b: &str| a == b || a.strip_prefix(b).is_some_and(|r| r.starts_with('/'));
    if under(path, base) {
        Scope::Covers
    } else if !anchored || under(base, path) {
        Scope::Overlaps
    } else {
        Scope::Apart
    }
}

/// The first of [`OWNED_PATHS`] that `text` does not give to `@owner` alone, or `None`. The last
/// line covering a path decides it, unless a later line that may match part of it names anyone else.
fn codeowners_gap(text: &str, owner: &str) -> Option<&'static str> {
    let rules: Vec<(&str, Vec<&str>)> = text
        .lines()
        .filter_map(|l| {
            let l = l.split('#').next().unwrap_or("").trim();
            let mut parts = l.split_whitespace();
            Some((parts.next()?, parts.collect()))
        })
        .collect();
    let me = format!("@{owner}");
    let only_me = |owners: &[&str]| owners.len() == 1 && owners[0].eq_ignore_ascii_case(&me);
    OWNED_PATHS.into_iter().find(|p| {
        match rules
            .iter()
            .rposition(|(pat, _)| scope(pat, p) == Scope::Covers)
        {
            None => true,
            Some(i) => rules[i..]
                .iter()
                .any(|(pat, owners)| scope(pat, p) != Scope::Apart && !only_me(owners)),
        }
    })
}

/// No GitHub credential found on the laptop belongs to Karthik or to a repository admin. Each is
/// used once, to ask `/user` who it is (one `/user` rejects is ignored); the app token then reads
/// that user's permission. Returns how many were checked.
pub async fn check_k5<H: Http>(
    h: &H,
    token: &str,
    found: &[Zeroizing<String>],
) -> Result<usize, NewsError> {
    let mut checked = 0;
    for cred in found {
        let r = h
            .send(
                Method::Get,
                &format!("{API}/user"),
                Some(cred.as_str()),
                Body::Empty,
            )
            .await
            .map_err(net("/user"))?;
        if r.status == 401 {
            continue;
        }
        let v = r.json();
        let login = v["login"].as_str().filter(|l| is_login(l));
        let Some(login) = login.filter(|_| r.ok()) else {
            return Err(NewsError::upstream(format!(
                "GitHub /user answered {} for a credential on this laptop: {}",
                r.status,
                message(&v)
            )));
        };
        if login.eq_ignore_ascii_case(OWNER) {
            return Err(NewsError::precondition(K5_REFUSAL).with_details(json!({
                "admin_login": login,
            })));
        }
        let p = get_json(
            h,
            token,
            &format!("/repos/{OWNER}/{REPO}/collaborators/{login}/permission"),
        )
        .await?
        .unwrap_or_default();
        if p["permission"] == "admin" || p["role_name"] == "admin" {
            return Err(NewsError::precondition(K5_REFUSAL).with_details(json!({
                "admin_login": login,
            })));
        }
        checked += 1;
    }
    Ok(checked)
}

/// `oauth_token:` values in `gh`'s `hosts.yml` (present when it stores tokens in the file).
pub fn hosts_yml_tokens(text: &str) -> Vec<Zeroizing<String>> {
    text.lines()
        .filter_map(|l| l.trim().strip_prefix("oauth_token:"))
        .map(|v| v.trim().trim_matches(['"', '\'']))
        .filter(|v| !v.is_empty())
        .map(|v| Zeroizing::new(v.to_owned()))
        .collect()
}

/// Tokens for github.com in git's credential store (`~/.git-credentials`: `https://user:token@host`).
pub fn git_credentials_tokens(text: &str) -> Vec<Zeroizing<String>> {
    text.lines()
        .filter_map(|l| reqwest::Url::parse(l.trim()).ok())
        .filter(|u| {
            u.host_str().is_some_and(|h| {
                h.eq_ignore_ascii_case("github.com") || h.eq_ignore_ascii_case("api.github.com")
            })
        })
        .filter_map(|u| {
            // `https://<token>:x-oauth-basic@github.com`: the fixed "password" says the user field is the token.
            let secret = match u.password() {
                Some(p) if is_basic_marker(p) => u.username(),
                Some(p) => p,
                None => u.username(),
            };
            (!secret.is_empty()).then(|| Zeroizing::new(secret.to_owned()))
        })
        .collect()
}

/// The fixed password git and curl send when the token is the user name.
fn is_basic_marker(p: &str) -> bool {
    p.eq_ignore_ascii_case("x-oauth-basic") || p.eq_ignore_ascii_case("x-access-token")
}

/// Passwords for github.com (or `default`) in a `_netrc` / `.netrc`.
pub fn netrc_tokens(text: &str) -> Vec<Zeroizing<String>> {
    // A block's token: the password, or the login when the password is `x-oauth-basic`.
    fn flush(
        github: bool,
        login: Option<&str>,
        password: Option<&str>,
        out: &mut Vec<Zeroizing<String>>,
    ) {
        match (github, login, password) {
            (true, Some(l), Some(p)) if is_basic_marker(p) => {
                out.push(Zeroizing::new(l.to_owned()))
            }
            (true, _, Some(p)) => out.push(Zeroizing::new(p.to_owned())),
            _ => {}
        }
    }
    let mut out = Vec::new();
    let (mut github, mut login, mut password) = (false, None, None);
    let mut words = text.split_whitespace();
    // Keywords take their value from the next word, so a value such as `login default` is never a keyword.
    while let Some(w) = words.next() {
        match w {
            "machine" => {
                flush(github, login, password, &mut out);
                github = words.next().is_some_and(|m| {
                    m.eq_ignore_ascii_case("github.com") || m.eq_ignore_ascii_case("api.github.com")
                });
                (login, password) = (None, None);
            }
            "default" => {
                flush(github, login, password, &mut out);
                github = true;
                (login, password) = (None, None);
            }
            "login" => login = words.next(),
            "password" => password = words.next(),
            "account" | "port" => {
                words.next();
            }
            _ => {}
        }
    }
    flush(github, login, password, &mut out);
    out
}

/// Every value of a [`TOKEN_VARIABLES`] key anywhere in a JSON file such as `~/.claude.json`
/// (where MCP servers keep `GITHUB_PERSONAL_ACCESS_TOKEN` in their `env`).
pub fn json_tokens(text: &str) -> Result<Vec<Zeroizing<String>>, String> {
    fn walk(v: &Value, out: &mut Vec<Zeroizing<String>>) {
        match v {
            Value::Object(m) => {
                for (k, v) in m {
                    match v {
                        Value::String(s) if TOKEN_VARIABLES.contains(&k.as_str()) => {
                            if !s.is_empty() {
                                out.push(Zeroizing::new(s.clone()));
                            }
                        }
                        _ => walk(v, out),
                    }
                }
            }
            Value::Array(a) => a.iter().for_each(|v| walk(v, out)),
            _ => {}
        }
    }
    let v: Value = serde_json::from_str(text).map_err(|e| e.to_string())?;
    let mut out = Vec::new();
    walk(&v, &mut out);
    Ok(out)
}

/// A credential store's text: `None` when the file does not exist; any other read error refuses
/// (K5 must not pass because a store could not be read).
pub fn read_store(path: &std::path::Path) -> Result<Option<Zeroizing<String>>, NewsError> {
    match std::fs::read_to_string(path) {
        Ok(t) => Ok(Some(Zeroizing::new(t))),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(unreadable(&path.display().to_string(), &e.to_string())),
    }
}

/// The refusal when a place K5 must look cannot be read.
pub fn unreadable(place: &str, why: &str) -> NewsError {
    NewsError::precondition(format!(
        "cannot read {place} ({why}), so K5 cannot check it; nothing was changed"
    ))
    .with_hint("fix the access to it (or remove it), then run trust-board again")
}

/// A Credential Manager target holding a github.com token: `gh`'s keyring entries
/// (`gh:github.com:<user>`) and Git Credential Manager's (`git:https://[<user>@]github.com[/…]`).
pub fn is_github_target(target: &str) -> bool {
    let t = target.to_ascii_lowercase();
    if t.starts_with("gh:github.com:") {
        return true;
    }
    let Some(rest) = t.strip_prefix("git:https://") else {
        return false;
    };
    let host = rest.split('/').next().unwrap_or("");
    let host = host.rsplit('@').next().unwrap_or(host);
    host == "github.com"
}

/// A credential's secret as text: UTF-8 (`gh`) or UTF-16LE (some Git Credential Manager versions).
pub fn blob_text(blob: &[u8]) -> Option<Zeroizing<String>> {
    let clean = |s: &str| {
        let s = s.trim();
        (!s.is_empty() && !s.contains('\0')).then(|| Zeroizing::new(s.to_owned()))
    };
    if let Ok(s) = std::str::from_utf8(blob)
        && let Some(t) = clean(s)
    {
        return Some(t);
    }
    let (pairs, rest) = blob.as_chunks::<2>();
    if !rest.is_empty() {
        return None;
    }
    let units: Vec<u16> = pairs.iter().map(|c| u16::from_le_bytes(*c)).collect();
    let s = Zeroizing::new(String::from_utf16(&units).ok()?);
    clean(&s)
}

// ---- 5. Upload ------------------------------------------------------------------------------------

/// A libsodium sealed box (`crypto_box_seal`) of `plain` for `key`, base64 as GitHub takes it.
pub fn seal(key: &crypto_box::PublicKey, plain: &[u8]) -> Result<String, NewsError> {
    key.seal(&mut crypto_box::aead::OsRng, plain)
        .map(|c| B64.encode(c))
        .map_err(|_| NewsError::internal("cannot seal a secret for GitHub"))
}

/// Set the sealed PFX (base64) and its password as `board-release` secrets, and the pin as its
/// variable. Any refusal is an error; nothing here touches the laptop. `changed` is set once GitHub
/// may hold anything new: after a write succeeds, or one fails without an answer or with a 5xx.
pub async fn upload<H: Http>(
    h: &H,
    token: &str,
    pfx: &[u8],
    password: &str,
    pin_hex: &str,
    changed: &mut bool,
) -> Result<(), NewsError> {
    let env = format!("/repos/{OWNER}/{REPO}/environments/{ENVIRONMENT}");
    let key = get_json(h, token, &format!("{env}/secrets/public-key"))
        .await?
        .ok_or_else(|| {
            NewsError::precondition(format!("{ENVIRONMENT} has no secrets key on GitHub"))
        })?;
    let key_id = key["key_id"]
        .as_str()
        .filter(|k| !k.is_empty())
        .ok_or_else(|| NewsError::upstream("GitHub sent no key_id"))?;
    let raw: [u8; 32] = key["key"]
        .as_str()
        .and_then(|k| B64.decode(k).ok())
        .and_then(|b| b.try_into().ok())
        .ok_or_else(|| NewsError::upstream("GitHub's environment key is not 32 bytes of base64"))?;
    let pk = crypto_box::PublicKey::from(raw);
    let pfx_b64 = Zeroizing::new(B64.encode(pfx));
    for (name, plain) in [
        (PFX_SECRET, pfx_b64.as_bytes()),
        (PASSWORD_SECRET, password.as_bytes()),
    ] {
        let body = json!({"encrypted_value": seal(&pk, plain)?, "key_id": key_id});
        let path = format!("{env}/secrets/{name}");
        let r = h
            .send(
                Method::Put,
                &format!("{API}{path}"),
                Some(token),
                Body::Json(body),
            )
            .await
            .inspect_err(|_| *changed = true)
            .map_err(net(&path))?;
        if !r.ok() {
            // A 4xx is a clean refusal; a 5xx may have been applied.
            *changed |= r.status >= 500;
            return Err(NewsError::upstream(format!(
                "GitHub refused {name} ({}): {}",
                r.status,
                message(&r.json())
            )));
        }
        *changed = true;
    }
    let var = json!({"name": PIN_VARIABLE, "value": pin_hex});
    let path = format!("{env}/variables/{PIN_VARIABLE}");
    let mut r = h
        .send(
            Method::Patch,
            &format!("{API}{path}"),
            Some(token),
            Body::Json(var.clone()),
        )
        .await
        .map_err(net(&path))?;
    if r.status == 404 {
        let path = format!("{env}/variables");
        r = h
            .send(
                Method::Post,
                &format!("{API}{path}"),
                Some(token),
                Body::Json(var),
            )
            .await
            .map_err(net(&path))?;
    }
    if !r.ok() {
        return Err(NewsError::upstream(format!(
            "GitHub refused {PIN_VARIABLE} ({}): {}",
            r.status,
            message(&r.json())
        )));
    }
    Ok(())
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
pub(crate) mod tests {
    use super::*;
    use std::collections::HashMap;
    use std::sync::Mutex;

    /// Test-only token values, not credentials.
    pub const APP_TOKEN: &str = "test-app-token";
    pub const CLIENT_ID: &str = "Iv23liTESTCLIENT";

    /// The libsodium key pair of RustCrypto `crypto_box`'s own sealed-box test, with a ciphertext
    /// `crypto_box_seal` made for it.
    pub const SEAL_SECRET_KEY: [u8; 32] = [
        0x15, 0xb3, 0x6c, 0xb0, 0x02, 0x13, 0x37, 0x3f, 0xb3, 0xfb, 0x03, 0x95, 0x8f, 0xb0, 0xcc,
        0x00, 0x12, 0xec, 0xac, 0xa1, 0x12, 0xfd, 0x24, 0x9d, 0x3c, 0xf0, 0x96, 0x1e, 0x31, 0x1c,
        0xaa, 0xc9,
    ];
    const SEAL_PUBLIC_KEY: [u8; 32] = [
        0xfb, 0x4c, 0xb3, 0x4f, 0x74, 0xa9, 0x28, 0xb7, 0x91, 0x23, 0x33, 0x3c, 0x1e, 0x63, 0xd9,
        0x91, 0x06, 0x02, 0x44, 0xcd, 0xa9, 0x8a, 0xff, 0xee, 0x14, 0xc3, 0x39, 0x8c, 0x6d, 0x31,
        0x55, 0x74,
    ];
    const SEAL_PLAINTEXT: &[u8] = b"Lorem ipsum dolor sit amet, consectetur adipiscing elit.";
    const SEAL_CIPHERTEXT: &[u8] = &[
        0x95, 0xeb, 0x5b, 0xf0, 0x5a, 0xda, 0x25, 0xee, 0x51, 0xf4, 0x15, 0x82, 0x01, 0xc2, 0x61,
        0xa0, 0x0b, 0xfb, 0x19, 0x55, 0xa9, 0x17, 0x6c, 0x8c, 0x7f, 0x1a, 0x62, 0xf2, 0x99, 0xa3,
        0x2e, 0x54, 0xf6, 0xeb, 0xcc, 0xc8, 0xab, 0x9d, 0x2c, 0xe1, 0xb1, 0xd3, 0x71, 0x0b, 0xa3,
        0x7d, 0x8d, 0xb1, 0x7a, 0xee, 0xec, 0x0b, 0x78, 0xfc, 0x3d, 0x32, 0xb3, 0x9b, 0x79, 0xed,
        0x96, 0xf1, 0x89, 0x48, 0xc5, 0xa5, 0x74, 0xb8, 0xe3, 0xf8, 0xec, 0xcc, 0x2f, 0x13, 0x24,
        0x08, 0xc2, 0x16, 0x46, 0xf3, 0xae, 0xda, 0xe4, 0xa6, 0x7f, 0xde, 0x4f, 0x77, 0x15, 0x3b,
        0x54, 0x58, 0xb8, 0xa6, 0xbd, 0x71, 0x2d, 0xd8, 0x36, 0x55, 0x34, 0xc5, 0x67, 0xec,
    ];

    /// A recorded exchange: method, URL, the token sent, the body sent.
    pub type Seen = (Method, String, Option<String>, String);
    /// (method, URL, token or any) -> queued answers.
    type Routes = HashMap<(Method, String, Option<String>), Vec<(u16, Value)>>;

    /// A mock GitHub: routes by (method, URL, token), else by (method, URL); everything else 404.
    #[derive(Default)]
    pub struct Mock {
        routes: Mutex<Routes>,
        pub seen: Mutex<Vec<Seen>>,
        pub waits: Mutex<Vec<u64>>,
    }

    impl Mock {
        /// Answer `method url` (with `token`, or any) with `status` and `body`; several calls
        /// queue answers, the last repeating.
        pub fn on(&self, method: Method, url: &str, token: Option<&str>, status: u16, body: Value) {
            self.routes
                .lock()
                .unwrap()
                .entry((method, url.to_owned(), token.map(str::to_owned)))
                .or_default()
                .push((status, body));
        }
        pub fn set(&self, method: Method, url: &str, status: u16, body: Value) {
            let mut r = self.routes.lock().unwrap();
            r.insert((method, url.to_owned(), None), vec![(status, body)]);
        }
        pub fn sent(&self, method: Method, url: &str) -> Vec<Seen> {
            self.seen
                .lock()
                .unwrap()
                .iter()
                .filter(|s| s.0 == method && s.1 == url)
                .cloned()
                .collect()
        }
    }

    impl Http for Mock {
        async fn send(
            &self,
            method: Method,
            url: &str,
            token: Option<&str>,
            body: Body<'_>,
        ) -> Result<Reply, String> {
            assert!(allowed(url).is_some(), "the flow asked for {url}");
            let body = match body {
                Body::Empty => String::new(),
                Body::Json(v) => v.to_string(),
                Body::Form(f) => form(f).to_string(),
            };
            self.seen.lock().unwrap().push((
                method,
                url.to_owned(),
                token.map(str::to_owned),
                body,
            ));
            let mut routes = self.routes.lock().unwrap();
            let key = (method, url.to_owned(), token.map(str::to_owned));
            let any = (method, url.to_owned(), None);
            let q = if routes.contains_key(&key) {
                routes.get_mut(&key)
            } else {
                routes.get_mut(&any)
            };
            let (status, v) = match q {
                Some(q) if q.len() > 1 => q.remove(0),
                Some(q) => q[0].clone(),
                None => (404, json!({"message": "Not Found"})),
            };
            Ok(Reply {
                status,
                body: Zeroizing::new(v.to_string().into_bytes()),
            })
        }
        async fn wait(&self, seconds: u64) {
            self.waits.lock().unwrap().push(seconds);
        }
    }

    pub fn api(path: &str) -> String {
        format!("{API}{path}")
    }

    pub const CODEOWNERS: &str = "\
# K4: Karthik reviews every signing and trust path.
* @agents-test
/.github/ @Karthik-beta
/board/signing/** @Karthik-beta
/board/packaging/ @Karthik-beta
/cli/crates/news-win/ @Karthik-beta
/cli/crates/news-hotline/ @Karthik-beta
/scripts/update-bureau.ps1 @Karthik-beta
/cli/crates/news-service/src/trust.rs @Karthik-beta
/cli/crates/news-service/src/trust/ @Karthik-beta
/cli/crates/news-wire/src/runner.rs @Karthik-beta
/cli/crates/news-service/src/vault.rs @Karthik-beta
/cli/crates/news-service/src/install.rs @Karthik-beta
/board/src/ @agents-test
";

    /// A GitHub where every check passes and every upload is accepted.
    pub fn github_ok() -> Mock {
        let m = Mock::default();
        let repo = format!("/repos/{OWNER}/{REPO}");
        let env = format!("{repo}/environments/{ENVIRONMENT}");
        m.set(Method::Get, &api("/user"), 200, json!({"login": OWNER}));
        m.set(
            Method::Get,
            &api("/user/installations"),
            200,
            json!({"total_count": 1, "installations": [{
                "id": 77, "client_id": CLIENT_ID, "app_slug": "news-signing-setup",
                "account": {"login": OWNER}, "repository_selection": "selected",
                "permissions": {"environments": "write", "actions": "read", "metadata": "read"},
            }]}),
        );
        m.set(
            Method::Get,
            &api("/user/installations/77/repositories"),
            200,
            json!({"total_count": 1, "repositories": [{"full_name": "Karthik-beta/news"}]}),
        );
        m.set(
            Method::Get,
            &api(&format!("{repo}/rules/branches/main")),
            200,
            json!([{"type": "deletion", "ruleset_id": 9}, {"type": "pull_request", "ruleset_id": 9,
                "parameters": {"require_code_owner_review": true, "required_approving_review_count": 0}}]),
        );
        m.set(
            Method::Get,
            &api(&format!("{repo}/contents/.github/CODEOWNERS?ref=main")),
            200,
            json!({"encoding": "base64", "content": B64.encode(CODEOWNERS)}),
        );
        m.set(
            Method::Get,
            &api(&env),
            200,
            json!({"name": ENVIRONMENT, "can_admins_bypass": false,
                "protection_rules": [{"type": "required_reviewers", "prevent_self_review": true,
                    "reviewers": [{"type": "User", "reviewer": {"login": OWNER}}]},
                    {"type": "branch_policy"}],
                "deployment_branch_policy": {"protected_branches": false, "custom_branch_policies": true}}),
        );
        m.set(
            Method::Get,
            &api(&format!("{env}/deployment-branch-policies")),
            200,
            json!({"total_count": 1, "branch_policies": [{"name": "main", "type": "branch"}]}),
        );
        m.set(
            Method::Get,
            &api(&format!("{env}/secrets/public-key")),
            200,
            json!({"key_id": "test-key-id", "key": B64.encode(SEAL_PUBLIC_KEY)}),
        );
        for name in [PFX_SECRET, PASSWORD_SECRET] {
            m.set(
                Method::Put,
                &api(&format!("{env}/secrets/{name}")),
                201,
                json!({}),
            );
        }
        m.set(
            Method::Patch,
            &api(&format!("{env}/variables/{PIN_VARIABLE}")),
            204,
            json!({}),
        );
        m
    }

    fn block<F: std::future::Future>(f: F) -> F::Output {
        tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap()
            .block_on(f)
    }

    fn precondition_message(r: Result<impl std::fmt::Debug, NewsError>) -> String {
        let e = r.unwrap_err();
        e.message.clone()
    }

    #[test]
    fn only_https_to_github_is_allowed() {
        for ok in [
            "https://api.github.com/user",
            "https://github.com/login/device/code",
        ] {
            assert!(allowed(ok).is_some(), "{ok}");
        }
        for bad in [
            "http://api.github.com/user",
            "https://api.github.com:8443/user",
            "https://user@api.github.com/user",
            "https://api.github.com.attacker.example/user",
            "https://uploads.github.com/x",
            "https://127.0.0.1/user",
            "not a url",
        ] {
            assert!(allowed(bad).is_none(), "{bad}");
        }
        // The real client refuses before it opens a connection.
        let h = GitHubHttp::new().unwrap();
        let r = block(h.send(
            Method::Get,
            "https://attacker.example/user",
            Some("t"),
            Body::Empty,
        ));
        assert!(r.is_err_and(|e| e.contains("only https to github.com")));
    }

    #[test]
    fn the_device_flow_waits_for_approval_and_keeps_the_token() {
        let m = Mock::default();
        m.set(
            Method::Post,
            DEVICE_CODE_URL,
            200,
            json!({"device_code": "dc123", "user_code": "ABCD-1234", "interval": 5, "expires_in": 900}),
        );
        m.on(
            Method::Post,
            TOKEN_URL,
            None,
            200,
            json!({"error": "authorization_pending"}),
        );
        m.on(
            Method::Post,
            TOKEN_URL,
            None,
            200,
            json!({"error": "slow_down", "interval": 10}),
        );
        m.on(
            Method::Post,
            TOKEN_URL,
            None,
            200,
            json!({"access_token": APP_TOKEN, "refresh_token": "test-refresh", "token_type": "bearer"}),
        );
        let mut said = Vec::new();
        let t = block(sign_in(&m, CLIENT_ID, &mut |s| said.push(s.to_owned()))).unwrap();
        assert_eq!(t.as_str(), APP_TOKEN);
        assert_eq!(*m.waits.lock().unwrap(), [5, 5, 10]);
        assert!(
            said[0].contains("ABCD-1234") && said[0].contains("https://github.com/login/device")
        );
        let polls = m.sent(Method::Post, TOKEN_URL);
        assert!(polls[0].3.contains("device_code=dc123"));
        assert!(
            polls[0]
                .3
                .contains("grant_type=urn%3Aietf%3Aparams%3Aoauth%3Agrant-type%3Adevice_code")
        );
        assert!(polls.iter().all(|p| p.2.is_none()), "no token on the poll");
    }

    #[test]
    fn the_device_flow_stops_when_declined_expired_or_misconfigured() {
        for (answer, want) in [
            (json!({"error": "access_denied"}), "declined"),
            (json!({"error": "expired_token"}), "expired"),
            (
                json!({"error": "device_flow_disabled"}),
                "device_flow_disabled",
            ),
        ] {
            let m = Mock::default();
            m.set(Method::Post, DEVICE_CODE_URL, 200,
                json!({"device_code": "dc", "user_code": "ABCD-1234", "interval": 5, "expires_in": 900}));
            m.set(Method::Post, TOKEN_URL, 200, answer);
            let msg = precondition_message(block(sign_in(&m, CLIENT_ID, &mut |_| {})));
            assert!(msg.contains(want), "{msg}");
        }
        // Pending past expiry stops instead of polling for ever.
        let m = Mock::default();
        m.set(
            Method::Post,
            DEVICE_CODE_URL,
            200,
            json!({"device_code": "dc", "user_code": "ABCD-1234", "interval": 5, "expires_in": 12}),
        );
        m.set(
            Method::Post,
            TOKEN_URL,
            200,
            json!({"error": "authorization_pending"}),
        );
        let msg = precondition_message(block(sign_in(&m, CLIENT_ID, &mut |_| {})));
        assert!(msg.contains("expired"), "{msg}");
        assert_eq!(*m.waits.lock().unwrap(), [5, 5, 5]);
        // A user code with terminal escapes is never shown.
        let m = Mock::default();
        m.set(
            Method::Post,
            DEVICE_CODE_URL,
            200,
            json!({"device_code": "dc", "user_code": "\u{1b}]0;x\u{7}", "interval": 5}),
        );
        let mut said = 0;
        assert!(block(sign_in(&m, CLIENT_ID, &mut |_| said += 1)).is_err());
        assert_eq!(said, 0);
        // A client id that is not one is refused before any request.
        let m = Mock::default();
        assert!(block(sign_in(&m, "Iv1.x&scope=repo", &mut |_| {})).is_err());
        assert!(m.seen.lock().unwrap().is_empty());
    }

    #[test]
    fn the_app_must_be_this_one_on_news_only_with_exactly_its_permissions() {
        assert!(block(check_app(&github_ok(), APP_TOKEN, CLIENT_ID)).is_ok());
        // Contents read is allowed beside the three.
        let with_contents = github_ok();
        with_contents.set(Method::Get, &api("/user/installations"), 200, json!({"total_count": 1, "installations": [{
            "id": 77, "client_id": CLIENT_ID, "account": {"login": OWNER}, "repository_selection": "selected",
            "permissions": {"environments": "write", "actions": "read", "metadata": "read", "contents": "read"}}]}));
        assert!(block(check_app(&with_contents, APP_TOKEN, CLIENT_ID)).is_ok());

        let inst = |client: &str, selection: &str, perms: Value| {
            json!({"total_count": 1, "installations": [{"id": 77, "client_id": client,
                "account": {"login": OWNER}, "repository_selection": selection, "permissions": perms}]})
        };
        let good_perms = json!({"environments": "write", "actions": "read", "metadata": "read"});
        let cases: Vec<(&str, &str, u16, Value, &str)> = vec![
            (
                "someone else signed in",
                "/user",
                200,
                json!({"login": "agents-test"}),
                "not Karthik-beta",
            ),
            (
                "not installed",
                "/user/installations",
                200,
                json!({"total_count": 0, "installations": []}),
                "0 installations",
            ),
            (
                "installed twice",
                "/user/installations",
                200,
                json!({"total_count": 2, "installations": [
                {"id": 77}, {"id": 78}]}),
                "2 installations",
            ),
            (
                "no client_id",
                "/user/installations",
                200,
                json!({"total_count": 1, "installations": [{"id": 77,
                "account": {"login": OWNER}, "repository_selection": "selected", "permissions": good_perms.clone()}]}),
                "not this app's",
            ),
            (
                "wrong app",
                "/user/installations",
                200,
                inst("Iv23liOTHER", "selected", good_perms.clone()),
                "not this app's",
            ),
            (
                "all repositories",
                "/user/installations",
                200,
                inst(CLIENT_ID, "all", good_perms.clone()),
                "all repositories",
            ),
            (
                "administration write",
                "/user/installations",
                200,
                inst(
                    CLIENT_ID,
                    "selected",
                    json!({"environments": "write", "actions": "read", "metadata": "read", "administration": "write"}),
                ),
                "administration",
            ),
            (
                "secrets write",
                "/user/installations",
                200,
                inst(
                    CLIENT_ID,
                    "selected",
                    json!({"environments": "write", "actions": "read", "metadata": "read", "secrets": "write"}),
                ),
                "secrets",
            ),
            (
                "contents write",
                "/user/installations",
                200,
                inst(
                    CLIENT_ID,
                    "selected",
                    json!({"environments": "write", "actions": "read", "metadata": "read", "contents": "write"}),
                ),
                "contents",
            ),
            (
                "environments read only",
                "/user/installations",
                200,
                inst(
                    CLIENT_ID,
                    "selected",
                    json!({"environments": "read", "actions": "read", "metadata": "read"}),
                ),
                "environments is not write",
            ),
            (
                "no actions",
                "/user/installations",
                200,
                inst(
                    CLIENT_ID,
                    "selected",
                    json!({"environments": "write", "metadata": "read"}),
                ),
                "actions",
            ),
            (
                "extra repository",
                "/user/installations/77/repositories",
                200,
                json!({"total_count": 2,
                "repositories": [{"full_name": "Karthik-beta/news"}, {"full_name": "Karthik-beta/other"}]}),
                "news only",
            ),
            (
                "another repository",
                "/user/installations/77/repositories",
                200,
                json!({"total_count": 1,
                "repositories": [{"full_name": "Karthik-beta/other"}]}),
                "news only",
            ),
            (
                "more repositories than one page shows",
                "/user/installations/77/repositories",
                200,
                json!({"total_count": 31,
                "repositories": [{"full_name": "Karthik-beta/news"}]}),
                "news only",
            ),
        ];
        for (name, path, status, body, want) in cases {
            let m = github_ok();
            m.set(Method::Get, &api(path), status, body);
            let msg = precondition_message(block(check_app(&m, APP_TOKEN, CLIENT_ID)));
            assert!(msg.contains(want), "{name}: {msg}");
        }
        // GitHub refusing the read stops it too (a token without the permission).
        let m = github_ok();
        m.set(
            Method::Get,
            &api("/user/installations"),
            403,
            json!({"message": "Resource not accessible"}),
        );
        assert!(block(check_app(&m, APP_TOKEN, CLIENT_ID)).is_err());
    }

    #[test]
    fn k4_must_be_in_force() {
        assert_eq!(block(check_k4(&github_ok(), APP_TOKEN)).unwrap(), [9]);
        let repo = format!("/repos/{OWNER}/{REPO}");
        let env = format!("{repo}/environments/{ENVIRONMENT}");
        let env_with = |patch: &dyn Fn(&mut Value)| {
            let mut v = json!({"name": ENVIRONMENT, "can_admins_bypass": false,
                "protection_rules": [{"type": "required_reviewers", "prevent_self_review": true,
                    "reviewers": [{"type": "User", "reviewer": {"login": OWNER}}]}],
                "deployment_branch_policy": {"protected_branches": false, "custom_branch_policies": true}});
            patch(&mut v);
            v
        };
        let owners = |text: &str| json!({"content": B64.encode(text)});
        let cases: Vec<(&str, String, u16, Value, &str)> = vec![
            (
                "no rules",
                format!("{repo}/rules/branches/main"),
                200,
                json!([]),
                "code-owner review",
            ),
            (
                "pull request rule without code owners",
                format!("{repo}/rules/branches/main"),
                200,
                json!([{"type": "pull_request", "parameters": {"require_code_owner_review": false}}]),
                "code-owner review",
            ),
            (
                "a code-owner rule with no ruleset",
                format!("{repo}/rules/branches/main"),
                200,
                json!([{"type": "pull_request", "parameters": {"require_code_owner_review": true}}]),
                "names no ruleset",
            ),
            (
                "CODEOWNERS misses trust/",
                format!("{repo}/contents/.github/CODEOWNERS?ref=main"),
                200,
                owners(
                    &CODEOWNERS.replace("/cli/crates/news-service/src/trust/ @Karthik-beta\n", ""),
                ),
                "cli/crates/news-service/src/trust",
            ),
            (
                "CODEOWNERS misses runner.rs",
                format!("{repo}/contents/.github/CODEOWNERS?ref=main"),
                200,
                owners(
                    &CODEOWNERS.replace("/cli/crates/news-wire/src/runner.rs @Karthik-beta\n", ""),
                ),
                "news-wire/src/runner.rs",
            ),
            (
                "no CODEOWNERS",
                format!("{repo}/contents/.github/CODEOWNERS?ref=main"),
                404,
                json!({}),
                "not on main",
            ),
            (
                "CODEOWNERS misses a path",
                format!("{repo}/contents/.github/CODEOWNERS?ref=main"),
                200,
                owners(&CODEOWNERS.replace("/cli/crates/news-hotline/ @Karthik-beta\n", "")),
                "cli/crates/news-hotline",
            ),
            (
                "a later line hands part of .github to the agents",
                format!("{repo}/contents/.github/CODEOWNERS?ref=main"),
                200,
                owners(&format!("{CODEOWNERS}/.github/workflows/ @agents-test\n")),
                ".github",
            ),
            (
                "an owner beside Karthik",
                format!("{repo}/contents/.github/CODEOWNERS?ref=main"),
                200,
                owners(&CODEOWNERS.replace(
                    "/board/signing/** @Karthik-beta",
                    "/board/signing/** @Karthik-beta @agents-test",
                )),
                "board/signing",
            ),
            (
                "no environment",
                env.clone(),
                404,
                json!({}),
                "does not exist",
            ),
            (
                "no required reviewer",
                env.clone(),
                200,
                env_with(&|v| v["protection_rules"] = json!([])),
                "required reviewer",
            ),
            (
                "another reviewer",
                env.clone(),
                200,
                env_with(&|v| {
                    v["protection_rules"][0]["reviewers"] =
                        json!([{"type": "User", "reviewer": {"login": "agents-test"}}]);
                }),
                "required reviewer",
            ),
            (
                "a second reviewer",
                env.clone(),
                200,
                env_with(&|v| {
                    v["protection_rules"][0]["reviewers"] = json!([{"type": "User", "reviewer": {"login": OWNER}},
                    {"type": "User", "reviewer": {"login": "agents-test"}}]);
                }),
                "required reviewer",
            ),
            (
                "self-review allowed",
                env.clone(),
                200,
                env_with(&|v| v["protection_rules"][0]["prevent_self_review"] = json!(false)),
                "self-review",
            ),
            (
                "admins can bypass",
                env.clone(),
                200,
                env_with(&|v| v["can_admins_bypass"] = json!(true)),
                "bypass",
            ),
            (
                "bypass not stated",
                env.clone(),
                200,
                env_with(&|v| {
                    v.as_object_mut().unwrap().remove("can_admins_bypass");
                }),
                "bypass",
            ),
            (
                "any branch deploys",
                env.clone(),
                200,
                env_with(&|v| v["deployment_branch_policy"] = Value::Null),
                "main only",
            ),
            (
                "protected branches deploy",
                env.clone(),
                200,
                env_with(&|v| {
                    v["deployment_branch_policy"] =
                        json!({"protected_branches": true, "custom_branch_policies": false});
                }),
                "main only",
            ),
            (
                "a second branch policy",
                format!("{env}/deployment-branch-policies"),
                200,
                json!({"branch_policies": [{"name": "main", "type": "branch"}, {"name": "release/*", "type": "branch"}]}),
                "main only",
            ),
            (
                "a wildcard policy",
                format!("{env}/deployment-branch-policies"),
                200,
                json!({"branch_policies": [{"name": "*", "type": "branch"}]}),
                "main only",
            ),
        ];
        for (name, path, status, body, want) in cases {
            let m = github_ok();
            m.set(Method::Get, &api(&path), status, body);
            let msg = precondition_message(block(check_k4(&m, APP_TOKEN)));
            assert!(msg.contains(want), "{name}: {msg}");
        }
    }

    #[test]
    fn codeowners_is_read_the_way_github_reads_it() {
        assert_eq!(codeowners_gap(CODEOWNERS, OWNER), None);
        // The repository's own file, as K4 puts it on main, passes.
        let real = include_str!("../../../../../.github/CODEOWNERS");
        assert_eq!(codeowners_gap(real, OWNER), None);
        // Anchored folders, `/**`, unanchored folder names at the root, and `*` all cover.
        let all = "* @Karthik-beta\n";
        assert_eq!(codeowners_gap(all, OWNER), None);
        assert_eq!(
            codeowners_gap(&all.to_uppercase(), OWNER),
            None,
            "logins ignore case"
        );
        // A broad later line with a wildcard or a bare name may reach into an owned path.
        for later in [
            "*.rs @agents-test",
            "**/ci.yml @agents-test",
            "trust.rs @agents-test",
            "docs/ @agents-test",
        ] {
            assert!(
                codeowners_gap(&format!("{all}{later}\n"), OWNER).is_some(),
                "{later}"
            );
        }
        // A later anchored line elsewhere does not.
        for later in [
            "/site/ @agents-test",
            "/board/src/** @agents-test",
            "/cli/crates/news-core/ @agents-test",
        ] {
            assert_eq!(
                codeowners_gap(&format!("{all}{later}\n"), OWNER),
                None,
                "{later}"
            );
        }
        // Comments and blank lines are skipped; an owner-less line un-owns what it covers.
        assert_eq!(
            codeowners_gap(&format!("# a comment\n\n{all}   # trailing\n"), OWNER),
            None
        );
        assert_eq!(
            codeowners_gap(&format!("{all}/scripts/\n"), OWNER),
            Some("scripts/update-bureau.ps1")
        );
        assert_eq!(codeowners_gap("", OWNER), Some(".github"));
        assert_eq!(scope("/.github/", ".github"), Scope::Covers);
        assert_eq!(scope(".github/**", ".github"), Scope::Covers);
        assert_eq!(scope("/cli/", "cli/crates/news-win"), Scope::Covers);
        assert_eq!(
            scope("/cli/crates/news-win/src/", "cli/crates/news-win"),
            Scope::Overlaps
        );
        assert_eq!(
            scope("/cli/crates/news-wire/", "cli/crates/news-win"),
            Scope::Apart
        );
    }

    #[test]
    fn an_admin_credential_on_the_laptop_stops_it() {
        let m = github_ok();
        let perm = |login: &str| {
            api(&format!(
                "/repos/{OWNER}/{REPO}/collaborators/{login}/permission"
            ))
        };
        m.on(
            Method::Get,
            &api("/user"),
            Some("test-agent-cred"),
            200,
            json!({"login": "agents-test"}),
        );
        m.on(
            Method::Get,
            &api("/user"),
            Some("test-stale-cred"),
            401,
            json!({"message": "Bad credentials"}),
        );
        m.on(
            Method::Get,
            &api("/user"),
            Some("test-admin-cred"),
            200,
            json!({"login": "Karthik-beta"}),
        );
        m.set(
            Method::Get,
            &perm("agents-test"),
            200,
            json!({"permission": "write", "role_name": "write"}),
        );
        m.set(
            Method::Get,
            &perm("Karthik-beta"),
            200,
            json!({"permission": "admin", "role_name": "admin"}),
        );
        let creds = |c: &[&str]| {
            c.iter()
                .map(|s| Zeroizing::new((*s).to_owned()))
                .collect::<Vec<_>>()
        };
        // The agents' write login passes; a rejected token is ignored.
        assert_eq!(
            block(check_k5(
                &m,
                APP_TOKEN,
                &creds(&["test-agent-cred", "test-stale-cred"])
            ))
            .unwrap(),
            1
        );
        let msg = precondition_message(block(check_k5(
            &m,
            APP_TOKEN,
            &creds(&["test-agent-cred", "test-admin-cred"]),
        )));
        assert_eq!(msg, K5_REFUSAL);
        // The permission is read with the app token, never with the found credential.
        let reads = m.sent(Method::Get, &perm("Karthik-beta"));
        assert!(reads.iter().all(|s| s.2.as_deref() == Some(APP_TOKEN)));
        // A custom role named admin counts too; an unexplained /user failure stops it.
        m.set(
            Method::Get,
            &perm("agents-test"),
            200,
            json!({"permission": "write", "role_name": "admin"}),
        );
        assert_eq!(
            precondition_message(block(check_k5(&m, APP_TOKEN, &creds(&["test-agent-cred"])))),
            K5_REFUSAL
        );
        m.on(
            Method::Get,
            &api("/user"),
            Some("test-odd-cred"),
            500,
            json!({}),
        );
        assert!(block(check_k5(&m, APP_TOKEN, &creds(&["test-odd-cred"]))).is_err());
        // Karthik's own login stops it even if its permission read says less than admin.
        m.set(
            Method::Get,
            &perm("Karthik-beta"),
            200,
            json!({"permission": "write", "role_name": "write"}),
        );
        m.on(
            Method::Get,
            &api("/user"),
            Some("test-own-cred"),
            200,
            json!({"login": "karthik-BETA"}),
        );
        assert_eq!(
            precondition_message(block(check_k5(&m, APP_TOKEN, &creds(&["test-own-cred"])))),
            K5_REFUSAL
        );
        assert!(
            m.sent(Method::Get, &perm("karthik-BETA")).is_empty(),
            "refused before the read"
        );
    }

    #[test]
    fn the_ruleset_bypass_list_is_confirmed_by_hand() {
        let mut said = String::new();
        let ok = confirm_no_bypass(&[9, 12], &mut |s| said.push_str(s), &mut || {
            Ok(" Yes\r\n".into())
        });
        assert!(ok.is_ok());
        assert!(said.contains("https://github.com/Karthik-beta/news/settings/rules/9"));
        assert!(said.contains("/settings/rules/12") && said.contains("Bypass list"));
        for answer in ["", "no", "y", "yes please"] {
            let r = confirm_no_bypass(&[9], &mut |_| {}, &mut || Ok(answer.to_owned()));
            assert!(
                r.unwrap_err().message.contains("not confirmed"),
                "{answer:?}"
            );
        }
        let r = confirm_no_bypass(&[9], &mut |_| {}, &mut || {
            Err(std::io::Error::other("closed"))
        });
        assert!(r.is_err());
    }

    #[test]
    fn more_credential_stores_are_read_and_a_store_that_cannot_be_read_refuses() {
        let strs = |v: Vec<Zeroizing<String>>| v.iter().map(|z| z.to_string()).collect::<Vec<_>>();
        assert_eq!(
            strs(git_credentials_tokens(
                "https://someone:test-store-token@github.com\nhttps://x:test-other@gitlab.com\n\nnot a url\n"
            )),
            ["test-store-token"]
        );
        assert_eq!(
            strs(netrc_tokens(
                "machine gitlab.com login a password test-not-github\nmachine github.com\n  login someone\n  password test-netrc\ndefault login b password test-default\n"
            )),
            ["test-netrc", "test-default"]
        );
        // `default` is a keyword only where a block starts, never a value; a token in the user field is found.
        assert!(
            netrc_tokens("machine gitlab.com login default password test-x\nmachine example.com login c password test-y\n")
                .is_empty()
        );
        assert_eq!(
            strs(netrc_tokens(
                "machine github.com login test-login-token password x-oauth-basic\nmachine gitlab.com login a password test-no\n"
            )),
            ["test-login-token"]
        );
        assert_eq!(
            strs(netrc_tokens(
                "machine gitlab.com account default login default password test-n\ndefault login b password test-dflt\n"
            )),
            ["test-dflt"]
        );
        assert_eq!(
            strs(git_credentials_tokens(
                "https://test-user-token:x-oauth-basic@github.com\nhttps://x-access-token:test-app@github.com\n"
            )),
            ["test-user-token", "test-app"]
        );
        let claude = r#"{"mcpServers": {"github": {"command": "x", "env": {"GITHUB_PERSONAL_ACCESS_TOKEN": "test-mcp"}}},
            "projects": {"D:/p": {"mcpServers": {"gh": {"env": {"GH_TOKEN": "test-project"}}}}}, "other": "test-ignored"}"#;
        assert_eq!(
            strs(json_tokens(claude).unwrap()),
            ["test-mcp", "test-project"]
        );
        assert!(json_tokens("{not json").is_err());
        // Missing is fine; present but unreadable (here a folder) refuses.
        let dir = std::env::temp_dir().join(format!("news-k5-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        assert!(read_store(&dir.join("absent")).unwrap().is_none());
        std::fs::write(dir.join("present"), "test").unwrap();
        assert_eq!(
            read_store(&dir.join("present")).unwrap().unwrap().as_str(),
            "test"
        );
        assert!(
            read_store(&dir)
                .unwrap_err()
                .message
                .contains("K5 cannot check it")
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn laptop_credentials_are_recognised() {
        let hosts = "github.com:\n    users:\n        someone:\n            oauth_token: test-file-token\n    oauth_token: \"test-quoted\"\n    user: someone\n";
        let t: Vec<String> = hosts_yml_tokens(hosts)
            .iter()
            .map(|z| z.to_string())
            .collect();
        assert_eq!(t, ["test-file-token", "test-quoted"]);
        for yes in [
            "gh:github.com:someone",
            "gh:github.com:",
            "git:https://github.com",
            "git:https://someone@github.com",
            "GIT:https://GitHub.com/Karthik-beta/news.git",
        ] {
            assert!(is_github_target(yes), "{yes}");
        }
        for no in [
            "git:https://gitlab.com",
            "git:https://github.com.attacker.example",
            "news:fred",
            "gh:gitlab.com:x",
            "LegacyGeneric:target=other",
        ] {
            assert!(!is_github_target(no), "{no}");
        }
        assert_eq!(blob_text(b"test-utf8\n").unwrap().as_str(), "test-utf8");
        let utf16: Vec<u8> = "test-utf16"
            .encode_utf16()
            .flat_map(u16::to_le_bytes)
            .collect();
        assert_eq!(blob_text(&utf16).unwrap().as_str(), "test-utf16");
        assert!(blob_text(b"").is_none());
    }

    #[test]
    fn the_upload_seals_both_secrets_for_the_environment_key_and_sets_the_pin() {
        let m = github_ok();
        let pfx = b"\x30\x82test pfx bytes".to_vec();
        block(upload(
            &m,
            APP_TOKEN,
            &pfx,
            "test-password",
            "ab12",
            &mut false,
        ))
        .unwrap();
        let sk = crypto_box::SecretKey::from(SEAL_SECRET_KEY);
        let env = format!("/repos/{OWNER}/{REPO}/environments/{ENVIRONMENT}");
        for (name, want) in [
            (PFX_SECRET, B64.encode(&pfx).into_bytes()),
            (PASSWORD_SECRET, b"test-password".to_vec()),
        ] {
            let sent = m.sent(Method::Put, &api(&format!("{env}/secrets/{name}")));
            assert_eq!(sent.len(), 1, "{name}");
            assert_eq!(sent[0].2.as_deref(), Some(APP_TOKEN));
            let body: Value = serde_json::from_str(&sent[0].3).unwrap();
            assert_eq!(body["key_id"], "test-key-id");
            assert!(
                !sent[0].3.contains("test-password"),
                "{name} went in the clear"
            );
            let sealed = B64
                .decode(body["encrypted_value"].as_str().unwrap())
                .unwrap();
            assert_eq!(sk.unseal(&sealed).unwrap(), want, "{name}");
        }
        let pin = m.sent(
            Method::Patch,
            &api(&format!("{env}/variables/{PIN_VARIABLE}")),
        );
        assert_eq!(
            serde_json::from_str::<Value>(&pin[0].3).unwrap(),
            json!({"name": PIN_VARIABLE, "value": "ab12"})
        );
        // A first run creates the variable.
        let m = github_ok();
        m.set(
            Method::Patch,
            &api(&format!("{env}/variables/{PIN_VARIABLE}")),
            404,
            json!({}),
        );
        m.set(
            Method::Post,
            &api(&format!("{env}/variables")),
            201,
            json!({}),
        );
        block(upload(
            &m,
            APP_TOKEN,
            &pfx,
            "test-password",
            "ab12",
            &mut false,
        ))
        .unwrap();
        assert_eq!(
            m.sent(Method::Post, &api(&format!("{env}/variables")))
                .len(),
            1
        );
        // Every refusal is an error.
        for (method, path, status) in [
            (Method::Get, format!("{env}/secrets/public-key"), 404),
            (Method::Put, format!("{env}/secrets/{PFX_SECRET}"), 403),
            (Method::Put, format!("{env}/secrets/{PFX_SECRET}"), 500),
            (Method::Put, format!("{env}/secrets/{PASSWORD_SECRET}"), 422),
            (
                Method::Patch,
                format!("{env}/variables/{PIN_VARIABLE}"),
                500,
            ),
        ] {
            let m = github_ok();
            m.set(method, &api(&path), status, json!({"message": "no"}));
            let mut changed = false;
            assert!(
                block(upload(
                    &m,
                    APP_TOKEN,
                    &pfx,
                    "test-password",
                    "ab12",
                    &mut changed
                ))
                .is_err(),
                "{path}"
            );
            // GitHub may hold something new once the first secret was set.
            let clean =
                path.ends_with("public-key") || (path.ends_with(PFX_SECRET) && status < 500);
            assert_eq!(changed, !clean, "{path} {status}");
        }
        let m = github_ok();
        m.set(
            Method::Get,
            &api(&format!("{env}/secrets/public-key")),
            200,
            json!({"key_id": "k", "key": "c2hvcnQ="}),
        );
        assert!(
            block(upload(&m, APP_TOKEN, &pfx, "p", "ab", &mut false)).is_err(),
            "a short key"
        );
    }

    #[test]
    fn the_sealed_box_is_libsodiums() {
        // Known answer: the secret key's X25519 public key is the one libsodium derives.
        let sk = crypto_box::SecretKey::from(SEAL_SECRET_KEY);
        assert_eq!(sk.public_key().as_bytes(), &SEAL_PUBLIC_KEY);
        // RFC 7748 §6.1: crypto_box keys are X25519 keys.
        let alice = crypto_box::SecretKey::from(
            <[u8; 32]>::try_from(unhex(
                "77076d0a7318a57d3c16c17251b26645df4c2f87ebc0992ab177fba51db92c2a",
            ))
            .unwrap(),
        );
        assert_eq!(
            alice.public_key().as_bytes().to_vec(),
            unhex("8520f0098930a754748b7ddcb43ef75a0dbf3a0d26381af4eba4a98eaa9b4e6a")
        );
        // A crypto_box_seal ciphertext opens with the matching secret key...
        assert_eq!(sk.unseal(SEAL_CIPHERTEXT).unwrap(), SEAL_PLAINTEXT);
        // ...and ours, made for the public key, opens the same way, fresh each time.
        let pk = crypto_box::PublicKey::from(SEAL_PUBLIC_KEY);
        let a = B64.decode(seal(&pk, SEAL_PLAINTEXT).unwrap()).unwrap();
        let b = B64.decode(seal(&pk, SEAL_PLAINTEXT).unwrap()).unwrap();
        assert_eq!(a.len(), 32 + 16 + SEAL_PLAINTEXT.len());
        assert_ne!(a, b);
        assert_eq!(sk.unseal(&a).unwrap(), SEAL_PLAINTEXT);
        // The wrong key does not open it.
        assert!(alice.unseal(&a).is_err());
    }

    fn unhex(s: &str) -> Vec<u8> {
        (0..s.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap())
            .collect()
    }
}
