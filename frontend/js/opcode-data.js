/* 8085 opcode reference data.

   Extracted from the scanned "INSTRUCTION SET FOR 8085 MICROPROCESSOR"
   table (VMC-850X User's Manual, pages 1-4 of hex code.pdf). The table has
   246 printed entries. No opcodes were added or corrected here. Values,
   mnemonics and operand notation follow the printed source ("8-Bit",
   "16-Bit", "A,A", "B, 16-Bit", "RST 0", ...). Category is the standard
   8085 instruction group. */
(function (root) {
  "use strict";

  // [hex, mnemonic, operand, category] in the order printed in the PDF.
  const RAW = [
    // Page 1, left column
    ["CE", "ACI", "8-Bit", "Arithmetic"],
    ["8F", "ADC", "A", "Arithmetic"],
    ["88", "ADC", "B", "Arithmetic"],
    ["89", "ADC", "C", "Arithmetic"],
    ["8A", "ADC", "D", "Arithmetic"],
    ["8B", "ADC", "E", "Arithmetic"],
    ["8C", "ADC", "H", "Arithmetic"],
    ["8D", "ADC", "L", "Arithmetic"],
    ["8E", "ADC", "M", "Arithmetic"],
    ["87", "ADD", "A", "Arithmetic"],
    ["80", "ADD", "B", "Arithmetic"],
    ["81", "ADD", "C", "Arithmetic"],
    ["82", "ADD", "D", "Arithmetic"],
    ["83", "ADD", "E", "Arithmetic"],
    ["84", "ADD", "H", "Arithmetic"],
    ["85", "ADD", "L", "Arithmetic"],
    ["86", "ADD", "M", "Arithmetic"],
    ["C6", "ADI", "8-Bit", "Arithmetic"],
    ["A7", "ANA", "A", "Logical"],
    ["A0", "ANA", "B", "Logical"],
    ["A1", "ANA", "C", "Logical"],
    ["A2", "ANA", "D", "Logical"],
    ["A3", "ANA", "E", "Logical"],
    ["A4", "ANA", "H", "Logical"],
    ["A5", "ANA", "L", "Logical"],
    ["A6", "ANA", "M", "Logical"],
    ["E6", "ANI", "8-Bit", "Logical"],
    ["CD", "CALL", "16-Bit", "Branching"],
    ["DC", "CC", "16-Bit", "Branching"],
    ["FC", "CM", "16-Bit", "Branching"],
    ["2F", "CMA", "", "Logical"],
    // Page 1, right column
    ["3F", "CMC", "", "Logical"],
    ["BF", "CMP", "A", "Logical"],
    ["B8", "CMP", "B", "Logical"],
    ["B9", "CMP", "C", "Logical"],
    ["BA", "CMP", "D", "Logical"],
    ["BB", "CMP", "E", "Logical"],
    ["BC", "CMP", "H", "Logical"],
    ["BD", "CMP", "L", "Logical"],
    ["BE", "CMP", "M", "Logical"],
    ["D4", "CNC", "16-Bit", "Branching"],
    ["C4", "CNZ", "16-Bit", "Branching"],
    ["F4", "CP", "16-Bit", "Branching"],
    ["EC", "CPE", "16-Bit", "Branching"],
    ["FE", "CPI", "8-Bit", "Logical"],
    ["E4", "CPO", "16-Bit", "Branching"],
    ["CC", "CZ", "16-Bit", "Branching"],
    ["27", "DAA", "", "Arithmetic"],
    ["09", "DAD", "B", "Arithmetic"],
    ["19", "DAD", "D", "Arithmetic"],
    ["29", "DAD", "H", "Arithmetic"],
    ["39", "DAD", "SP", "Arithmetic"],
    ["3D", "DCR", "A", "Arithmetic"],
    ["05", "DCR", "B", "Arithmetic"],
    ["0D", "DCR", "C", "Arithmetic"],
    ["15", "DCR", "D", "Arithmetic"],
    ["1D", "DCR", "E", "Arithmetic"],
    ["25", "DCR", "H", "Arithmetic"],
    ["2D", "DCR", "L", "Arithmetic"],
    ["35", "DCR", "M", "Arithmetic"],
    ["0B", "DCX", "B", "Arithmetic"],
    ["1B", "DCX", "D", "Arithmetic"],
    // Page 2, left column
    ["2B", "DCX", "H", "Arithmetic"],
    ["3B", "DCX", "SP", "Arithmetic"],
    ["F3", "DI", "", "Stack & Machine Control"],
    ["FB", "EI", "", "Stack & Machine Control"],
    ["76", "HLT", "", "Stack & Machine Control"],
    ["DB", "IN", "8-Bit", "Input/Output"],
    ["3C", "INR", "A", "Arithmetic"],
    ["04", "INR", "B", "Arithmetic"],
    ["0C", "INR", "C", "Arithmetic"],
    ["14", "INR", "D", "Arithmetic"],
    ["1C", "INR", "E", "Arithmetic"],
    ["24", "INR", "H", "Arithmetic"],
    ["2C", "INR", "L", "Arithmetic"],
    ["34", "INR", "M", "Arithmetic"],
    ["03", "INX", "B", "Arithmetic"],
    ["13", "INX", "D", "Arithmetic"],
    ["23", "INX", "H", "Arithmetic"],
    ["33", "INX", "SP", "Arithmetic"],
    ["DA", "JC", "16-Bit", "Branching"],
    ["FA", "JM", "16-Bit", "Branching"],
    ["C3", "JMP", "16-Bit", "Branching"],
    ["D2", "JNC", "16-Bit", "Branching"],
    ["C2", "JNZ", "16-Bit", "Branching"],
    ["F2", "JP", "16-Bit", "Branching"],
    ["EA", "JPE", "16-Bit", "Branching"],
    ["E2", "JPO", "16-Bit", "Branching"],
    ["CA", "JZ", "16-Bit", "Branching"],
    ["3A", "LDA", "16-Bit", "Data Transfer"],
    ["0A", "LDAX", "B", "Data Transfer"],
    ["1A", "LDAX", "D", "Data Transfer"],
    ["2A", "LHLD", "16-Bit", "Data Transfer"],
    // Page 2, right column
    ["01", "LXI", "B, 16-Bit", "Data Transfer"],
    ["11", "LXI", "D, 16-Bit", "Data Transfer"],
    ["21", "LXI", "H, 16-Bit", "Data Transfer"],
    ["31", "LXI", "SP, 16-Bit", "Data Transfer"],
    ["7F", "MOV", "A,A", "Data Transfer"],
    ["78", "MOV", "A,B", "Data Transfer"],
    ["79", "MOV", "A,C", "Data Transfer"],
    ["7A", "MOV", "A,D", "Data Transfer"],
    ["7B", "MOV", "A,E", "Data Transfer"],
    ["7C", "MOV", "A,H", "Data Transfer"],
    ["7D", "MOV", "A,L", "Data Transfer"],
    ["7E", "MOV", "A,M", "Data Transfer"],
    ["47", "MOV", "B,A", "Data Transfer"],
    ["40", "MOV", "B,B", "Data Transfer"],
    ["41", "MOV", "B,C", "Data Transfer"],
    ["42", "MOV", "B,D", "Data Transfer"],
    ["43", "MOV", "B,E", "Data Transfer"],
    ["44", "MOV", "B,H", "Data Transfer"],
    ["45", "MOV", "B,L", "Data Transfer"],
    ["46", "MOV", "B,M", "Data Transfer"],
    ["4F", "MOV", "C,A", "Data Transfer"],
    ["48", "MOV", "C,B", "Data Transfer"],
    ["49", "MOV", "C,C", "Data Transfer"],
    ["4A", "MOV", "C,D", "Data Transfer"],
    ["4B", "MOV", "C,E", "Data Transfer"],
    ["4C", "MOV", "C,H", "Data Transfer"],
    ["4D", "MOV", "C,L", "Data Transfer"],
    ["4E", "MOV", "C,M", "Data Transfer"],
    ["57", "MOV", "D,A", "Data Transfer"],
    ["50", "MOV", "D,B", "Data Transfer"],
    ["51", "MOV", "D,C", "Data Transfer"],
    // Page 3, left column
    ["52", "MOV", "D,D", "Data Transfer"],
    ["53", "MOV", "D,E", "Data Transfer"],
    ["54", "MOV", "D,H", "Data Transfer"],
    ["55", "MOV", "D,L", "Data Transfer"],
    ["56", "MOV", "D,M", "Data Transfer"],
    ["5F", "MOV", "E,A", "Data Transfer"],
    ["58", "MOV", "E,B", "Data Transfer"],
    ["59", "MOV", "E,C", "Data Transfer"],
    ["5A", "MOV", "E,D", "Data Transfer"],
    ["5B", "MOV", "E,E", "Data Transfer"],
    ["5C", "MOV", "E,H", "Data Transfer"],
    ["5D", "MOV", "E,L", "Data Transfer"],
    ["5E", "MOV", "E,M", "Data Transfer"],
    ["67", "MOV", "H,A", "Data Transfer"],
    ["60", "MOV", "H,B", "Data Transfer"],
    ["61", "MOV", "H,C", "Data Transfer"],
    ["62", "MOV", "H,D", "Data Transfer"],
    ["63", "MOV", "H,E", "Data Transfer"],
    ["64", "MOV", "H,H", "Data Transfer"],
    ["65", "MOV", "H,L", "Data Transfer"],
    ["66", "MOV", "H,M", "Data Transfer"],
    ["6F", "MOV", "L,A", "Data Transfer"],
    ["68", "MOV", "L,B", "Data Transfer"],
    ["69", "MOV", "L,C", "Data Transfer"],
    ["6A", "MOV", "L,D", "Data Transfer"],
    ["6B", "MOV", "L,E", "Data Transfer"],
    ["6C", "MOV", "L,H", "Data Transfer"],
    ["6D", "MOV", "L,L", "Data Transfer"],
    ["6E", "MOV", "L,M", "Data Transfer"],
    ["77", "MOV", "M,A", "Data Transfer"],
    ["70", "MOV", "M,B", "Data Transfer"],
    // Page 3, right column
    ["71", "MOV", "M,C", "Data Transfer"],
    ["72", "MOV", "M,D", "Data Transfer"],
    ["73", "MOV", "M,E", "Data Transfer"],
    ["74", "MOV", "M,H", "Data Transfer"],
    ["75", "MOV", "M,L", "Data Transfer"],
    ["3E", "MVI", "A, 8-Bit", "Data Transfer"],
    ["06", "MVI", "B, 8-Bit", "Data Transfer"],
    ["0E", "MVI", "C, 8-Bit", "Data Transfer"],
    ["16", "MVI", "D, 8-Bit", "Data Transfer"],
    ["1E", "MVI", "E, 8-Bit", "Data Transfer"],
    ["26", "MVI", "H, 8-Bit", "Data Transfer"],
    ["2E", "MVI", "L, 8-Bit", "Data Transfer"],
    ["36", "MVI", "M, 8-Bit", "Data Transfer"],
    ["00", "NOP", "", "Stack & Machine Control"],
    ["B7", "ORA", "A", "Logical"],
    ["B0", "ORA", "B", "Logical"],
    ["B1", "ORA", "C", "Logical"],
    ["B2", "ORA", "D", "Logical"],
    ["B3", "ORA", "E", "Logical"],
    ["B4", "ORA", "H", "Logical"],
    ["B5", "ORA", "L", "Logical"],
    ["B6", "ORA", "M", "Logical"],
    ["F6", "ORI", "8-Bit", "Logical"],
    ["D3", "OUT", "8-Bit", "Input/Output"],
    ["E9", "PCHL", "", "Stack & Machine Control"],
    ["C1", "POP", "B", "Stack & Machine Control"],
    ["D1", "POP", "D", "Stack & Machine Control"],
    ["E1", "POP", "H", "Stack & Machine Control"],
    ["F1", "POP", "PSW", "Stack & Machine Control"],
    ["C5", "PUSH", "B", "Stack & Machine Control"],
    ["D5", "PUSH", "D", "Stack & Machine Control"],
    // Page 4, left column
    ["E5", "PUSH", "H", "Stack & Machine Control"],
    ["F5", "PUSH", "PSW", "Stack & Machine Control"],
    ["17", "RAL", "", "Logical"],
    ["1F", "RAR", "", "Logical"],
    ["D8", "RC", "", "Branching"],
    ["C9", "RET", "", "Branching"],
    ["20", "RIM", "", "Stack & Machine Control"],
    ["07", "RLC", "", "Logical"],
    ["F8", "RM", "", "Branching"],
    ["D0", "RNC", "", "Branching"],
    ["C0", "RNZ", "", "Branching"],
    ["F0", "RP", "", "Branching"],
    ["E8", "RPE", "", "Branching"],
    ["E0", "RPO", "", "Branching"],
    ["0F", "RRC", "", "Logical"],
    ["C7", "RST", "0", "Branching"],
    ["CF", "RST", "1", "Branching"],
    ["D7", "RST", "2", "Branching"],
    ["DF", "RST", "3", "Branching"],
    ["E7", "RST", "4", "Branching"],
    ["EF", "RST", "5", "Branching"],
    ["F7", "RST", "6", "Branching"],
    ["FF", "RST", "7", "Branching"],
    ["C8", "RZ", "", "Branching"],
    ["9F", "SBB", "A", "Arithmetic"],
    ["98", "SBB", "B", "Arithmetic"],
    ["99", "SBB", "C", "Arithmetic"],
    ["9A", "SBB", "D", "Arithmetic"],
    ["9B", "SBB", "E", "Arithmetic"],
    ["9C", "SBB", "H", "Arithmetic"],
    // Page 4, right column
    ["9D", "SBB", "L", "Arithmetic"],
    ["9E", "SBB", "M", "Arithmetic"],
    ["DE", "SBI", "8-Bit", "Arithmetic"],
    ["22", "SHLD", "16-Bit", "Data Transfer"],
    ["30", "SIM", "", "Stack & Machine Control"],
    ["F9", "SPHL", "", "Stack & Machine Control"],
    ["32", "STA", "16-Bit", "Data Transfer"],
    ["02", "STAX", "B", "Data Transfer"],
    ["12", "STAX", "D", "Data Transfer"],
    ["37", "STC", "", "Logical"],
    ["97", "SUB", "A", "Arithmetic"],
    ["90", "SUB", "B", "Arithmetic"],
    ["91", "SUB", "C", "Arithmetic"],
    ["92", "SUB", "D", "Arithmetic"],
    ["93", "SUB", "E", "Arithmetic"],
    ["94", "SUB", "H", "Arithmetic"],
    ["95", "SUB", "L", "Arithmetic"],
    ["96", "SUB", "M", "Arithmetic"],
    ["D6", "SUI", "8-Bit", "Arithmetic"],
    ["EB", "XCHG", "", "Data Transfer"],
    ["AF", "XRA", "A", "Logical"],
    ["A8", "XRA", "B", "Logical"],
    ["A9", "XRA", "C", "Logical"],
    ["AA", "XRA", "D", "Logical"],
    ["AB", "XRA", "E", "Logical"],
    ["AC", "XRA", "H", "Logical"],
    ["AD", "XRA", "L", "Logical"],
    ["AE", "XRA", "M", "Logical"],
    ["EE", "XRI", "8-Bit", "Logical"],
    ["E3", "XTHL", "", "Stack & Machine Control"]
  ];

  const ENTRIES = RAW.map(function (row) {
    const entry = {
      hex: row[0],
      mnemonic: row[1],
      operand: row[2],
      category: row[3]
    };
    entry._haystack = (entry.hex + " " + entry.mnemonic + " " + entry.operand + " " + entry.category).toLowerCase();
    return entry;
  });

  // Case-insensitive instant filter. Every whitespace-separated word in the
  // query must occur in the opcode, mnemonic, operand or category.
  function filter(query, entries) {
    const list = entries || ENTRIES;
    const text = String(query || "").trim().toLowerCase();
    if (!text) return list.slice();
    const words = text.split(/\s+/);
    return list.filter(function (entry) {
      return words.every(function (word) {
        return entry._haystack.indexOf(word) !== -1;
      });
    });
  }

  // Column sorting with a stable tie-breaker on the printed order.
  function sortEntries(list, key, direction) {
    const dir = direction === "desc" ? -1 : 1;
    const indexed = list.map(function (entry, index) { return { entry: entry, index: index }; });
    indexed.sort(function (a, b) {
      const av = String(a.entry[key] || "");
      const bv = String(b.entry[key] || "");
      let cmp;
      if (key === "hex") cmp = av.localeCompare(bv);
      else cmp = av.localeCompare(bv, undefined, { sensitivity: "base" }) || av.localeCompare(bv);
      if (cmp === 0) return a.index - b.index;
      return cmp * dir;
    });
    return indexed.map(function (item) { return item.entry; });
  }

  const api = {
    source: "INSTRUCTION SET FOR 8085 MICROPROCESSOR (VMC-850X User's Manual), pages 1-4 of hex code.pdf",
    entries: ENTRIES,
    filter: filter,
    sortEntries: sortEntries
  };

  if (root) root.OpcodeData = api;
  if (typeof module !== "undefined" && module.exports) module.exports = api;
})(typeof window !== "undefined" ? window : (typeof globalThis !== "undefined" ? globalThis : this));
