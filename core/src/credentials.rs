//! Android stores sealed credentials in the existing device-only columns.
//! Other shells and legacy values keep their existing representation.
use std::sync::OnceLock;
type Vault = fn(bool, &str) -> Result<String, String>;
static VAULT: OnceLock<Vault> = OnceLock::new();
const PREFIX: &str = "gc-keystore:v1:";

pub fn register(vault: Vault) {
    VAULT.set(vault).expect("Android Keystore registered twice");
}

fn transform(value: String, seal: bool, vault: Option<&Vault>) -> rusqlite::Result<String> {
    let Some(vault) = vault else {
        return Ok(value);
    };
    if value.is_empty() {
        return Ok(value);
    }
    let text = if seal {
        &value
    } else if let Some(data) = value.strip_prefix(PREFIX) {
        data
    } else {
        return Ok(value);
    };
    let changed = vault(seal, text)
        .map_err(|reason| rusqlite::Error::ToSqlConversionFailure(reason.into()))?;
    Ok(if seal {
        format!("{PREFIX}{changed}")
    } else {
        changed
    })
}

pub(crate) fn seal(value: Option<String>) -> rusqlite::Result<Option<String>> {
    value.map(|s| transform(s, true, VAULT.get())).transpose()
}

pub(crate) fn open(value: Option<String>) -> rusqlite::Result<Option<String>> {
    value.map(|s| transform(s, false, VAULT.get())).transpose()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn keeps_legacy_secrets_and_never_uses_ciphertext_when_the_key_is_lost() {
        let vault: Vault = |_, value| Ok(value.chars().rev().collect());
        let lost: Vault = |_, _| Err("unavailable".into());
        let raw = "demo".to_owned();
        assert_eq!(transform(raw.clone(), false, Some(&vault)).unwrap(), raw);
        let sealed = transform(raw.clone(), true, Some(&vault)).unwrap();
        assert_ne!(sealed, raw);
        assert!(transform(sealed.clone(), false, Some(&lost)).is_err());
        assert_eq!(transform(sealed, false, Some(&vault)).unwrap(), raw);
        assert!(transform(raw, true, Some(&lost)).is_err());
    }
}
