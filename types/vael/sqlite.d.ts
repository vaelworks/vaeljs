declare module "vael:sqlite" {
  /** Scalar value bound to a `?` / `$N` / `:name` sqlite placeholder. */
  export type SqliteBindingValue = string | number | bigint | boolean | null | Uint8Array | ArrayBuffer | ArrayBufferView;

  /**
   * Arguments accepted by `exec`/`query`/`PreparedStatement` methods:
   * positional values for `?`/`$N` placeholders, one array of positional
   * values, or one record of named values for `:name`/`@name`/`$name`
   * placeholders. Strings are quoted safely (single quotes doubled, NUL
   * rejected); `Uint8Array`, other `ArrayBufferView`s, and `ArrayBuffer`
   * bind as blobs.
   */
  export type SqliteParams =
    | SqliteBindingValue
    | Record<string, SqliteBindingValue>
    | readonly SqliteBindingValue[];

  export interface PreparedStatement {
    all(...params: SqliteParams[]): Record<string, unknown>[];
    get(...params: SqliteParams[]): Record<string, unknown> | undefined;
    run(...params: SqliteParams[]): { changes: number };
  }
  export class Database {
    constructor(path?: string);
    readonly path: string;
    exec(sql: string, ...params: SqliteParams[]): number;
    query(sql: string, ...params: SqliteParams[]): Record<string, unknown>[];
    prepare(sql: string): PreparedStatement;
    close(): void;
  }
  const _default: { Database: typeof Database };
  export default _default;
}