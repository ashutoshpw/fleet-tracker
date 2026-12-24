// Ported from Traccar (https://github.com/traccar/traccar-web), Copyright Anton Tananaev and contributors, Apache License 2.0. Modified: rewritten in TypeScript.

export const dayMs = 86_400_000;

/** Maintenance by date, such as `fixTime`: starts on a day and repeats after a number of days. */
export const isTimeType = (type: string | undefined): boolean => Boolean(type?.endsWith('Time'));
