declare module "vael:config/keychain" {
  export interface KeychainOptions {
    service: string;
    name?: string;
    keys?: string[];
    optional?: boolean;
    secret?: boolean;
    secretPaths?: string[];
    prefix?: string;
  }
  export interface KeychainDescriptor {
    readonly kind: "keychain";
    readonly name: string;
    readonly service: string;
    readonly keys?: string[];
    readonly optional?: boolean;
    readonly prefix?: string;
    readonly secret: boolean;
    loadSync(): Record<string, unknown>;
  }
  export function keychain(options: KeychainOptions): KeychainDescriptor;
}