// Ported from Traccar (https://github.com/traccar/traccar-web), Copyright Anton Tananaev and contributors, Apache License 2.0. Modified: rewritten in TypeScript.
import { isHexColor, mapColors } from '@/lib/color';
import { saveFile } from '@/lib/util/download';
import { createExcel, type Sheets } from '@/lib/util/export-excel';
import { createPdf } from '@/lib/util/export-pdf';
import { useServer } from '@/store';
import type { ExportFormat } from './ReportFilter';

interface Options {
  format: ExportFormat;
  /** Puts the sheet's name above each table of a PDF. Default: true. */
  showDeviceHeader?: boolean;
}

/** Returns a function that writes rows to an Excel or PDF file and downloads it. */
export const useReportExport = () => {
  const { colorPrimary } = useServer().attributes;

  return async (title: string, fileName: string, sheets: Sheets, options: Options) => {
    const pdf = options.format === 'pdf';
    const headerColor =
      isHexColor(colorPrimary) && colorPrimary.length === 7 ? colorPrimary : mapColors.accent;
    const file = pdf
      ? await createPdf(sheets, options)
      : await createExcel(title, sheets, headerColor);
    if (file) {
      saveFile(file, `${fileName}.${pdf ? 'pdf' : 'xlsx'}`);
    }
  };
};
