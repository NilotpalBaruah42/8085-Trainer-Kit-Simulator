/* Exam Mode controller.
   No exam interface is shown. Entering Exam Mode silently starts a backend
   exam session so the keypad works. The same hardware remains on screen. */
(function () {
  "use strict";

  let exam = null;
  let timeoutHandle = null;
  let startRequested = false;
  let endNoticeShown = false;

  function send(message) {
    if (window.App && window.App.send) window.App.send(message);
  }

  function currentMode() {
    return window.App ? window.App.mode : "trainer";
  }

  function clearTimer() {
    if (timeoutHandle) {
      window.clearTimeout(timeoutHandle);
      timeoutHandle = null;
    }
  }

  // Ask the backend for an exam status update when the hidden time limit ends.
  function scheduleTimeout(next) {
    clearTimer();
    if (!next || !next.active || next.finished) return;
    const ms = Math.max(0, Number(next.time_remaining || 0) * 1000) + 200;
    timeoutHandle = window.setTimeout(function () {
      timeoutHandle = null;
      send({ type: "exam_status" });
    }, ms);
  }

  function requestStart() {
    if (startRequested) return;
    startRequested = true;
    send({ type: "exam_start" });
    window.setTimeout(function () { startRequested = false; }, 1500);
  }

  function init() {
    /* No exam panel to bind. */
  }

  function applyExam(next) {
    if (!next) return;
    exam = next;
    if (next.active) startRequested = false;
    scheduleTimeout(next);
    if (next.active && next.finished && !endNoticeShown) {
      endNoticeShown = true;
      if (currentMode() === "exam" && window.App && window.App.toast) {
        window.App.toast("Exam time is over. Select Trainer Kit to leave Exam Mode.", "warn");
      }
    }
    if (!next.active || !next.finished) endNoticeShown = false;
  }

  function showForMode(mode) {
    if (mode === "exam") {
      if (!exam || !exam.active) requestStart();
    } else {
      clearTimer();
      startRequested = false;
      endNoticeShown = false;
    }
  }

  window.ExamUI = {
    init: init,
    applyExam: applyExam,
    showForMode: showForMode
  };
})();
