/** The arithmetic of the line chart, apart from the drawing. */

export type Range = readonly [from: number, to: number];

/** Maps `domain` to `range` in a straight line. */
export const scaleLinear =
  ([from, to]: Range, [start, end]: Range) =>
  (value: number): number =>
    to === from ? (start + end) / 2 : start + ((value - from) / (to - from)) * (end - start);

const multiplesWithin = (step: number, [from, to]: Range, offset = 0): number[] => {
  const first = Math.ceil((from - offset) / step);
  const last = Math.floor((to - offset) / step);
  return Array.from({ length: Math.max(0, last - first + 1) }, (_, index) => {
    const value = (first + index) * step + offset;
    // Takes the noise out of sums such as 3 * 0.1.
    return Number(value.toPrecision(15));
  });
};

/** Round numbers inside the domain, `count` of them or fewer. */
export const valueTicks = (domain: Range, count: number): number[] => {
  const span = domain[1] - domain[0];
  if (!(span > 0) || count < 1) {
    return [];
  }
  const magnitude = 10 ** Math.floor(Math.log10(span / count));
  const step = [1, 2, 5, 10].find((it) => span / (it * magnitude) <= count) ?? 10;
  return multiplesWithin(step * magnitude, domain);
};

const second = 1000;
const minute = 60 * second;
const hour = 60 * minute;
const day = 24 * hour;
const timeSteps = [
  ...[1, 2, 5, 10, 15, 30].map((it) => it * second),
  ...[1, 2, 5, 10, 15, 30].map((it) => it * minute),
  ...[1, 2, 3, 6, 12].map((it) => it * hour),
  ...[1, 2, 7, 14, 30, 90, 365].map((it) => it * day),
];

/** Full minutes, hours or days of the local time zone, `count` of them or fewer. */
export const timeTicks = (domain: Range, count: number): number[] => {
  const span = domain[1] - domain[0];
  if (!(span > 0) || count < 1) {
    return [];
  }
  const step = timeSteps.find((it) => span / it <= count) ?? span / count;
  return multiplesWithin(step, domain, new Date(domain[0]).getTimezoneOffset() * minute);
};

/** The smallest and largest value with some room around them. Never empty. */
export const paddedDomain = (values: Iterable<number | null>): Range => {
  let min = Infinity;
  let max = -Infinity;
  for (const value of values) {
    if (value !== null) {
      min = Math.min(min, value);
      max = Math.max(max, value);
    }
  }
  if (min > max) {
    return [0, 100];
  }
  const room = (max - min) / 10 || Math.abs(max) / 10 || 1;
  // Values that cannot be negative, such as a speed, keep their axis at zero.
  return [min >= 0 ? Math.max(0, min - room) : min - room, max + room];
};

/** The index of the time that is closest to `time`, or -1. The times may be in any order. */
export const nearestIndex = (times: readonly number[], time: number): number => {
  let best = -1;
  let distance = Infinity;
  times.forEach((it, index) => {
    if (Math.abs(it - time) < distance) {
      best = index;
      distance = Math.abs(it - time);
    }
  });
  return best;
};

interface PathOptions {
  times: readonly number[];
  values: readonly (number | null)[];
  /** The part of the time that is shown. */
  shown: Range;
  x: (time: number) => number;
  y: (value: number) => number;
}

/**
 * A line through the values, as the `d` of an SVG path. Values that are missing are skipped. Of the
 * points that share a pixel column, only the first, lowest, highest and last are drawn. That looks
 * the same, and a day with tens of thousands of positions stays quick.
 */
export const linePath = ({ times, values, shown: [from, to], x, y }: PathOptions): string => {
  const inside = (time: number) => time >= from && time <= to;
  if (!times.some(inside)) {
    return '';
  }
  // One value further on each side, so that the line runs out of the picture.
  const neighbour = (index: number, step: 1 | -1): number => {
    let next = index + step;
    while (values[next] === null) {
      next += step;
    }
    return values[next] === undefined ? index : next;
  };
  const first = neighbour(times.findIndex(inside), -1);
  const last = neighbour(times.findLastIndex(inside), 1);

  const parts: string[] = [];
  let column = NaN;
  let bucket: [x: number, y: number][] = [];
  const flush = () => {
    const [start] = bucket;
    const end = bucket.at(-1);
    if (!start || !end) {
      return;
    }
    const low = bucket.reduce((a, b) => (b[1] > a[1] ? b : a));
    const high = bucket.reduce((a, b) => (b[1] < a[1] ? b : a));
    const kept = new Set([start, low, high, end]);
    bucket.forEach((point) => {
      if (kept.has(point)) {
        const command = parts.length ? 'L' : 'M';
        parts.push(`${command}${point[0].toFixed(1)} ${point[1].toFixed(1)}`);
      }
    });
    bucket = [];
  };
  for (let index = first; index <= last; index += 1) {
    const value = values[index];
    const time = times[index];
    if (value !== null && value !== undefined && time !== undefined) {
      const position = x(time);
      if (Math.floor(position) !== column) {
        flush();
        column = Math.floor(position);
      }
      bucket.push([position, y(value)]);
    }
  }
  flush();
  return parts.join('');
};
