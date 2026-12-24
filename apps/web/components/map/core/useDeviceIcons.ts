// Ported from Traccar (https://github.com/traccar/traccar-web), Copyright Anton Tananaev and contributors, Apache License 2.0. Modified: rewritten in TypeScript.
import { useMemo, useState } from 'react';
import { useShallow } from 'zustand/react/shallow';
import { useAsyncTask } from '@/lib/hooks';
import { mediaUrl } from '@/lib/util/media-url';
import { useDevicesStore } from '@/store';
import { getMap } from './map';
import { drawDeviceIcon, loadImage } from './map-images';

/** Map images of devices with a picture of their own, by device ID. */
export const useDeviceIcons = (): Record<string, string> => {
  const [loaded, setLoaded] = useState<Record<string, string>>({});
  const icons = useDevicesStore(
    useShallow((state) =>
      Object.fromEntries(
        Object.values(state.items).flatMap((device) =>
          device.attributes.deviceIcon
            ? [[device.id, mediaUrl(device.uniqueId, String(device.attributes.deviceIcon))]]
            : [],
        ),
      ),
    ),
  );

  useAsyncTask(
    async ({ signal }) => {
      const map = getMap();
      const load = async ([id, url]: [string, string]) => {
        const response = await fetch(url, { cache: 'no-cache', signal });
        if (!response.ok) {
          return;
        }
        const objectUrl = URL.createObjectURL(await response.blob());
        try {
          const data = drawDeviceIcon(await loadImage(objectUrl));
          if (signal.aborted) {
            return;
          }
          if (map.hasImage(url)) {
            map.updateImage(url, data);
          } else {
            map.addImage(url, data, { pixelRatio: devicePixelRatio });
          }
          setLoaded((previous) => ({ ...previous, [id]: url }));
        } finally {
          URL.revokeObjectURL(objectUrl);
        }
      };
      // A picture that fails is no error. The device keeps the icon of its category.
      await Promise.allSettled(Object.entries(icons).map(load));
    },
    [icons],
  );

  return useMemo(
    () => Object.fromEntries(Object.entries(icons).filter(([id, url]) => loaded[id] === url)),
    [icons, loaded],
  );
};
