use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender, TryRecvError};

use eframe::egui;

use crate::engine::{self, Ignore, LowSpace, Outcome, Progress};

enum Message {
    Progress(Progress),
    LowSpace(Question),
    Finished(Outcome),
}

/// Question of the engine, which waits for the answer before it writes the ZIP.
pub struct Question {
    pub low_space: LowSpace,
    answer: Sender<bool>,
}

pub struct Task {
    rx: Receiver<Message>,
    cancel: Arc<AtomicBool>,
    /// Last progress received. `None` while the engine scans the source folders.
    pub progress: Option<Progress>,
    /// Set while the engine waits for the user to continue or cancel.
    pub question: Option<Question>,
}

impl Task {
    /// Starts the backup in a new thread. Requests a repaint of `ctx` for each message.
    pub fn spawn(
        ctx: &egui::Context,
        name: String,
        sources: Vec<PathBuf>,
        dest: PathBuf,
        ignore: Ignore,
    ) -> Self {
        let cancel = Arc::new(AtomicBool::new(false));
        let (tx, rx) = mpsc::channel();
        let thread_cancel = cancel.clone();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let send = |message| {
                let _ = tx.send(message);
                ctx.request_repaint();
            };
            let outcome = engine::run(
                &name,
                &sources,
                &dest,
                &ignore,
                &thread_cancel,
                |p| send(Message::Progress(p)),
                |low_space| {
                    let (answer, answered) = mpsc::channel();
                    send(Message::LowSpace(Question { low_space, answer }));
                    // If the task no longer exists, nobody can answer: do not continue.
                    answered.recv().unwrap_or(false)
                },
            );
            send(Message::Finished(outcome));
        });
        Self {
            rx,
            cancel,
            progress: None,
            question: None,
        }
    }

    /// Task with no thread behind it, which stays in progress (screenshots).
    #[cfg(test)]
    pub fn idle(progress: Option<Progress>) -> Self {
        let (tx, rx) = mpsc::channel();
        // Keeps the sender alive so that `poll` does not see a closed channel.
        std::mem::forget(tx);
        Self {
            rx,
            cancel: Arc::new(AtomicBool::new(false)),
            progress,
            question: None,
        }
    }

    /// Task with no thread behind it, which waits for an answer (screenshots).
    #[cfg(test)]
    pub fn waiting(low_space: LowSpace) -> Self {
        Self {
            question: Some(Question {
                low_space,
                answer: mpsc::channel().0,
            }),
            ..Self::idle(None)
        }
    }

    /// Answers `question`: `true` continues and `false` cancels the backup.
    pub fn answer(&mut self, proceed: bool) {
        if let Some(question) = self.question.take() {
            let _ = question.answer.send(proceed);
        }
    }

    /// Asks the engine to stop. The task finishes with `Outcome::Cancelled`.
    pub fn cancel(&self) {
        self.cancel.store(true, Ordering::Relaxed);
    }

    /// Reads the pending messages. Returns the outcome when the backup finishes.
    pub fn poll(&mut self) -> Option<Outcome> {
        loop {
            match self.rx.try_recv() {
                Ok(Message::Progress(p)) => self.progress = Some(p),
                Ok(Message::LowSpace(question)) => self.question = Some(question),
                Ok(Message::Finished(outcome)) => return Some(outcome),
                Err(TryRecvError::Empty) => return None,
                Err(TryRecvError::Disconnected) => {
                    return Some(Outcome::Failed(
                        "The backup process stopped unexpectedly.".into(),
                    ));
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs::{self, File};
    use std::time::{Duration, Instant};

    /// Backs up a sparse file that is larger than the free space of the disk, and waits for the
    /// question.
    fn spawn_low_space(name: &str) -> (Task, PathBuf) {
        let source = crate::test_dir(&format!("{name}-src"));
        let dest = crate::test_dir(&format!("{name}-dest"));
        let size = fs4::available_space(&dest).unwrap() + (1 << 30);
        File::create(source.join("large.bin"))
            .and_then(|f| f.set_len(size))
            .unwrap();
        let mut task = Task::spawn(
            &egui::Context::default(),
            "backup".to_owned(),
            vec![source],
            dest.clone(),
            Ignore::default(),
        );
        wait(|| {
            assert!(task.poll().is_none());
            task.question.is_some().then_some(())
        });
        (task, dest)
    }

    fn wait<T>(mut poll: impl FnMut() -> Option<T>) -> T {
        let start = Instant::now();
        loop {
            if let Some(value) = poll() {
                return value;
            }
            assert!(start.elapsed() < Duration::from_secs(10), "timeout");
            std::thread::sleep(Duration::from_millis(1));
        }
    }

    #[test]
    fn low_space_cancel() {
        let (mut task, dest) = spawn_low_space("task-no");
        task.answer(false);
        assert!(matches!(wait(|| task.poll()), Outcome::Cancelled));
        assert_eq!(fs::read_dir(&dest).unwrap().count(), 0);
    }

    #[test]
    fn low_space_continue() {
        let (mut task, dest) = spawn_low_space("task-yes");
        task.answer(true);
        // The copy starts. Stop it, because the file is very large.
        wait(|| {
            assert!(task.poll().is_none());
            task.progress.is_some().then_some(())
        });
        task.cancel();
        assert!(matches!(wait(|| task.poll()), Outcome::Cancelled));
        assert_eq!(fs::read_dir(&dest).unwrap().count(), 0);
    }
}
