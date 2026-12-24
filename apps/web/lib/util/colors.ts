// Ported from Traccar (https://github.com/traccar/traccar-web), Copyright Anton Tananaev and contributors, Apache License 2.0. Modified: rewritten in TypeScript.

type Channel = readonly [number, number, number, number, number, number];
export type Rgb = [number, number, number];

/** Google's Turbo colour map as polynomials. */
export const turboPolynomials: Record<'r' | 'g' | 'b', Channel> = {
  r: [0.13572138, 4.6153926, -42.66032258, 132.13108234, -152.94239396, 59.28637943],
  g: [0.09140261, 2.19418839, 4.84296658, -14.18503333, 4.27729857, 2.82956604],
  b: [0.1066733, 12.64194608, -60.58204836, 110.36276771, -89.90310912, 27.34824973],
};

const interpolateChannel = (value: number, coefficients: Channel): number => {
  const result = coefficients.reduce((sum, factor, power) => sum + factor * value ** power, 0);
  return Math.max(0, Math.min(1, result));
};

export const interpolateTurbo = (value: number): Rgb => {
  const normalized = Math.max(0, Math.min(1, value));
  return [
    Math.round(255 * interpolateChannel(normalized, turboPolynomials.r)),
    Math.round(255 * interpolateChannel(normalized, turboPolynomials.g)),
    Math.round(255 * interpolateChannel(normalized, turboPolynomials.b)),
  ];
};

export const getSpeedColor = (speed: number, minSpeed: number, maxSpeed: number): string => {
  // A route with one constant speed has no range. Zero keeps its colour valid.
  const range = maxSpeed - minSpeed;
  const [r, g, b] = interpolateTurbo(range > 0 ? (speed - minSpeed) / range : 0);
  return `rgb(${r}, ${g}, ${b})`;
};
