//! Find the newest signed release a channel may install. One unreadable
//! manifest is skipped. It never turns into "no update available".
use super::{
    channel_accepts_manifest,
    failure::{Failure, Step},
    version, Manifest,
};
use serde_json::Value;
use std::{future::Future, time::Duration};

const RELEASES: &str =
    "https://api.github.com/repos/Master-Bayesian/Nioh3-Scroll-Generator/releases?per_page=20";
const DOWNLOADS: &str =
    "https://github.com/Master-Bayesian/Nioh3-Scroll-Generator/releases/download/";
const RELEASE_LIMIT: usize = 20;
/// The host itself is failing after this many, so stop waiting for the rest.
const UNREADABLE_LIMIT: usize = 3;
const RETRY_PAUSE: Duration = Duration::from_millis(500);

pub(super) trait Source: Sync {
    fn get(
        &self,
        step: Step,
        url: &str,
        limit: usize,
    ) -> impl Future<Output = Result<Vec<u8>, Failure>> + Send;
}

#[derive(Debug)]
pub(super) struct Discovery {
    pub(super) offer: Option<Manifest>,
    pub(super) skipped: Vec<Failure>,
}

async fn get_with_retry(
    source: &impl Source,
    step: Step,
    url: &str,
    limit: usize,
) -> Result<Vec<u8>, Failure> {
    match source.get(step, url, limit).await {
        Err(failure) if failure.is_transient() => {
            tokio::time::sleep(RETRY_PAUSE).await;
            source.get(step, url, limit).await
        }
        settled => settled,
    }
}

/// Manifest addresses worth reading, newest tag first. The unsigned tag only
/// saves requests. The signed manifest still decides what can be offered.
fn candidates(releases: &[Value], channel: &str, installed: &str) -> Result<Vec<String>, Failure> {
    let mut found = Vec::new();
    for release in releases.iter().take(RELEASE_LIMIT) {
        if release["draft"] == true || (channel == "stable" && release["prerelease"] == true) {
            continue;
        }
        let Some(asset) = release["assets"]
            .as_array()
            .and_then(|assets| assets.iter().find(|a| a["name"] == "tauri-update.json"))
        else {
            continue;
        };
        let tag = release["tag_name"]
            .as_str()
            .and_then(|tag| version(tag.strip_prefix('v').unwrap_or(tag)));
        if tag.is_some() && tag <= version(installed) {
            continue;
        }
        let url = asset["browser_download_url"]
            .as_str()
            .filter(|url| url.starts_with(DOWNLOADS))
            .ok_or_else(|| Failure::new(Step::ReleaseList, "UPDATE_ORIGIN_INVALID"))?;
        found.push((tag, url.to_owned()));
    }
    found.sort_by_key(|(tag, _)| std::cmp::Reverse(*tag));
    Ok(found.into_iter().map(|(_, url)| url).collect())
}

pub(super) async fn discover(
    source: &impl Source,
    channel: &str,
    installed: &str,
    validate: fn(&Manifest) -> Result<(), String>,
) -> Result<Discovery, Failure> {
    let list = get_with_retry(source, Step::ReleaseList, RELEASES, 1_048_576).await?;
    let releases: Vec<Value> = serde_json::from_slice(&list)
        .map_err(|_| Failure::new(Step::ReleaseList, "UPDATE_RESPONSE_INVALID"))?;
    let mut skipped = Vec::new();
    for url in candidates(&releases, channel, installed)? {
        let read = get_with_retry(source, Step::Manifest, &url, 131_072)
            .await
            .and_then(|bytes| {
                serde_json::from_slice::<Manifest>(&bytes)
                    .map_err(|_| Failure::new(Step::Manifest, "UPDATE_RESPONSE_INVALID"))
            });
        let manifest = match read {
            Ok(manifest) => manifest,
            Err(failure) => {
                skipped.push(failure);
                if skipped.len() == UNREADABLE_LIMIT {
                    break;
                }
                continue;
            }
        };
        // A manifest that was read but fails its signature is not a network
        // fault. Refuse the whole check instead of looking for another one.
        validate(&manifest).map_err(|error| Failure::local(Step::Manifest, &error))?;
        if channel_accepts_manifest(channel, &manifest.channel)
            && version(&manifest.version) > version(installed)
        {
            return Ok(Discovery {
                offer: Some(manifest),
                skipped,
            });
        }
    }
    match skipped.first() {
        Some(failure) => Err(failure.clone()),
        None => Ok(Discovery {
            offer: None,
            skipped,
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::{collections::HashMap, sync::Mutex};

    type Answer = Result<Vec<u8>, Failure>;

    #[derive(Default)]
    struct Feed {
        answers: Mutex<HashMap<String, Vec<Answer>>>,
        asked: Mutex<Vec<String>>,
    }

    impl Feed {
        /// Answers are used in order. The last one repeats.
        fn with(self, url: &str, answers: Vec<Answer>) -> Self {
            self.answers.lock().unwrap().insert(url.into(), answers);
            self
        }

        fn manifests_read(&self) -> Vec<String> {
            let asked = self.asked.lock().unwrap();
            asked
                .iter()
                .filter(|url| *url != RELEASES)
                .cloned()
                .collect()
        }
    }

    impl Source for Feed {
        async fn get(&self, _: Step, url: &str, _: usize) -> Result<Vec<u8>, Failure> {
            self.asked.lock().unwrap().push(url.into());
            let mut answers = self.answers.lock().unwrap();
            let answers = answers.get_mut(url).expect("unexpected address");
            if answers.len() > 1 {
                answers.remove(0)
            } else {
                answers[0].clone()
            }
        }
    }

    fn url(tag: &str) -> String {
        format!("{DOWNLOADS}v{tag}/tauri-update.json")
    }

    fn list(tags: &[&str]) -> Vec<Answer> {
        let releases: Vec<_> = tags
            .iter()
            .map(|tag| {
                json!({"tag_name":format!("v{tag}"),"draft":false,"prerelease":tag.contains('-'),
                "assets":[{"name":"tauri-update.json","browser_download_url":url(tag)}]})
            })
            .collect();
        vec![Ok(serde_json::to_vec(&releases).unwrap())]
    }

    fn manifest(version: &str) -> Vec<Answer> {
        let channel = if version.contains('-') {
            "beta"
        } else {
            "stable"
        };
        vec![Ok(
            json!({"schema":"","version":version,"channel":channel,"platform":"","notes":"",
            "asset":{"name":"","url":"","size":1,"sha256":""},"signature":""})
            .to_string()
            .into_bytes(),
        )]
    }

    fn lost() -> Result<Vec<u8>, Failure> {
        Err(Failure::new(Step::Manifest, "UPDATE_NETWORK_TIMEOUT"))
    }

    async fn check(feed: &Feed, channel: &str) -> Result<Discovery, Failure> {
        discover(feed, channel, "1.0.0", |_| Ok(())).await
    }

    fn offered(found: &Discovery) -> Option<&str> {
        found.offer.as_ref().map(|m| m.version.as_str())
    }

    #[tokio::test]
    async fn a_current_client_reads_no_manifest() {
        let feed = Feed::default().with(RELEASES, list(&["1.0.0", "0.9.0"]));
        assert!(check(&feed, "stable").await.unwrap().offer.is_none());
        assert!(feed.manifests_read().is_empty());
    }

    #[tokio::test]
    async fn the_newest_release_is_offered_in_any_list_order() {
        let feed = Feed::default()
            .with(
                RELEASES,
                list(&["1.0.1", "1.0.10", "1.1.0-beta.1", "1.0.2"]),
            )
            .with(&url("1.0.10"), manifest("1.0.10"))
            .with(&url("1.1.0-beta.1"), manifest("1.1.0-beta.1"));
        assert_eq!(
            offered(&check(&feed, "stable").await.unwrap()),
            Some("1.0.10")
        );
        assert_eq!(
            offered(&check(&feed, "beta").await.unwrap()),
            Some("1.1.0-beta.1")
        );
    }

    #[tokio::test]
    async fn one_lost_answer_is_asked_again() {
        let mut answers = vec![lost()];
        answers.extend(manifest("1.0.1"));
        let feed = Feed::default()
            .with(RELEASES, list(&["1.0.1"]))
            .with(&url("1.0.1"), answers);
        let found = check(&feed, "stable").await.unwrap();
        assert_eq!(offered(&found), Some("1.0.1"));
        assert!(found.skipped.is_empty());
    }

    #[tokio::test]
    async fn an_unreadable_manifest_is_skipped_and_reported() {
        for broken in [
            lost(),
            Ok(b"<html>".to_vec()),
            Err(Failure::status(Step::Manifest, 404)),
        ] {
            let feed = Feed::default()
                .with(RELEASES, list(&["1.0.2", "1.0.1"]))
                .with(&url("1.0.2"), vec![broken])
                .with(&url("1.0.1"), manifest("1.0.1"));
            let found = check(&feed, "stable").await.unwrap();
            assert_eq!(offered(&found), Some("1.0.1"));
            assert_eq!(found.skipped.len(), 1);
        }
    }

    #[tokio::test]
    async fn an_unread_newer_release_is_never_reported_as_current() {
        let tags = ["1.0.5", "1.0.4", "1.0.3", "1.0.2"];
        let mut feed = Feed::default().with(RELEASES, list(&tags));
        for tag in tags {
            feed = feed.with(&url(tag), vec![lost()]);
        }
        let failure = check(&feed, "stable").await.unwrap_err();
        assert_eq!(failure.code(), "UPDATE_NETWORK_TIMEOUT");
        // Each unreadable address is asked twice, then the check gives up.
        assert_eq!(feed.manifests_read().len(), UNREADABLE_LIMIT * 2);
    }

    #[tokio::test]
    async fn a_failed_signature_or_foreign_address_stops_the_check() {
        let feed = Feed::default()
            .with(RELEASES, list(&["1.0.2", "1.0.1"]))
            .with(&url("1.0.2"), manifest("1.0.2"))
            .with(&url("1.0.1"), manifest("1.0.1"));
        let failure = discover(&feed, "stable", "1.0.0", |_| {
            Err("UPDATE_SIGNATURE_INVALID".into())
        })
        .await
        .unwrap_err();
        assert_eq!(failure.code(), "UPDATE_SIGNATURE_INVALID");
        assert_eq!(feed.manifests_read(), [url("1.0.2")]);

        let foreign = json!([{"tag_name":"v1.0.2","assets":[{"name":"tauri-update.json",
            "browser_download_url":"https://example.invalid/tauri-update.json"}]}]);
        let feed = Feed::default().with(RELEASES, vec![Ok(foreign.to_string().into_bytes())]);
        let failure = check(&feed, "stable").await.unwrap_err();
        assert_eq!(failure.code(), "UPDATE_ORIGIN_INVALID");
    }
}
