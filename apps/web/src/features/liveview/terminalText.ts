/**
 * What a shell writes is meant for a terminal screen: colour codes, requests for the cursor
 * position, carriage returns that redraw a line. Shown as plain text those come out as boxes
 * and doubled prompts, so this keeps the words and the 8 standard colours (what `ls` and most
 * prompts use), applying `\r` and backspace the way a terminal would. Anything fancier is dropped.
 */
export interface TerminalSpan {
  readonly text: string;
  /** Index into the 8 standard colours, 0 to 7, or `null` for the default. */
  readonly color: number | null;
  readonly bold: boolean;
}

interface Cell {
  readonly ch: string;
  readonly color: number | null;
  readonly bold: boolean;
}

/* eslint-disable no-control-regex */
const ESCAPE =
  /\u001b(?:\][^\u0007\u001b]*(?:\u0007|\u001b\\)|\[([0-?]*)[ -/]*([@-~])|[@-Z\\-_]|[()][0-9A-B])/y;
/* eslint-enable no-control-regex */

export function terminalSpans(raw: string): TerminalSpan[] {
  const rows: Cell[][] = [[]];
  let col = 0;
  let color: number | null = null;
  let bold = false;

  const applyColours = (params: string): void => {
    for (const code of (params === "" ? "0" : params).split(";").map(Number)) {
      if (code === 0) {
        color = null;
        bold = false;
      } else if (code === 1) {
        bold = true;
      } else if (code === 22) {
        bold = false;
      } else if (code >= 30 && code <= 37) {
        color = code - 30;
      } else if (code >= 90 && code <= 97) {
        color = code - 90;
      } else if (code === 39) {
        color = null;
      }
    }
  };

  let i = 0;
  while (i < raw.length) {
    const ch = raw.charAt(i);
    if (ch === "\u001b") {
      ESCAPE.lastIndex = i;
      const found = ESCAPE.exec(raw);
      if (found === null) {
        i += 1;
        continue;
      }
      if (found[2] === "m") {
        applyColours(found[1] ?? "");
      }
      i = ESCAPE.lastIndex;
      continue;
    }
    const point = String.fromCodePoint(raw.codePointAt(i) ?? 0);
    i += point.length;
    if (point === "\n") {
      rows.push([]);
      col = 0;
    } else if (point === "\r") {
      col = 0;
    } else if (point === "\b" || point === "\u007f") {
      col = Math.max(0, col - 1);
    } else if (point < " " && point !== "\t") {
      continue;
    } else {
      const row = rows[rows.length - 1];
      if (row !== undefined) {
        row[col] = { ch: point, color, bold };
      }
      col += 1;
    }
  }

  const spans: TerminalSpan[] = [];
  const add = (text: string, c: number | null, b: boolean): void => {
    const last = spans[spans.length - 1];
    if (last !== undefined && last.color === c && last.bold === b) {
      spans[spans.length - 1] = { text: last.text + text, color: c, bold: b };
    } else {
      spans.push({ text, color: c, bold: b });
    }
  };
  rows.forEach((row, index) => {
    let end = row.length;
    while (end > 0 && (row[end - 1]?.ch ?? " ") === " ") {
      end -= 1;
    }
    for (let c = 0; c < end; c += 1) {
      const cell = row[c];
      add(cell?.ch ?? " ", cell?.color ?? null, cell?.bold ?? false);
    }
    if (index < rows.length - 1) {
      add("\n", null, false);
    }
  });
  return spans;
}

/** The same output as plain text. */
export function terminalText(raw: string): string {
  return terminalSpans(raw)
    .map((span) => span.text)
    .join("");
}
