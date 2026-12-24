import { strToU8, zipSync } from 'fflate';
import { escapeXml } from '../../export/xml';
import { formatDouble } from '../../json/writer';

export interface LayoutRow {
  height: number;
  cells: { column: string; style: number; text?: string }[];
}

/** The look of one report: everything of Traccar's template except the values. */
export interface Layout {
  styles: string;
  theme: string;
  widths: number[];
  /** Rows above the list, starting with row 1. */
  rows: LayoutRow[];
  /** Repeated for every item of the list. */
  item: LayoutRow;
  merges: string[];
  /** Merged columns of each item, like `A:B`. */
  itemMerges: string[];
}

export interface Link {
  url: string;
  text: string;
}

/** Null leaves a cell empty. */
export type CellValue = string | number | boolean | Link | null;

export interface Sheet {
  name: string;
  /** Values above the list by cell, like `B4`. */
  header: Record<string, CellValue>;
  /** Values of the list by column. */
  items: Iterable<Record<string, CellValue>>;
}

const HEADER = '<?xml version="1.0" encoding="UTF-8" standalone="yes"?>\n';
const MAIN = 'http://schemas.openxmlformats.org/spreadsheetml/2006/main';
const RELATIONS = 'http://schemas.openxmlformats.org/officeDocument/2006/relationships';
const PACKAGE = 'http://schemas.openxmlformats.org/package/2006';
/** Excel refuses longer texts. */
const MAX_TEXT = 32_767;

const attributeText = (text: string) => escapeXml(text).replaceAll('"', '&quot;');

class SharedStrings {
  private readonly indexes = new Map<string, number>();

  index(text: string): number {
    let index = this.indexes.get(text);
    if (index === undefined) {
      index = this.indexes.size;
      this.indexes.set(text, index);
    }
    return index;
  }

  xml(): string {
    const items = [...this.indexes.keys()].map((text) => `<si><t xml:space="preserve">${escapeXml(text)}</t></si>`);
    return `${HEADER}<sst xmlns="${MAIN}" uniqueCount="${items.length}">${items.join('')}</sst>`;
  }
}

function writeSheet(layout: Layout, sheet: Sheet, strings: SharedStrings, selected: boolean) {
  const links: { cell: string; url: string }[] = [];

  function cell(reference: string, style: number, value: CellValue): string {
    const open = `<c r="${reference}" s="${style}"`;
    if (value === null) return `${open}/>`;
    if (typeof value === 'boolean') return `${open} t="b"><v>${value ? 1 : 0}</v></c>`;
    if (typeof value === 'number') {
      return Number.isFinite(value) ? `${open}><v>${formatDouble(value)}</v></c>` : `${open} t="e"><v>#NUM!</v></c>`;
    }
    if (typeof value === 'object') links.push({ cell: reference, url: value.url });
    const text = typeof value === 'object' ? value.text : value;
    return `${open} t="s"><v>${strings.index(text.slice(0, MAX_TEXT))}</v></c>`;
  }

  const row = (number: number, { height, cells }: LayoutRow, value: (column: string, text?: string) => CellValue) =>
    `<row r="${number}" ht="${height}" customHeight="1">${
      cells.map(({ column, style, text }) => cell(`${column}${number}`, style, value(column, text))).join('')}</row>`;

  const rows = layout.rows.map((definition, index) => row(index + 1, definition,
    (column, text) => sheet.header[`${column}${index + 1}`] ?? text ?? null));
  const merges = [...layout.merges];
  for (const item of sheet.items) {
    const number = rows.length + 1;
    rows.push(row(number, layout.item, (column) => item[column] ?? null));
    merges.push(...layout.itemMerges.map((range) => range.replace(/[A-Z]+/g, `$&${number}`)));
  }

  const columns = layout.widths.map((width, index) =>
    `<col min="${index + 1}" max="${index + 1}" width="${width}" customWidth="1"/>`);
  const xml = `${HEADER}<worksheet xmlns="${MAIN}" xmlns:r="${RELATIONS}">`
    + `<sheetViews><sheetView${selected ? ' tabSelected="1"' : ''} workbookViewId="0"/></sheetViews>`
    + `<sheetFormatPr defaultRowHeight="15"/><cols>${columns.join('')}</cols><sheetData>${rows.join('')}</sheetData>`
    + (merges.length > 0
      ? `<mergeCells count="${merges.length}">${merges.map((range) => `<mergeCell ref="${range}"/>`).join('')}</mergeCells>` : '')
    + (links.length > 0
      ? `<hyperlinks>${links.map((link, index) => `<hyperlink ref="${link.cell}" r:id="rId${index + 1}"/>`).join('')}</hyperlinks>` : '')
    + '<pageMargins left="0.7" right="0.7" top="0.75" bottom="0.75" header="0.3" footer="0.3"/>'
    + '<pageSetup paperSize="9" orientation="portrait"/></worksheet>';
  const relations = links.map((link, index) =>
    `<Relationship Id="rId${index + 1}" Type="${RELATIONS}/hyperlink" Target="${attributeText(link.url)}" TargetMode="External"/>`);
  return { xml, relations };
}

const relationships = (items: readonly string[]) =>
  `${HEADER}<Relationships xmlns="${PACKAGE}/relationships">${items.join('')}</Relationships>`;

/** An xlsx file with one or more sheets of the same layout. */
export function writeWorkbook(layout: Layout, sheets: readonly Sheet[]): Uint8Array<ArrayBuffer> {
  const strings = new SharedStrings();
  const files: Record<string, Uint8Array> = {};
  const add = (name: string, text: string) => {
    files[name] = strToU8(text);
  };
  const type = (name: string) => `application/vnd.openxmlformats-officedocument.${name}+xml`;
  const override = (path: string, name: string) => `<Override PartName="/${path}" ContentType="${type(name)}"/>`;

  sheets.forEach((sheet, index) => {
    const { xml, relations } = writeSheet(layout, sheet, strings, index === 0);
    add(`xl/worksheets/sheet${index + 1}.xml`, xml);
    if (relations.length > 0) add(`xl/worksheets/_rels/sheet${index + 1}.xml.rels`, relationships(relations));
  });
  add('xl/sharedStrings.xml', strings.xml());
  add('xl/styles.xml', layout.styles);
  add('xl/theme/theme1.xml', layout.theme);
  add('xl/workbook.xml', `${HEADER}<workbook xmlns="${MAIN}" xmlns:r="${RELATIONS}"><bookViews><workbookView/></bookViews><sheets>${
    sheets.map(({ name }, index) => `<sheet name="${attributeText(name)}" sheetId="${index + 1}" r:id="rId${index + 1}"/>`).join('')
  }</sheets></workbook>`);
  const parts = [
    ...sheets.map((_, index) => ['worksheet', `worksheets/sheet${index + 1}.xml`]),
    ['styles', 'styles.xml'], ['theme', 'theme/theme1.xml'], ['sharedStrings', 'sharedStrings.xml'],
  ];
  add('xl/_rels/workbook.xml.rels', relationships(parts.map(([name, target], index) =>
    `<Relationship Id="rId${index + 1}" Type="${RELATIONS}/${name}" Target="${target}"/>`)));
  add('_rels/.rels', relationships([
    `<Relationship Id="rId1" Type="${RELATIONS}/officeDocument" Target="xl/workbook.xml"/>`,
  ]));
  add('[Content_Types].xml', `${HEADER}<Types xmlns="${PACKAGE}/content-types">`
    + `<Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/>`
    + `<Default Extension="xml" ContentType="application/xml"/>${override('xl/workbook.xml', 'spreadsheetml.sheet.main')}`
    + sheets.map((_, index) => override(`xl/worksheets/sheet${index + 1}.xml`, 'spreadsheetml.worksheet')).join('')
    + override('xl/styles.xml', 'spreadsheetml.styles') + override('xl/theme/theme1.xml', 'theme')
    + `${override('xl/sharedStrings.xml', 'spreadsheetml.sharedStrings')}</Types>`);
  return zipSync(files) as Uint8Array<ArrayBuffer>;
}
