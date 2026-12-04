// 🦀 Original UTF-8 positions differ from TypeScript's UTF-16 positions.
class Base {
  declare readonly id: string | number;
  declare tick: number;
}

class Holder extends Base {
  constructor(
    plain: string,
    public override readonly \u0069d: /* type edge */ (string | number) = /* default edge */ (1 + 2),
    override tick = 0x10,
    private initialized = { emoji: "𐐀", render: <span /> },
    readonly inferred = /\[/u,
    protected readonly view?: JSX.Element,
  ) {
    super();
    class Child {
      constructor(private readonly nested: Map<string, string> = new Map()) {}
    }
  }
  static ["constructor"](readonly = 0) {}
  ["constructor"](@decorateParameter readonly: number) { return readonly; }
  *read(override: number) { yield override; }
}

class WithOverloads {
  constructor(value: Promise<string>);
  constructor(public value: Promise<string>) {}
}

@decorateClass
class PrivateConstructor {
  private "constructor"(@decorateParameter public quoted: number[] = [1], fallback: string) {}
}

class ProtectedConstructor {
  protected constructor(readonly nullable?: boolean, fallback = true) {}
}

const expression = class NamedExpression {
  constructor(public excludedExpression: number) {}
};

export default class {
  constructor(public excludedAnonymous: number) {}
}
