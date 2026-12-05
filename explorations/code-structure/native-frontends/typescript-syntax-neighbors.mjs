// Hold the disputed syntax next to both valid declarations and independent errors.
const cases = [
  ["binding", "uninitialized", "const pending: number;"],
  ["binding", "definite", "const pending!: number;"],
  ["binding", "nested-three-clause", "for (const pending: number; condition;) { const local: number; }"],
  ["binding", "for-of", "for (const value of values) {}"],
  ["binding", "object-pattern", "const { value };"],
  ["binding", "array-pattern", "const [value];"],
  ["binding", "three-clause-object-pattern", "for (const { value }; condition;) {}"],
  ["binding", "unrelated-initializer-error", "const pending: number;\nconst broken: number = ;"],
  ["binding", "unrelated-using-diagnostic", "const pending: number;\nusing misplaced;"],
  ["index", "await-class", "class Indexed { [await: string]: number }"],
  ["index", "await-interface", "interface Indexed { [await: string]: number }"],
  ["index", "escaped-await-interface", String.raw`interface Indexed { [aw\u0061it: string]: number }`],
  ["index", "unrelated-await-binding", "type Indexed = { [await: string]: number };\nconst await = 1;"],
  ["index", "unrelated-member-type-error", "interface Indexed { [await: string]: number; broken: ; }"],
  ["index", "await-in-async-function", "interface Indexed { [await: string]: number }\nasync function work() { const await = 1; }"],
  ["constructor", "bare-escaped", String.raw`class Candidate { constr\u0075ctor() {} }`],
  ["constructor", "static-bare-escaped", String.raw`class Candidate { static constr\u{75}ctor() {} }`],
  ["constructor", "overload-escaped", String.raw`class Candidate { constr\u0075ctor(value: number); constructor(value: number) {} }`],
  ["constructor", "escaped-getter", String.raw`class Candidate { get constr\u0075ctor() { return 1; } }`],
  ["constructor", "escaped-setter", String.raw`class Candidate { set constr\u0075ctor(value: number) {} }`],
  ["constructor", "static-escaped-getter", String.raw`class Candidate { static get constr\u0075ctor() { return 1; } }`],
  ["constructor", "static-escaped-setter", String.raw`class Candidate { static set constr\u0075ctor(value: number) {} }`],
  ["constructor", "escaped-generator", String.raw`class Candidate { *constr\u0075ctor() {} }`],
  ["constructor", "static-escaped-async-generator", String.raw`class Candidate { static async *constr\u0075ctor() {} }`],
  ["constructor", "quoted-escaped", String.raw`class Candidate { 'constr\u0075ctor'() {} }`],
  ["constructor", "computed-string-escaped", String.raw`class Candidate { ['constr\u0075ctor']() {} }`],
  ["constructor", "computed-identifier-escaped", String.raw`class Candidate { [constr\u0075ctor]() {} }`],
  ["constructor", "escaped-field", String.raw`class Candidate { constr\u0075ctor = 1; }`],
  ["constructor", "static-escaped-field", String.raw`class Candidate { static constr\u0075ctor = 1; }`],
  ["constructor", "object-and-interface-key", String.raw`const object = { constr\u0075ctor() {} }; interface Ordinary { constr\u0075ctor(): void; }`],
  ["constructor", "unrelated-key-and-string", String.raw`class Candidate { \u006dethod() {} } const key = 'constr\u0075ctor';`],
  ["combined", "index-and-uninitialized", "interface Indexed { [await: string]: number }\nconst pending: number;"],
  ["combined", "index-const-and-escaped-constructor", String.raw`interface Indexed { [await: string]: number }
const pending: number;
class Candidate { static constr\u0075ctor() {} }`],
  ["combined", "index-const-and-unrelated-syntax-error", "interface Indexed { [await: string]: number }\nconst pending: number;\nfunction unresolved("],
];

const contexts = [
  { id: "implicit", filename: "neighbor.ts", eol: "\n", header: "" },
  { id: "explicit-bom-crlf", filename: "neighbor.ts", eol: "\r\n", header: "\ufeff", module: "export {};" },
  { id: "esm", filename: "neighbor.mts", eol: "\n", header: "" },
  { id: "commonjs", filename: "neighbor.cts", eol: "\r\n", header: "" },
  { id: "declaration-bom", filename: "neighbor.d.ts", eol: "\n", header: "\ufeff" },
];

export const neighborRegistration = {
  fixtureManifestSha256: "df177dc66841cbe1313f8f89926bd627af3b28eb9f801eb9bed0f65325242ac1",
  oracle: { files: 170, admitted: 125, refused: 45, entities: 465, acceptedZeroFiles: 0,
    byKind: { class: 55, enum: 125, function: 5, interface: 150, type_alias: 130 } },
};

export function syntaxNeighborFixtures() {
  return contexts.flatMap(({ id: context, filename, eol, header, module }) => cases.map(([family, name, tail]) => ({
    id: [family, name, context].join("/"), family, context, filename,
    source: header + [
      "// 🦀 Independent byte offsets",
      ...(module ? [module] : []),
      "interface Prior { p: number } enum PriorEnum { A }",
      ...tail.split("\n"),
      "type After = number;",
      "",
    ].join(eol),
  })));
}
