/**
 * Takes the look of Traccar's report templates (styles, column widths, row heights, titles) into layouts.json.
 * Run it again after an update of Traccar: bun build-layouts.ts <folder with the xlsx templates>
 */
import { strFromU8, unzipSync } from 'fflate';
import type { Layout, LayoutRow } from './workbook';

const REPORTS = ['devices', 'events', 'route', 'stops', 'summary', 'trips'];

/** Of rows without a height, in points. */
const DEFAULT_HEIGHT = 15;

const attribute = (tag: string, name: string) => new RegExp(` ${name}="([^"]*)"`).exec(tag)?.[1];
const unescape = (text: string) => text.replace(/&lt;/g, '<').replace(/&gt;/g, '>').replace(/&quot;/g, '"').replace(/&amp;/g, '&');

function readLayout(file: Uint8Array): Layout {
  const parts = unzipSync(file);
  const text = (name: string) => strFromU8(parts[name]!);
  const sheet = text('xl/worksheets/sheet1.xml');
  const strings = [...text('xl/sharedStrings.xml').matchAll(/<si>(.*?)<\/si>/gs)]
    .map(([, item]) => unescape([...item!.matchAll(/<t[^>]*>(.*?)<\/t>/gs)].map((part) => part[1]).join('')));

  const rows: LayoutRow[] = [];
  for (const [row, content] of sheet.matchAll(/<row [^>]*?(?:\/>|>(.*?)<\/row>)/gs)) {
    const cells = [...(content ?? '').matchAll(/<c ([^>]*?)(?:\/>|>(.*?)<\/c>)/gs)].map(([, tag, value]) => {
      const index = /<v>(\d+)<\/v>/.exec(value ?? '')?.[1];
      const label = index === undefined ? undefined : strings[Number(index)];
      return {
        column: attribute(` ${tag}`, 'r')!.replace(/\d+$/, ''),
        style: Number(attribute(` ${tag}`, 's') ?? 0),
        ...(label !== undefined && !label.includes('${') ? { text: label } : {}),
      };
    });
    if (cells.length === 0 && rows.length > 6) break;
    rows.push({ height: Number(attribute(row, 'ht') ?? DEFAULT_HEIGHT), cells });
  }
  // The last row holds the expressions of the list. Empty styled cells to its right belong to no column.
  const item = rows.pop()!;
  const lastColumn = /lastCell="([A-Z]+)\d+"/.exec(unescape(text('xl/comments1.xml')))![1]!;
  const inside = ({ column }: { column: string }) =>
    column.length < lastColumn.length || (column.length === lastColumn.length && column <= lastColumn);
  for (const row of [...rows, item]) row.cells = row.cells.filter(inside);

  const widths: number[] = [];
  for (const [tag] of sheet.matchAll(/<col [^>]*>/g)) {
    for (let column = Number(attribute(tag, 'min')); column <= Number(attribute(tag, 'max')); column += 1) {
      if (column <= item.cells.length) widths[column - 1] = Number(attribute(tag, 'width'));
    }
  }
  const itemRow = rows.length + 1;
  const merges = [...sheet.matchAll(/<mergeCell ref="([^"]*)"/g)].map((match) => match[1]!);
  return {
    styles: text('xl/styles.xml'),
    theme: text('xl/theme/theme1.xml'),
    widths,
    rows,
    item,
    merges: merges.filter((range) => !range.includes(`${itemRow}:`)),
    itemMerges: merges.filter((range) => range.includes(`${itemRow}:`)).map((range) => range.replace(/\d+/g, '')),
  };
}

const folder = process.argv[2];
if (!folder) throw new Error('Name the folder with the templates');
const layouts: Record<string, Layout> = {};
for (const report of REPORTS) {
  layouts[report] = readLayout(await Bun.file(`${folder}/${report}.xlsx`).bytes());
}
await Bun.write(new URL('layouts.json', import.meta.url), `${JSON.stringify(layouts, null, 1)}\n`);
