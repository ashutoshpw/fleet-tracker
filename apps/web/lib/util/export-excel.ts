// Ported from Traccar (https://github.com/traccar/traccar-web), Copyright Anton Tananaev and contributors, Apache License 2.0. Modified: rewritten in TypeScript.
import type { Borders } from 'exceljs';
import { readableTextColor } from '@/lib/color';

export type SheetValue = string | number | boolean | Date | null | undefined;
/** Values by column title. */
export type SheetRow = Record<string, SheetValue>;
/** Rows by sheet name, which is usually the name of a device. */
export type Sheets = Map<string, SheetRow[]>;

const border: Partial<Borders> = {
  top: { style: 'thin' },
  left: { style: 'thin' },
  bottom: { style: 'thin' },
  right: { style: 'thin' },
};

const toArgb = (color: string) => ({ argb: `FF${color.slice(1).toUpperCase()}` });

/** Excel does not allow some characters, more than 31 characters, or the same name twice. */
export const sheetName = (name: string, taken: ReadonlySet<string>): string => {
  const clean = name.replace(/[*?:\\/[\]]|^'|'$/g, '').slice(0, 31) || 'Sheet';
  let result = clean;
  for (let count = 2; taken.has(result.toLowerCase()); count += 1) {
    const suffix = ` (${count})`;
    result = clean.slice(0, 31 - suffix.length) + suffix;
  }
  return result;
};

/** Writes one sheet per entry, with the title above the column names. Returns null without rows. */
export const createExcel = async (
  title: string,
  sheets: Sheets,
  headerColor: string,
): Promise<Blob | null> => {
  const filled = [...sheets].filter(([, rows]) => rows.length > 0);
  if (!filled.length) {
    return null;
  }
  // Loaded on demand, because it is large and few visits need it.
  const { default: ExcelJS } = await import('exceljs');
  const workbook = new ExcelJS.Workbook();
  const taken = new Set<string>();

  filled.forEach(([name, rows]) => {
    const uniqueName = sheetName(name, taken);
    taken.add(uniqueName.toLowerCase());
    const worksheet = workbook.addWorksheet(uniqueName);
    const headers = Object.keys(rows[0] ?? {});

    worksheet.addRow([title]).font = { bold: true };
    if (headers.length > 1) {
      worksheet.mergeCells(1, 1, 1, headers.length);
    }

    worksheet.addRow(headers).eachCell((cell) => {
      cell.border = border;
      cell.font = { color: toArgb(readableTextColor(headerColor)) };
      cell.fill = { type: 'pattern', pattern: 'solid', fgColor: toArgb(headerColor) };
    });

    rows.forEach((row) => {
      worksheet
        .addRow(headers.map((header) => row[header]))
        .eachCell({ includeEmpty: true }, (cell) => {
          cell.border = border;
        });
    });

    headers.forEach((header, index) => {
      const lengths = rows.map((row) => String(row[header] ?? '').length);
      worksheet.getColumn(index + 1).width = Math.max(
        header.length + 2,
        10,
        ...lengths.map((it) => it + 2),
      );
    });
  });

  return new Blob([await workbook.xlsx.writeBuffer()], {
    type: 'application/vnd.openxmlformats-officedocument.spreadsheetml.sheet',
  });
};
