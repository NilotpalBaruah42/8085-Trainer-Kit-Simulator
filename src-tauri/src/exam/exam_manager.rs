//! Examination session manager.
//!
//! The manager owns the exam workflow (start, navigation, submission, timer)
//! and delegates marking to evaluator.rs. It uses the same Trainer instance
//! and the same physical keypad as Trainer Kit mode.

use std::collections::BTreeMap;
use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::{json, Value};

use crate::trainer::operations::Trainer;

use super::evaluator::evaluate_question;
use super::question_bank::{self, ExamQuestion};

pub struct ExamManager {
    pub trainer: Trainer,
    pub duration_seconds: f64,
    questions: Vec<&'static ExamQuestion>,
    now: Box<dyn Fn() -> f64 + Send>,
    pub active: bool,
    pub finished: bool,
    pub current_index: usize,
    started_at: Option<f64>,
    deadline: Option<f64>,
    finished_at: Option<f64>,
    records: BTreeMap<String, Value>,
}

fn system_now() -> f64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs_f64())
        .unwrap_or(0.0)
}

impl ExamManager {
    pub fn new(trainer: Trainer) -> Self {
        Self::with_clock(trainer, 20.0 * 60.0, Box::new(system_now))
    }

    pub fn with_duration(trainer: Trainer, duration_seconds: f64) -> Self {
        Self::with_clock(trainer, duration_seconds, Box::new(system_now))
    }

    pub fn with_clock(
        trainer: Trainer,
        duration_seconds: f64,
        now: Box<dyn Fn() -> f64 + Send>,
    ) -> Self {
        Self {
            trainer,
            duration_seconds,
            questions: question_bank::questions().iter().collect(),
            now,
            active: false,
            finished: false,
            current_index: 0,
            started_at: None,
            deadline: None,
            finished_at: None,
            records: BTreeMap::new(),
        }
    }

    fn now(&self) -> f64 {
        (self.now)()
    }

    // ------------------------------------------------------------------
    // Properties
    // ------------------------------------------------------------------
    pub fn total_marks(&self) -> u32 {
        self.questions.iter().map(|q| q.marks()).sum()
    }

    pub fn current_question(&self) -> &'static ExamQuestion {
        self.questions[self.current_index]
    }

    fn score(&self) -> i64 {
        self.records
            .values()
            .map(|result| result.get("score").and_then(|v| v.as_i64()).unwrap_or(0))
            .sum()
    }

    fn summary(&self) -> Value {
        let mut rows = Vec::new();
        for (index, question) in self.questions.iter().enumerate() {
            let record = self.records.get(question.id);
            rows.push(json!({
                "number": index + 1,
                "id": question.id,
                "title": question.title,
                "marks": question.marks(),
                "score": record.and_then(|r| r.get("score")).and_then(|v| v.as_i64()).unwrap_or(0),
                "status": record.and_then(|r| r.get("status")).and_then(|v| v.as_str()).unwrap_or("unanswered"),
            }));
        }
        let score = self.score();
        let total = self.total_marks() as i64;
        let percentage = if total != 0 {
            ((score as f64 / total as f64) * 100.0).round() as i64
        } else {
            0
        };
        let count_status = |status: &str| rows.iter().filter(|r| r["status"] == status).count();
        json!({
            "score": score,
            "total": total,
            "percentage": percentage,
            "correct_count": count_status("correct"),
            "partial_count": count_status("partial"),
            "incorrect_count": count_status("incorrect"),
            "unanswered_count": count_status("unanswered"),
            "questions": rows,
        })
    }

    // ------------------------------------------------------------------
    // Workflow
    // ------------------------------------------------------------------
    fn load_question(&mut self, index: usize) {
        self.current_index = index;
        let question = self.questions[index];
        // Fresh 64 KB memory for every question; the same trainer hardware is used.
        self.trainer.reset_all();
        for (address, value) in question.setup {
            self.trainer.cpu.mem.write(*address, *value);
        }
        self.trainer.status =
            format!("Question {}: input data loaded. Program through the keypad.", index + 1);
        self.trainer.revision += 1;
    }

    pub fn start_exam(&mut self) -> Value {
        if self.active {
            self.check_timeout();
            return self.state();
        }
        self.active = true;
        self.finished = false;
        self.records.clear();
        self.finished_at = None;
        self.started_at = Some(self.now());
        self.deadline = Some(self.started_at.unwrap_or(0.0) + self.duration_seconds);
        self.trainer.exam_active = true;
        self.load_question(0);
        self.state()
    }

    /// Finish the exam automatically when the timer reaches zero.
    fn check_timeout(&mut self) -> bool {
        if !self.active || self.finished {
            return false;
        }
        let now = self.now();
        if now < self.deadline.unwrap_or(f64::INFINITY) {
            return false;
        }
        let question = self.current_question();
        if !self.records.contains_key(question.id) {
            let result = evaluate_question(question, &self.trainer.cpu);
            self.records.insert(question.id.to_string(), result);
        }
        self.finished = true;
        self.finished_at = self.deadline;
        true
    }

    /// True only while the current question is still answerable.
    pub fn accepts_keypad(&mut self) -> bool {
        self.check_timeout();
        if !self.active || self.finished {
            return false;
        }
        !self.records.contains_key(self.current_question().id)
    }

    pub fn goto(&mut self, index: i64) -> Result<Value, String> {
        self.check_timeout();
        if !self.active {
            return Err("No examination is active.".to_string());
        }
        if self.finished {
            return Err("The examination is finished.".to_string());
        }
        if index < 0 || index >= self.questions.len() as i64 {
            return Err("Question number is out of range.".to_string());
        }
        let index = index as usize;
        if index == self.current_index {
            return Ok(self.state());
        }
        let target = self.questions[index];
        if self.records.contains_key(target.id) {
            // Review a submitted question. The keypad stays locked because
            // the current question is already submitted.
            self.current_index = index;
        } else {
            self.load_question(index);
        }
        Ok(self.state())
    }

    pub fn submit_current(&mut self) -> Result<Value, String> {
        self.check_timeout();
        if !self.active {
            return Err("No examination is active.".to_string());
        }
        if self.finished {
            return Ok(self.state());
        }
        let question = self.current_question();
        if !self.records.contains_key(question.id) {
            let result = evaluate_question(question, &self.trainer.cpu);
            self.records.insert(question.id.to_string(), result);
        }
        if self.records.len() == self.questions.len() {
            self.finished = true;
            self.finished_at = Some(self.now());
        }
        Ok(self.state())
    }

    /// Leave examination mode and return to normal trainer controls.
    pub fn exit_exam(&mut self) -> Value {
        self.check_timeout();
        let summary = if self.active { Some(self.summary()) } else { None };
        let was_active = self.active;
        let was_finished = self.finished;
        self.active = false;
        self.finished = false;
        self.current_index = 0;
        self.records.clear();
        self.started_at = None;
        self.deadline = None;
        self.finished_at = None;
        self.trainer.exam_active = false;
        let state = self.trainer.reset_all();
        json!({
            "summary": summary,
            "was_active": was_active,
            "was_finished": was_finished,
            "state": state,
        })
    }

    // ------------------------------------------------------------------
    // Sanitised state for the frontend
    // ------------------------------------------------------------------
    pub fn state(&mut self) -> Value {
        if !self.active {
            return json!({
                "active": false,
                "finished": false,
                "questions": [],
                "current": Value::Null,
                "current_index": 0,
                "total_questions": self.questions.len(),
                "total_marks": self.total_marks(),
                "duration": self.duration_seconds as i64,
            });
        }

        self.check_timeout();
        let question = self.current_question();
        let record = self.records.get(question.id).cloned();
        let mut current = json!({
            "index": self.current_index,
            "number": self.current_index + 1,
            "id": question.id,
            "title": question.title,
            "prompt": question.prompt,
            "marks": question.marks(),
            "setup_text": question.setup_text(),
            "status": if record.is_some() { "submitted" } else { "unanswered" },
        });
        // Expected answers and checks are only included after submission.
        if let (Some(record), Some(map)) = (&record, current.as_object_mut()) {
            map.insert("result".to_string(), record.clone());
        }

        let now = self.now();
        let remaining = match self.deadline {
            Some(deadline) => (deadline - now).max(0.0),
            None => 0.0,
        };
        let mut questions = Vec::new();
        for (index, q) in self.questions.iter().enumerate() {
            let rec = self.records.get(q.id);
            questions.push(json!({
                "index": index,
                "number": index + 1,
                "id": q.id,
                "title": q.title,
                "marks": q.marks(),
                "status": if rec.is_some() { "submitted" } else { "unanswered" },
                "score": rec.and_then(|r| r.get("score")).and_then(|v| v.as_i64()),
            }));
        }

        let locked = self.finished || record.is_some();
        json!({
            "active": true,
            "finished": self.finished,
            "current_index": self.current_index,
            "current": current,
            "questions": questions,
            "total_questions": self.questions.len(),
            "total_marks": self.total_marks(),
            "score": self.score(),
            "time_remaining": remaining.ceil() as i64,
            "duration": self.duration_seconds as i64,
            "progress": {"answered": self.records.len(), "total": self.questions.len()},
            "keypad_locked": locked,
            "summary": if self.finished { self.summary() } else { Value::Null },
        })
    }
}
