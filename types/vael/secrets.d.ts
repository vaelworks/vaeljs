/**
 * Opaque secret handles backed by the host-encrypted vault. Plaintext
 * never exists on the JS heap: `SecretValue` stringifies, JSON-encodes,
 * and inspects as `"********"`, while authorized sinks (fs writes,
 * child-process env, `withPlaintext`) decrypt host-side only.
 *
 * @since 0.0.0-alpha.18
 */
declare module "vael:secrets" {
  /** Options accepted by `seal` and env secret creation. */
  export interface SealOptions {
    /** Non-secret human-readable label stored with the secret. */
    label?: string;
    /** Env var name this secret is bound to, when applicable. */
    envKey?: string;
    /** Hosts this secret may be sent to (HTTP sinks). */
    allowedHosts?: string[];
    /** Zeroize a `Uint8Array` input after sealing. */
    wipeInput?: boolean;
  }

  /** Non-secret metadata for a sealed secret. */
  export interface SecretMeta {
    id: number;
    label: string;
    envKey: string | null;
    allowedHosts: string[];
    revoked: boolean;
  }

  /**
   * Frozen handle to a host-vault secret. Every stringification renders
   * `"********"`; use `withPlaintext` for scoped, zeroized access.
   */
  export class SecretValue {
    toString(): string;
    valueOf(): string;
    toJSON(): string;
    withPlaintext<T>(fn: (text: string) => T, opts: { encoding: "utf8" }): T;
    withPlaintext<T>(fn: (bytes: Uint8Array) => T, opts?: { encoding?: string }): T;
    expose(): string;
    reveal(): string;
    isRevoked(): boolean;
    revoke(): boolean;
    /** Explicitly clear this secret from memory (same as `revoke`). */
    clear(): boolean;
    /** Alias of `clear()` for `using` declarations. */
    dispose(): void;
    /** Whether this handle has been cleared from memory. */
    readonly isCleared: boolean;
    [Symbol.dispose](): void;
  }

  /** Options accepted by `protect` and `unprotect` (VSHP envelopes). */
  export interface ProtectOptions {
    /** Key material: string bytes or raw bytes. Defaults to the `VAEL_SECRET_KEY` env var, then the runtime vault key. */
    key?: string | Uint8Array;
    /** Base64 form of `key`, when the caller already holds it encoded. */
    keyBase64?: string;
    /** Key-derivation function: PBKDF2-HMAC-SHA256 (default) or HKDF-SHA256. */
    kdf?: "pbkdf2" | "hkdf";
    /** PBKDF2 iteration count (default: 60000 for PBKDF2). */
    iterations?: number;
    /** Chunk size triggering chunked (mode 2) envelopes above it. */
    chunkSize?: number;
  }

  /**
   * Frozen recipe combining literal text with secret handles (for
   * composite headers such as `Bearer <token>`). Renders with every
   * secret slot masked.
   */
  export class SecretExpr {
    toString(): string;
    valueOf(): string;
    toJSON(): string;
  }

  /** Seals a string or byte value into the host vault. */
  export function seal(value: string | Uint8Array | ArrayBuffer | SecretValue, opts?: SealOptions): SecretValue;
  /** Tagged-template constructor for composite secret values. */
  export function secret(strings: TemplateStringsArray, ...values: unknown[]): SecretExpr;
  /** Builds a secret header expression such as `Bearer <token>`. */
  export function secretHeader(prefix: string, value: unknown, suffix?: string): SecretExpr;
  /** Builds a `Basic <base64>` secret expression from user/password. */
  export function secretBasicAuth(user: string | SecretValue, pass: string | SecretValue): SecretExpr;
  /** Whether a value is a `SecretValue` handle. */
  export function isSecret(v: unknown): v is SecretValue;
  /**
   * Converts a value (including a `vael:config` `SecretValue`) into a
   * host-vault `SecretValue`; vault-backed secrets pass through.
   *
   * @since 0.0.0-alpha.19
   */
  export function toSecretValue(v: unknown): SecretValue;
  /** Whether a value is a `SecretExpr`. */
  export function isSecretExpr(v: unknown): v is SecretExpr;
  /** Runs `fn` with the decrypted bytes, zeroizing them afterwards. */
  export function withPlaintext<T>(secret: SecretValue, fn: (text: string) => T, opts: { encoding: "utf8" }): T;
  export function withPlaintext<T>(secret: SecretValue, fn: (bytes: Uint8Array) => T, opts?: { encoding?: string }): T;
  /** Alias for `withPlaintext`. */
  export function useSecret<T>(secret: SecretValue, fn: (text: string) => T, opts: { encoding: "utf8" }): T;
  export function useSecret<T>(secret: SecretValue, fn: (bytes: Uint8Array) => T, opts?: { encoding?: string }): T;
  /** Redacts every known secret (raw and encoded forms) from `text`. */
  export function scrub(text: string): string;
  /** Non-secret metadata for a `SecretValue`. */
  export function meta(value: SecretValue): SecretMeta | undefined;
  /**
   * Encrypts a value into a VaelShell-compatible VSHP envelope: strings
   * (and secrets) return `"vshp1:<base64>"`, bytes return raw envelope bytes.
   */
  export function protect(value: string | SecretValue, opts?: ProtectOptions): string;
  export function protect(value: Uint8Array | ArrayBuffer, opts?: ProtectOptions): Uint8Array;
  /**
   * Decrypts a VSHP envelope (raw base64, `"vshp1:..."`,
   * `"vsh:enc:v1:..."`, or `"vaelenv:enc:v1:..."`) or unmasks a secret;
   * other strings pass through.
   */
  export function unprotect(value: string | SecretValue, opts?: ProtectOptions): string | Uint8Array;
  export function unprotect(value: Uint8Array | ArrayBuffer, opts?: ProtectOptions): string | Uint8Array;
  /** Clears every secret from the vault and rotates its key. */
  export function clearAll(): boolean;

  const _default: {
    SecretValue: typeof SecretValue;
    SecretExpr: typeof SecretExpr;
    seal: typeof seal;
    secret: typeof secret;
    secretHeader: typeof secretHeader;
    secretBasicAuth: typeof secretBasicAuth;
    isSecret: typeof isSecret;
    isSecretExpr: typeof isSecretExpr;
    toSecretValue: typeof toSecretValue;
    withPlaintext: typeof withPlaintext;
    useSecret: typeof useSecret;
    scrub: typeof scrub;
    meta: typeof meta;
    protect: typeof protect;
    unprotect: typeof unprotect;
    clearAll: typeof clearAll;
  };
  export default _default;
}