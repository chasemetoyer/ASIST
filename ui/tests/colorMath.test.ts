// U1.1: the color math checked against published data before any token is scored
// (docs/U1-1-COLOR-TEST.md §1 and §6).
import { test } from "node:test";
import assert from "node:assert/strict";
import { ciede2000, contrast, hexToRgb, inGamut, linearToLab, linearToOklch, luminance, MACHADO_2009, oklchToLinear, rgbToLab, simulateLinear } from "./colorMath.ts";

// Sharma, Wu and Dalal (2005), "The CIEDE2000 Color-Difference Formula: Implementation Notes,
// Supplementary Test Data, and Mathematical Observations", Table 1: L1 a1 b1 L2 a2 b2 ΔE00. Taken
// from scikit-image's copy (tests/skimage/color/ciede2000_test_data.txt).
const SHARMA_2005: [number, number, number, number, number, number, number][] = [
  [50.0, 2.6772, -79.7751, 50.0, 0.0, -82.7485, 2.0425],
  [50.0, 3.1571, -77.2803, 50.0, 0.0, -82.7485, 2.8615],
  [50.0, 2.8361, -74.02, 50.0, 0.0, -82.7485, 3.4412],
  [50.0, -1.3802, -84.2814, 50.0, 0.0, -82.7485, 1.0],
  [50.0, -1.1848, -84.8006, 50.0, 0.0, -82.7485, 1.0],
  [50.0, -0.9009, -85.5211, 50.0, 0.0, -82.7485, 1.0],
  [50.0, 0.0, 0.0, 50.0, -1.0, 2.0, 2.3669],
  [50.0, -1.0, 2.0, 50.0, 0.0, 0.0, 2.3669],
  [50.0, 2.49, -0.001, 50.0, -2.49, 0.0009, 7.1792],
  [50.0, 2.49, -0.001, 50.0, -2.49, 0.001, 7.1792],
  [50.0, 2.49, -0.001, 50.0, -2.49, 0.0011, 7.2195],
  [50.0, 2.49, -0.001, 50.0, -2.49, 0.0012, 7.2195],
  [50.0, -0.001, 2.49, 50.0, 0.0009, -2.49, 4.8045],
  [50.0, -0.001, 2.49, 50.0, 0.001, -2.49, 4.8045],
  [50.0, -0.001, 2.49, 50.0, 0.0011, -2.49, 4.7461],
  [50.0, 2.5, 0.0, 50.0, 0.0, -2.5, 4.3065],
  [50.0, 2.5, 0.0, 73.0, 25.0, -18.0, 27.1492],
  [50.0, 2.5, 0.0, 61.0, -5.0, 29.0, 22.8977],
  [50.0, 2.5, 0.0, 56.0, -27.0, -3.0, 31.903],
  [50.0, 2.5, 0.0, 58.0, 24.0, 15.0, 19.4535],
  [50.0, 2.5, 0.0, 50.0, 3.1736, 0.5854, 1.0],
  [50.0, 2.5, 0.0, 50.0, 3.2972, 0.0, 1.0],
  [50.0, 2.5, 0.0, 50.0, 1.8634, 0.5757, 1.0],
  [50.0, 2.5, 0.0, 50.0, 3.2592, 0.335, 1.0],
  [60.2574, -34.0099, 36.2677, 60.4626, -34.1751, 39.4387, 1.2644],
  [63.0109, -31.0961, -5.8663, 62.8187, -29.7946, -4.0864, 1.263],
  [61.2901, 3.7196, -5.3901, 61.4292, 2.248, -4.962, 1.8731],
  [35.0831, -44.1164, 3.7933, 35.0232, -40.0716, 1.5901, 1.8645],
  [22.7233, 20.0904, -46.694, 23.0331, 14.973, -42.5619, 2.0373],
  [36.4612, 47.858, 18.3852, 36.2715, 50.5065, 21.2231, 1.4146],
  [90.8027, -2.0831, 1.441, 91.1528, -1.6435, 0.0447, 1.4441],
  [90.9257, -0.5406, -0.9208, 88.6381, -0.8985, -0.7239, 1.5381],
  [6.7747, -0.2908, -2.4247, 5.8714, -0.0985, -2.2286, 0.6377],
  [2.0776, 0.0795, -1.135, 0.9033, -0.0636, -0.5514, 0.9082],
];

test("CIEDE2000 matches all 34 of Sharma et al.'s published pairs to four decimals", () => {
  SHARMA_2005.forEach(([L1, a1, b1, L2, a2, b2, want], i) => {
    const got = ciede2000([L1, a1, b1], [L2, a2, b2]);
    assert.ok(Math.abs(got - want) < 5e-5, `pair ${i + 1}: ${got.toFixed(6)}, published ${want}`);
  });
});

test("Machado's severity-1.0 matrices keep white white and black black", () => {
  for (const [name, m] of Object.entries(MACHADO_2009)) {
    for (const row of m) assert.ok(Math.abs(row[0] + row[1] + row[2] - 1) < 1e-5, `${name}: a row sums to ${row[0] + row[1] + row[2]}`);
  }
  for (const v of ["protanopia", "deuteranopia", "tritanopia"] as const) {
    assert.deepEqual(simulateLinear([1, 1, 1], v).map((c) => +c.toFixed(4)), [1, 1, 1]);
    assert.deepEqual(simulateLinear([0, 0, 0], v), [0, 0, 0]);
  }
});

test("Machado's simulation makes red and green alike for protanopes and deuteranopes, not tritanopes", () => {
  const red = hexToRgb("#d32f2f"), green = hexToRgb("#388e3c");
  const d = (v: "protanopia" | "deuteranopia" | "tritanopia") => ciede2000(linearToLab(simulateLinear(red, v)), linearToLab(simulateLinear(green, v)));
  const normal = ciede2000(rgbToLab(red), rgbToLab(green));
  assert.ok(d("protanopia") < normal / 2 && d("deuteranopia") < normal / 2, `protan ${d("protanopia")}, deutan ${d("deuteranopia")}, normal ${normal}`);
  assert.ok(d("tritanopia") > normal / 2, `tritan ${d("tritanopia")}`);
});

test("WCAG contrast matches its known values", () => {
  assert.equal(+contrast(hexToRgb("#000"), hexToRgb("#fff")).toFixed(2), 21);
  assert.equal(+contrast(hexToRgb("#767676"), hexToRgb("#fff")).toFixed(2), 4.54);
  assert.equal(+contrast(hexToRgb("#fff"), hexToRgb("#fff")).toFixed(2), 1);
  // The transfer function's linear segment, for channels at or below 0.04045 (IEC 61966-2-1).
  assert.ok(Math.abs(luminance(hexToRgb("#010101")) - 1 / 255 / 12.92) < 1e-12);
  assert.ok(Math.abs(luminance(hexToRgb("#0a0a0a")) - 10 / 255 / 12.92) < 1e-12);
});

test("sRGB white is L* 100 under D65, and OKLCH round-trips", () => {
  const [L, a, b] = rgbToLab([1, 1, 1]);
  assert.ok(Math.abs(L - 100) < 0.01 && Math.abs(a) < 0.01 && Math.abs(b) < 0.01, `${L} ${a} ${b}`);
  for (const [l, c, h] of [[0.76, 0.11, 10], [0.52, 0.12, 140], [0.6, 0.15, 260]]) {
    const lin = oklchToLinear(l, c, h);
    assert.ok(inGamut(lin));
    const [l2, c2, h2] = linearToOklch(lin);
    assert.ok(Math.abs(l2 - l) < 1e-6 && Math.abs(c2 - c) < 1e-6 && Math.abs(h2 - h) < 1e-4, `${l2} ${c2} ${h2}`);
  }
});
