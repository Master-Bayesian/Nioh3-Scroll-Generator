//! One slot per target. Localized synonyms must never satisfy two targets
//! with the same effect, or silently substitute a different primary.
use crate::HostError;
use serde_json::Value;
use std::collections::HashSet;

pub(crate) fn invalid() -> HostError {
    HostError::coded("AFFIX_QUERY_INVALID", "AFFIX_QUERY_INVALID")
}

pub(crate) enum Scope {
    Scroll,
    SoulCore,
}

pub(crate) fn groups(p: &Value, primary: &[u16], scope: Scope) -> Result<Vec<Vec<u16>>, HostError> {
    let (slots, variants) = match scope {
        Scope::Scroll => (1..=7, 16),
        Scope::SoulCore => (0..=2, 256),
    };
    if !slots.contains(&primary.len()) {
        return Err(invalid());
    }
    let groups: Vec<Vec<u16>> = match p.get("target_effect_groups") {
        Some(value) => serde_json::from_value(value.clone()).map_err(|_| invalid())?,
        None => primary.iter().map(|&id| vec![id]).collect(),
    };
    let mut unique = HashSet::new();
    if groups.len() != primary.len()
        || groups.iter().zip(primary).any(|(g, id)| {
            g.len() > variants
                || !g.contains(id)
                || g.iter()
                    .any(|&x| x == 0 || x == u16::MAX || !unique.insert(x))
        })
    {
        return Err(invalid());
    }
    Ok(groups)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn groups_preserve_primaries_and_do_not_overlap() -> Result<(), HostError> {
        let parse = |v| groups(&json!({"target_effect_groups":v}), &[5, 8], Scope::Scroll);
        assert_eq!(parse(json!([[3, 5], [8]]))?, vec![vec![3, 5], vec![8]]);
        for invalid in [
            json!([[5]]),
            json!([[6], [8]]),
            json!([[5, 8], [8]]),
            json!([[5], [8, 8]]),
            json!([[5, 65535], [8]]),
            json!([[5], [8, 65536]]),
        ] {
            assert_eq!(
                parse(invalid).err().and_then(|e| e.code),
                Some("AFFIX_QUERY_INVALID")
            );
        }
        assert!(groups(&json!({}), &[], Scope::SoulCore)?.is_empty());
        assert!(groups(&json!({}), &[], Scope::Scroll).is_err());
        assert_eq!(
            groups(&json!({}), &[5, 8], Scope::Scroll)?,
            vec![vec![5], vec![8]]
        );
        Ok(())
    }
}
