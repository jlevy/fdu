// Generic arrows versus comparison, satisfies, abstract methods, and JSX masks.
export const identity = <T,>(value: T): T => value;
export const less = 1 < 2;
export const checked = { value: 1 } satisfies { value: number };

export abstract class TsContainer {
  abstract render(): unknown;
  view() {
    const element = <section title="class FakeTsAttribute {}">
      function FakeTsText() {}
      {`class FakeTsTemplate {} ${identity(1)}`}
    </section>;
    function genuineAfterJsx() {
      return element;
    }
    return genuineAfterJsx();
  }
}
