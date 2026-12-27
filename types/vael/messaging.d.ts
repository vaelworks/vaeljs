declare module "vael:messaging" {
  export function validateNatsSubject(subject: string, allowWildcards?: boolean): boolean;
  export function validateAmqpName(name: string): boolean;
  export function validateRedisToken(token: string): boolean;
  const _default: { validateNatsSubject: typeof validateNatsSubject; validateAmqpName: typeof validateAmqpName; validateRedisToken: typeof validateRedisToken };
  export default _default;
}