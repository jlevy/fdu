// Original key spelling in café 🦀 source.
@decorate(() => {
  class DecoratorClass { decoratorMember() {} }
})
export class Container extends (() => {
  class HeritageClass { #heritageField = 1; }
  return HeritageClass;
})() {
  public constructor(value: string);
  public constructor(value: number);
  public constructor(public parameterProperty: unknown) {}
  static constructor() {}
  #secret = 1;
  static readonly 0x10 = 2;
  2n() {}
  get "state"() { return 1; }
  set "state"(value: number) {}
  \u0072un(value: string): number;
  \u0072un(value: number): number;
  \u0072un(value: unknown) { return 0; }
  accessor storage = 0;
  static accessor "static storage" = 0;
  ["skipComputed"]() { class InsideComputed { computedChild() {} } }
  static { class InsideStaticBlock { static blockChild() {} } }
  [index: string]: unknown;
}

class QuotedConstructor { 'constr\u0075ctor'() {} }
declare class AmbientClass { declaredField: string; declaredMethod(): void; }
abstract class AbstractClass { abstract abstractField: number; abstract abstractMethod(): void; }
const ignored = class ExpressionOnly {
  expressionMember() { class WithinExpression { nestedMember() {} } }
};
interface InterfaceOnly { interfaceMethod(): void }
export default class { anonymousMember() {} }
