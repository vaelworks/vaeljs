/// <reference lib="esnext.disposable" />

declare namespace Vael {
  export const engine: "vael-lite";
  export const version: string;
}

declare interface Console {
  log(...args: unknown[]): void;
  debug(...args: unknown[]): void;
  info(...args: unknown[]): void;
  warn(...args: unknown[]): void;
  error(...args: unknown[]): void;
}

declare var console: Console;