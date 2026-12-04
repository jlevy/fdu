// 🦀 UTF-8 positions differ from TypeScript's UTF-16 positions below.
class Computed {
  plain() {}
  [ /* leading */ (keys["𐐀"] + 1) /* trailing */ ]() {}
  static get [getKey]() { return 0; }
  set [setKey](value: number) {}
  ["constructor"]() {}
  [0x10] = 0;
  static [`name-${key}`] = 0;
  accessor [autoKey] = 0;
  [<span />]() {}
  [(function () { class Middle { [nestedKey]() {} } return Middle; })()]() {}
  method() {
    const local = class NamedExpression { [expressionKey]() {} };
  }
}
interface Unrelated { [signatureKey](): void }
export default class { [anonymousKey]() {} }
