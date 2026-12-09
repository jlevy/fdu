// Keep a fixed grid of source roles and filenames so parser disagreements
// can be replayed without selecting inputs after observing each backend.
const prefix = "interface Prior { p: number } enum PriorE { A }\n";
const filenames = ["context.ts", "context.tsx", "context.cts", "context.mts", "context.d.ts"];

function bindingCases() {
  const cases = [];
  for (const binding of ["let", "var", "const"]) {
    for (const marker of ["", "!"]) {
      const declaration = binding + " value" + marker + ": T";
      const forms = {
        "for-of": "for (" + declaration + " of entries) {}",
        "for-in": "for (" + declaration + " in entries) {}",
        "three-clause": "for (" + declaration + "; condition; step()) {}",
        "statement": declaration + ";",
      };
      for (const [form, expression] of Object.entries(forms)) {
        const spelling = marker ? "definite" : "ordinary";
        cases.push({ id: [binding, spelling, form].join("-"), expression });
      }
    }
  }
  return cases;
}

function constructorCases() {
  const escaped = "construc\\u0074or";
  const cases = {
    "bare": "class C { constructor(public x: T) {} }",
    "escaped": "class C { " + escaped + "(public x: T) {} }",
    "escaped-ordinary-param": "class C { " + escaped + "(x: T) {} }",
    "quoted": 'class C { "constructor"(x: T) {} }',
    "quoted-escaped": 'class C { "' + escaped + '"(x: T) {} }',
    "computed-escaped": 'class C { ["' + escaped + '"](x: T) {} }',
    "static-escaped": "class C { static " + escaped + "(x: T) {} }",
    "method": "class C { other(x: T) {} }",
    "unrelated-escape": "class C { oth\\u0065r(x: T) {} }",
  };
  return Object.entries(cases).map(([id, expression]) => ({ id, expression }));
}

function indexCases() {
  const names = ["default", "in", "export", "const", "await", "yield", "readonly", "constructor", "public", "key"];
  const cases = [];
  for (const name of names) {
    const signature = "[" + name + ": string]: number";
    const roles = {
      "class": "class C { " + signature + " }",
      "class-expression": "const value = class { " + signature + " };",
      "interface": "interface C { " + signature + " }",
      "type-literal": "type C = { " + signature + " };",
    };
    for (const [role, expression] of Object.entries(roles)) {
      cases.push({ id: role + "-" + name, expression });
    }
  }
  return cases;
}

export function syntaxContextFixtures() {
  const families = [
    ["binding", bindingCases()],
    ["constructor", constructorCases()],
    ["index", indexCases()],
  ];
  const fixtures = [];
  for (const filename of filenames) {
    for (const [family, cases] of families) {
      for (const { id, expression } of cases) {
        fixtures.push({
          id: [family, id, filename].join("/"),
          family,
          filename,
          source: prefix + expression,
        });
      }
    }
  }
  return fixtures;
}
