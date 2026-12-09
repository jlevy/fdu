// 保留 UTF-16 specifiers 🦀 and their original UTF-8 source ranges.
async function load() {
  return import(("./left\uD800😀\uDC00-tail.js"));
}
const ordinary = import("./literal\\ud800.js");
