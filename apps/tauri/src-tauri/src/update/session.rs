//! A selection owns its check, download and staged candidate. The renderer
//! observes the selection through status and changes it only through select.
use super::{channel_accepts_manifest, Failure, Manifest, Step};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::path::PathBuf;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Channel {
    Stable,
    Beta,
}

impl Channel {
    pub(super) const fn name(self) -> &'static str {
        match self {
            Self::Stable => "stable",
            Self::Beta => "beta",
        }
    }

    fn accepts(self, manifest: &Manifest) -> bool {
        channel_accepts_manifest(self.name(), &manifest.channel)
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) enum Action {
    Status,
    Select,
    Check,
    Download,
    Apply,
    RetryStartup,
}

#[derive(Deserialize)]
pub(crate) struct Request {
    pub(crate) action: Action,
    pub(crate) channel: Channel,
    generation: Option<u32>,
    version: Option<String>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) enum Startup {
    Development,
    Starting,
    HandshakeFailed,
    CleanupPending,
    Acknowledged,
}

impl Startup {
    const fn can_stage(self) -> bool {
        match self {
            Self::Development | Self::Acknowledged => true,
            Self::Starting | Self::HandshakeFailed | Self::CleanupPending => false,
        }
    }
}

#[derive(Clone)]
pub(super) struct Staged {
    pub(super) manifest: Manifest,
    pub(super) stage: PathBuf,
    pub(super) manifest_hash: String,
}

pub(super) enum Phase {
    Idle,
    Checking,
    Current,
    Available(Manifest),
    Downloading { manifest: Manifest, downloaded: u64 },
    Ready(Staged),
    RetryClose(Staged),
    Applying(Staged),
    Failed(Failure),
}

impl Phase {
    fn published(&self) -> Value {
        match self {
            Self::Idle => json!({"phase":"idle"}),
            Self::Checking => json!({"phase":"checking"}),
            Self::Current => json!({"phase":"current"}),
            Self::Available(manifest) => {
                json!({"phase":"available","version":manifest.version,"notes":manifest.notes})
            }
            Self::Downloading {
                manifest,
                downloaded,
            } => json!({
                "phase":"downloading","version":manifest.version,
                "downloaded":downloaded,"total":manifest.asset.size,
            }),
            Self::Ready(stage) => json!({"phase":"ready","version":stage.manifest.version}),
            Self::RetryClose(stage) => json!({
                "phase":"ready","version":stage.manifest.version,"error":"UPDATE_CLOSE_BUSY"
            }),
            Self::Applying(stage) => json!({"phase":"applying","version":stage.manifest.version}),
            Self::Failed(failure) => json!({"phase":"failed","error":failure.code()}),
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) struct Owner {
    pub(super) channel: Channel,
    generation: u32,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum CloseOutcome {
    Exit,
    Launch,
    Resume,
}

pub(super) enum Effect {
    Observe,
    Check(Owner),
    Download(Owner, Manifest),
    Retire(PathBuf),
    Close,
}

pub(super) struct Session {
    channel: Option<Channel>,
    /// A check can advance the candidate before the next panel poll. It
    /// cannot invalidate consent to leave the same channel selection.
    selected_at: u32,
    generation: u32,
    phase: Phase,
    pub(super) startup: Startup,
}

impl Session {
    pub(super) const fn new(packaged: bool) -> Self {
        Self {
            channel: None,
            selected_at: 0,
            generation: 0,
            phase: Phase::Idle,
            startup: if packaged {
                Startup::Starting
            } else {
                Startup::Development
            },
        }
    }

    pub(super) fn published(&self, requested: Channel) -> Value {
        let mut value = self.phase.published();
        value["channel"] = json!(self.channel.unwrap_or(requested));
        value["generation"] = json!(self.generation);
        value["startup"] = json!(self.startup);
        value["canCheck"] = json!(true);
        value["canDownload"] = json!(self.startup.can_stage());
        value["canApply"] = json!(self.startup == Startup::Acknowledged);
        value
    }

    fn advance(&mut self, channel: Channel, phase: Phase) -> Result<Owner, String> {
        self.generation = self
            .generation
            .checked_add(1)
            .ok_or("UPDATE_GENERATION_EXHAUSTED")?;
        self.channel = Some(channel);
        self.phase = phase;
        Ok(Owner {
            channel,
            generation: self.generation,
        })
    }

    fn owns(&self, owner: Owner) -> bool {
        self.channel == Some(owner.channel) && self.generation == owner.generation
    }

    fn confirm(&self, request: &Request, manifest: &Manifest) -> Result<(), String> {
        if request.generation != Some(self.generation)
            || request.version.as_deref() != Some(manifest.version.as_str())
            || !request.channel.accepts(manifest)
        {
            return Err("UPDATE_CANDIDATE_CHANGED".into());
        }
        Ok(())
    }

    pub(super) fn dispatch(&mut self, request: &Request) -> Result<Effect, String> {
        let channel = request.channel;
        if matches!(request.action, Action::Status | Action::RetryStartup) {
            return Ok(Effect::Observe);
        }
        if self.applying().is_some() {
            return Err("UPDATE_INSTALL_PENDING".into());
        }
        if request.action == Action::Select {
            if request
                .generation
                .is_none_or(|seen| !(self.selected_at..=self.generation).contains(&seen))
            {
                return Err("UPDATE_CANDIDATE_CHANGED".into());
            }
            if self.channel == Some(channel) {
                return Ok(Effect::Observe);
            }
            let effect = match &self.phase {
                Phase::Ready(stage) | Phase::RetryClose(stage) => {
                    Effect::Retire(stage.stage.clone())
                }
                _ => Effect::Observe,
            };
            self.selected_at = self.advance(channel, Phase::Idle)?.generation;
            return Ok(effect);
        }
        if self.channel.is_some_and(|active| active != channel) {
            return Err("UPDATE_CHANNEL_CHANGED".into());
        }
        match (request.action, &self.phase) {
            (
                Action::Check,
                Phase::Idle | Phase::Current | Phase::Available(_) | Phase::Failed(_),
            ) => {
                if request
                    .generation
                    .is_some_and(|generation| generation != self.generation)
                {
                    return Err("UPDATE_CANDIDATE_CHANGED".into());
                }
                self.advance(channel, Phase::Checking).map(Effect::Check)
            }
            (Action::Check, Phase::Checking) => Ok(Effect::Observe),
            (Action::Check, Phase::Ready(_) | Phase::RetryClose(_)) => {
                Err("UPDATE_ALREADY_READY".into())
            }
            (Action::Download, _) if !self.startup.can_stage() => {
                Err("UPDATE_STARTUP_PENDING".into())
            }
            (Action::Download, Phase::Available(manifest)) => {
                self.confirm(request, manifest)?;
                let manifest = manifest.clone();
                let owner = self.advance(
                    channel,
                    Phase::Downloading {
                        manifest: manifest.clone(),
                        downloaded: 0,
                    },
                )?;
                Ok(Effect::Download(owner, manifest))
            }
            (Action::Apply, Phase::Ready(stage) | Phase::RetryClose(stage))
                if self.startup == Startup::Acknowledged =>
            {
                self.confirm(request, &stage.manifest)?;
                // Consume the observed generation even if the host later refuses
                // to close. A queued duplicate must not restart an installation.
                self.advance(channel, Phase::Applying(stage.clone()))?;
                Ok(Effect::Close)
            }
            (Action::Apply, _) => Err("UPDATE_NOT_READY".into()),
            _ => Err("INVALID_UPDATE_ACTION".into()),
        }
    }

    pub(super) fn progress(&mut self, owner: Owner, size: u64) -> Result<(), String> {
        if self.owns(owner) {
            if let Phase::Downloading { downloaded, .. } = &mut self.phase {
                *downloaded = size;
                return Ok(());
            }
        }
        Err("UPDATE_CANDIDATE_CHANGED".into())
    }

    /// A late successful download owns only its own disposable stage.
    pub(super) fn settle(
        &mut self,
        owner: Owner,
        result: Result<Phase, Failure>,
    ) -> Option<PathBuf> {
        let outcome = result.unwrap_or_else(Phase::Failed);
        if self.owns(owner) {
            match (&self.phase, &outcome) {
                (Phase::Checking, Phase::Available(m)) if owner.channel.accepts(m) => {}
                (Phase::Downloading { manifest, .. }, Phase::Ready(stage))
                    if owner.channel.accepts(&stage.manifest)
                        && stage.manifest.version == manifest.version
                        && stage.manifest.asset.sha256 == manifest.asset.sha256 => {}
                (Phase::Checking, Phase::Current | Phase::Failed(_))
                | (Phase::Downloading { .. }, Phase::Failed(_)) => {}
                (Phase::Checking | Phase::Downloading { .. }, _) => {
                    self.phase =
                        Phase::Failed(Failure::new(Step::Manifest, "UPDATE_CANDIDATE_CHANGED"));
                    return Self::unused_stage(outcome);
                }
                _ => return Self::unused_stage(outcome),
            }
            self.phase = outcome;
            None
        } else {
            Self::unused_stage(outcome)
        }
    }

    fn unused_stage(phase: Phase) -> Option<PathBuf> {
        match phase {
            Phase::Ready(staged) | Phase::RetryClose(staged) => Some(staged.stage),
            _ => None,
        }
    }

    pub(super) const fn applying(&self) -> Option<&Staged> {
        match &self.phase {
            Phase::Applying(stage) => Some(stage),
            _ => None,
        }
    }

    pub(super) fn finish_close(&mut self, clean: bool) -> CloseOutcome {
        let Some(staged) = self.applying() else {
            return CloseOutcome::Exit;
        };
        if clean {
            return CloseOutcome::Launch;
        }
        self.phase = Phase::RetryClose(staged.clone());
        CloseOutcome::Resume
    }

    pub(super) fn release_install(&mut self) {
        if let Some(staged) = self.applying() {
            self.phase = Phase::Ready(staged.clone());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state_roots::ProfileMode;
    use crate::update::{Asset, Updater};

    fn release(channel: Channel) -> Manifest {
        Manifest {
            schema: "fixture".into(),
            version: match channel {
                Channel::Beta => "1.0.0-beta.1",
                Channel::Stable => "1.0.0",
            }
            .into(),
            channel: channel.name().into(),
            platform: "win-x64".into(),
            notes: String::new(),
            asset: Asset {
                name: String::new(),
                url: String::new(),
                size: 10,
                sha256: "fixture".into(),
            },
            signature: String::new(),
        }
    }

    fn request(session: &Session, channel: Channel, action: Action) -> Request {
        let state = session.published(channel);
        Request {
            action,
            channel,
            generation: Some(session.generation),
            version: state["version"].as_str().map(String::from),
        }
    }

    fn command(s: &mut Session, c: Channel, action: Action) -> Effect {
        s.dispatch(&request(s, c, action)).unwrap()
    }

    fn start(s: &mut Session, c: Channel) -> Owner {
        let Effect::Check(owner) = command(s, c, Action::Check) else {
            panic!("expected check")
        };
        owner
    }

    fn download(s: &mut Session, c: Channel, release: Channel) -> (Owner, Manifest) {
        let check = start(s, c);
        s.settle(check, Ok(Phase::Available(self::release(release))));
        let Effect::Download(owner, m) = command(s, c, Action::Download) else {
            panic!("expected download")
        };
        (owner, m)
    }

    fn staged(m: Manifest) -> Phase {
        Phase::Ready(Staged {
            manifest: m,
            stage: "disposable/package".into(),
            manifest_hash: "synthetic".into(),
        })
    }

    #[test]
    fn automatic_check_does_not_cancel_a_user_switch_but_a_later_switch_does() {
        use Channel::{Beta, Stable};
        let mut s = Session::new(true);
        command(&mut s, Stable, Action::Select);
        let select = request(&s, Beta, Action::Select);
        let owner = start(&mut s, Stable);
        s.settle(owner, Ok(Phase::Current));
        assert!(s.dispatch(&select).is_ok());
        assert_eq!(s.channel, Some(Beta));
        command(&mut s, Stable, Action::Select);
        assert!(s.dispatch(&select).is_err());
        assert_eq!(s.channel, Some(Stable));
    }

    #[test]
    fn late_discovery_progress_and_staging_cannot_resurrect_a_retired_channel() {
        use Channel::{Beta, Stable};
        let mut s = Session::new(true);
        s.startup = Startup::Acknowledged;
        let old = start(&mut s, Beta);
        command(&mut s, Stable, Action::Select);
        let fresh = start(&mut s, Stable);
        s.settle(old, Ok(Phase::Available(release(Beta))));
        assert_eq!(s.published(Beta)["channel"], "stable");
        assert_eq!(s.published(Beta)["phase"], "checking");
        s.settle(fresh, Ok(Phase::Current));
        let (retired, m) = download(&mut s, Stable, Stable);
        s.progress(retired, 2).unwrap();
        command(&mut s, Beta, Action::Select);
        command(&mut s, Stable, Action::Select);
        let (current, new) = download(&mut s, Stable, Stable);
        s.progress(current, 3).unwrap();
        assert!(s.progress(retired, 9).is_err());
        assert_eq!(s.published(Beta)["downloaded"], 3);
        assert_eq!(
            s.settle(retired, Ok(staged(m))),
            Some("disposable/package".into())
        );
        s.settle(
            retired,
            Err(Failure::new(Step::Manifest, "UPDATE_NETWORK_TIMEOUT")),
        );
        assert_eq!(s.published(Stable)["phase"], "downloading");
        assert_eq!(s.settle(current, Ok(staged(new))), None);
        assert_eq!(s.published(Stable)["phase"], "ready");
    }

    #[test]
    fn status_is_observational_and_only_exact_ready_consent_can_reserve_close() {
        use Channel::{Beta, Stable};
        let mut s = Session::new(true);
        s.startup = Startup::Acknowledged;
        let (owner, m) = download(&mut s, Beta, Beta);
        s.settle(owner, Ok(staged(m)));
        let old = request(&s, Beta, Action::Apply);
        command(&mut s, Stable, Action::Status);
        assert_eq!(s.published(Stable)["channel"], "beta");
        assert!(s.dispatch(&request(&s, Stable, Action::Apply)).is_err());
        assert!(matches!(
            command(&mut s, Stable, Action::Select),
            Effect::Retire(_)
        ));
        assert!(s.dispatch(&old).is_err());
        assert!(s.dispatch(&request(&s, Stable, Action::Apply)).is_err());
        command(&mut s, Beta, Action::Select);
        let (owner, m) = download(&mut s, Beta, Stable);
        s.settle(owner, Ok(staged(m)));
        assert!(s.dispatch(&old).is_err());
        let mut changed = request(&s, Beta, Action::Apply);
        changed.version = Some("1.0.8".into());
        assert!(s.dispatch(&changed).is_err());
        let earlier = request(&s, Beta, Action::Apply);
        let mut missing = request(&s, Beta, Action::Apply);
        missing.generation = None;
        assert!(s.dispatch(&missing).is_err());
        assert!(matches!(
            command(&mut s, Beta, Action::Apply),
            Effect::Close
        ));
        assert!(s.dispatch(&request(&s, Stable, Action::Select)).is_err());
        assert!(s.dispatch(&request(&s, Beta, Action::Apply)).is_err());
        assert_eq!(s.applying().unwrap().manifest.channel, "stable");
        s.release_install();
        assert_eq!(s.published(Beta)["phase"], "ready");
        assert!(
            s.dispatch(&earlier).is_err(),
            "a repeated request must not relaunch the installer"
        );
        assert!(matches!(
            command(&mut s, Beta, Action::Apply),
            Effect::Close
        ));
    }

    #[test]
    fn a_busy_close_preserves_the_reviewed_stage_and_requires_a_new_confirmation() {
        use Channel::{Beta, Stable};
        for retry in [true, false] {
            let mut s = Session::new(true);
            assert_eq!(s.finish_close(false), CloseOutcome::Exit);
            s.startup = Startup::Acknowledged;
            let (owner, m) = download(&mut s, Stable, Stable);
            s.settle(owner, Ok(staged(m)));
            let exact = request(&s, Stable, Action::Apply);
            assert!(matches!(s.dispatch(&exact), Ok(Effect::Close)));
            assert_eq!(s.finish_close(false), CloseOutcome::Resume);
            let state = s.published(Stable);
            assert_eq!(state["phase"], "ready");
            assert_eq!(state["version"], "1.0.0");
            assert_eq!(state["error"], "UPDATE_CLOSE_BUSY");
            assert_eq!(state["canApply"], true);
            assert!(s.applying().is_none());
            assert!(s.dispatch(&exact).is_err());
            assert!(s.dispatch(&request(&s, Stable, Action::Check)).is_err());
            assert_eq!(s.finish_close(true), CloseOutcome::Exit);
            if retry {
                assert!(matches!(
                    command(&mut s, Stable, Action::Apply),
                    Effect::Close
                ));
                assert_eq!(s.finish_close(true), CloseOutcome::Launch);
                assert!(s.published(Stable).get("error").is_none());
                assert_eq!(
                    s.applying().unwrap().stage,
                    PathBuf::from("disposable/package")
                );
            } else {
                assert!(matches!(command(&mut s, Beta, Action::Select),
                    Effect::Retire(path) if path == std::path::Path::new("disposable/package")));
                assert_eq!(s.published(Beta)["phase"], "idle");
            }
        }
    }

    #[test]
    fn stable_rejects_beta_and_a_new_check_invalidates_old_download_consent() {
        use Channel::Stable;
        let mut s = Session::new(true);
        s.startup = Startup::Acknowledged;
        let owner = start(&mut s, Stable);
        s.settle(owner, Ok(Phase::Available(release(Channel::Beta))));
        assert_eq!(s.published(Stable)["phase"], "failed");
        let owner = start(&mut s, Stable);
        s.settle(owner, Ok(Phase::Available(release(Stable))));
        let old = request(&s, Stable, Action::Download);
        let owner = start(&mut s, Stable);
        s.settle(owner, Ok(Phase::Available(release(Stable))));
        assert!(s.dispatch(&old).is_err());
        let Effect::Download(owner, mut m) = command(&mut s, Stable, Action::Download) else {
            panic!()
        };
        m.asset.sha256 = "other".into();
        assert!(s.settle(owner, Ok(staged(m))).is_some());
        assert_eq!(s.published(Stable)["phase"], "failed");
    }

    #[tokio::test]
    async fn missing_game_worker_or_save_never_blocks_discovery_or_acknowledges_startup() {
        use Channel::Stable;
        for failure in [
            "GAME_UNKNOWN",
            "WORKER_NOT_READY",
            "SAVE_NEGOTIATION_FAILED",
        ] {
            let updater = Updater::new("unused".into(), ProfileMode::System, true, || None);
            let failed = updater
                .acknowledge(async { Err(failure.to_string()) }, || panic!("no cleanup"))
                .await;
            assert_eq!(failed, Err(failure.into()));
            {
                let mut s = updater.session.lock().await;
                assert_eq!(s.startup, Startup::HandshakeFailed);
                assert_eq!(s.published(Stable)["canCheck"], true);
                assert_eq!(s.published(Stable)["canApply"], false);
                let owner = start(&mut s, Stable);
                s.settle(owner, Ok(Phase::Available(release(Stable))));
                for action in [Action::Download, Action::Apply] {
                    let req = request(&s, Stable, action);
                    assert!(s.dispatch(&req).is_err());
                }
            }
            assert!(updater
                .acknowledge(async { Ok(()) }, || Err("UPDATE_RECEIPT_MISMATCH".into()))
                .await
                .is_err());
            assert_eq!(updater.state(Stable).await["startup"], "cleanupPending");
            assert_eq!(updater.state(Stable).await["canDownload"], false);
            updater
                .acknowledge(async { Ok(()) }, || Ok(()))
                .await
                .unwrap();
            updater
                .acknowledge(async { panic!("already initialized") }, || {
                    panic!("already cleaned")
                })
                .await
                .unwrap();
            assert_eq!(updater.state(Stable).await["canApply"], true);
            let mut s = updater.session.lock().await;
            assert!(matches!(
                command(&mut s, Stable, Action::Download),
                Effect::Download(..)
            ));
        }
    }
}
