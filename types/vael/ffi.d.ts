declare module "vael:ffi" {
  export const types: {
    readonly Void: "void";
    readonly Bool: "bool";
    readonly Char: "char";
    readonly Int8: "int8";
    readonly Uint8: "uint8";
    readonly Int16: "int16";
    readonly Uint16: "uint16";
    readonly Int32: "int32";
    readonly Uint32: "uint32";
    readonly Int64: "int64";
    readonly Uint64: "uint64";
    readonly Float: "float";
    readonly Double: "double";
    readonly Float32: "float32";
    readonly Float64: "float64";
    readonly Pointer: "pointer";
    readonly Buffer: "buffer";
    readonly ArrayBuffer: "arraybuffer";
    readonly Function: "function";
    readonly String: "string";
  };
  export interface FfiSymbolSpec {
    args?: string[];
    returns?: string;
  }
  export interface FfiLibrary {
    symbols: Record<string, (...args: unknown[]) => unknown>;
    close(): void;
  }
  export function dlopen(path: string | null, defs?: Record<string, FfiSymbolSpec>): FfiLibrary;
  const _default: { types: typeof types; dlopen: typeof dlopen };
  export default _default;
}