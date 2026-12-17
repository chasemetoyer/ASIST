// U1.2: a mean's 95% interval for the chart kit (pure, for `node --test`).

/** t's 0.975 quantile for 1 to 30 degrees of freedom; beyond, the normal's 1.96. */
const T975 = [12.706, 4.303, 3.182, 2.776, 2.571, 2.447, 2.365, 2.306, 2.262, 2.228, 2.201, 2.179, 2.16, 2.145, 2.131, 2.12, 2.11, 2.101, 2.093, 2.086, 2.08, 2.074, 2.069, 2.064, 2.06, 2.056, 2.052, 2.048, 2.045, 2.042];

/** mean ± t(0.975, n−1) · s / √n, with s the sample standard deviation; null under two values. */
export function interval95(values: number[]): { lo: number; hi: number } | null {
  const n = values.length;
  if (n < 2) return null;
  const mean = values.reduce((a, b) => a + b, 0) / n;
  const sd = Math.sqrt(values.reduce((a, v) => a + (v - mean) ** 2, 0) / (n - 1));
  const t = n - 1 <= T975.length ? T975[n - 2] : 1.96;
  const half = (t * sd) / Math.sqrt(n);
  return { lo: mean - half, hi: mean + half };
}
