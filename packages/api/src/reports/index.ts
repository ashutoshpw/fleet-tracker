// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2016 - 2026 Anton Tananaev (anton@traccar.org),
// Copyright 2016 - 2017 Andrey Kunitsyn (andrey@traccar.org), Apache License 2.0. Modified: rewritten in TypeScript.
import { Keys } from '../config/index';
import type { RequestContext } from '../context';
import { errorResponse, httpError } from '../dispatch';
import { SecurityException } from '../errors';
import { writeEntity } from '../model/define';
import { Event, Position, Report } from '../model/index';
import { entities, file, jsonText, noContent } from '../reply';
import { objectRoutes } from '../resources/objects';
import { accepts, JSON_TYPE, type Route } from '../route';
import { formatDouble } from '../json/writer';
import { type CombinedItem, GeofenceItem, StopItem, SummaryItem, TripItem } from './items';
import { requestReportMail } from './mail';
import {
  combinedReport, eventsReport, geofencesReport, routeReport, stopsReport, summaryReport, tripsReport,
} from './queries';
import { createWorkbook, EXCEL_TYPE, startReport, type WorkbookRequest, type WorkbookType } from './report';
import type { ReportFilter } from './source';

function writeCombined({ deviceId, route, events, positions }: CombinedItem): string {
  const points = route.map((point) => `[${point.map(formatDouble).join(',')}]`).join(',');
  return `{"deviceId":${deviceId},"route":[${points}],"events":[${
    events.map((event) => writeEntity(Event, event)).join(',')}],"positions":[${
    positions.map((position) => writeEntity(Position, position)).join(',')}]}`;
}

/** Reports as JSON, by the last part of their path. */
const JSON_REPORTS: Record<string, (context: RequestContext, filter: ReportFilter) => Promise<Response>> = {
  combined: async (context, filter) =>
    jsonText(`[${(await combinedReport(context, filter)).map(writeCombined).join(',')}]`),
  route: async (context, filter) => entities(Position, await routeReport(context, filter)),
  events: async (context, filter) => entities(Event, await eventsReport(
    context, filter, context.query.strings('type'), context.query.strings('alarm'))),
  geofences: async (context, filter) => entities(GeofenceItem, await geofencesReport(
    context, filter, context.query.longs('geofenceId'))),
  summary: async (context, filter) => entities(SummaryItem, await summaryReport(
    context, filter, context.query.boolean('daily'))),
  trips: async (context, filter) => entities(TripItem, await tripsReport(context, filter)),
  stops: async (context, filter) => entities(StopItem, await stopsReport(context, filter)),
};

function readRequest({ userId, query }: RequestContext): Omit<WorkbookRequest, 'type'> {
  return {
    userId,
    deviceIds: query.longs('deviceId'),
    groupIds: query.longs('groupId'),
    from: query.date('from'),
    to: query.date('to'),
    types: query.strings('type'),
    alarms: query.strings('alarm'),
    daily: query.boolean('daily'),
  };
}

async function jsonReport(context: RequestContext, type: string): Promise<Response> {
  const request = readRequest(context);
  await context.permissions.checkRestriction(context.userId, 'disableReports');
  return JSON_REPORTS[type]!(context, await startReport(context.audit, type, request));
}

async function excelReport(context: RequestContext, type: WorkbookType, mail: boolean): Promise<Response> {
  const request = { type, ...readRequest(context) };
  await context.permissions.checkRestriction(context.userId, 'disableReports');
  if (!context.config.boolean(Keys.REPORT_EXCEL_ENABLED)) {
    throw new SecurityException('Excel reports are disabled');
  }
  if (mail) {
    await requestReportMail(context.storage, context.tenantId, request);
    return noContent();
  }
  return file(await createWorkbook(context, request), EXCEL_TYPE, 'report.xlsx');
}

/** Errors have the type of the wanted answer. The log of actions keeps the attempt, as in Traccar. */
async function answer(context: RequestContext, type: string, create: () => Promise<Response>): Promise<Response> {
  try {
    return await create();
  } catch (error) {
    return errorResponse(context.services, context.request, error, type);
  }
}

const WORKBOOKS: WorkbookType[] = ['route', 'events', 'summary', 'trips', 'stops'];

interface Match {
  quality: number;
  /** Two for the type itself, one for its family, zero for any type. */
  detail: number;
  position: number;
}

function matchType(accept: string, type: string): Match | null {
  const matches = accept.split(',').flatMap((part, position): Match[] => {
    const [range = '', ...parameters] = part.split(';').map((item) => item.trim().toLowerCase());
    if (!accepts(range, type)) return [];
    const quality = Number(parameters.find((item) => item.startsWith('q='))?.slice(2) ?? 1);
    return [{ quality, position, detail: 3 - range.split('*').length }];
  });
  return matches.sort((a, b) => b.detail - a.detail)[0] ?? null;
}

/**
 * JSON or a workbook, whichever the Accept header prefers. For a wildcard Traccar picks one that
 * changes with every start; Fleet then answers JSON.
 */
export function wantsExcel(accept: string | null): boolean {
  if (!accept) return false;
  const [json, excel] = [matchType(accept, JSON_TYPE), matchType(accept, EXCEL_TYPE)];
  if (!excel || !json) return excel !== null;
  return (excel.quality - json.quality || excel.detail - json.detail || json.position - excel.position) > 0;
}

function reportRoute(type: string): Route {
  const workbook = WORKBOOKS.find((known) => known === type);
  return {
    method: 'GET',
    path: `/reports/${type}`,
    produces: null,
    async handle(context) {
      const accept = context.request.headers.get('Accept');
      if (workbook && accepts(accept, EXCEL_TYPE) && wantsExcel(accept)) {
        return answer(context, EXCEL_TYPE, () => excelReport(context, workbook, context.query.boolean('mail')));
      }
      if (accepts(accept, JSON_TYPE)) {
        return answer(context, JSON_TYPE, () => jsonReport(context, type));
      }
      return errorResponse(context.services, context.request, httpError(406, 'NotAcceptableException'), null);
    },
  };
}

const workbookRoute = (type: WorkbookType): Route => ({
  method: 'GET',
  path: `/reports/${type}/:type{xlsx|mail}`,
  produces: EXCEL_TYPE,
  handle: (context) => answer(context, EXCEL_TYPE, () =>
    excelReport(context, type, context.path.string('type') === 'mail')),
});

export const reportsRoutes: Route[] = [
  ...Object.keys(JSON_REPORTS).map(reportRoute),
  ...[...WORKBOOKS, 'devices' as const].map(workbookRoute),
  ...objectRoutes('/reports', Report, { sortField: 'description', searchColumns: ['description'] }),
];
