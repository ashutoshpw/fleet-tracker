import { BodyException } from '../errors';

function parserError(line: number, problem: string): BodyException {
  return new BodyException(`net.fortuna.ical4j.data.ParserException: Error at line ${line}:${problem}`);
}

/** Checks the outline of an iCalendar file: known start, name and value on every line, closed components. */
export function checkCalendar(data: Uint8Array): void {
  const lines = new TextDecoder().decode(data).split(/\r?\n/);
  const open: string[] = [];
  let finished = false;
  for (const [index, line] of lines.entries()) {
    if (line.trim() === '' || (index > 0 && /^[ \t]/.test(line))) continue;
    const name = /^[^;:]*/.exec(line)![0];
    if (index === 0 && name.toUpperCase() !== 'BEGIN') {
      throw parserError(1, `Expected [BEGIN], read [${name}]`);
    }
    if (index === 0 && !/^BEGIN:VCALENDAR\s*$/i.test(line)) {
      throw parserError(1, `Expected [VCALENDAR], read [${line.slice(name.length + 1).trim()}]`);
    }
    if (finished) {
      throw parserError(index + 1, `Unexpected content [${name}]`);
    }
    if (!line.includes(':')) {
      throw parserError(index + 1, `Expected [58], read [10]`);
    }
    const value = line.slice(line.indexOf(':') + 1).trim().toUpperCase();
    if (name.toUpperCase() === 'BEGIN') {
      open.push(value);
    } else if (name.toUpperCase() === 'END') {
      const expected = open.pop();
      if (value !== expected) {
        throw parserError(index + 1, `Expected [${expected}], read [${value}]`);
      }
      finished = open.length === 0;
    }
  }
  if (!finished) {
    throw parserError(lines.length, 'Unexpected end of file');
  }
}
