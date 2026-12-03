// The binding is already known, but its function kind waits for the arrow.
const before = 1;
const longArrow = <Parameter,>(value: Parameter): Parameter => value;
const after = 2;
