declare module "vael:sqlite" {
  export interface PreparedStatement {
    all(): Record<string, unknown>[];
    get(): Record<string, unknown> | undefined;
    run(): { changes: number };
  }
  export class Database {
    constructor(path?: string);
    readonly path: string;
    exec(sql: string): number;
    query(sql: string): Record<string, unknown>[];
    prepare(sql: string): PreparedStatement;
    close(): void;
  }
  const _default: { Database: typeof Database };
  export default _default;
}