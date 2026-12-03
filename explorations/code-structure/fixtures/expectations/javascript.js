// Regex versus division, nested templates, ASI, and fake function FakeJsComment() {}.
export function lexJs(value = 8) {
  const pattern = /function FakeJsRegex\(\) \{\}|[{}\/]/u;
  const quotient = value / 2 / 2;
  const escaped = "function FakeJsString() {}";
  const nested = `class FakeJsTemplate {} ${`function FakeJsNestedText() {} ${value / 2}`} class FakeJsAfterNested {}`;
  function actualAfterMasks() {
    return pattern.test(escaped) ? quotient : nested;
  }
  return
  /class FakeJsAfterReturn/.test(nested);
}

export const jsArrow = () => 1
export class JsAfterAsi {
  method() {
    return jsArrow();
  }
}
