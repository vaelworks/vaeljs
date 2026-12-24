// System-language-agnostic erasable TypeScript, ESM, RegExp /v, and TLA conformance tests.
import { test } from "vael:test";
import { strictEqual } from "node:assert/strict";

declare const AMBIENT_CONST: string;
declare namespace AmbientNS {
  export const unused: number;
}

interface Formatter<T> {
  format(value: T): string;
}

type Label = string;

class BaseBox<T> {
  value!: T;
}

class TaggedFormatter<T> extends BaseBox<T> implements Formatter<T> {
  private readonly tag: Label = "tag";
  optional?: number;
  format<U>(value: U): string {
    return this.tag + ":" + String(value);
  }
}

const add = (a: number, b: number): number => a + b;
const identity = <T,>(x: T): T => x;

const tlaValue: number = await Promise.resolve(40);

test("erasable TypeScript classes, generics, arrows, assertions, and TLA", () => {
  const fmt = new TaggedFormatter<number>();
  const map = new Map<string, number>();
  map.set("k", add(tlaValue, identity<number>(2 as number satisfies number)));
  const pair: [number, number] = [map.get("k")!, 1];
  strictEqual(pair[0], 42);
  strictEqual(fmt.format<string>("ok"), "tag:ok");
});

test("RegExp /v Unicode set notation and dynamic import()", async () => {
  const re = /[\p{ASCII}--[0-9]]+/v;
  strictEqual(re.test("abc"), true);
  strictEqual(re.test("123"), false);

  const pathMod = await import("vael:path");
  strictEqual(pathMod.join("dir", "file.ts"), "dir/file.ts");
  strictEqual(typeof import.meta.url, "string");
});
