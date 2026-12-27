//! Native close (Alt+F4 or the taskbar) must respect the same unsubmitted
//! work as the title bar. A confirmed application exit is consumed once.
use serde::Deserialize;
use std::sync::Mutex;
use tauri_plugin_dialog::{DialogExt, MessageDialogButtons};

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq)]
enum Language {
    #[serde(rename = "zh-CN")]
    Chinese,
    #[serde(rename = "en-US")]
    English,
    #[serde(rename = "ja-JP")]
    Japanese,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DraftState {
    dirty: bool,
    locale: Language,
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
enum Gate {
    Editing,
    Approved,
    Asking,
}

struct State {
    draft: Option<Language>,
    gate: Gate,
}

pub struct CloseReview(Mutex<State>);

#[derive(Debug, PartialEq, Eq)]
pub enum Decision {
    Proceed,
    Ask(Question),
    Pending,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Question(Language);

impl Question {
    pub fn confirm(self, window: &tauri::Window) -> bool {
        let (prompt, discard, stay) = match self.0 {
            Language::Chinese => ("放弃未提交的修改并退出？", "放弃并退出", "继续编辑"),
            Language::English => (
                "Discard unsubmitted changes and exit?",
                "Discard and exit",
                "Keep editing",
            ),
            Language::Japanese => (
                "未送信の変更を破棄して終了しますか？",
                "破棄して終了",
                "編集を続ける",
            ),
        };
        window
            .dialog()
            .message(prompt)
            .parent(window)
            .buttons(MessageDialogButtons::OkCancelCustom(
                discard.into(),
                stay.into(),
            ))
            .blocking_show()
    }
}

impl Default for CloseReview {
    fn default() -> Self {
        Self(Mutex::new(State {
            draft: None,
            gate: Gate::Editing,
        }))
    }
}

impl CloseReview {
    fn state(&self) -> std::sync::MutexGuard<'_, State> {
        self.0.lock().unwrap_or_else(|error| error.into_inner())
    }

    pub fn publish(&self, state: DraftState) {
        self.state().draft = state.dirty.then_some(state.locale);
    }

    /// The title bar and the explicit update action have already asked the
    /// renderer. Keep their consent separate from any later OS close request.
    pub fn request(&self, window: &tauri::WebviewWindow) -> Result<(), String> {
        {
            let mut state = self.state();
            if state.gate != Gate::Editing {
                return Err("CLOSE_ALREADY_REQUESTED".into());
            }
            state.gate = Gate::Approved;
        }
        window.close().map_err(|error| {
            self.finish();
            error.to_string()
        })
    }

    pub fn decide(&self) -> Decision {
        let mut state = self.state();
        match (state.gate, state.draft) {
            (Gate::Asking, _) => Decision::Pending,
            (Gate::Approved, _) | (Gate::Editing, None) => {
                state.gate = Gate::Editing;
                Decision::Proceed
            }
            (Gate::Editing, Some(language)) => {
                state.gate = Gate::Asking;
                Decision::Ask(Question(language))
            }
        }
    }

    pub fn finish(&self) {
        self.state().gate = Gate::Editing;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn close_respects_native_cancellation_and_consumes_consent_once() {
        let guard = CloseReview::default();
        assert_eq!(guard.decide(), Decision::Proceed);
        for lang in [Language::English, Language::Japanese, Language::Chinese] {
            guard.publish(DraftState {
                dirty: true,
                locale: lang,
            });
            assert_eq!(guard.decide(), Decision::Ask(Question(lang)));
            assert_eq!(guard.decide(), Decision::Pending);
            guard.finish();
            assert_eq!(guard.decide(), Decision::Ask(Question(lang)));
            guard.finish();
            guard.state().gate = Gate::Approved;
            assert_eq!(guard.decide(), Decision::Proceed);
            assert_eq!(guard.decide(), Decision::Ask(Question(lang)));
            guard.finish();
            guard.publish(DraftState {
                dirty: false,
                locale: lang,
            });
            assert_eq!(guard.decide(), Decision::Proceed);
        }
    }
}
