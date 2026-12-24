// Ported from Traccar (https://github.com/traccar/traccar-web), Copyright Anton Tananaev and contributors, Apache License 2.0. Modified: rewritten in TypeScript.
import { create } from 'zustand';

export type ReportPeriod = 'day' | 'week' | 'month' | 'custom';
/** ISO times. */
export type ReportRange = [from: string, to: string];

export interface ReportsState {
  period: ReportPeriod;
  range: ReportRange | null;
}

/** The last period shown, so that it carries over from one report to the next. */
export const useReportsStore = create<ReportsState>()(() => ({ period: 'day', range: null }));

export const reportsActions = {
  updatePeriod: (period: ReportPeriod, range: ReportRange) =>
    useReportsStore.setState({ period, range }),
};
