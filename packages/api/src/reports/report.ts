import type { AuditLog } from '../audit';
import { NullPointerException } from '../errors';
import {
  devicesWorkbook, eventsWorkbook, routeWorkbook, stopsWorkbook, summaryWorkbook, tripsWorkbook,
} from './excel/sheets';
import type { ReportFilter, ReportSource } from './source';

export const EXCEL_TYPE = 'application/vnd.openxmlformats-officedocument.spreadsheetml.sheet';

export type WorkbookType = 'route' | 'events' | 'summary' | 'trips' | 'stops' | 'devices';

/** A workbook as a request names it. */
export interface WorkbookRequest {
  type: WorkbookType;
  userId: number;
  deviceIds: readonly number[];
  groupIds: readonly number[];
  /** Only the list of devices has no period. */
  from: Date | null;
  to: Date | null;
  /** Kinds of events and alarms, for the events report. */
  types: readonly string[];
  alarms: readonly string[];
  /** One row a day, for the summary. */
  daily: boolean;
}

/** Notes a report in the log of actions and returns its filter. Fails like Traccar without a period. */
export async function startReport(
  audit: AuditLog, type: string, { userId, deviceIds, groupIds, from, to }: Omit<WorkbookRequest, 'type' | 'types' | 'alarms' | 'daily'>,
): Promise<ReportFilter> {
  if (!from || !to) {
    throw new NullPointerException('java.util.Date.toInstant()', from ? 'to' : 'from');
  }
  await audit.report(userId, false, type, from, to, deviceIds, groupIds);
  return { userId, deviceIds, groupIds, from, to };
}

export async function createWorkbook(
  source: ReportSource & { audit: AuditLog }, request: WorkbookRequest,
): Promise<Uint8Array<ArrayBuffer>> {
  const { type } = request;
  if (type === 'devices') return devicesWorkbook(source, request.userId);
  const filter = await startReport(source.audit, type, request);
  switch (type) {
    case 'route': return routeWorkbook(source, filter);
    case 'events': return eventsWorkbook(source, filter, request.types, request.alarms);
    case 'summary': return summaryWorkbook(source, filter, request.daily);
    case 'trips': return tripsWorkbook(source, filter);
    case 'stops': return stopsWorkbook(source, filter);
  }
}
