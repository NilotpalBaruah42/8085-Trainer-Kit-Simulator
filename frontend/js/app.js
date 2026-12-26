/* Application shell: WebSocket link, mode switching, shared state. */
(function () {
  "use strict";

  const App = {
    mode: "trainer",
    exam: null,
    state: null,
    connected: false,
    ws: null,
    pending: [],
    reconnectTimer: null,
    modeApplied: false
  };
  window.App = App;

  let toastTimer = null;
  const RECONNECT_MS = 1200;

  function $(id) { return document.getElementById(id); }

  // ------------------------------------------------------------------
  // WebSocket
  // ------------------------------------------------------------------
  function wsUrl() {
    const proto = window.location.protocol === "https:" ? "wss:" : "ws:";
    return proto + "//" + window.location.host + "/ws";
  }

  function setConnected(connected) {
    App.connected = connected;
    const banner = $("conn-banner");
    const chip = $("connection-chip");
    if (banner) banner.classList.toggle("hidden", connected);
    if (chip) {
      chip.classList.toggle("online", connected);
      chip.classList.toggle("offline", !connected);
      const label = chip.querySelector("span");
      if (label) label.textContent = connected ? "Local" : "Reconnecting";
    }
  }

  function connect() {
    if (App.ws && (App.ws.readyState === WebSocket.OPEN || App.ws.readyState === WebSocket.CONNECTING)) return;
    let socket;
    try {
      socket = new WebSocket(wsUrl());
    } catch (err) {
      scheduleReconnect();
      return;
    }
    App.ws = socket;

    socket.onopen = function () {
      if (App.ws !== socket) return;
      setConnected(true);
      const queued = App.pending.splice(0);
      queued.forEach(function (message) {
        if (socket.readyState === WebSocket.OPEN) socket.send(JSON.stringify(message));
      });
    };

    socket.onmessage = function (event) {
      if (App.ws !== socket) return;
      let message;
      try {
        message = JSON.parse(event.data);
      } catch (err) {
        return;
      }
      handleMessage(message);
    };

    socket.onclose = function () {
      if (App.ws !== socket) return;
      App.ws = null;
      setConnected(false);
      scheduleReconnect();
    };

    socket.onerror = function () {
      try { socket.close(); } catch (err) { /* ignore */ }
    };
  }

  function scheduleReconnect() {
    if (App.reconnectTimer) return;
    App.reconnectTimer = window.setTimeout(function () {
      App.reconnectTimer = null;
      connect();
    }, RECONNECT_MS);
  }

  function send(message) {
    if (App.ws && App.ws.readyState === WebSocket.OPEN) {
      App.ws.send(JSON.stringify(message));
    } else {
      App.pending.push(message);
      setConnected(false);
      scheduleReconnect();
    }
  }

  // ------------------------------------------------------------------
  // Mode and keypad lock
  // ------------------------------------------------------------------
  function isKeypadLocked() {
    if (App.mode !== "exam") return false;
    if (!App.exam || !App.exam.active) return true;
    return !!(App.exam.finished || App.exam.keypad_locked);
  }

  function sendKey(key) {
    if (isKeypadLocked()) {
      if (!App.exam || !App.exam.active) {
        toast("Click Start Exam to begin the examination.", "info");
      } else if (App.exam.finished) {
        toast("The examination is finished. Use Finish Exam & Return to Trainer.", "info");
      } else {
        toast("This answer is submitted. Use Next to continue.", "info");
      }
      return;
    }
    send({ type: "key", key: key });
  }

  function sendShift(down) {
    if (down && isKeypadLocked()) return;
    send({ type: "shift", down: !!down });
  }

  function panelAction(action, extra) {
    if (App.mode !== "trainer" || (App.exam && App.exam.active)) {
      toast("Front-panel controls are disabled in Exam Mode. Use the trainer keypad.", "info");
      return;
    }
    send(Object.assign({ type: "panel", action: action }, extra || {}));
  }

  function loadAssembler() {
    if (App.mode !== "trainer" || (App.exam && App.exam.active)) {
      toast("The assembler is disabled in Exam Mode.", "info");
      return;
    }
    send({ type: "panel", action: "load_asm", source: window.TrainerUI.getAssemblySource() });
  }

  function updateHardware() {
    if (!App.state || !window.Keypad.isBuilt()) return;
    window.Keypad.updateHardware({
      display: App.state.display,
      shift: App.state.shift,
      halted: App.state.halted,
      locked: isKeypadLocked()
    });
  }

  function updateFooter() {
    const state = App.state || {};
    const examMode = App.mode === "exam";
    if ($("status-display")) $("status-display").textContent = state.display_text || "C 08";
    if ($("status-last")) $("status-last").textContent = state.last_instruction || "--";
    if ($("status-cycles")) $("status-cycles").textContent = String(state.cycles === undefined ? 0 : state.cycles);
    if ($("status-mode")) $("status-mode").textContent = "Mode: " + (examMode ? "Exam Mode" : "Trainer Kit");

    const cpuText = $("status-cpu");
    if (cpuText) {
      if (examMode) cpuText.textContent = (App.exam && App.exam.active) ? "Exam in progress" : "Exam standby";
      else cpuText.textContent = state.halted ? "CPU Halted" : "8085 Ready";
    }
    const cpuStatus = $("cpu-status");
    if (cpuStatus) {
      cpuStatus.classList.toggle("halted", !examMode && !!state.halted);
      cpuStatus.classList.toggle("exam", examMode);
    }
  }

  function setMode(nextMode, force) {
    const normalized = nextMode === "exam" ? "exam" : "trainer";
    const changed = normalized !== App.mode || !App.modeApplied;
    App.mode = normalized;
    App.modeApplied = true;

    const appEl = $("app");
    if (appEl) {
      appEl.classList.toggle("mode-trainer", normalized === "trainer");
      appEl.classList.toggle("mode-exam", normalized === "exam");
      if (normalized === "trainer") appEl.classList.remove("exam-live");
    }
    document.body.dataset.mode = normalized;

    ["trainer", "exam"].forEach(function (name) {
      const btn = $("nav-" + name);
      if (!btn) return;
      const active = name === normalized;
      btn.classList.toggle("active", active);
      if (active) btn.setAttribute("aria-current", "page");
      else btn.removeAttribute("aria-current");
    });

    if (window.ExamUI) window.ExamUI.showForMode(normalized);
    if (changed) {
      // Fresh hardware state for the new mode (keypad lock, footer, status).
      updateHardware();
      updateFooter();
    }
    if (normalized === "trainer" && window.KeyboardInput) window.KeyboardInput.releaseShift();
  }

  // ------------------------------------------------------------------
  // State application
  // ------------------------------------------------------------------
  function applyState(state) {
    if (!state) return;
    App.state = state;
    updateHardware();
    if (!state.exam_active && window.TrainerUI) {
      window.TrainerUI.applyState(state);
    }
    updateFooter();
  }

  function applyExam(exam) {
    App.exam = exam;
    const appEl = $("app");
    if (appEl) appEl.classList.toggle("exam-live", !!(exam && exam.active));
    if (window.ExamUI) window.ExamUI.applyExam(exam);
    updateHardware();
    updateFooter();
  }

  // ------------------------------------------------------------------
  // Incoming messages
  // ------------------------------------------------------------------
  function handleMessage(message) {
    if (!message || typeof message.type !== "string") return;

    if (message.type === "init") {
      App.exam = message.exam;
      App.state = message.state;
      const hardware = $("hardware");
      if (hardware && !window.Keypad.isBuilt()) {
        window.Keypad.buildHardware(hardware, message.keypad);
      }
      const targetMode = message.exam && message.exam.active ? "exam" : "trainer";
      setMode(targetMode, true);
      applyExam(message.exam);
      applyState(message.state);
      return;
    }

    if (message.type === "state") {
      applyState(message.state);
      if (message.exam) applyExam(message.exam);
      return;
    }

    if (message.type === "exam") {
      if (message.state) applyState(message.state);
      applyExam(message.exam);
      if (message.exam && message.exam.active) {
        if (App.mode !== "exam") setMode("exam");
      }
      if (message.error) {
        toast(message.error, "error");
      } else if (message.event === "submit" && message.exam) {
        if (message.exam.finished && message.exam.summary) {
          const s = message.exam.summary;
          toast("Exam finished. Score: " + s.score + " of " + s.total + " marks (" + s.percentage + "%).", "ok");
        } else if (message.exam.current && message.exam.current.result) {
          const r = message.exam.current.result;
          toast("Answer submitted: " + r.score + " of " + r.total + " marks.", r.correct ? "ok" : "info");
        }
      }
      return;
    }

    if (message.type === "exam_exit") {
      if (message.state) applyState(message.state);
      const summary = message.summary;
      applyExam(message.exam);
      setMode("trainer");
      if (summary && message.was_finished) {
        toast("Exam finished: " + summary.score + " of " + summary.total + " marks (" + summary.percentage + "%).", "ok");
      } else if (summary) {
        toast("Exam ended early. Recorded score: " + summary.score + " of " + summary.total + " marks.", "info");
      } else {
        toast("Returned to Trainer Kit.", "info");
      }
      return;
    }

    if (message.type === "assembled") {
      if (message.state) applyState(message.state);
      if (window.TrainerUI) window.TrainerUI.onAssembled(message);
      return;
    }

    if (message.type === "error") {
      toast(message.message || "The simulator reported an error.", "error");
      return;
    }
  }

  // ------------------------------------------------------------------
  // Toast and dialogs
  // ------------------------------------------------------------------
  function toast(text, kind) {
    const el = $("toast");
    if (!el) return;
    el.textContent = text;
    el.className = "toast show " + (kind || "info");
    if (toastTimer) window.clearTimeout(toastTimer);
    toastTimer = window.setTimeout(function () {
      el.className = "toast hidden " + (kind || "info");
    }, 3400);
  }

  function confirmLeaveExam() {
    if (App.mode !== "exam") return;
    if (!App.exam || !App.exam.active) {
      setMode("trainer");
      return;
    }
    const text = App.exam.finished
      ? "Return to Trainer Kit? The exam is finished."
      : "Leave Exam Mode now? The exam will end and your submitted answers will be scored.";
    if (window.confirm(text)) {
      send({ type: "exam_exit" });
    }
  }

  function bindUi() {
    const navTrainer = $("nav-trainer");
    const navExam = $("nav-exam");
    if (navTrainer) {
      navTrainer.addEventListener("click", function () {
        navTrainer.blur();
        if (App.mode === "trainer") return;
        confirmLeaveExam();
      });
    }
    if (navExam) {
      navExam.addEventListener("click", function () {
        navExam.blur();
        if (App.mode === "exam") return;
        setMode("exam");
      });
    }

    const infoBtn = $("info-btn");
    const helpDialog = $("help-dialog");
    const helpClose = $("help-close");
    if (infoBtn && helpDialog) {
      infoBtn.addEventListener("click", function () {
        infoBtn.blur();
        if (typeof helpDialog.showModal === "function") helpDialog.showModal();
        else helpDialog.setAttribute("open", "");
      });
      helpDialog.addEventListener("click", function (event) {
        if (event.target === helpDialog) helpDialog.close();
      });
    }
    if (helpClose && helpDialog) {
      helpClose.addEventListener("click", function () { helpDialog.close(); });
    }
  }

  function fetchExamples() {
    if (!window.fetch) return;
    window.fetch("/api/examples")
      .then(function (response) { return response.ok ? response.json() : null; })
      .then(function (payload) {
        if (payload && Array.isArray(payload.examples) && window.TrainerUI) {
          window.TrainerUI.setExamples(payload.examples);
        }
      })
      .catch(function () { /* examples stay unavailable; editor still works */ });
  }

  // ------------------------------------------------------------------
  // Public methods used by the other modules
  // ------------------------------------------------------------------
  App.send = send;
  App.sendKey = sendKey;
  App.sendShift = sendShift;
  App.panelAction = panelAction;
  App.loadAssembler = loadAssembler;
  App.toast = toast;

  function init() {
    window.TrainerUI.init();
    window.ExamUI.init();
    window.KeyboardInput.init();
    bindUi();
    fetchExamples();
    setMode("trainer", true);
    connect();
  }

  if (document.readyState === "loading") {
    document.addEventListener("DOMContentLoaded", init);
  } else {
    init();
  }
})();
