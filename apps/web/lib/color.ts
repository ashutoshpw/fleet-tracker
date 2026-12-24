/** Colours for the map and for exported files, which cannot read CSS variables. */
export const mapColors = {
  success: '#2e7d32',
  error: '#d32f2f',
  neutral: '#737b87',
  info: '#0277bd',
  geometry: '#2f7fc4',
  accent: '#1f5fa8',
} as const;

export const isHexColor = (value: unknown): value is string =>
  typeof value === 'string' && /^#([0-9A-Fa-f]{3}){1,2}$/.test(value);

const parseHex = (color: string): [number, number, number] => {
  const digits = color.slice(1);
  const full = digits.length === 3 ? [...digits].map((it) => it + it).join('') : digits;
  const value = parseInt(full, 16);
  return [(value >> 16) & 255, (value >> 8) & 255, value & 255];
};

/** Black or white, whichever is easier to read on the given colour (WCAG relative luminance). */
export const readableTextColor = (background: string): '#000000' | '#ffffff' => {
  const [r = 0, g = 0, b = 0] = parseHex(background).map((channel) => {
    const value = channel / 255;
    return value <= 0.04045 ? value / 12.92 : ((value + 0.055) / 1.055) ** 2.4;
  });
  const luminance = 0.2126 * r + 0.7152 * g + 0.0722 * b;
  return luminance > 0.179 ? '#000000' : '#ffffff';
};
