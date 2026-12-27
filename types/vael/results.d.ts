declare module "vael:results" {
  export function ok<T>(value: T): { ok: true; value: T };
  export function err<E>(error: E): { ok: false; error: E };
  export function isOk<T, E>(r: { ok: boolean }): boolean;
  export function isErr<T, E>(r: { ok: boolean }): boolean;
}