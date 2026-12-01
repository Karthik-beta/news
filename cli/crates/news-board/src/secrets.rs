//! Credentials (ADR 0019 §9). Karthik types one into a field; Board sends it once, in a
//! `credential.set` request to the service, which keeps it in its admin-only vault. Board stores no
//! credential and cannot read one back: it shows only whether each is set (`credential.list`). The
//! value is never shown, logged or put in a message, and the field's `Debug` output is masked.

use news_core::secrets::Secret;
use serde_json::{Value, json};

/// A secret being typed. Cleared on save and on drop; never printed.
#[derive(Default)]
pub struct Entry(String);

impl std::fmt::Debug for Entry {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Entry(<{} characters>)", self.0.chars().count())
    }
}

impl Entry {
    pub fn buffer(&mut self) -> &mut String {
        &mut self.0
    }

    pub fn is_empty(&self) -> bool {
        self.0.trim().is_empty()
    }

    /// Take the typed text, leaving the field empty (and the old buffer wiped).
    fn take(&mut self) -> String {
        let v = self.0.trim().to_owned();
        wipe(std::mem::take(&mut self.0));
        v
    }
}

impl Drop for Entry {
    fn drop(&mut self) {
        wipe(std::mem::take(&mut self.0));
    }
}

fn wipe(s: String) {
    let mut b = s.into_bytes();
    b.fill(0);
}

/// The args of `credential.set` for what was typed for `secret`; the field is emptied either way.
pub fn set_args(secret: &Secret, entry: &mut Entry) -> Result<Value, String> {
    let value = entry.take();
    if value.is_empty() {
        return Err(format!("Type the {} first.", secret.label));
    }
    Ok(json!({"name": secret.name, "value": value}))
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use news_core::secrets::SECRETS;

    #[test]
    fn the_field_is_emptied_and_its_debug_is_masked() {
        let mut e = Entry::default();
        e.buffer().push_str("  sentinel-secret-7f3a9c ");
        assert!(!format!("{e:?}").contains("sentinel"));
        let args = set_args(&SECRETS[0], &mut e).unwrap();
        assert_eq!(
            args,
            json!({"name": "write-api-key", "value": "sentinel-secret-7f3a9c"})
        );
        assert!(e.is_empty());
        assert!(
            set_args(&SECRETS[0], &mut e).is_err(),
            "an empty field sends nothing"
        );
    }
}
