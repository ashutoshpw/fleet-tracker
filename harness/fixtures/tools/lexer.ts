// Java tokenizer, enough of JLS chapter 3 for Traccar's test sources:
// comments, string and char literals (all escapes, \uXXXX, text blocks),
// numeric literals with suffixes and underscores, identifiers, operators.

export type TokenKind = "ident" | "keyword" | "string" | "char" | "number" | "op" | "eof";

export interface Token {
  kind: TokenKind;
  /** Raw source text of the token. */
  text: string;
  /** Decoded value for string/char literals. */
  value?: string;
  /** True when a string literal was a text block ("""..."""). */
  textBlock?: boolean;
  /** Offset into the source. */
  start: number;
  end: number;
  /** 1-based line of the token start. */
  line: number;
}

const KEYWORDS = new Set([
  "abstract", "assert", "boolean", "break", "byte", "case", "catch", "char", "class", "const",
  "continue", "default", "do", "double", "else", "enum", "extends", "final", "finally", "float",
  "for", "goto", "if", "implements", "import", "instanceof", "int", "interface", "long", "native",
  "new", "package", "private", "protected", "public", "return", "short", "static", "strictfp",
  "super", "switch", "synchronized", "this", "throw", "throws", "transient", "try", "void",
  "volatile", "while", "true", "false", "null",
]);

// Longest first.
const OPERATORS = [
  ">>>=", "<<=", ">>=", ">>>", "...", "->", "::", "++", "--", "&&", "||", "==", "!=", "<=", ">=",
  "+=", "-=", "*=", "/=", "&=", "|=", "^=", "%=", "<<", ">>",
  "(", ")", "{", "}", "[", "]", ";", ",", ".", "@", "=", ">", "<", "!", "~", "?", ":",
  "+", "-", "*", "/", "&", "|", "^", "%",
];

export class LexError extends Error {
  constructor(message: string, public line: number) {
    super(`line ${line}: ${message}`);
  }
}

function isIdentStart(c: string): boolean {
  return /[A-Za-z_$]/.test(c) || c.charCodeAt(0) > 0x7f;
}

function isIdentPart(c: string): boolean {
  return /[A-Za-z0-9_$]/.test(c) || c.charCodeAt(0) > 0x7f;
}

/**
 * Read one escape sequence starting at src[i] === '\\'. Returns the decoded
 * text and the index after the escape. Handles \uXXXX (with any number of
 * 'u'), octal escapes, \s and the standard escapes.
 */
function readEscape(src: string, i: number, line: number): { text: string; next: number } {
  const c = src[i + 1];
  switch (c) {
    case "b": return { text: "\b", next: i + 2 };
    case "t": return { text: "\t", next: i + 2 };
    case "n": return { text: "\n", next: i + 2 };
    case "f": return { text: "\f", next: i + 2 };
    case "r": return { text: "\r", next: i + 2 };
    case "s": return { text: " ", next: i + 2 };
    case "\"": return { text: "\"", next: i + 2 };
    case "'": return { text: "'", next: i + 2 };
    case "\\": return { text: "\\", next: i + 2 };
    case "u": {
      let j = i + 1;
      while (src[j] === "u") j++;
      const hex = src.slice(j, j + 4);
      if (!/^[0-9A-Fa-f]{4}$/.test(hex)) throw new LexError(`bad unicode escape \\u${hex}`, line);
      // Unicode escapes are translated before lexing in Java; inside a
      // literal the result is simply that character. (\u005c, \u0022 and
      // \u000a would change the literal's structure; Traccar's tests don't
      // use them and we reject them rather than guess.)
      const code = parseInt(hex, 16);
      if (code === 0x5c || code === 0x22 || code === 0x0a || code === 0x0d) {
        throw new LexError(`unsupported structural unicode escape \\u${hex}`, line);
      }
      return { text: String.fromCharCode(code), next: j + 4 };
    }
    default: {
      if (c !== undefined && /[0-7]/.test(c)) {
        // OctalEscape: \[0-3][0-7][0-7] | \[0-7][0-7] | \[0-7]
        let j = i + 1;
        let digits = "";
        const max = /[0-3]/.test(c) ? 3 : 2;
        while (digits.length < max && src[j] !== undefined && /[0-7]/.test(src[j])) {
          digits += src[j];
          j++;
        }
        return { text: String.fromCharCode(parseInt(digits, 8)), next: j };
      }
      throw new LexError(`bad escape \\${c}`, line);
    }
  }
}

/** Java text block content processing (JLS 3.10.6). */
export function processTextBlock(raw: string, line: number): string {
  // raw: everything between the opening """ (after its line terminator) and the closing """.
  const normalized = raw.replace(/\r\n?/g, "\n");
  const lines = normalized.split("\n");
  // The last line is the one holding the closing delimiter; if it's all
  // whitespace it counts for indentation and the content ends with "\n".
  const closingOnOwnLine = /^[ \t\f]*$/.test(lines[lines.length - 1]);
  let minIndent = Infinity;
  lines.forEach((l, idx) => {
    const isLast = idx === lines.length - 1;
    if (!isLast && /^[ \t\f]*$/.test(l)) return; // blank lines don't count
    const indent = l.match(/^[ \t\f]*/)![0].length;
    if (isLast && !closingOnOwnLine) {
      minIndent = Math.min(minIndent, indent);
    } else {
      minIndent = Math.min(minIndent, indent);
    }
  });
  if (minIndent === Infinity) minIndent = 0;
  const stripped = lines.map((l, idx) => {
    const isLast = idx === lines.length - 1;
    let s = /^[ \t\f]*$/.test(l) ? "" : l.slice(minIndent);
    if (!(isLast && !closingOnOwnLine)) s = s.replace(/[ \t\f]+$/, "");
    return s;
  });
  let content = stripped.join("\n");
  // Interpret escapes, including \<line-terminator> continuation.
  let out = "";
  for (let i = 0; i < content.length; i++) {
    const c = content[i];
    if (c === "\\") {
      if (content[i + 1] === "\n") {
        i += 1;
        continue;
      }
      const e = readEscape(content, i, line);
      out += e.text;
      i = e.next - 1;
    } else {
      out += c;
    }
  }
  return out;
}

export function tokenize(src: string): Token[] {
  const tokens: Token[] = [];
  let i = 0;
  let line = 1;
  const n = src.length;

  const countLines = (from: number, to: number) => {
    for (let k = from; k < to; k++) if (src[k] === "\n") line++;
  };

  while (i < n) {
    const c = src[i];
    // whitespace
    if (c === " " || c === "\t" || c === "\f" || c === "\r" || c === "\n") {
      if (c === "\n") line++;
      i++;
      continue;
    }
    // comments
    if (c === "/" && src[i + 1] === "/") {
      while (i < n && src[i] !== "\n") i++;
      continue;
    }
    if (c === "/" && src[i + 1] === "*") {
      const endIdx = src.indexOf("*/", i + 2);
      if (endIdx < 0) throw new LexError("unterminated comment", line);
      countLines(i, endIdx + 2);
      i = endIdx + 2;
      continue;
    }
    const start = i;
    const startLine = line;
    // text block
    if (src.startsWith("\"\"\"", i)) {
      let j = i + 3;
      while (j < n && (src[j] === " " || src[j] === "\t" || src[j] === "\f")) j++;
      if (src[j] === "\r") j++;
      if (src[j] !== "\n") throw new LexError("text block must start with a line terminator", line);
      j++;
      const contentStart = j;
      while (j < n) {
        if (src[j] === "\\") { j += 2; continue; }
        if (src.startsWith("\"\"\"", j)) break;
        j++;
      }
      if (j >= n) throw new LexError("unterminated text block", line);
      const raw = src.slice(contentStart, j);
      const end = j + 3;
      countLines(i, end);
      tokens.push({
        kind: "string", text: src.slice(start, end), value: processTextBlock(raw, startLine),
        textBlock: true, start, end, line: startLine,
      });
      i = end;
      continue;
    }
    // string / char literal
    if (c === "\"" || c === "'") {
      const quote = c;
      let j = i + 1;
      let value = "";
      while (true) {
        if (j >= n || src[j] === "\n") throw new LexError("unterminated literal", line);
        const d = src[j];
        if (d === quote) { j++; break; }
        if (d === "\\") {
          const e = readEscape(src, j, line);
          value += e.text;
          j = e.next;
        } else {
          value += d;
          j++;
        }
      }
      tokens.push({ kind: quote === "\"" ? "string" : "char", text: src.slice(start, j), value, start, end: j, line: startLine });
      i = j;
      continue;
    }
    // number
    if (/[0-9]/.test(c) || (c === "." && /[0-9]/.test(src[i + 1] ?? ""))) {
      let j = i;
      if (c === "0" && /[xX]/.test(src[i + 1] ?? "")) {
        j += 2;
        while (j < n && /[0-9A-Fa-f_]/.test(src[j])) j++;
        // hex floating point (rare): 0x1.8p1
        if (src[j] === "." || /[pP]/.test(src[j] ?? "")) {
          if (src[j] === ".") { j++; while (j < n && /[0-9A-Fa-f_]/.test(src[j])) j++; }
          if (/[pP]/.test(src[j] ?? "")) { j++; if (/[+-]/.test(src[j])) j++; while (/[0-9_]/.test(src[j] ?? "")) j++; }
          if (/[fFdD]/.test(src[j] ?? "")) j++;
        } else if (/[lL]/.test(src[j] ?? "")) j++;
      } else if (c === "0" && /[bB]/.test(src[i + 1] ?? "")) {
        j += 2;
        while (j < n && /[01_]/.test(src[j])) j++;
        if (/[lL]/.test(src[j] ?? "")) j++;
      } else {
        while (j < n && /[0-9_]/.test(src[j])) j++;
        if (src[j] === "." && /[0-9]/.test(src[j + 1] ?? "")) {
          j++;
          while (j < n && /[0-9_]/.test(src[j])) j++;
        } else if (src[j] === "." && !/[A-Za-z_.]/.test(src[j + 1] ?? "")) {
          j++; // "1." is a valid double literal
        }
        if (/[eE]/.test(src[j] ?? "")) {
          j++;
          if (/[+-]/.test(src[j])) j++;
          while (j < n && /[0-9_]/.test(src[j])) j++;
        }
        if (/[lLfFdD]/.test(src[j] ?? "")) j++;
      }
      tokens.push({ kind: "number", text: src.slice(start, j), start, end: j, line: startLine });
      i = j;
      continue;
    }
    // identifier / keyword
    if (isIdentStart(c)) {
      let j = i + 1;
      while (j < n && isIdentPart(src[j])) j++;
      const text = src.slice(start, j);
      tokens.push({ kind: KEYWORDS.has(text) ? "keyword" : "ident", text, start, end: j, line: startLine });
      i = j;
      continue;
    }
    // operator
    const op = OPERATORS.find((o) => src.startsWith(o, i));
    if (!op) throw new LexError(`unexpected character ${JSON.stringify(c)}`, line);
    tokens.push({ kind: "op", text: op, start, end: i + op.length, line: startLine });
    i += op.length;
  }
  tokens.push({ kind: "eof", text: "", start: n, end: n, line });
  return tokens;
}
