/** A size token's length in CSS pixels as the window draws it now; a token that is not a length is a broken stylesheet, and throws. */
export function tokenPx(name: string): number {
  const value = Number.parseFloat(getComputedStyle(document.documentElement).getPropertyValue(name));
  if (!Number.isFinite(value)) throw new Error(`token ${name} is not a length`);
  return value;
}
