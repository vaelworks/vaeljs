declare module "vael:vaults" {
  export function seal(passphrase: string, secrets: Record<string, string> | string): string;
  export function open(passphrase: string, envelope: string | Record<string, unknown>): Record<string, unknown>;
  const _default: { seal: typeof seal; open: typeof open };
  export default _default;
}