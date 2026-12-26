/* Trainer Kit side panels: registers, virtual 64 KB memory, assembly editor. */
(function () {
  "use strict";

  const ROW_H = 18;
  const ROW_BYTES = 8;
  const TOTAL_ROWS = 65536 / ROW_BYTES;
  const MAX_BASE = 0xFF00;
  const REG_KEYS = ["A", "B", "C", "D", "E", "H", "L", "F", "PC", "SP"];

  let viewport = null;
  let spacer = null;
  let rowsEl = null;
  let editor = null;
  let linesEl = null;
  let asmStatus = null;
  let examplesSelect = null;
  let examples = [];
  let initialized = false;

  let memBase = 0;
  let memRows = [];
  let lastFocus = null;
  let requestedBases = new Set();
  let scrollTimer = null;

  function $(id) { return document.getElementById(id); }

  function hex(value, width) {
    return (Number(value) >>> 0).toString(16).toUpperCase().padStart(width, "0");
  }

  function escapeHtml(text) {
    return String(text).replace(/[&<>"']/g, function (ch) {
      return { "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" }[ch];
    });
  }

  // ------------------------------------------------------------------
  // Memory panel: virtual scrolling through all 64 KB
  // ------------------------------------------------------------------
  function paintMemory(focus) {
    if (!rowsEl) return;
    if (!memRows.length) { rowsEl.innerHTML = ""; return; }
    const baseRow = memBase / ROW_BYTES;
    const delta = viewport.scrollTop - baseRow * ROW_H;
    rowsEl.style.transform = "translateY(" + (-delta) + "px)";

    const chunks = [];
    for (let r = 0; r < memRows.length; r++) {
      const row = memRows[r];
      const bytes = [];
      for (let i = 0; i < row.bytes.length; i++) {
        const address = (row.addr + i) & 0xFFFF;
        const cls = (focus !== null && focus !== undefined && focus === address) ? "mem-byte focus" : "mem-byte";
        bytes.push('<span class="' + cls + '">' + hex(row.bytes[i], 2) + "</span>");
      }
      chunks.push('<div class="mem-row"><span class="mem-addr">' + hex(row.addr, 4) + ':</span><span class="mem-bytes">' + bytes.join("") + "</span></div>");
    }
    rowsEl.innerHTML = chunks.join("");
  }

  function onMemoryScroll() {
    paintMemory(lastFocus);
    const firstRow = Math.floor(viewport.scrollTop / ROW_H);
    const targetBase = Math.max(0, Math.min(MAX_BASE, firstRow * ROW_BYTES));
    if (targetBase === memBase || requestedBases.has(targetBase)) return;
    if (scrollTimer) window.clearTimeout(scrollTimer);
    scrollTimer = window.setTimeout(function () {
      scrollTimer = null;
      const rowNow = Math.floor(viewport.scrollTop / ROW_H);
      const baseNow = Math.max(0, Math.min(MAX_BASE, rowNow * ROW_BYTES));
      if (baseNow === memBase || requestedBases.has(baseNow)) return;
      requestedBases.add(baseNow);
      if (window.App) window.App.send({ type: "set_memory_base", base: baseNow });
    }, 24);
  }

  function applyMemory(memory, focus) {
    if (!memory || !rowsEl) return;
    lastFocus = focus === undefined ? lastFocus : focus;
    const wasRequested = requestedBases.has(memory.base);
    if (wasRequested) {
      requestedBases.delete(memory.base);
    } else if (memory.base !== memBase || memRows.length === 0) {
      viewport.scrollTop = (memory.base / ROW_BYTES) * ROW_H; // backend auto-centred
    }
    memBase = memory.base;
    memRows = memory.rows || [];
    paintMemory(lastFocus);
  }

  // ------------------------------------------------------------------
  // Registers
  // ------------------------------------------------------------------
  function applyRegisters(regs) {
    if (!regs) return;
    REG_KEYS.forEach(function (key) {
      const el = $("reg-" + key);
      if (!el) return;
      el.textContent = hex(regs[key], (key === "PC" || key === "SP") ? 4 : 2);
    });
  }

  // ------------------------------------------------------------------
  // Assembly editor
  // ------------------------------------------------------------------
  function updateLines() {
    if (!editor || !linesEl) return;
    const count = Math.max(1, editor.value.split("\n").length);
    const numbers = [];
    for (let i = 1; i <= count; i++) numbers.push(String(i));
    linesEl.textContent = numbers.join("\n");
    linesEl.scrollTop = editor.scrollTop;
  }

  function setEditorCode(code) {
    if (!editor) return;
    editor.value = String(code == null ? "" : code);
    updateLines();
  }

  function setAsmStatus(text, kind) {
    if (!asmStatus) return;
    asmStatus.textContent = text;
    asmStatus.className = "asm-status" + (kind ? " " + kind : "");
    asmStatus.title = text;
  }

  function onAssembled(payload) {
    if (!payload) return;
    if (payload.ok) {
      setAsmStatus("Loaded " + payload.size + " bytes at " + hex(payload.start, 4) + "H–" + hex(payload.end, 4) +
        "H. PC=" + hex(payload.start, 4) + "H. Press Run (F9), Step (F8), GO or SI.", "ok");
    } else {
      const errors = payload.errors || ["Unknown assembly error"];
      setAsmStatus("Assembly failed: " + errors[0] + (errors.length > 1 ? " (+" + (errors.length - 1) + " more)" : ""), "error");
      if (window.App && window.App.toast) window.App.toast(errors.slice(0, 3).join("  |  "), "error");
    }
  }

  function loadSelectedExample() {
    if (!examplesSelect) return;
    const id = examplesSelect.value;
    const example = examples.find(function (item) { return item.id === id; });
    examplesSelect.blur();
    if (!example) return;
    setEditorCode(example.code);
    setAsmStatus("Example loaded: " + example.name + ". Assembling…", "info");
    if (window.App) window.App.loadAssembler();
  }

  function setExamples(list) {
    examples = Array.isArray(list) ? list.slice() : [];
    if (!examplesSelect) return;
    const current = examplesSelect.value;
    const options = ['<option value="">Examples</option>'];
    examples.forEach(function (example) {
      options.push('<option value="' + escapeHtml(example.id) + '">' + escapeHtml(example.name) + "</option>");
    });
    examplesSelect.innerHTML = options.join("");
    if (examples.some(function (e) { return e.id === current; })) examplesSelect.value = current;
  }

  // ------------------------------------------------------------------
  // Initialisation
  // ------------------------------------------------------------------
  function init() {
    if (initialized) return;
    initialized = true;

    viewport = $("memory-viewport");
    spacer = $("memory-spacer");
    rowsEl = $("memory-rows");
    editor = $("asm-editor");
    linesEl = $("asm-lines");
    asmStatus = $("asm-status");
    examplesSelect = $("examples-select");

    if (spacer) spacer.style.height = (TOTAL_ROWS * ROW_H) + "px";
    if (viewport) viewport.addEventListener("scroll", onMemoryScroll, { passive: true });

    document.querySelectorAll("[data-panel-action]").forEach(function (btn) {
      btn.addEventListener("click", function () {
        const action = btn.dataset.panelAction;
        btn.blur();
        if (window.App) window.App.panelAction(action);
      });
    });

    const clockSelect = $("clock-select");
    if (clockSelect) {
      clockSelect.addEventListener("change", function () {
        const hz = Number(clockSelect.value);
        clockSelect.blur();
        if (window.App) window.App.panelAction("set_clock", { hz: hz });
      });
    }

    if (examplesSelect) examplesSelect.addEventListener("change", loadSelectedExample);

    const loadBtn = $("btn-load-program");
    const fileInput = $("file-load");
    if (loadBtn && fileInput) {
      loadBtn.addEventListener("click", function () { loadBtn.blur(); fileInput.click(); });
      fileInput.addEventListener("change", function () {
        const file = fileInput.files && fileInput.files[0];
        if (!file) return;
        const reader = new FileReader();
        reader.onload = function () {
          setEditorCode(String(reader.result || ""));
          setAsmStatus("Loaded file " + file.name + ". Assembling…", "info");
          if (window.App) window.App.loadAssembler();
        };
        reader.readAsText(file);
        fileInput.value = "";
      });
    }

    const saveBtn = $("btn-save-program");
    if (saveBtn) {
      saveBtn.addEventListener("click", function () {
        saveBtn.blur();
        const blob = new Blob([editor.value], { type: "text/plain;charset=utf-8" });
        const url = URL.createObjectURL(blob);
        const link = document.createElement("a");
        link.href = url;
        link.download = "program.asm";
        document.body.appendChild(link);
        link.click();
        link.remove();
        window.setTimeout(function () { URL.revokeObjectURL(url); }, 1000);
        setAsmStatus("Program saved as program.asm in your Downloads folder.", "ok");
      });
    }

    const assembleBtn = $("btn-assemble");
    if (assembleBtn) {
      assembleBtn.addEventListener("click", function () {
        assembleBtn.blur();
        if (window.App) window.App.loadAssembler();
      });
    }

    if (editor) {
      editor.addEventListener("input", updateLines);
      editor.addEventListener("scroll", function () { if (linesEl) linesEl.scrollTop = editor.scrollTop; });
      editor.addEventListener("keydown", function (event) {
        if (event.key === "Tab") {
          event.preventDefault();
          const start = editor.selectionStart;
          const end = editor.selectionEnd;
          editor.setRangeText("        ", start, end, "end");
          updateLines();
        }
      });
      updateLines();
    }
    setAsmStatus("Ready. Write 8085 assembly, then click Assemble & Load. Examples are in the System panel.", "info");
  }

  function applyState(state) {
    if (!state) return;
    if (state.registers) applyRegisters(state.registers);
    if (state.memory) applyMemory(state.memory, state.focus_address);
  }

  window.TrainerUI = {
    init: init,
    applyState: applyState,
    setExamples: setExamples,
    onAssembled: onAssembled,
    setEditorCode: setEditorCode,
    getAssemblySource: function () { return editor ? editor.value : ""; }
  };
})();
