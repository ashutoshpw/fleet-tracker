// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2022 - 2026 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in TypeScript.
import { type Database, schema, withSystem } from '@fleet/db';
import { sql } from 'drizzle-orm';
import {
  createPrivateKey, createPublicKey, generateKeyPairSync, type KeyObject, sign as signData, verify as verifyData,
} from 'node:crypto';
import { ApiException, SecurityException } from '../errors';

const KEYSTORE_LOCK = 7_233_802;

/** Java's checked security errors, which some endpoints treat differently from a refusal. */
export class GeneralSecurityException extends ApiException {
  constructor(message: string, javaClass = 'java.security.GeneralSecurityException') {
    super(javaClass, message);
  }
}

/** Whether bytes have the form of an ECDSA signature: a sequence of two integers. */
function isSignature(block: Uint8Array): boolean {
  if (block.length < 8 || block[0] !== 0x30 || block[1] !== block.length - 2 || block[2] !== 0x02) return false;
  const second = 4 + block[3]!;
  return block[second] === 0x02 && second + 2 + (block[second + 1] ?? 0) === block.length;
}

/** Signs and checks data with the EC key in tc_keystore, in Traccar's layout: length, signature, data. */
export class CryptoManager {
  private keys?: Promise<{ publicKey: KeyObject; privateKey: KeyObject }>;

  constructor(private readonly db: Database) {}

  /** Loads or creates the key. Opens its own transaction, so call it before a request's transaction starts. */
  load(): Promise<{ publicKey: KeyObject; privateKey: KeyObject }> {
    if (!this.keys) {
      this.keys = this.loadOrGenerate();
      this.keys.catch(() => {
        this.keys = undefined;
      });
    }
    return this.keys;
  }

  private loadOrGenerate() {
    return withSystem(this.db, async (tx) => {
      await tx.execute(sql`SELECT pg_advisory_xact_lock(${KEYSTORE_LOCK})`);
      const [stored] = await tx.select().from(schema.keystore).orderBy(schema.keystore.id).limit(1);
      if (stored) {
        return {
          publicKey: createPublicKey({ key: Buffer.from(stored.publicKey), format: 'der', type: 'spki' }),
          privateKey: createPrivateKey({ key: Buffer.from(stored.privateKey), format: 'der', type: 'pkcs8' }),
        };
      }
      const pair = generateKeyPairSync('ec', { namedCurve: 'prime256v1' });
      await tx.insert(schema.keystore).values({
        publicKey: pair.publicKey.export({ format: 'der', type: 'spki' }),
        privateKey: pair.privateKey.export({ format: 'der', type: 'pkcs8' }),
      });
      return pair;
    });
  }

  async sign(data: Uint8Array): Promise<Uint8Array> {
    const { privateKey } = await this.load();
    const block = signData('sha256', data, privateKey);
    return Buffer.concat([Buffer.from([block.length]), block, data]);
  }

  async verify(data: Uint8Array): Promise<Uint8Array> {
    // The checks and their messages follow Java's array handling, because malformed tokens reach them.
    if (data.length === 0) {
      throw new ApiException('java.lang.ArrayIndexOutOfBoundsException', 'Index 0 out of bounds for length 0');
    }
    const length = (data[0]! << 24) >> 24;
    const size = data.length - 1 - length;
    if (size < 0) {
      throw new ApiException('java.lang.NegativeArraySizeException', String(size));
    }
    if (length < -1) {
      throw new ApiException('java.lang.ArrayIndexOutOfBoundsException',
        `arraycopy: source index ${length + 1} out of bounds for byte[${data.length}]`);
    }
    const block = data.subarray(1, 1 + length);
    const original = data.subarray(1 + length);
    if (!isSignature(block)) {
      throw new GeneralSecurityException('Invalid encoding for signature', 'java.security.SignatureException');
    }
    const { publicKey } = await this.load();
    if (!verifyData('sha256', original, publicKey, block)) {
      throw new SecurityException('Invalid signature');
    }
    return original;
  }
}
