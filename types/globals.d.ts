declare namespace Vael {
  export const engine: "vael";
  export const version: string;
}

declare interface Console {
  log(...args: unknown[]): void;
  debug(...args: unknown[]): void;
  info(...args: unknown[]): void;
  warn(...args: unknown[]): void;
  error(...args: unknown[]): void;
}

declare const console: Console;
