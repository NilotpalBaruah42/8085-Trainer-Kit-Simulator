/* Physical keyboard bridge for the trainer keypad and Trainer Kit shortcuts. */
(function () {
  "use strict";

  const KEY_BY_CODE = {
    Escape: "reset",
    KeyV: "vct",
    KeyQ: "insd",
    KeyW: "deld",
    KeyM: "rel",
    KeyJ: "ins",
    KeyG: "del",
    KeyP: "strng",
    KeyN: "memc",
    KeyX: "exreg",
    Enter: "fill",
    NumpadEnter: "fill"
  };

  const HEX_BY_CODE = {};
  "0123456789".split("").forEach(function (digit) {
    HEX_BY_CODE["Digit" + digit] = digit;
    HEX_BY_CODE["Numpad" + digit] = digit;
  });
  "ABCDEF".split("").forEach(function (letter) {
    HEX_BY_CODE["Key" + letter] = letter;
  });

  const SHIFT_CODES = {};
  let shiftCodesDown = 0;
  let shiftSent = false;

  function isTypingTarget(target) {
    return !!(target && target.closest && target.closest('input, textarea, select, [contenteditable="true"]'));
  }

  function mode() {
    return window.App ? window.App.mode : "trainer";
  }

  function examActive() {
    return !!(window.App && window.App.exam && window.App.exam.active);
  }

  function sendShiftDown() {
    if (shiftSent) return;
    shiftSent = true;
    if (window.App && window.App.sendShift) window.App.sendShift(true);
  }

  function sendShiftUp() {
    if (!shiftSent) return;
    shiftSent = false;
    if (window.App && window.App.sendShift) window.App.sendShift(false);
  }

  function releaseShift() {
    SHIFT_CODES[",left"] = false;
    SHIFT_CODES[",right"] = false;
    shiftCodesDown = 0;
    sendShiftUp();
  }

  function onKeyDown(event) {
    const target = event.target;
    const typing = isTypingTarget(target);

    // Physical SHIFT: keydown lights the indicator; keyup restores normal mode.
    if (event.key === "Shift") {
      if (typing) return;
      if (event.code === "ShiftLeft") SHIFT_CODES[",left"] = true;
      else SHIFT_CODES[",right"] = true;
      shiftCodesDown = (SHIFT_CODES[",left"] ? 1 : 0) + (SHIFT_CODES[",right"] ? 1 : 0);
      if (shiftCodesDown > 0) sendShiftDown();
      return;
    }

    // Trainer Kit panel shortcuts.
    if ((event.ctrlKey || event.metaKey) && !event.altKey) {
      if (event.code === "KeyR") {
        if (mode() === "exam") {
          // Never let Ctrl+R reload away from an examination.
          event.preventDefault();
          return;
        }
        if (mode() === "trainer" && !examActive()) {
          event.preventDefault();
          if (!event.repeat) window.App.panelAction("reset");
        }
      }
      return; // leave copy, paste, select-all and other browser shortcuts alone
    }

    if (typing || event.altKey) return;

    if (event.code === "F9" || event.code === "F8") {
      event.preventDefault();
      if (mode() !== "trainer" || examActive() || event.repeat) return;
      window.App.panelAction(event.code === "F9" ? "run" : "step");
      return;
    }

    // Let focused buttons, links and selects activate normally with Enter/Space.
    if ((event.code === "Enter" || event.code === "NumpadEnter" || event.code === "Space") &&
        target && target.closest && target.closest("button, a, select, summary")) {
      return;
    }

    const hex = HEX_BY_CODE[event.code];
    if (hex) {
      event.preventDefault();
      if (window.App) {
        window.App.sendKey(hex);
        window.Keypad.flashPress(hex);
      }
      return;
    }

    const mapped = KEY_BY_CODE[event.code];
    if (mapped) {
      event.preventDefault();
      if (event.repeat) return;
      if (window.App) {
        window.App.sendKey(mapped);
        window.Keypad.flashPress(mapped);
      }
    }
  }

  function onKeyUp(event) {
    if (event.key !== "Shift") return;
    if (event.code === "ShiftLeft") SHIFT_CODES[",left"] = false;
    else if (event.code === "ShiftRight") SHIFT_CODES[",right"] = false;
    else {
      SHIFT_CODES[",left"] = false;
      SHIFT_CODES[",right"] = false;
    }
    shiftCodesDown = (SHIFT_CODES[",left"] ? 1 : 0) + (SHIFT_CODES[",right"] ? 1 : 0);
    if (shiftCodesDown === 0) sendShiftUp();
  }

  function init() {
    window.addEventListener("keydown", onKeyDown, true);
    window.addEventListener("keyup", onKeyUp, true);
    window.addEventListener("blur", releaseShift);
    document.addEventListener("visibilitychange", function () {
      if (document.hidden) releaseShift();
    });
  }

  window.KeyboardInput = {
    init: init,
    KEY_BY_CODE: KEY_BY_CODE,
    HEX_BY_CODE: HEX_BY_CODE,
    releaseShift: releaseShift
  };
})();
