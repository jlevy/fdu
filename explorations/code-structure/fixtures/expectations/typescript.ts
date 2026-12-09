// Overloads fold; named local functions survive, while local arrows do not.
export function 𐐀name(value: string): string;
export function 𐐀name(value: number): number;
export function 𐐀name(value: string | number) {
  function inner() {
    return 1;
  }
  const local = () => inner();
  return value;
}

export const arrow = (value: number) => value;
export const count = 1;
