//! Read-only discovery for a damaged batch reminder. Only the protected
//! worker can interpret a journal or decide what actually reached the game.
use serde_json::{json, Value};
use std::{io, path::Path, time::UNIX_EPOCH};

const PAGE: usize = 12;

pub fn claims(data: &Path, page: u32) -> Result<Value, String> {
    let offset = (page as usize)
        .checked_mul(PAGE)
        .ok_or("BATCH_HISTORY_PAGE")?;
    let io_error = |_: io::Error| "BATCH_HISTORY_UNAVAILABLE".to_string();
    let batches = data.join("live-add").join("batches");
    let entries = match std::fs::read_dir(batches) {
        Ok(entries) => entries,
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            return Ok(json!({"claims": [], "more": false}));
        }
        Err(error) => return Err(io_error(error)),
    };
    let mut ordered = Vec::new();
    for entry in entries {
        let entry = entry.map_err(io_error)?;
        let Some(name) = entry.file_name().to_str().map(str::to_string) else {
            continue;
        };
        if !uuid::Uuid::parse_str(&name).is_ok_and(|id| id.to_string() == name)
            || !entry.file_type().map_err(io_error)?.is_dir()
        {
            continue;
        }
        let claim = match entry.path().join("claim.json").symlink_metadata() {
            Ok(value) if value.is_file() => value,
            Ok(_) => continue,
            Err(error) if error.kind() == io::ErrorKind::NotFound => continue,
            Err(error) => return Err(io_error(error)),
        };
        let claimed_at = claim
            .modified()
            .map_err(io_error)?
            .duration_since(UNIX_EPOCH)
            .map_err(|_| "BATCH_HISTORY_UNAVAILABLE")?
            .as_millis();
        ordered.push((claimed_at, name));
    }
    ordered.sort_unstable_by(|a, b| b.cmp(a));
    let more = ordered.len() > offset.saturating_add(PAGE);
    let claims = ordered
        .into_iter()
        .skip(offset)
        .take(PAGE)
        .map(|(time, id)| json!({"batch_id":id,"claimed_at":time}))
        .collect::<Vec<_>>();
    Ok(json!({"claims":claims,"more":more}))
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;

    #[test]
    fn discovery_pages_only_claimed_ids_and_never_interprets_or_changes_contents() {
        let root = std::env::temp_dir().join(format!("studio-claims-{}", uuid::Uuid::new_v4()));
        let batches = root.join("live-add").join("batches");
        assert_eq!(claims(&root, 0).unwrap(), json!({"claims":[],"more":false}));
        assert!(!root.exists());
        let mut ids = Vec::new();
        for number in 0..=PAGE {
            let id = uuid::Uuid::new_v4().to_string();
            let dir = batches.join(&id);
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::write(dir.join("claim.json"), format!("private-{number}")).unwrap();
            ids.push(id);
        }
        std::fs::create_dir(batches.join(uuid::Uuid::new_v4().to_string())).unwrap();
        std::fs::create_dir(batches.join("unknown")).unwrap();
        std::fs::write(batches.join("unknown/claim.json"), b"private").unwrap();
        let first = claims(&root, 0).unwrap();
        let second = claims(&root, 1).unwrap();
        assert_eq!(first["more"], true);
        assert_eq!(second["more"], false);
        assert_eq!(first["claims"].as_array().unwrap().len(), PAGE);
        assert_eq!(second["claims"].as_array().unwrap().len(), 1);
        assert!(!first.to_string().contains("private"));
        let mut listed = Vec::new();
        for page in [first, second] {
            for row in page["claims"].as_array().unwrap() {
                assert_eq!(row.as_object().unwrap().len(), 2);
                assert!(row["claimed_at"].is_u64());
                listed.push(row["batch_id"].as_str().unwrap().to_owned());
            }
        }
        assert_eq!(
            std::fs::read_to_string(batches.join(&ids[0]).join("claim.json")).unwrap(),
            "private-0"
        );
        ids.sort();
        listed.sort();
        assert_eq!(listed, ids);
        std::fs::remove_dir_all(root).unwrap();
    }
}
