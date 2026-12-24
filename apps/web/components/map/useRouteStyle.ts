// Ported from Traccar (https://github.com/traccar/traccar-web), Copyright Anton Tananaev and contributors, Apache License 2.0. Modified: rewritten in TypeScript.
import { useAttributePreference } from '@/lib/preferences';
import { useDevicesStore } from '@/store';

/** Line settings of the user, and the colour that a device has for reports, if any. */
export const useRouteStyle = (deviceId: number | undefined) => {
  const reportColor = useDevicesStore((state) =>
    deviceId === undefined ? undefined : state.items[deviceId]?.attributes['web.reportColor'],
  );
  return {
    color: reportColor ? String(reportColor) : undefined,
    width: useAttributePreference('mapLineWidth', 2),
    opacity: useAttributePreference('mapLineOpacity', 1),
  };
};
