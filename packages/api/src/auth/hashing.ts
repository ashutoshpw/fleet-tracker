// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2015 - 2026 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in TypeScript.
import { createHmac, pbkdf2, randomBytes, timingSafeEqual } from 'node:crypto';
import { promisify } from 'node:util';
import { NullPointerException } from '../errors';

const derive = promisify(pbkdf2);

const ALGORITHM = 'PBKDF2WithHmacSHA256';
const ITERATIONS = 200_000;
const LEGACY_ITERATIONS = 1_000;
const SALT_SIZE = 24;
const HASH_SIZE = 24;

const CACHE_SIZE = 128;
const CACHE_MILLIS = 15 * 60_000;
const cacheKey = randomBytes(32);
/** Keyed digests of recently confirmed passwords, so that basic authentication stays fast. */
const confirmed = new Map<string, number>();

export async function createHash(password: string): Promise<{ hash: string; salt: string }> {
  const salt = randomBytes(SALT_SIZE);
  const hash = await derive(password, salt, ITERATIONS, HASH_SIZE, 'sha256');
  return { hash: `${ALGORITHM}$${ITERATIONS}$${hash.toString('hex')}`, salt: salt.toString('hex') };
}

export async function validatePassword(
  password: string | null, hashedPassword: string | null, salt: string | null,
): Promise<boolean> {
  if (password === null) throw new NullPointerException('String.length()', 'password');
  if (hashedPassword === null) throw new NullPointerException('String.length()', 'hashedPasswordField');
  if (salt === null) throw new NullPointerException('java.lang.CharSequence.length()', 'charSequence');

  const digest = createHmac('sha256', cacheKey)
    .update(JSON.stringify([password, hashedPassword, salt])).digest('base64');
  if ((confirmed.get(digest) ?? 0) > Date.now()) {
    return true;
  }

  const parts = hashedPassword.split('$');
  const modern = parts.length > 1;
  const expected = Buffer.from(modern ? parts[2] ?? '' : parts[0]!, 'hex');
  const actual = await derive(
    password, Buffer.from(salt, 'hex'), modern ? Number(parts[1]) : LEGACY_ITERATIONS, HASH_SIZE,
    modern ? 'sha256' : 'sha1',
  );
  const valid = expected.length === actual.length && timingSafeEqual(expected, actual);
  if (valid) {
    if (confirmed.size >= CACHE_SIZE) {
      confirmed.delete(confirmed.keys().next().value!);
    }
    confirmed.set(digest, Date.now() + CACHE_MILLIS);
  }
  return valid;
}
