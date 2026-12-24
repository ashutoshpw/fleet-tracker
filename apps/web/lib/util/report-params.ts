// Ported from Traccar (https://github.com/traccar/traccar-web), Copyright Anton Tananaev and contributors, Apache License 2.0. Modified: rewritten in TypeScript.

/**
 * The query of a report page with other values for one filter. The result that was loaded no longer
 * fits, so the range goes too and nothing is loaded until the user asks for it.
 */
export const replaceParam = (
  params: URLSearchParams,
  key: string,
  values: readonly (string | number)[],
): URLSearchParams => {
  const next = new URLSearchParams(params);
  [key, 'from', 'to'].forEach((name) => next.delete(name));
  values.forEach((value) => next.append(key, String(value)));
  return next;
};
