declare module "vael:error" {
  export class VaelError extends Error {
    readonly code: string;
    constructor(code: string, message: string);
  }
}