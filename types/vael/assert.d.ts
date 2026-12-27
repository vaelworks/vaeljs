declare module "vael:assert" {
  export class AssertionError extends Error {}
  export function assert(cond: unknown, message?: string): asserts cond;
  export function strictEquals(actual: unknown, expected: unknown, message?: string): void;
}