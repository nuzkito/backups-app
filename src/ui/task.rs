use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender, TryRecvError};

use eframe::egui;

use super::widgets::Answer;
use crate::engine::{self, BackupJob, LowSpace, Outcome, Progress};

enum Message {
    Progress(Progress),
    LowSpace(Question),
    Finished(Outcome),
}

/// The engine waits for the answer before it writes the ZIP.
pub struct Question {
    pub low_space: LowSpace,
    answer_sender: Sender<Answer>,
}

pub struct Task {
    messages: Receiver<Message>,
    cancel: Arc<AtomicBool>,
    /// `None` while the engine scans the source folders.
    pub progress: Option<Progress>,
    pub question: Option<Question>,
}

impl Task {
    pub fn spawn(ctx: &egui::Context, job: BackupJob) -> Self {
        let cancel = Arc::new(AtomicBool::new(false));
        let (message_sender, messages) = mpsc::channel();
        let engine_cancel = cancel.clone();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let send = |message| {
                let _ = message_sender.send(message);
                ctx.request_repaint();
            };
            let outcome = engine::run(
                &job,
                &engine_cancel,
                |progress| send(Message::Progress(progress)),
                |low_space| {
                    let (answer_sender, answers) = mpsc::channel();
                    send(Message::LowSpace(Question {
                        low_space,
                        answer_sender,
                    }));
                    // If the task no longer exists, nobody can answer: do not continue.
                    answers.recv() == Ok(Answer::Yes)
                },
            );
            send(Message::Finished(outcome));
        });
        Self {
            messages,
            cancel,
            progress: None,
            question: None,
        }
    }

    #[cfg(test)]
    pub fn without_thread(progress: Option<Progress>) -> Self {
        let (message_sender, messages) = mpsc::channel();
        // Keeps the sender alive so that `poll` does not see a closed channel.
        std::mem::forget(message_sender);
        Self {
            messages,
            cancel: Arc::new(AtomicBool::new(false)),
            progress,
            question: None,
        }
    }

    #[cfg(test)]
    pub fn without_thread_asking(low_space: LowSpace) -> Self {
        Self {
            question: Some(Question {
                low_space,
                answer_sender: mpsc::channel().0,
            }),
            ..Self::without_thread(None)
        }
    }

    pub fn answer(&mut self, answer: Answer) {
        if let Some(question) = self.question.take() {
            let _ = question.answer_sender.send(answer);
        }
    }

    /// The task does not finish here: `poll` returns `Outcome::Cancelled` later.
    pub fn cancel(&self) {
        self.cancel.store(true, Ordering::Relaxed);
    }

    /// Returns the outcome when the backup finishes.
    pub fn poll(&mut self) -> Option<Outcome> {
        loop {
            match self.messages.try_recv() {
                Ok(Message::Progress(progress)) => self.progress = Some(progress),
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
    use std::path::PathBuf;
    use std::time::{Duration, Instant};

    use crate::engine::IgnorePatterns;

    fn spawn_and_wait_for_low_space_question(name: &str) -> (Task, PathBuf) {
        let source = crate::test_dir(&format!("{name}-src"));
        let dest = crate::test_dir(&format!("{name}-dest"));
        let more_than_free_bytes = fs4::available_space(&dest).unwrap() + (1 << 30);
        let sparse_file = File::create(source.join("large.bin")).unwrap();
        sparse_file.set_len(more_than_free_bytes).unwrap();
        let mut task = Task::spawn(
            &egui::Context::default(),
            BackupJob {
                name: "backup".to_owned(),
                sources: vec![source],
                destination: dest.clone(),
                ignore: IgnorePatterns::default(),
            },
        );
        wait_for(|| {
            assert!(task.poll().is_none());
            task.question.is_some().then_some(())
        });
        (task, dest)
    }

    fn wait_for<T>(mut poll: impl FnMut() -> Option<T>) -> T {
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
        let (mut task, dest) = spawn_and_wait_for_low_space_question("task-no");
        task.answer(Answer::No);
        assert!(matches!(wait_for(|| task.poll()), Outcome::Cancelled));
        assert_eq!(fs::read_dir(&dest).unwrap().count(), 0);
    }

    #[test]
    fn low_space_continue() {
        let (mut task, dest) = spawn_and_wait_for_low_space_question("task-yes");
        task.answer(Answer::Yes);
        // The copy starts. Stop it, because the file is very large.
        wait_for(|| {
            assert!(task.poll().is_none());
            task.progress.is_some().then_some(())
        });
        task.cancel();
        assert!(matches!(wait_for(|| task.poll()), Outcome::Cancelled));
        assert_eq!(fs::read_dir(&dest).unwrap().count(), 0);
    }
}
