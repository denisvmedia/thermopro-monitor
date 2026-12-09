// The differences between two parity scenes, as "path: want ≠ got" lines.
// Numbers are equal within 1e-6: both sides round to 4 decimals.
export function diff(want, got, path = "") {
  if (typeof want === "number" && typeof got === "number") return Math.abs(want - got) <= 1e-6 ? [] : [`${path}: ${want} ≠ ${got}`];
  if (Array.isArray(want) && Array.isArray(got)) {
    if (want.length !== got.length) return [`${path}: ${want.length} items ≠ ${got.length} items`];
    return want.flatMap((w, i) => diff(w, got[i], `${path}[${i}]`));
  }
  if (want && got && typeof want === "object" && typeof got === "object" && !Array.isArray(want) && !Array.isArray(got)) {
    const keys = [...new Set([...Object.keys(want), ...Object.keys(got)])].sort();
    return keys.flatMap((k) => (k in want && k in got ? diff(want[k], got[k], `${path}.${k}`) : [`${path}.${k}: ${k in want ? "missing" : "unexpected"}`]));
  }
  return JSON.stringify(want) === JSON.stringify(got) ? [] : [`${path}: ${JSON.stringify(want)} ≠ ${JSON.stringify(got)}`];
}
