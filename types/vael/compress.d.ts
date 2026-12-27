declare module "vael:compress" {
  export function lz4Compress(input: string | Uint8Array | ArrayBuffer): Uint8Array;
  export function lz4Decompress(input: string | Uint8Array | ArrayBuffer): Uint8Array;
  const _default: { lz4Compress: typeof lz4Compress; lz4Decompress: typeof lz4Decompress };
  export default _default;
}