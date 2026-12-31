// Unary minus performs ToNumeric and accepts both numeric types. Negating
// twice preserves the original sign, including negative zero, with one coercion.
export function _pow(base, exponent) {
  let factor = -(-base);
  let power = -(-exponent);
  if (typeof factor !== "bigint" || typeof power !== "bigint") {
    return Math.pow(factor, power);
  }
  if (power < 0) throw new RangeError("Exponent must be non-negative");
  const one = BigInt(1);
  if (!power) return one;
  if (!factor || factor === one) return factor;
  if (factor === -one) return power & one ? factor : one;
  let result = one;
  while (power) {
    if (power & one) result *= factor;
    power >>= one;
    if (power) factor *= factor;
  }
  return result;
}
