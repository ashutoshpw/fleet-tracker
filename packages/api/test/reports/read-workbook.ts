import ExcelJS from 'exceljs';

export interface SheetView {
  name: string;
  widths: (number | undefined)[];
  merges: string[];
  /** One entry for each cell with a value or a style. */
  cells: Record<string, unknown>;
  heights: Record<number, number>;
}

/** Numbers of the file are written with different precision. */
const round = (value: number | undefined) => (value === undefined ? undefined : Math.round(value * 20) / 20);

/** Words in alphabetical order: attributes have no meaningful order. */
const sortWords = (value: unknown) => (typeof value === 'string' ? value.split('  ').sort().join('  ') : value);

/** What a person sees of a workbook: values, links and looks of every cell. */
export async function readWorkbook(
  file: Uint8Array, columns: number, attributesColumn?: string,
): Promise<SheetView[]> {
  const workbook = new ExcelJS.Workbook();
  await workbook.xlsx.load(file.buffer.slice(file.byteOffset, file.byteOffset + file.byteLength) as ArrayBuffer);
  return workbook.worksheets.map((sheet) => {
    const view: SheetView = {
      name: sheet.name,
      widths: Array.from({ length: columns }, (_, index) => round(sheet.getColumn(index + 1).width)),
      merges: [...(sheet.model as unknown as { merges: string[] }).merges].sort(),
      cells: {},
      heights: {},
    };
    // Traccar keeps empty rows of the template below the list.
    const last = sheet.actualRowCount === 0 ? 0 : Math.max(...sheet.getRows(1, sheet.rowCount)!
      .filter((row) => row.hasValues).map((row) => row.number));
    for (let number = 2; number <= last; number += 1) {
      const row = sheet.getRow(number);
      view.heights[number] = row.height;
      for (let index = 1; index <= columns; index += 1) {
        const cell = row.getCell(index);
        const { value, numFmt, font, fill, border, alignment } = cell;
        const pattern = fill?.type === 'pattern' ? fill.pattern : 'none';
        // An empty cell without borders and colours looks the same whether the file mentions it or not.
        if (value === null && pattern === 'none' && Object.keys(border ?? {}).length === 0) continue;
        view.cells[cell.address] = {
          value: number > 8 && cell.address.startsWith(attributesColumn ?? '-') ? sortWords(value) : value,
          numFmt, font, fill, border, alignment,
        };
      }
    }
    return view;
  });
}
