/* Exam Mode panel.  Uses only sanitised exam state from the backend. */
(function () {
  "use strict";

  let bar = null;
  let exam = null;
  let renderedSignature = "";
  let deadlineMs = 0;
  let timerHandle = null;
  let timeoutSent = false;
  let initialized = false;

  function send(message) {
    if (window.App) window.App.send(message);
  }

  function escapeHtml(text) {
    return String(text == null ? "" : text).replace(/[&<>"']/g, function (ch) {
      return { "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" }[ch];
    });
  }

  function formatTime(seconds) {
    const s = Math.max(0, Math.floor(seconds));
    return String(Math.floor(s / 60)).padStart(2, "0") + ":" + String(s % 60).padStart(2, "0");
  }

  function statusLabel(status) {
    if (status === "correct") return "Correct";
    if (status === "partial") return "Partly correct";
    if (status === "incorrect") return "Incorrect";
    if (status === "submitted") return "Submitted";
    return "Not submitted";
  }

  // ------------------------------------------------------------------
  // Actions
  // ------------------------------------------------------------------
  function requestGoto(index) {
    if (!exam || !exam.active || exam.finished) return;
    if (index < 0 || index >= exam.questions.length) return;
    if (index === exam.current_index) return;
    const current = exam.current;
    if (current && current.status !== "submitted") {
      const ok = window.confirm(
        "Question " + current.number + " is not submitted. Move away from it and discard your work on this question?"
      );
      if (!ok) return;
    }
    send({ type: "exam_goto", index: index });
  }

  function onBarClick(event) {
    const btn = event.target.closest("[data-exam-action]");
    if (!btn || btn.disabled) return;
    const action = btn.dataset.examAction;
    btn.blur();

    if (action === "start") {
      send({ type: "exam_start" });
      return;
    }
    if (action === "goto") {
      requestGoto(Number(btn.dataset.index));
      return;
    }
    if (action === "prev") {
      if (exam && exam.active) requestGoto(exam.current_index - 1);
      return;
    }
    if (action === "next") {
      if (exam && exam.active) requestGoto(exam.current_index + 1);
      return;
    }
    if (action === "submit") {
      if (!exam || !exam.current || exam.current.status === "submitted") return;
      const ok = window.confirm(
        "Submit the answer for Question " + exam.current.number + "? You cannot change it after submission."
      );
      if (!ok) return;
      send({ type: "exam_submit" });
      return;
    }
    if (action === "finish") {
      send({ type: "exam_exit" });
      return;
    }
  }

  // ------------------------------------------------------------------
  // Timer
  // ------------------------------------------------------------------
  function timerValue() {
    return Math.max(0, Math.ceil((deadlineMs - Date.now()) / 1000));
  }

  function updateTimerText() {
    const el = document.getElementById("exam-timer-value");
    if (!el) return;
    const t = timerValue();
    el.textContent = formatTime(t);
    el.classList.toggle("low", t <= 60);
  }

  function syncTimer(next) {
    if (!next.active || next.finished) {
      deadlineMs = 0;
      timeoutSent = false;
      return;
    }
    const remaining = Number(next.time_remaining || 0);
    if (remaining <= 0) {
      deadlineMs = Date.now();
    } else if (deadlineMs === 0 || Math.abs(timerValue() - remaining) > 1) {
      deadlineMs = Date.now() + remaining * 1000;
    }
    updateTimerText();
  }

  function tick() {
    if (!exam || !exam.active || exam.finished) return;
    const t = timerValue();
    updateTimerText();
    if (t <= 0 && !timeoutSent) {
      timeoutSent = true;
      send({ type: "exam_status" });
    }
  }

  // ------------------------------------------------------------------
  // Rendering
  // ------------------------------------------------------------------
  function startScreenHtml() {
    const totalQuestions = exam.total_questions || 6;
    const totalMarks = exam.total_marks || 0;
    const minutes = Math.round((exam.duration || 1200) / 60);
    return (
      '<div class="exam-start">' +
        '<div class="exam-start-main">' +
          "<h2>Exam Mode</h2>" +
          "<p>The physical trainer keypad is the only way to operate the processor. " +
          "Memory, registers, the assembly editor, clock and Run/Step/Halt controls are hidden and blocked.</p>" +
          "<ul>" +
            "<li>Each question starts with fresh RAM and its own input data.</li>" +
            "<li>Answers are marked from the actual 8085 register, flag and memory state after submission. Partial marks apply.</li>" +
            "<li>Expected answers are not shown until you submit that question.</li>" +
          "</ul>" +
        "</div>" +
        '<div class="exam-start-side">' +
          '<div class="exam-facts"><span><b>' + totalQuestions + "</b> questions</span><span><b>" + totalMarks +
          "</b> marks</span><span><b>" + minutes + " min</b> time</span></div>" +
          '<button type="button" class="exam-btn primary" data-exam-action="start">Start Exam</button>' +
        "</div>" +
      "</div>"
    );
  }

  function checksHtml(result) {
    const checks = (result.checks || []).map(function (check) {
      const cls = check.passed ? "pass" : "fail";
      const mark = check.passed ? "&#10003;" : "&#10007;";
      return (
        '<li class="exam-check ' + cls + '">' +
          '<span class="check-mark">' + mark + "</span>" +
          '<div class="check-text">' +
            '<div class="check-label">' + escapeHtml(check.label) + "</div>" +
            '<div class="check-detail">' + escapeHtml(check.target) +
              " &middot; expected <b>" + escapeHtml(check.expected) + "</b>" +
              " &middot; found <b>" + escapeHtml(check.actual) + "</b></div>" +
          "</div>" +
          '<span class="check-marks">' + check.marks_awarded + "/" + check.marks + "</span>" +
        "</li>"
      );
    }).join("");
    return '<ul class="exam-checks">' + checks + "</ul>";
  }

  function questionHtml() {
    const current = exam.current;
    const total = exam.total_questions;
    const index = exam.current_index;
    const submitted = current.status === "submitted";
    const result = current.result;

    let dots = "";
    (exam.questions || []).forEach(function (q) {
      const classes = ["exam-dot"];
      if (q.index === index) classes.push("current");
      if (q.status === "submitted") classes.push("submitted");
      const score = (q.score === null || q.score === undefined) ? "" : " (" + q.score + "/" + q.marks + ")";
      dots += '<button type="button" class="' + classes.join(" ") + '" data-exam-action="goto" data-index="' + q.index +
        '" title="Question ' + q.number + ": " + escapeHtml(q.title) + " — " +
        (q.status === "submitted" ? "submitted" + escapeHtml(score) : "not submitted") + '">' + q.number + "</button>";
    });

    let feedback = "";
    if (submitted && result) {
      feedback =
        '<div class="exam-feedback ' + escapeHtml(result.status) + '">' +
          '<div class="feedback-head"><b>' + statusLabel(result.status) + "</b>" +
            "<span>" + result.score + " / " + result.total + " marks</span></div>" +
          "<p>" + escapeHtml(result.feedback) + "</p>" +
          (result.checks && result.checks.length ? checksHtml(result) : "") +
        "</div>";
    } else {
      feedback =
        '<div class="exam-hint">' +
          "Program the trainer with the physical keypad. Select <b>Submit Answer</b> when you are ready. " +
          "After submission you can review the marks, but you cannot change the answer." +
        "</div>";
    }

    const isLast = index >= total - 1;
    const answered = exam.progress ? exam.progress.answered : 0;
    const progressPct = total ? Math.round((answered / total) * 100) : 0;

    return (
      '<div class="exam-head">' +
        '<div class="exam-head-left"><span class="exam-badge">Question ' + (index + 1) + " of " + total + "</span>" +
          '<span class="exam-score">Score: <b>' + (exam.score || 0) + "</b> / " + exam.total_marks + "</span></div>" +
        '<div class="exam-timer" title="Time remaining"><span class="timer-label">Time</span>' +
          '<span id="exam-timer-value" class="timer-value">' + formatTime(timerValue()) + "</span></div>" +
        '<span class="exam-answered">' + answered + " of " + total + " submitted</span>" +
      "</div>" +
      '<div class="exam-progress"><i style="width:' + progressPct + '%"></i></div>' +
      '<div class="exam-dots" aria-label="Question navigator">' + dots + "</div>" +
      '<div class="exam-question">' +
        '<div class="exam-q-head"><h3>' + (index + 1) + ". " + escapeHtml(current.title) + "</h3>" +
          '<span class="exam-marks">' + current.marks + " marks</span></div>" +
        '<p class="exam-prompt">' + escapeHtml(current.prompt) + "</p>" +
        '<p class="exam-setup"><b>Input data loaded:</b> ' + escapeHtml(current.setup_text) + "</p>" +
        feedback +
      "</div>" +
      '<div class="exam-controls">' +
        '<button type="button" class="exam-btn" data-exam-action="prev"' + (index <= 0 ? " disabled" : "") + ">&#8592; Previous</button>" +
        '<span class="exam-controls-spacer"></span>' +
        (!submitted
          ? '<button type="button" class="exam-btn submit" data-exam-action="submit">Submit Answer</button>'
          : '<span class="exam-submitted-tag">&#10003; Answer submitted</span>') +
        '<button type="button" class="exam-btn primary" data-exam-action="next"' + (isLast ? " disabled" : "") + ">Next &#8594;</button>" +
      "</div>"
    );
  }

  function summaryHtml() {
    const summary = exam.summary;
    if (!summary) return "";
    const rows = (summary.questions || []).map(function (q) {
      return (
        "<tr>" +
          "<td>" + q.number + "</td>" +
          "<td>" + escapeHtml(q.title) + "</td>" +
          '<td class="num">' + q.score + " / " + q.marks + "</td>" +
          '<td><span class="summary-status ' + escapeHtml(q.status) + '">' + statusLabel(q.status) + "</span></td>" +
        "</tr>"
      );
    }).join("");
    return (
      '<div class="exam-summary">' +
        '<div class="summary-head">' +
          "<div><h2>Exam Result</h2><p>" + summary.correct_count + " correct, " + summary.partial_count +
          " partial, " + summary.incorrect_count + " incorrect, " + summary.unanswered_count + " not submitted.</p></div>" +
          '<div class="summary-score"><b>' + summary.score + "</b><span>/ " + summary.total + " marks</span>" +
          '<em>' + summary.percentage + "%</em></div>" +
        "</div>" +
        '<div class="summary-table-wrap"><table class="summary-table">' +
          "<thead><tr><th>#</th><th>Question</th><th>Marks</th><th>Result</th></tr></thead>" +
          "<tbody>" + rows + "</tbody>" +
        "</table></div>" +
        '<div class="exam-controls summary-controls">' +
          '<button type="button" class="exam-btn primary" data-exam-action="finish">Finish Exam &amp; Return to Trainer</button>' +
        "</div>" +
      "</div>"
    );
  }

  function render() {
    if (!bar || !exam) return;
    const signature = JSON.stringify(exam, function (key, value) {
      return key === "time_remaining" ? undefined : value;
    });
    // Timer text still needs syncing on every message, even when the layout is unchanged.
    if (signature === renderedSignature) {
      updateTimerText();
      return;
    }
    renderedSignature = signature;

    bar.classList.remove("hidden");

    if (!exam.active) {
      bar.innerHTML = startScreenHtml();
      return;
    }
    if (exam.finished) {
      bar.innerHTML = summaryHtml();
      return;
    }
    bar.innerHTML = questionHtml();
  }

  // ------------------------------------------------------------------
  // Public API
  // ------------------------------------------------------------------
  function init() {
    if (initialized) return;
    initialized = true;
    bar = document.getElementById("exam-bar");
    if (!bar) return;
    bar.addEventListener("click", onBarClick);
    timerHandle = window.setInterval(tick, 250);
  }

  function applyExam(next) {
    if (!next) return;
    exam = next;
    syncTimer(next);
    if (window.App && window.App.mode === "exam") {
      render();
    } else if (bar) {
      renderedSignature = ""; // force a fresh render when Exam Mode is opened again
    }
    if (timeoutSent && (!next.active || next.finished)) timeoutSent = false;
  }

  function showForMode(mode) {
    if (!bar) return;
    if (mode === "exam") {
      bar.classList.remove("hidden");
      renderedSignature = "";
      if (exam) {
        syncTimer(exam);
        render();
      }
    } else {
      bar.classList.add("hidden");
    }
  }

  window.ExamUI = {
    init: init,
    applyExam: applyExam,
    showForMode: showForMode
  };
})();
