/* Application shell: WebSocket link, mode switching, shared trainer state. */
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

  // ------------------------------------------------------------------
  // Social links and portfolio popup
  // ------------------------------------------------------------------
  function isConfiguredUrl(url) {
    return typeof url === "string" && /^https?:\/\//i.test(url.trim());
  }

  function bindSocial() {
    const cfg = window.SiteConfig || {};
    const profiles = [
      { el: $("social-github"), url: cfg.GITHUB_URL, label: "GitHub" },
      { el: $("social-linkedin"), url: cfg.LINKEDIN_URL, label: "LinkedIn" }
    ];
    profiles.forEach(function (profile) {
      if (!profile.el) return;
      if (isConfiguredUrl(profile.url)) {
        profile.el.href = profile.url.trim();
        profile.el.target = "_blank";
        profile.el.rel = "noopener noreferrer";
        return;
      }
      profile.el.href = "#";
      profile.el.addEventListener("click", function (event) {
        event.preventDefault();
        toast(profile.label + " profile link is not set yet.", "info");
      });
    });

    const portfolio = $("social-portfolio");
    if (!portfolio) return;
    if (isConfiguredUrl(cfg.PORTFOLIO_URL)) {
      // A live portfolio URL replaces the temporary popup.
      portfolio.href = cfg.PORTFOLIO_URL.trim();
      portfolio.target = "_blank";
      portfolio.rel = "noopener noreferrer";
      portfolio.removeAttribute("role");
      portfolio.removeAttribute("aria-haspopup");
      portfolio.removeAttribute("aria-controls");
    } else {
      portfolio.addEventListener("click", function (event) {
        event.preventDefault();
        openPortfolio();
      });
    }
  }

  function openPortfolio() {
    const popup = $("portfolio-popup");
    if (!popup) return;
    popup.classList.remove("hidden");
    const closeBtn = $("portfolio-popup-close");
    if (closeBtn) closeBtn.focus();
  }

  function closePortfolio() {
    const popup = $("portfolio-popup");
    if (!popup || popup.classList.contains("hidden")) return;
    popup.classList.add("hidden");
    const portfolio = $("social-portfolio");
    if (portfolio) portfolio.focus();
  }

  function bindPortfolioPopup() {
    const popup = $("portfolio-popup");
    if (!popup) return;
    const closeBtn = $("portfolio-popup-close");
    if (closeBtn) closeBtn.addEventListener("click", closePortfolio);
    popup.addEventListener("click", function (event) {
      if (event.target === popup) closePortfolio();
    });
    document.addEventListener("keydown", function (event) {
      if (event.key === "Escape" && !popup.classList.contains("hidden")) {
        event.preventDefault();
        event.stopPropagation();
        closePortfolio();
      }
    }, true);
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
    bindSocial();
    bindPortfolioPopup();
    setMode("trainer", true);
    connect();
    window.setTimeout(function () {
      const boot = $("boot-screen");
      const status = $("boot-status");
      if (boot && !boot.classList.contains("done") && !window.Keypad.isBuilt() && status) {
        status.textContent = App.connected
          ? "Waiting for trainer kit link"
          : "Connecting to simulator";
      }
    }, 6000);
  }

  if (document.readyState === "loading") {
    document.addEventListener("DOMContentLoaded", init);
  } else {
    init();
  }
})();
