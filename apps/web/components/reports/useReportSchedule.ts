// Ported from Traccar (https://github.com/traccar/traccar-web), Copyright Anton Tananaev and contributors, Apache License 2.0. Modified: rewritten in TypeScript.
import { useCatch } from '@/lib/hooks';
import { useNavigate } from '@/lib/navigation';
import type { Attributes } from '@/lib/types';
import { scheduleReport } from '@/lib/util/schedule-report';
import type { ReportSchedule } from './ReportFilter';

/** Returns the `onSchedule` of a `ReportFilter`. `attributes` are settings such as `daily`. */
export const useReportSchedule = (type: string, attributes: Attributes = {}) => {
  const navigate = useNavigate();
  return useCatch(async (deviceIds: number[], groupIds: number[], report: ReportSchedule) => {
    await scheduleReport(deviceIds, groupIds, {
      ...report,
      type,
      attributes: { ...report.attributes, ...attributes },
    });
    navigate('/reports/scheduled');
  });
};
