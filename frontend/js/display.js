/* Seven-segment LED display.  Segments are real DOM elements, not an image. */
(function () {
  "use strict";

  const SEGMENT_ORDER = ["a", "b", "c", "d", "e", "f", "g"];
  const SEGMENTS = {
    "0": "abcdef",
    "1": "bc",
    "2": "abdeg",
    "3": "abcdg",
    "4": "bcfg",
    "5": "acdfg",
    "6": "acdefg",
    "7": "abc",
    "8": "abcdefg",
    "9": "abcdfg",
    "A": "abcefg",
    "B": "cdefg",
    "b": "cdefg",
    "C": "adef",
    "D": "bcdeg",
    "d": "bcdeg",
    "E": "adefg",
    "F": "aefg",
    "r": "eg",
    "o": "cdeg",
    "n": "ceg",
    "H": "bcefg",
    "L": "def",
    "P": "abefg",
    "S": "afgcd",
    "U": "bcdef",
    "t": "defg",
    "I": "ef",
    "-": "g",
    " ": ""
  };

  let containerEl = null;
  let digitEls = [];

  function segmentsFor(char) {
    const ch = char || " ";
    if (Object.prototype.hasOwnProperty.call(SEGMENTS, ch)) {
      return SEGMENTS[ch].split("");
    }
    const upper = ch.toUpperCase();
    if (Object.prototype.hasOwnProperty.call(SEGMENTS, upper)) {
      return SEGMENTS[upper].split("");
    }
    return [];
  }

  function build(container) {
    containerEl = container;
    container.innerHTML = "";
    container.classList.add("led-display");
    digitEls = [];

    const addressGroup = document.createElement("div");
    addressGroup.className = "digit-group address-group";
    const dataGroup = document.createElement("div");
    dataGroup.className = "digit-group data-group";

    [addressGroup, addressGroup, addressGroup, addressGroup, dataGroup, dataGroup].forEach((group, index) => {
      const digit = document.createElement("div");
      digit.className = "digit";
      digit.dataset.digit = String(index);
      const segs = {};
      SEGMENT_ORDER.forEach((name) => {
        const seg = document.createElement("span");
        seg.className = "seg seg-" + name;
        seg.dataset.seg = name;
        digit.appendChild(seg);
        segs[name] = seg;
      });
      group.appendChild(digit);
      digitEls.push({ el: digit, segs: segs });
    });

    container.appendChild(addressGroup);
    container.appendChild(dataGroup);
    render([" ", " ", " ", "C", "0", "8"]);
  }

  function render(chars) {
    if (!digitEls.length) return;
    const joined = Array.isArray(chars) ? chars.join("") : String(chars == null ? "" : chars);
    const values = joined.padEnd(6, " ").slice(0, 6).split("");
    digitEls.forEach((digit, index) => {
      const active = segmentsFor(values[index]);
      SEGMENT_ORDER.forEach((name) => {
        digit.segs[name].classList.toggle("on", active.indexOf(name) !== -1);
      });
    });
    if (containerEl) {
      containerEl.dataset.value = values.join("");
      containerEl.setAttribute("aria-label", "Seven-segment display: " + values.join("").trim());
    }
  }

  window.LEDDisplay = {
    SEGMENTS: SEGMENTS,
    SEGMENT_ORDER: SEGMENT_ORDER,
    segmentsFor: segmentsFor,
    build: build,
    render: render
  };
})();
