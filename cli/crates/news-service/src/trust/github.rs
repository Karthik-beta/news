//! `trust-board`'s GitHub part (ADR 0019 §5 steps 1–3 and 5): Karthik's device-flow sign-in to the
//! "News signing setup" app, the app and K4 checks, and the upload of the sealed PFX, its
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

const API: &str = "https://api.github.com";
const DEVICE_CODE_URL: &str = "https://github.com/login/device/code";
const TOKEN_URL: &str = "https://github.com/login/oauth/access_token";
const DEVICE_GRANT: &str = "urn:ietf:params:oauth:grant-type:device_code";
const ALLOWED_HOSTS: [&str; 2] = ["github.com", "api.github.com"];

/// Exactly what the signing-setup app may do; `contents: read` is still allowed beside them (§5
/// step 1), though trust-board no longer reads CODEOWNERS.
const APP_PERMISSIONS: [(&str, &str); 3] = [
    ("environments", "write"),
    ("actions", "read"),
    ("metadata", "read"),
];
const OPTIONAL_PERMISSION: (&str, &str) = ("contents", "read");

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

// ---- 3. K4 ------------------------------------------------------------------------------------

/// The `board-release` environment is as K4 sets it. One GitHub login (ADR 0019 §5, 2 Dec 2026):
/// no code-owner ruleset, and self-review is allowed, so Karthik can approve a release he merged.
pub async fn check_k4<H: Http>(h: &H, token: &str) -> Result<(), NewsError> {
    let k4 = |what: String| {
        NewsError::precondition(format!("K4 is not in force: {what}")).with_hint(
            "run `pwsh scripts/board-ruleset.ps1` with your own login (K4), then trust-board again",
        )
    };
    let repo = format!("/repos/{OWNER}/{REPO}");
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
    Ok(())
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
        block(check_k4(&github_ok(), APP_TOKEN)).unwrap();
        // One login (2 Dec 2026): self-review allowed and no code-owner ruleset still pass.
        let m = github_ok();
        m.set(
            Method::Get,
            &api(&format!("/repos/{OWNER}/{REPO}/environments/{ENVIRONMENT}")),
            200,
            json!({"name": ENVIRONMENT, "can_admins_bypass": false,
                "protection_rules": [{"type": "required_reviewers", "prevent_self_review": false,
                    "reviewers": [{"type": "User", "reviewer": {"login": OWNER}}]}],
                "deployment_branch_policy": {"protected_branches": false, "custom_branch_policies": true}}),
        );
        block(check_k4(&m, APP_TOKEN)).unwrap();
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
        let cases: Vec<(&str, String, u16, Value, &str)> = vec![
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
