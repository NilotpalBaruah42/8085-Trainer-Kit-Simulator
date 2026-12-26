/* Shared physical trainer hardware: display bezel + 28-key keypad.
   The DOM is built once from the backend layout and reused in both modes. */
(function () {
  "use strict";

  let hardwareEl = null;
  let keypadEl = null;
  let displayHost = null;
  let keyButtons = {};
  let built = false;

  function makeElement(tag, className, text) {
    const el = document.createElement(tag);
    if (className) el.className = className;
    if (text !== undefined) el.textContent = text;
    return el;
  }

  function makeScrew(extraClass) {
    const screw = makeElement("span", "screw" + (extraClass ? " " + extraClass : ""));
    screw.setAttribute("aria-hidden", "true");
    return screw;
  }

  function keyTitle(def) {
    if (def.fill_dot) return "FILL — fill memory range; executes GO when the start address is ready (keyboard: Enter)";
    if (def.id === "shift") return "SHIFT — press to latch upper functions, or hold keyboard Shift";
    if (def.kind === "function") {
      if (def.top && def.bottom) {
        return "Direct: " + def.bottom + " | SHIFT: " + def.top;
      }
      return def.bottom || def.top;
    }
    if (def.bottom) return "Hex digit " + def.top + (def.bottom === "I" ? " — interrupt mask register in EXREG" : " — register key in EXREG");
    return "Hex digit " + def.top;
  }

  function buildHardware(container, layout) {
    if (!container || !layout || !Array.isArray(layout.rows)) return;
    hardwareEl = container;
    hardwareEl.innerHTML = "";
    keyButtons = {};

    const pcbEdge = makeElement("div", "pcb-edge");
    const board = makeElement("div", "pcb-board");

    // --- Display bezel ---------------------------------------------------
    const bezel = makeElement("div", "display-bezel");
    bezel.appendChild(makeScrew("display-screw left"));
    displayHost = makeElement("div", "led-display");
    displayHost.id = "led-display";
    displayHost.setAttribute("role", "img");
    window.LEDDisplay.build(displayHost);
    bezel.appendChild(displayHost);

    const shiftLamp = makeElement("div", "shift-lamp");
    shiftLamp.id = "shift-lamp";
    shiftLamp.title = "SHIFT indicator";
    const lampDot = makeElement("span", "lamp-dot");
    const lampText = makeElement("span", "lamp-text", "SHIFT");
    shiftLamp.appendChild(lampDot);
    shiftLamp.appendChild(lampText);
    bezel.appendChild(shiftLamp);
    bezel.appendChild(makeScrew("display-screw right"));

    // --- Keypad frame ----------------------------------------------------
    const frame = makeElement("div", "keypad-frame");
    frame.appendChild(makeScrew("frame-screw tl"));
    frame.appendChild(makeScrew("frame-screw tr"));
    frame.appendChild(makeScrew("frame-screw bl"));
    frame.appendChild(makeScrew("frame-screw br"));

    keypadEl = makeElement("div", "keypad");
    keypadEl.id = "keypad";
    keypadEl.setAttribute("role", "group");
    keypadEl.setAttribute("aria-label", "Trainer keypad");

    layout.rows.forEach((row) => {
      row.forEach((def) => {
        const btn = makeElement("button", "key " + def.kind + " key-" + def.id);
        btn.type = "button";
        btn.dataset.key = def.id;
        btn.setAttribute("tabindex", "-1");
        btn.setAttribute("aria-label", keyTitle(def));
        btn.title = keyTitle(def);

        const top = makeElement("span", "lbl lbl-top", def.top || "");
        const push = makeElement("span", "push");
        push.setAttribute("aria-hidden", "true");
        const bottom = makeElement("span", "lbl lbl-bottom", def.bottom || "");
        btn.appendChild(top);
        btn.appendChild(push);
        btn.appendChild(bottom);

        if (def.fill_dot) {
          const dot = makeElement("span", "fill-dot");
          dot.setAttribute("aria-hidden", "true");
          btn.appendChild(dot);
        }

        btn.addEventListener("click", function (event) {
          event.preventDefault();
          btn.blur();
          if (window.App && window.App.sendKey) window.App.sendKey(def.id);
        });

        keypadEl.appendChild(btn);
        keyButtons[def.id] = btn;
      });
    });

    frame.appendChild(keypadEl);
    board.appendChild(bezel);
    board.appendChild(frame);
    pcbEdge.appendChild(board);
    hardwareEl.appendChild(pcbEdge);
    built = true;
  }

  function updateHardware(state) {
    if (!built || !state) return;
    window.LEDDisplay.render(state.display || [" ", " ", " ", " ", " ", " "]);
    hardwareEl.classList.toggle("shift-active", !!state.shift);
    hardwareEl.classList.toggle("halted", !!state.halted);
    hardwareEl.classList.toggle("locked", !!state.locked);
    if (keypadEl) {
      keypadEl.setAttribute("aria-disabled", state.locked ? "true" : "false");
    }
  }

  function flashPress(keyId) {
    const btn = keyButtons[keyId];
    if (!btn) return;
    btn.classList.add("pressed");
    window.setTimeout(function () {
      btn.classList.remove("pressed");
    }, 120);
  }

  function isBuilt() {
    return built;
  }

  window.Keypad = {
    buildHardware: buildHardware,
    updateHardware: updateHardware,
    flashPress: flashPress,
    isBuilt: isBuilt
  };
})();
