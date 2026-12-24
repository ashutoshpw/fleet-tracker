import type { Row } from './targets';

/** Java and Rust round sines differently in the last digit, which shows in distances. */
const RELATIVE_ERROR = 1e-9;
let largest = 0;
export const largestError = (): number => largest;

/** Paths at which two values differ. */
export function differences(stock: unknown, fleet: unknown, path = ''): string[] {
  if (typeof stock === 'number' && typeof fleet === 'number' && stock !== fleet) {
    const error = Math.abs(stock - fleet) / Math.max(Math.abs(stock), Math.abs(fleet));
    if (error < RELATIVE_ERROR) {
      largest = Math.max(largest, error);
      return [];
    }
  }
  if (stock && fleet && typeof stock === 'object' && typeof fleet === 'object') {
    const keys = new Set([...Object.keys(stock), ...Object.keys(fleet)]);
    return [...keys].flatMap((key) => differences((stock as Row)[key], (fleet as Row)[key], path ? `${path}.${key}` : key));
  }
  return Object.is(stock, fleet) ? [] : [`${path}: stock ${JSON.stringify(stock)}, Fleet ${JSON.stringify(fleet)}`];
}
