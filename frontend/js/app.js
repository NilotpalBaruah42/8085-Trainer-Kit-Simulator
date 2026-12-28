/* Application shell: Tauri command bridge, mode switching, shared trainer state. */
(function () {
  "use strict";

  const App = {
    mode: "trainer",
    exam: null,
    state: null,
    connected: false,
    modeApplied: false
  };
  window.App = App;

  let toastTimer = null;
  let requestQueue = Promise.resolve();

  // Boot screen: stays visible until the trainer hardware is built, with a
  // short minimum time so the animation is always seen.
  const BOOT_MIN_MS = 1100;
  let bootShownAt = (window.performance && performance.now) ? performance.now() : Date.now();

  function $(id) { return document.getElementById(id); }

  function bootElapsed() {
    const now = (window.performance && performance.now) ? performance.now() : Date.now();
    return now - bootShownAt;
  }

  function hideBootScreen() {
    const boot = $("boot-screen");
    if (!boot || boot.classList.contains("done")) return;
    const wait = Math.max(0, BOOT_MIN_MS - bootElapsed());
    window.setTimeout(function () {
      boot.classList.add("done");
      window.setTimeout(function () { boot.classList.add("hidden"); }, 500);
    }, wait);
  }

  // ------------------------------------------------------------------
  // Desktop bridge (Tauri commands; no web server or WebSocket)
  // ------------------------------------------------------------------
  function tauriInvoke(command, args) {
    const tauri = window.__TAURI__;
    if (!tauri || !tauri.core || typeof tauri.core.invoke !== "function") {
      return Promise.reject(new Error("Desktop bridge is not available."));
    }
    return tauri.core.invoke(command, args || {});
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
      if (label) label.textContent = connected ? "Local" : "Offline";
    }
  }

  function invokeFor(message) {
    switch (message.type) {
      case "ping": return tauriInvoke("ping");
      case "key": return tauriInvoke("press_key", { key: message.key });
      case "shift": return tauriInvoke("set_shift", { down: !!message.down });
      case "set_memory_base": return tauriInvoke("set_memory_base", { base: message.base });
      case "panel": {
        const args = { action: message.action };
        if (message.hz !== undefined) args.hz = message.hz;
        if (message.source !== undefined) args.source = message.source;
        if (message.origin !== undefined) args.origin = message.origin;
        return tauriInvoke("panel_action", args);
      }
      case "exam_start": return tauriInvoke("exam_start");
      case "exam_goto": return tauriInvoke("exam_goto", { index: message.index });
      case "exam_submit": return tauriInvoke("exam_submit");
      case "exam_status": return tauriInvoke("exam_status");
      case "exam_exit": return tauriInvoke("exam_exit");
      default: return Promise.resolve(null);
    }
  }

  function errorText(error, fallback) {
    if (typeof error === "string") return error;
    if (error && error.message) return error.message;
    return fallback;
  }

  // Requests run in arrival order, in a single queue.
  function send(message) {
    if (!message || typeof message.type !== "string") return;
    requestQueue = requestQueue.then(function () {
      return invokeFor(message).then(function (response) {
        if (response) {
          setConnected(true);
          handleMessage(response);
        }
      }, function (error) {
        handleMessage({ type: "error", message: errorText(error, "The simulator reported an error.") });
      });
    });
  }

  function startBackend() {
    tauriInvoke("init_app").then(function (payload) {
      setConnected(true);
      handleMessage(payload);
    }, function (error) {
      setConnected(false);
      toast(errorText(error, "The trainer backend did not start."), "error");
      const status = $("boot-status");
      if (status) status.textContent = "Backend unavailable";
    });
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
      if (App.mode === "exam" && App.exam && App.exam.finished) {
        toast("Exam time is over. Select Trainer Kit to leave Exam Mode.", "warn");
      }
      return;
    }
    send({ type: "key", key: key });
  }

  function sendShift(down) {
    if (down && isKeypadLocked()) return;
    send({ type: "shift", down: !!down });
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
    if ($("status-mode")) $("status-mode").textContent = "Mode: " + (examMode ? "Exam Mode" : "Trainer Kit");

    const cpuText = $("status-cpu");
    if (cpuText) {
      if (examMode) {
        if (App.exam && App.exam.finished) cpuText.textContent = "Exam time is over";
        else if (App.exam && App.exam.active) cpuText.textContent = "Exam in progress";
        else cpuText.textContent = "Exam starting";
      } else {
        cpuText.textContent = state.halted ? "CPU Halted" : "8085 Ready";
      }
    }
    const cpuStatus = $("cpu-status");
    if (cpuStatus) {
      cpuStatus.classList.toggle("halted", !examMode && !!state.halted);
      cpuStatus.classList.toggle("exam", examMode && !(App.exam && App.exam.finished));
      cpuStatus.classList.toggle("ended", examMode && !!(App.exam && App.exam.finished));
    }

    const modeIcon = $("status-mode-icon");
    if (modeIcon) {
      const iconSrc = "assets/icons/navigation/" + (examMode ? "exam-mode.png" : "trainer-kit.png");
      if (!modeIcon.getAttribute("src").endsWith(iconSrc)) modeIcon.setAttribute("src", iconSrc);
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
    // Opcode reference exists only in Trainer Kit. Exam Mode has no trace of it.
    if (window.OpcodeReference) {
      if (normalized === "trainer") window.OpcodeReference.mount($("app"));
      else window.OpcodeReference.unmount();
    }
    if (changed) {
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
    updateFooter();
  }

  function applyExam(exam) {
    App.exam = exam;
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
      hideBootScreen();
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
      if (message.error) {
        toast(message.error, "warn");
      }
      return;
    }

    if (message.type === "exam_exit") {
      if (message.state) applyState(message.state);
      applyExam(message.exam);
      setMode("trainer");
      toast("Returned to Trainer Kit.", "info");
      return;
    }

    if (message.type === "error") {
      toast(message.message || "The simulator reported an error.", "error");
      return;
    }
  }

  // ------------------------------------------------------------------
  // Toast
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
    if (!App.exam || !App.exam.active) {
      setMode("trainer");
      return;
    }
    const text = App.exam.finished
      ? "Return to Trainer Kit? The exam is over."
      : "Leave Exam Mode now? The exam will end and your work on it will be discarded.";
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
  }

  // ------------------------------------------------------------------
  // Public methods used by the other modules
  // ------------------------------------------------------------------
  App.send = send;
  App.sendKey = sendKey;
  App.sendShift = sendShift;
  App.toast = toast;

  function init() {
    if (window.ExamUI) window.ExamUI.init();
    window.KeyboardInput.init();
    bindUi();
    setMode("trainer", true);
    startBackend();
    window.setTimeout(function () {
      const boot = $("boot-screen");
      const status = $("boot-status");
      if (boot && !boot.classList.contains("done") && !window.Keypad.isBuilt() && status) {
        status.textContent = App.connected
          ? "Waiting for trainer kit hardware"
          : "Starting trainer backend";
      }
    }, 6000);
  }

  if (document.readyState === "loading") {
    document.addEventListener("DOMContentLoaded", init);
  } else {
    init();
  }
})();
