// Ported from Traccar (https://github.com/traccar/traccar-web), Copyright Anton Tananaev and contributors, Apache License 2.0. Modified: rewritten in TypeScript.
import { api } from '@/lib/api';
import type { ScheduledReport } from '@/lib/types';

/** Creates a scheduled report and links the devices and groups it is about. */
export const scheduleReport = async (
  deviceIds: readonly number[],
  groupIds: readonly number[],
  report: Omit<ScheduledReport, 'id'>,
): Promise<void> => {
  const { id: reportId } = await api.create('reports', report);
  if (deviceIds.length) {
    await api.permissions.addAll(deviceIds.map((deviceId) => ({ deviceId, reportId })));
  }
  if (groupIds.length) {
    await api.permissions.addAll(groupIds.map((groupId) => ({ groupId, reportId })));
  }
};
