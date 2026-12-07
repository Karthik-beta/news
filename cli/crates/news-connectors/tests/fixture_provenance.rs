//! Every SEC, FRED and BLS fixture is a valid file that `fixtures/README.md` labels Recorded or
//! Synthetic, so a synthetic file can never pass for a recording and an unlisted file fails CI (#9).

#![allow(clippy::unwrap_used)]

use std::path::Path;

/// `pattern` has at most one `*`, as the README writes them.
fn matches(pattern: &str, path: &str) -> bool {
    match pattern.split_once('*') {
        Some((pre, post)) => {
            path.len() >= pre.len() + post.len() && path.starts_with(pre) && path.ends_with(post)
        }
        None => pattern == path,
    }
}

/// The README rows (`| `a`, `b` | origin | licence |`) as (patterns, origin).
fn rows(readme: &str) -> Vec<(Vec<String>, String)> {
    readme
        .lines()
        .filter(|l| l.starts_with("| `"))
        .filter_map(|l| {
            let mut cells = l.trim_matches('|').split('|');
            let (files, origin) = (cells.next()?, cells.next()?);
            let pats = files
                .split('`')
                .enumerate()
                .filter(|(i, _)| i % 2 == 1)
                .map(|(_, s)| s.to_owned())
                .collect();
            Some((pats, origin.to_owned()))
        })
        .collect()
}

/// Origins of the README rows that name `path`.
fn origins(rows: &[(Vec<String>, String)], path: &str) -> Vec<String> {
    rows.iter()
        .filter(|(pats, _)| pats.iter().any(|p| matches(p, path)))
        .map(|(_, o)| o.clone())
        .collect()
}

#[test]
fn every_sec_fred_and_bls_fixture_is_listed_as_recorded_or_synthetic() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
    let rows = rows(&std::fs::read_to_string(root.join("README.md")).unwrap());
    let mut seen = 0;
    for dir in ["sec", "fred", "bls"] {
        for e in std::fs::read_dir(root.join(dir)).unwrap().flatten() {
            let name = format!("{dir}/{}", e.file_name().to_string_lossy());
            let bytes = std::fs::read(e.path()).unwrap();
            assert!(!bytes.is_empty(), "{name} is empty");
            if name.ends_with(".json") {
                serde_json::from_slice::<serde_json::Value>(&bytes)
                    .unwrap_or_else(|err| panic!("{name} is not JSON: {err}"));
            }
            let got = origins(&rows, &name);
            assert!(
                !got.is_empty(),
                "{name} is not listed in fixtures/README.md"
            );
            for o in &got {
                assert!(
                    o.contains("**Recorded**") || o.contains("**Synthetic**"),
                    "{name}: origin does not say Recorded or Synthetic: {o}"
                );
            }
            // BLS data files are real responses: a rewrite as synthetic must be a deliberate edit.
            if dir == "bls" {
                assert!(got.iter().all(|o| o.contains("**Recorded**")), "{name}");
            }
            seen += 1;
        }
    }
    assert!(seen >= 15, "only {seen} fixtures seen");
}

#[test]
fn the_readme_matcher_sees_what_it_should() {
    let rows =
        rows("| `a/*.json`, `b/x.htm` | **Synthetic** | - |\n| `a/y.json` | **Recorded** | - |\n");
    assert_eq!(origins(&rows, "a/y.json").len(), 2);
    assert_eq!(origins(&rows, "b/x.htm").len(), 1);
    assert!(origins(&rows, "b/z.htm").is_empty());
    assert!(!matches("a/*.json", "a/y.txt"));
}
