declare module "vael:yaml" {
  export function parse(source: string): Record<string, unknown>;
  const _default: { parse: typeof parse };
  export default _default;
}