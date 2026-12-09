// An astral character in 𐐀name occupies two UTF-16 code units and four UTF-8 bytes.
export function 𐐀name(input: string): string;
export function 𐐀name(input: number): number;
export function 𐐀name(input: string | number) {
  return input;
}

export const identity = <T,>(value: T) => value;
export const less = 1 < 2;
export const quotient = 8 / 2;
export const markup = <div>/* JSX text */</div>;

if (less) {
  console.log(quotient);
}
/\{/.test("{");

export const template = `outer ${`inner /* template text */ ${/[{}]/.test("{")}`} end`;
