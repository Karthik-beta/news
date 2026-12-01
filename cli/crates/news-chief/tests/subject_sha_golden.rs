//! Golden vectors for the approval hashes (`contracts/cli/golden/subject-sha.v1.json`), so a client
//! that is not Rust (a C# Board) can prove it hashes exactly like `news_core::tier::gate_sha`,
//! `form_sha` and `news_chief::gates::{subject_sha, shown_summary, gate_sha}`.
//!
//! Each case is raw JSON text, parsed the way the service and Board parse it (serde_json), hashed by
//! the real functions, with the exact bytes written next to the digest. The test rebuilds the whole
//! file and fails on any difference; `NEWS_UPDATE_GOLDEN=1` rewrites it after a deliberate change.
//! A deliberate change is a break for every client: bump the file's version, do not edit it in place.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use news_chief::gates::{self, GateOpen};
use news_core::tier;
use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};
use std::path::PathBuf;

/// (name, function, JSON text of the input). Functions: `gate_sha` (input `{summary, preview?}`),
/// `subject_sha` and `form_sha` (input is the value itself), `gate_open` (input
/// `{subject, summary, preview?, whole_subject}`: what Chief hashes when it opens a gate).
const CASES: &[(&str, &str, &str)] = &[
    // --- gate_sha: the plain gate and the preview rule
    ("gate plain", "gate_sha", r#"{"summary": {"text": "Plan"}}"#),
    (
        "gate with preview",
        "gate_sha",
        r#"{"summary": {"text": "Plan", "figures": 3}, "preview": {"draft": 1}}"#,
    ),
    (
        "gate preview null is the same as none",
        "gate_sha",
        r#"{"summary": {"text": "Plan"}, "preview": null}"#,
    ),
    (
        "gate summary keys in any order",
        "gate_sha",
        r#"{"preview": {"b": 2, "a": 1}, "summary": {"text": "Plan", "subject_items": ["a", "b"], "subject_hash": "ab"}}"#,
    ),
    (
        "gate summary that is not an object",
        "gate_sha",
        r#"{"summary": "just text"}"#,
    ),
    ("gate summary null", "gate_sha", r#"{"summary": null}"#),
    (
        "gate empty containers",
        "gate_sha",
        r#"{"summary": {}, "preview": []}"#,
    ),
    // --- subject_sha: structure
    ("subject empty object", "subject_sha", "{}"),
    ("subject empty array", "subject_sha", "[]"),
    ("subject null", "subject_sha", "null"),
    ("subject true", "subject_sha", "true"),
    ("subject false", "subject_sha", "false"),
    ("subject empty string", "subject_sha", r#""""#),
    (
        "subject empty strings and containers nested",
        "subject_sha",
        r#"{"a": "", "b": [], "c": {}, "d": null, "e": [[], {}, ""]}"#,
    ),
    (
        "subject nested objects, keys not sorted",
        "subject_sha",
        r#"{"z": {"y": {"x": 1, "b": [ {"q": 1, "p": 2}, {"n": null, "m": true} ], "a": 0}, "a": 1}, "b": 2, "a": {"c": 3, "b": 2, "a": 1}}"#,
    ),
    (
        "subject array order is kept",
        "subject_sha",
        r#"{"items": [3, 1, 2, "b", "a", null]}"#,
    ),
    (
        "subject whitespace in the text is not hashed",
        "subject_sha",
        "  {  \"b\" :\n 1 ,\t\"a\"  : [ 1 ,\r\n 2 ] }  ",
    ),
    (
        "subject keys sort as bytes: upper before lower, digits before letters, underscore after upper",
        "subject_sha",
        r#"{"b": 1, "a": 2, "B": 3, "A": 4, "_": 5, "1": 6, "10": 7, "2": 8, "a b": 9, "a-b": 10, "": 11}"#,
    ),
    (
        "subject keys sort by UTF-8 bytes, not UTF-16: U+E000 before U+1F600",
        "subject_sha",
        r#"{"\ud83d\ude00": 1, "\ue000": 2, "\uffff": 3, "z": 4}"#,
    ),
    (
        "subject duplicate key: the last one wins",
        "subject_sha",
        r#"{"a": 1, "b": 2, "a": 3}"#,
    ),
    (
        "subject key with escapes and unicode",
        "subject_sha",
        r#"{"a\"b\\c\n\u0001\u0928": 1, "\u00e9": 2}"#,
    ),
    // --- strings
    (
        "string escapes: quote and backslash",
        "subject_sha",
        r#"{"s": "say \"hi\" \\ and a/slash \/"}"#,
    ),
    (
        "string escapes: short forms",
        "subject_sha",
        r#"{"s": "\b\f\n\r\t"}"#,
    ),
    (
        "string escapes: control characters use lower-case \\u00xx",
        "subject_sha",
        r#"{"s": "\u0000\u0001\u0007\u000b\u000e\u001a\u001f \u007f"}"#,
    ),
    (
        "string escapes: U+2028 and U+2029 stay raw",
        "subject_sha",
        r#"{"s": "a\u2028b\u2029c"}"#,
    ),
    (
        "string escapes: \\u written for plain letters is read back as the letter",
        "subject_sha",
        r#"{"s": "A\u00e9d / \/"}"#,
    ),
    (
        "unicode: Devanagari",
        "subject_sha",
        r#"{"title": "\u0928\u092e\u0938\u094d\u0924\u0947 \u0926\u0941\u0928\u093f\u092f\u093e", "figure": "\u0967\u0968\u0969"}"#,
    ),
    (
        "unicode: emoji and a flag (surrogate pairs in the text, one 4-byte scalar each)",
        "subject_sha",
        r#"{"s": "\ud83d\ude00 \ud83c\uddee\ud83c\uddf3 \ud83d\udc68\u200d\ud83d\udc69\u200d\ud83d\udc67"}"#,
    ),
    (
        "unicode: combining marks are not normalised",
        "subject_sha",
        r#"{"nfc": "\u00e9", "nfd": "e\u0301", "marks": "a\u0300\u0301\u0302", "hangul": "\u1100\u1161\u11a8"}"#,
    ),
    (
        "unicode: zero-width, BOM and non-breaking space are kept",
        "subject_sha",
        r#"{"s": "a\u200bb\ufeffc\u00a0d\u2060"}"#,
    ),
    (
        "unicode: U+FFFF and the last scalar",
        "subject_sha",
        r#"{"s": "\uffff\udbff\udfff"}"#,
    ),
    // --- numbers, as serde_json reads them (no arbitrary_precision)
    (
        "number integers",
        "subject_sha",
        r#"{"n": [0, 1, -1, 42, -42, 1000000]}"#,
    ),
    (
        "number integer limits",
        "subject_sha",
        r#"{"n": [9007199254740991, 9007199254740992, 9007199254740993, 9223372036854775807, -9223372036854775808, 18446744073709551615]}"#,
    ),
    (
        "number integers beyond u64 become doubles",
        "subject_sha",
        r#"{"n": [18446744073709551616, -9223372036854775809, 123456789012345678901234567890]}"#,
    ),
    (
        "number decimals",
        "subject_sha",
        r#"{"n": [0.1, 0.5, -0.5, 1.5, 3.14159, 0.30000000000000004, 2.5, 100.25, 1234.5678]}"#,
    ),
    (
        "number whole decimals keep .0",
        "subject_sha",
        r#"{"n": [1.0, -1.0, 100.0, 0.0, 1.50, 2.000]}"#,
    ),
    (
        "number zero forms",
        "subject_sha",
        r#"{"n": [0, -0, 0.0, -0.0, 0e0, 0e5]}"#,
    ),
    (
        "number exponent forms become doubles",
        "subject_sha",
        r#"{"n": [1e2, 1E2, 1e+2, 1.5e2, 25e-1, 1e0, 12e0, -1e2]}"#,
    ),
    (
        "number small and large exponents switch to scientific form",
        "subject_sha",
        r#"{"n": [1e15, 1e16, 1.5e16, 123456789012345680000.0, 1e21, 1e300, 1.7976931348623157e308, 1e-5, 1e-6, 0.00001234, 1.5e-7, 5e-324, 2.2250738585072014e-308]}"#,
    ),
    (
        "number precision beyond a double is rounded to the shortest form",
        "subject_sha",
        r#"{"n": [0.1234567890123456789, 1.00000000000000001, 9007199254740993.0, 4.35, 0.1e1]}"#,
    ),
    // --- form_sha: same bytes rule, its own function
    (
        "form plain",
        "form_sha",
        r#"{"fields": [{"name": "region", "value": "IN"}, {"name": "limit", "value": 5}], "title": "Pick"}"#,
    ),
    (
        "form unicode",
        "form_sha",
        r#"{"title": "\u0928\u092e\u0938\u094d\u0924\u0947 \ud83d\ude00", "fields": []}"#,
    ),
    // --- gate_open: summary as shown, whole_subject and subject_items
    (
        "gate_open whole_subject false, subject with items",
        "gate_open",
        r#"{"subject": {"items": ["a", 81], "draft_id": 7}, "summary": {"text": "Plan"}, "whole_subject": false}"#,
    ),
    (
        "gate_open whole_subject true, subject without items",
        "gate_open",
        r#"{"subject": {"draft": 7}, "summary": {"text": "Plan", "figures": [1, 2.5]}, "whole_subject": true}"#,
    ),
    (
        "gate_open whole_subject false, subject without items",
        "gate_open",
        r#"{"subject": {"draft": 7}, "summary": {"text": "Plan"}, "whole_subject": false}"#,
    ),
    (
        "gate_open a forged subject_hash and subject_items in the producer summary are replaced or dropped",
        "gate_open",
        r#"{"subject": {"items": ["real"], "n": 1}, "summary": {"text": "Plan", "subject_hash": "00", "subject_items": ["forged"], "whole_subject": true}, "whole_subject": false}"#,
    ),
    (
        "gate_open forged subject_items dropped when the subject has none",
        "gate_open",
        r#"{"subject": {"n": 1}, "summary": {"text": "Plan", "subject_items": ["forged"]}, "whole_subject": false}"#,
    ),
    (
        "gate_open with a preview",
        "gate_open",
        r#"{"subject": {"items": [1]}, "summary": {"text": "Plan"}, "preview": {"diff": "a\nb"}, "whole_subject": true}"#,
    ),
    (
        "gate_open preview null is the same as none",
        "gate_open",
        r#"{"subject": {"items": [1]}, "summary": {"text": "Plan"}, "preview": null, "whole_subject": true}"#,
    ),
    (
        "gate_open summary that is not an object is shown as it is",
        "gate_open",
        r#"{"subject": {"items": [1]}, "summary": "text only", "whole_subject": true}"#,
    ),
    (
        "gate_open unicode and numbers in subject and summary",
        "gate_open",
        r#"{"subject": {"items": ["\u0928", 1e2, 18446744073709551615], "t": "\ud83d\ude00"}, "summary": {"text": "\u00e9 e\u0301", "n": 0.1}, "whole_subject": true}"#,
    ),
];

fn golden_path() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../../contracts/cli/golden/subject-sha.v1.json")
}

/// The bytes a gate's hash covers: `{"preview": …, "summary": …}`, a JSON `null` preview as none.
fn gate_bytes(summary: &Value, preview: Option<&Value>) -> Vec<u8> {
    let preview = preview.filter(|p| !p.is_null());
    serde_json::to_vec(&json!({"preview": preview, "summary": summary})).unwrap()
}

/// Canonical bytes, the digest the real function gives, and any extra expected values.
fn run(function: &str, input: &Value) -> (Vec<u8>, [u8; 32], Map<String, Value>) {
    let mut extra = Map::new();
    let (bytes, sha) = match function {
        "gate_sha" => {
            let preview = input.get("preview");
            (
                gate_bytes(&input["summary"], preview),
                tier::gate_sha(&input["summary"], preview),
            )
        }
        "subject_sha" => (
            serde_json::to_vec(input).unwrap(),
            gates::subject_sha(input),
        ),
        "form_sha" => (serde_json::to_vec(input).unwrap(), tier::form_sha(input)),
        "gate_open" => {
            let g = GateOpen {
                gate: "plan".into(),
                subject: input["subject"].clone(),
                summary: input["summary"].clone(),
                preview: input.get("preview").cloned(),
                whole_subject: input["whole_subject"] == true,
            };
            let shown = gates::shown_summary(&g);
            extra.insert(
                "subject_hash_hex".into(),
                json!(tier::hex(&gates::subject_sha(&g.subject))),
            );
            let bytes = gate_bytes(&shown, g.preview.as_ref());
            extra.insert("shown_summary".into(), shown);
            (bytes, gates::gate_sha(&g))
        }
        other => panic!("unknown function {other}"),
    };
    // The written bytes must be what the real function hashes.
    assert_eq!(
        Sha256::digest(&bytes)[..],
        sha[..],
        "{function}: bytes and hash disagree"
    );
    (bytes, sha, extra)
}

fn build() -> String {
    let cases: Vec<Value> = CASES
        .iter()
        .map(|(name, function, text)| {
            let input: Value = serde_json::from_str(text).unwrap_or_else(|e| panic!("{name}: {e}"));
            let (bytes, sha, extra) = run(function, &input);
            let canonical = String::from_utf8(bytes.clone()).unwrap();
            let mut case = Map::new();
            case.insert("name".into(), json!(name));
            case.insert("function".into(), json!(function));
            case.insert("input_text".into(), json!(text));
            case.insert("input".into(), input);
            case.insert("canonical_bytes_utf8".into(), json!(canonical));
            case.insert("canonical_bytes_hex".into(), json!(tier::hex(&bytes)));
            case.insert("sha256_hex".into(), json!(tier::hex(&sha)));
            case.extend(extra);
            Value::Object(case)
        })
        .collect();
    let file = json!({
        "version": 1,
        "about": "Golden vectors for the approval hashes. See README.md in this folder for the rules. Generated by cli/crates/news-chief/tests/subject_sha_golden.rs (NEWS_UPDATE_GOLDEN=1); do not edit by hand.",
        "cases": cases,
    });
    // ASCII only, so no editor or transport can alter a code point; a JSON parser reads it back the same.
    let pretty = serde_json::to_string_pretty(&file).unwrap();
    let mut out = String::with_capacity(pretty.len());
    for c in pretty.chars() {
        if c.is_ascii() {
            out.push(c);
        } else {
            let mut buf = [0u16; 2];
            for unit in c.encode_utf16(&mut buf) {
                out.push_str(&format!("\\u{unit:04x}"));
            }
        }
    }
    out.push('\n');
    out
}

#[test]
fn the_golden_vectors_match_what_the_hash_functions_give() {
    let text = build();
    let path = golden_path();
    if std::env::var_os("NEWS_UPDATE_GOLDEN").is_some() {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, &text).unwrap();
        return;
    }
    let want = std::fs::read_to_string(&path)
        .unwrap_or_else(|e| panic!("{}: {e}; run with NEWS_UPDATE_GOLDEN=1", path.display()))
        .replace("\r\n", "\n");
    assert!(
        text == want,
        "{} differs from what the code gives. A change to a hash is a break for every client: bump \
         the version and tell the Board client; NEWS_UPDATE_GOLDEN=1 rewrites the file",
        path.display()
    );
}

#[test]
fn the_golden_file_stands_on_its_own() {
    // What a client does: read the file, hash `canonical_bytes_utf8` as UTF-8, compare digests.
    if std::env::var_os("NEWS_UPDATE_GOLDEN").is_some() {
        return; // the other test is writing the file
    }
    let text = std::fs::read_to_string(golden_path()).unwrap();
    let file: Value = serde_json::from_str(&text).unwrap();
    let cases = file["cases"].as_array().unwrap();
    assert_eq!(cases.len(), CASES.len());
    for c in cases {
        let bytes = c["canonical_bytes_utf8"].as_str().unwrap().as_bytes();
        assert_eq!(
            tier::hex(bytes),
            c["canonical_bytes_hex"].as_str().unwrap(),
            "{}",
            c["name"]
        );
        assert_eq!(
            tier::hex(&Sha256::digest(bytes)),
            c["sha256_hex"].as_str().unwrap(),
            "{}",
            c["name"]
        );
    }
}
