//! Saved monitor changes that are undone unless the user keeps them in time.

use std::sync::mpsc::{self, Receiver, Sender};
use std::time::{Duration, Instant};

use umbriel_config_core::layout::Files;
use umbriel_config_core::store::Store;
use umbriel_config_core::{Error, Result};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Answer {
    Keep,
    Undo,
}

/// Runs on a thread of its own. On a monitor without a picture, the compositor may not ask the
/// window to draw, and then no code of the interface runs that could notice the end of the time.
///
/// Dropping it undoes the changes, unless they were kept.
pub struct Trial {
    until: Instant,
    answer: Sender<Answer>,
    outcome: Receiver<Result<Answer>>,
}

impl Trial {
    /// Calls `wake` once the outcome is there.
    pub fn start(
        store: Store,
        previous: Files,
        patience: Duration,
        wake: impl FnOnce() + Send + 'static,
    ) -> Self {
        let (answer, answered) = mpsc::channel();
        let (done, outcome) = mpsc::channel();
        std::thread::spawn(move || {
            let result = match answered.recv_timeout(patience) {
                Ok(Answer::Keep) => Ok(Answer::Keep),
                Ok(Answer::Undo) | Err(_) => store.undo(&previous).map(|()| Answer::Undo),
            };
            let _ = done.send(result);
            wake();
        });
        Self {
            until: Instant::now() + patience,
            answer,
            outcome,
        }
    }

    pub fn left(&self) -> Duration {
        self.until.saturating_duration_since(Instant::now())
    }

    /// What happened, if the time ran out.
    pub fn expired(&self) -> Option<Result<Answer>> {
        self.outcome.try_recv().ok()
    }

    /// Returns what happened, which is an undo if the answer came too late.
    pub fn finish(self, answer: Answer) -> Result<Answer> {
        let _ = self.answer.send(answer);
        self.outcome
            .recv()
            .unwrap_or_else(|error| Err(Error::Internal(error.to_string())))
    }
}

impl Drop for Trial {
    /// Waits, because the process may be about to end.
    fn drop(&mut self) {
        let _ = self.answer.send(Answer::Undo);
        let _ = self.outcome.recv();
    }
}
