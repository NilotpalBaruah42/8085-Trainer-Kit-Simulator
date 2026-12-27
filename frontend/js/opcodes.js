/* 8085 opcode reference panel: rendered only while Trainer Kit is active.
   The section is built by mount() and removed from the DOM by unmount(), so
   Exam Mode has no trace of it and no reserved space. */
(function (root) {
  "use strict";

  const COLUMNS = [
    { key: "hex", label: "HEX OPCODE" },
    { key: "mnemonic", label: "MNEMONIC" },
    { key: "operand", label: "OPERAND" },
    { key: "category", label: "CATEGORY" }
  ];

  let state = { query: "", sortKey: "hex", sortDir: "asc" };
  let panelEl = null;
  let tbodyEl = null;
  let inputEl = null;
  let countEl = null;
  let emptyEl = null;
  let headerButtons = {};
  let hostEl = null;

  function data() {
    return root.OpcodeData || null;
  }

  function el(tag, className, text) {
    const node = document.createElement(tag);
    if (className) node.className = className;
    if (text !== undefined) node.textContent = text;
    return node;
  }

  function currentResults() {
    const api = data();
    if (!api) return [];
    const filtered = api.filter(state.query);
    return api.sortEntries(filtered, state.sortKey, state.sortDir);
  }

  function renderRows() {
    if (!tbodyEl) return;
    const total = data() ? data().entries.length : 0;
    const rows = currentResults();
    const fragment = document.createDocumentFragment();

    rows.forEach(function (entry) {
      const tr = document.createElement("tr");
      const hexTd = el("td", "op-hex", entry.hex);
      const mnTd = el("td", "op-mnemonic", entry.mnemonic);
      const opTd = el("td", "op-operand", entry.operand || "—");
      const catTd = el("td", "op-category", entry.category);
      tr.appendChild(hexTd);
      tr.appendChild(mnTd);
      tr.appendChild(opTd);
      tr.appendChild(catTd);
      fragment.appendChild(tr);
    });

    tbodyEl.textContent = "";
    tbodyEl.appendChild(fragment);

    if (countEl) {
      if (state.query.trim()) countEl.textContent = rows.length + " of " + total + " entries match";
      else countEl.textContent = total + " entries";
    }

    let emptyRow = tbodyEl.querySelector(".op-empty-row");
    if (rows.length === 0) {
      emptyRow = document.createElement("tr");
      emptyRow.className = "op-empty-row";
      const td = el("td", "op-empty", "");
      td.colSpan = COLUMNS.length;
      const q = state.query.trim();
      td.textContent = q
        ? "No opcodes match \"" + q + "\". Check the hex code, mnemonic or operand."
        : "No opcode entries are loaded.";
      emptyRow.appendChild(td);
      tbodyEl.appendChild(emptyRow);
    }
  }

  function updateSortIndicators() {
    COLUMNS.forEach(function (col) {
      const btn = headerButtons[col.key];
      if (!btn) return;
      const th = btn.closest("th");
      const active = state.sortKey === col.key;
      const arrow = active ? (state.sortDir === "asc" ? " \u2191" : " \u2193") : "";
      btn.textContent = col.label + arrow;
      if (th) th.setAttribute("aria-sort", active ? (state.sortDir === "asc" ? "ascending" : "descending") : "none");
    });
  }

  function clearSearch() {
    state.query = "";
    if (inputEl) {
      inputEl.value = "";
      inputEl.focus();
    }
    renderRows();
  }

  function buildPanel() {
    const section = el("section", "opcode-panel");
    section.id = "opcode-reference";
    section.setAttribute("aria-labelledby", "opcode-ref-title");

    const head = el("div", "opcode-head");
    head.appendChild(el("h2", "opcode-title", "8085 OPCODE REFERENCE"));
    head.appendChild(el("span", "opcode-note", "Transcribed from the supplied VMC-850X manual table (246 printed entries)."));
    section.appendChild(head);

    const tools = el("div", "opcode-tools");
    const label = el("label", "opcode-search-label", "Search");
    label.setAttribute("for", "opcode-search");
    inputEl = document.createElement("input");
    inputEl.type = "search";
    inputEl.id = "opcode-search";
    inputEl.className = "opcode-search";
    inputEl.placeholder = "Opcode, mnemonic or operand (e.g. 3E, MOV, PSW)";
    inputEl.autocomplete = "off";
    inputEl.spellcheck = false;
    inputEl.setAttribute("aria-controls", "opcode-table");
    inputEl.addEventListener("input", function () {
      state.query = inputEl.value;
      renderRows();
    });

    const clearBtn = el("button", "opcode-clear", "Clear");
    clearBtn.type = "button";
    clearBtn.addEventListener("click", clearSearch);

    countEl = el("span", "opcode-count");
    countEl.id = "opcode-count";
    countEl.setAttribute("role", "status");
    countEl.setAttribute("aria-live", "polite");

    tools.appendChild(label);
    tools.appendChild(inputEl);
    tools.appendChild(clearBtn);
    tools.appendChild(countEl);
    section.appendChild(tools);

    const wrap = el("div", "opcode-table-wrap");
    const table = document.createElement("table");
    table.className = "opcode-table";
    table.id = "opcode-table";

    const thead = document.createElement("thead");
    const headRow = document.createElement("tr");
    COLUMNS.forEach(function (col) {
      const th = document.createElement("th");
      th.scope = "col";
      th.className = "op-col-" + col.key;
      const btn = el("button", "opcode-sort", col.label);
      btn.type = "button";
      btn.addEventListener("click", function () {
        if (state.sortKey === col.key) {
          state.sortDir = state.sortDir === "asc" ? "desc" : "asc";
        } else {
          state.sortKey = col.key;
          state.sortDir = "asc";
        }
        updateSortIndicators();
        renderRows();
      });
      headerButtons[col.key] = btn;
      th.appendChild(btn);
      headRow.appendChild(th);
    });
    thead.appendChild(headRow);
    table.appendChild(thead);

    tbodyEl = document.createElement("tbody");
    table.appendChild(tbodyEl);
    wrap.appendChild(table);
    section.appendChild(wrap);

    return section;
  }

  function mount(host) {
    if (panelEl) return panelEl;
    if (!host || !root.OpcodeData) return null;
    hostEl = host;
    panelEl = buildPanel();
    host.appendChild(panelEl);
    updateSortIndicators();
    renderRows();
    return panelEl;
  }

  function unmount() {
    if (panelEl && panelEl.parentNode) panelEl.parentNode.removeChild(panelEl);
    panelEl = null;
    tbodyEl = null;
    inputEl = null;
    countEl = null;
    emptyEl = null;
    headerButtons = {};
    hostEl = null;
  }

  function isMounted() {
    return !!(panelEl && panelEl.parentNode);
  }

  root.OpcodeReference = {
    mount: mount,
    unmount: unmount,
    isMounted: isMounted
  };
})(typeof window !== "undefined" ? window : globalThis);
