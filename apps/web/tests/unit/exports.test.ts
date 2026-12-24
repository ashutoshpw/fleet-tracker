import { afterEach, beforeEach, describe, expect, test } from 'bun:test';
import { join } from 'node:path';
import { createExcel } from '@/lib/util/export-excel';
import { createPdf } from '@/lib/util/export-pdf';
import { toSheets } from '@/lib/util/report-sheets';

const publicFolder = join(import.meta.dir, '../../public');
const realFetch = globalThis.fetch;

beforeEach(() => {
  // The app serves the fonts from public/.
  globalThis.fetch = (async (url: string) =>
    new Response(await Bun.file(join(publicFolder, url)).arrayBuffer())) as typeof fetch;
});
afterEach(() => {
  globalThis.fetch = realFetch;
});

const items = [
  { device: 'Van', start: '08:00', distance: '3 km' },
  { device: 'Škoda Ωмега', start: '09:00', distance: '' },
  { device: 'Van', start: '10:00', distance: '4 km' },
];
const sheets = toSheets({
  items,
  columns: ['distance', 'start'],
  titleOf: (key) => key.toUpperCase(),
  valueOf: (item, key) => item[key],
  sheetOf: (item) => item.device,
});

const readExcel = async (blob: Blob | null) => {
  const { default: ExcelJS } = await import('exceljs');
  const workbook = new ExcelJS.Workbook();
  await workbook.xlsx.load(await blob!.arrayBuffer());
  return workbook;
};
const readPdf = async (blob: Blob | null) =>
  Buffer.from(await blob!.arrayBuffer()).toString('latin1');

test('rows are grouped by device and keep the order of the columns', () => {
  expect([...sheets.keys()]).toEqual(['Van', 'Škoda Ωмега']);
  expect(sheets.get('Van')).toEqual([
    { DISTANCE: '3 km', START: '08:00' },
    { DISTANCE: '4 km', START: '10:00' },
  ]);
  expect(Object.keys(sheets.get('Van')![0]!)).toEqual(['DISTANCE', 'START']);
});

describe('Excel', () => {
  test('has a sheet per device with title, column names, rows and colours', async () => {
    const workbook = await readExcel(await createExcel('Trips', sheets, '#1f5fa8'));
    expect(workbook.worksheets.map(({ name }) => name)).toEqual(['Van', 'Škoda Ωмега']);
    const [sheet] = workbook.worksheets;
    expect(sheet?.getCell('A1').value).toBe('Trips');
    expect(sheet?.getCell('B1').master.address).toBe('A1');
    expect(sheet?.getRow(2).values).toEqual([undefined, 'DISTANCE', 'START'] as never);
    expect(sheet?.getRow(4).values).toEqual([undefined, '4 km', '10:00'] as never);
    expect(sheet?.getCell('A2').fill).toMatchObject({ fgColor: { argb: 'FF1F5FA8' } });
    expect(sheet?.getCell('A2').font.color).toEqual({ argb: 'FFFFFFFF' });
  });

  test('keeps devices apart whose names are the same once shortened', async () => {
    const long = 'A very long name of a vehicle in the ';
    const workbook = await readExcel(
      await createExcel(
        'Trips',
        new Map([
          [`${long}north`, [{ A: 1 }]],
          [`${long}south`, [{ A: 2 }]],
          ['Empty', []],
        ]),
        '#ffffff',
      ),
    );
    expect(workbook.worksheets).toHaveLength(2);
    expect(workbook.worksheets.map((sheet) => sheet.getCell('A3').value)).toEqual([1, 2]);
  });
});

describe('PDF', () => {
  test('has a page per device and its own fonts', async () => {
    const blob = await createPdf(sheets);
    const text = await readPdf(blob);
    expect(blob?.type).toBe('application/pdf');
    expect(text).toStartWith('%PDF-');
    expect(text).toMatch(/\/Count 2\b/);
    expect(text).toMatch(/\/BaseFont \/Roboto/);
    // Landscape A4.
    expect(text).toMatch(/\/MediaBox \[0 0 841\.\d+ 595\.\d+\]/);
  });

  test('goes on over as many pages as it needs', async () => {
    const rows = Array.from({ length: 200 }, (_, index) => ({ Row: index, Empty: null }));
    const text = await readPdf(await createPdf(new Map([['Van', rows]])));
    expect(Number(/\/Count (\d+)/.exec(text)?.[1])).toBeGreaterThan(5);
  });

  test('is not made without rows, and a missing font is an error', async () => {
    expect(await createPdf(new Map([['Van', []]]))).toBeNull();
    globalThis.fetch = (async () => new Response('', { status: 404 })) as unknown as typeof fetch;
    expect(createPdf(sheets)).rejects.toThrow('/vendor/Roboto');
  });
});
