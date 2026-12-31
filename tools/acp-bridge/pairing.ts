import { createHash, randomBytes, timingSafeEqual } from 'node:crypto';

export const TOKEN_BYTES = 32;

export const createPairingToken = (): string => randomBytes(TOKEN_BYTES).toString('hex');

const digest = (value: string): Buffer => createHash('sha256').update(value).digest();

export const tokensEqual = (left: string, right: string): boolean =>
  timingSafeEqual(digest(left), digest(right));

export class PairingSlot {
  #token: string | null;
  #open: boolean;

  constructor(token: string) {
    this.#token = token;
    this.#open = true;
  }

  accept(candidate: string | undefined): boolean {
    if (!this.#open || this.#token === null || !candidate) return false;
    if (!tokensEqual(candidate, this.#token)) return false;
    this.#open = false;
    this.#token = null;
    return true;
  }
}
