// Ported from Traccar (https://github.com/traccar/traccar-web), Copyright Anton Tananaev and contributors, Apache License 2.0. Modified: rewritten in TypeScript.
import type { Sheets } from './export-excel';

// The fonts that come with PDF only cover Latin. These also have Greek and Cyrillic.
const fonts = [
  ['/vendor/Roboto_400Regular.ttf', 'normal'],
  ['/vendor/Roboto_700Bold.ttf', 'bold'],
] as const;

const loadBinaryString = async (url: string): Promise<string> => {
  const response = await fetch(url);
  if (!response.ok) {
    throw new Error(`${url}: ${response.status}`);
  }
  const bytes = new Uint8Array(await response.arrayBuffer());
  return Array.from(bytes, (byte) => String.fromCharCode(byte)).join('');
};

/** Writes a landscape A4 table per sheet. Returns null when there are no rows. */
export const createPdf = async (
  sheets: Sheets,
  { showDeviceHeader = true }: { showDeviceHeader?: boolean } = {},
): Promise<Blob | null> => {
  const sections = [...sheets].filter(([, rows]) => rows.length > 0);
  if (!sections.length) {
    return null;
  }
  const [{ jsPDF }, { autoTable }] = await Promise.all([
    import('jspdf'),
    import('jspdf-autotable'),
  ]);
  const pdf = new jsPDF({ compress: true, orientation: 'landscape', unit: 'pt', format: 'a4' });
  await Promise.all(
    fonts.map(async ([url, style]) => {
      const file = `Roboto-${style}.ttf`;
      pdf.addFileToVFS(file, await loadBinaryString(url));
      pdf.addFont(file, 'Roboto', style);
    }),
  );
  sections.forEach(([name, rows], index) => {
    if (index > 0) {
      pdf.addPage();
    }
    const headers = Object.keys(rows[0] ?? {});
    autoTable(pdf, {
      head: [...(showDeviceHeader ? [[{ content: name, colSpan: headers.length }]] : []), headers],
      body: rows.map((row) => headers.map((header) => String(row[header] ?? ''))),
      styles: { font: 'Roboto' },
    });
  });
  return pdf.output('blob');
};
