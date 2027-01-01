/// <reference lib="esnext.disposable" />

declare namespace Vael {
  export const engine: "v8" | "quickjs" | "vael-lite" | string;
  export const version: string;
  export function getBuiltInModule<T = unknown>(specifier: string): T | undefined;
  export function getBuiltInModulesList(): string[];
}

declare interface Console {
  log(...args: unknown[]): void;
  debug(...args: unknown[]): void;
  info(...args: unknown[]): void;
  warn(...args: unknown[]): void;
  error(...args: unknown[]): void;
}

declare var console: Console;