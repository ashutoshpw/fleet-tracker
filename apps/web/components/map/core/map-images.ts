// Ported from Traccar (https://github.com/traccar/traccar-web), Copyright Anton Tananaev and contributors, Apache License 2.0. Modified: rewritten in TypeScript.
import {
  Bike,
  Bus,
  Car,
  Caravan,
  CircleArrowDown,
  CircleArrowUp,
  CircleCheck,
  CirclePlay,
  CircleStop,
  CloudAlert,
  CloudCheck,
  CloudOff,
  Construction,
  Container,
  Gauge,
  Helicopter,
  Image as ImageIcon,
  MapPin,
  MessageSquare,
  Moon,
  Motorbike,
  PawPrint,
  Plane,
  Plug,
  RadioTower,
  Route,
  Sailboat,
  Scooter,
  Ship,
  Tractor,
  TrainFront,
  TramFront,
  TriangleAlert,
  Truck,
  Unplug,
  User,
  Van,
  Wrench,
} from 'lucide-static';
import type { Map as MapLibreMap } from 'maplibre-gl';
import { mapColors } from '@/lib/color';
import type { StatusColor } from '@/lib/util/formatter';

/** SVG source by device category. `start` and `finish` mark the ends of a trip. */
export const mapIcons: Record<string, string> = {
  animal: PawPrint,
  bicycle: Bike,
  boat: Sailboat,
  bus: Bus,
  camper: Caravan,
  car: Car,
  crane: Construction,
  default: MapPin,
  finish: CircleStop,
  helicopter: Helicopter,
  motorcycle: Motorbike,
  person: User,
  plane: Plane,
  scooter: Scooter,
  ship: Ship,
  start: CirclePlay,
  tractor: Tractor,
  trailer: Container,
  train: TrainFront,
  tram: TramFront,
  truck: Truck,
  van: Van,
};

export const mapIconKey = (category: string | null | undefined): string => {
  switch (category) {
    case 'offroad':
    case 'pickup':
      return 'car';
    case 'trolleybus':
      return 'bus';
    default:
      return category && Object.hasOwn(mapIcons, category) ? category : 'default';
  }
};

/** SVG source by event type. */
export const eventIcons: Record<string, string> = {
  alarm: TriangleAlert,
  commandResult: CircleCheck,
  deviceFuelDrop: CircleArrowDown,
  deviceFuelIncrease: CircleArrowUp,
  deviceInactive: Moon,
  deviceMoving: CirclePlay,
  deviceOffline: CloudOff,
  deviceOnline: CloudCheck,
  deviceOverspeed: Gauge,
  deviceStopped: CircleStop,
  deviceUnknown: CloudAlert,
  driverChanged: User,
  geofenceCrossed: Route,
  geofenceEnter: Route,
  geofenceExit: Route,
  ignitionOff: Unplug,
  ignitionOn: Plug,
  maintenance: Wrench,
  media: ImageIcon,
  proximityEnter: RadioTower,
  proximityExit: RadioTower,
  queuedCommandSent: CircleCheck,
  textMessage: MessageSquare,
  unaccompaniedMotion: RadioTower,
};

export const eventIconKey = (type: string): string =>
  Object.hasOwn(eventIcons, type) ? type : 'alarm';

/** An icon as an address for `<img>` or a CSS mask. The colour replaces `currentColor`. */
export const svgToUrl = (svg: string, color = '#000000'): string =>
  `data:image/svg+xml,${encodeURIComponent(svg.replaceAll('currentColor', color))}`;

const markerSize = 48;
const markerRadius = 17;
const ringWidth = 2.5;

const directionSvg = `<svg xmlns="http://www.w3.org/2000/svg" width="56" height="56" viewBox="0 0 56 56"><path d="M28 .5 36 9.5A20 20 0 0 0 20 9.5Z" fill="${mapColors.accent}"/></svg>`;

export const loadImage = (url: string): Promise<HTMLImageElement> =>
  new Promise((resolve, reject) => {
    const image = new Image();
    image.onload = () => resolve(image);
    image.onerror = () => reject(new Error('Image could not be loaded'));
    image.src = url;
  });

/** Draws on a canvas at the sharpness of the screen and returns the pixels. */
const draw = (
  width: number,
  height: number,
  paint: (context: CanvasRenderingContext2D) => void,
): ImageData => {
  const canvas = document.createElement('canvas');
  canvas.width = Math.round(width * devicePixelRatio);
  canvas.height = Math.round(height * devicePixelRatio);
  const context = canvas.getContext('2d');
  if (!context) {
    throw new Error('Canvas is not available');
  }
  context.scale(devicePixelRatio, devicePixelRatio);
  paint(context);
  return context.getImageData(0, 0, canvas.width, canvas.height);
};

const drawMarker = (color: string, icon?: HTMLImageElement): ImageData =>
  draw(markerSize, markerSize, (context) => {
    const center = markerSize / 2;
    context.beginPath();
    context.arc(center, center, markerRadius, 0, 2 * Math.PI);
    context.save();
    context.shadowColor = 'rgba(0, 0, 0, 0.35)';
    context.shadowBlur = 3;
    context.shadowOffsetY = 1;
    context.fillStyle = '#ffffff';
    context.fill();
    context.restore();
    context.beginPath();
    context.arc(center, center, markerRadius - ringWidth, 0, 2 * Math.PI);
    context.fillStyle = color;
    context.fill();
    if (icon) {
      const size = 18;
      context.drawImage(icon, center - size / 2, center - size / 2, size, size);
    }
  });

/** Fits a picture that the user has uploaded for a device into the size of a marker. */
export const drawDeviceIcon = (image: HTMLImageElement): ImageData =>
  draw(markerSize, markerSize, (context) => {
    const scale = Math.min(markerSize / image.width, markerSize / image.height);
    const width = image.width * scale;
    const height = image.height * scale;
    context.drawImage(image, (markerSize - width) / 2, (markerSize - height) / 2, width, height);
  });

type MarkerColor = StatusColor | 'info';
const markerColors: MarkerColor[] = ['info', 'success', 'error', 'neutral'];

const colorOf = (color: MarkerColor): string =>
  color === 'warning' ? '#b26a00' : mapColors[color];

const createImages = async (): Promise<Map<string, ImageData>> => {
  const images = new Map<string, ImageData>();
  images.set('background', drawMarker('#ffffff'));
  const direction = await loadImage(svgToUrl(directionSvg));
  images.set(
    'direction',
    draw(56, 56, (context) => context.drawImage(direction, 0, 0, 56, 56)),
  );
  await Promise.all([
    ...Object.entries(mapIcons).map(async ([key, svg]) => {
      const icon = await loadImage(svgToUrl(svg, '#ffffff'));
      markerColors.forEach((color) => {
        images.set(`${key}-${color}`, drawMarker(colorOf(color), icon));
      });
    }),
    ...Object.entries(eventIcons).map(async ([key, svg]) => {
      images.set(key, drawMarker(mapColors.neutral, await loadImage(svgToUrl(svg, '#ffffff'))));
    }),
  ]);
  return images;
};

let images: Promise<Map<string, ImageData>> | undefined;

/**
 * Adds every marker to the current style: `{category}-{info|success|error|neutral}`,
 * `{eventType}`, `background` for clusters and `direction` for the arrow at a marker's edge.
 */
export const addMapImages = async (map: MapLibreMap): Promise<void> => {
  images ??= createImages();
  (await images).forEach((data, key) => {
    if (!map.hasImage(key)) {
      map.addImage(key, data, { pixelRatio: devicePixelRatio });
    }
  });
};
