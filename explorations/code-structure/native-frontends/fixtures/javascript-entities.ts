// café 🦀
declare function ambient(): void;
function overloaded(input: string): string;
function overloaded(input: string) { return input; }

namespace Namespace {
  export interface Shape { size: number }
  export type Alias = Shape;
  export enum Choice { First }
  export function outer() {
    function \u0069nner() {}
    class Local {
      method() { function underMethod() {} }
    }
    const expression = function ExpressionOnly() {
      function underFunctionExpression() {}
    };
    const classExpression = class ClassExpressionOnly {
      method() { function underClassExpression() {} }
    };
  }
}

@decorate(() => { function insideDecorator() {} })
export class Decorated {
  method() { function 𐐀name() {} }
}

export default function () { function underAnonymousDefault() {} }
