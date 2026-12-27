declare module "vael:csv" {
  export function parse(source: string): string[][];
  const _default: { parse: typeof parse };
  export default _default;
}