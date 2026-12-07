// The color wheel of a color control (WP-U12, design/v2/spec.md section 22.19, question 3): 24
// hues in steps of 15 degrees and 6 rings of lightness (full saturation), with White in the
// middle. Each cell is a shape of straight lines. The arrow keys move on the wheel: Left and
// Right change the hue, Up goes to a lighter ring and Down to a darker ring.

/** The hues of the wheel: 24 steps of 15 degrees, red at the top. */
export const HUES = 24;
/** The lightness of each ring in percent, from the middle (lightest) to the edge. */
export const RINGS = [90, 80, 70, 60, 50, 40];
/** The radius of the white middle and the width of a ring, as parts of the wheel radius. */
const MIDDLE = 0.16;
const RING = (1 - MIDDLE) / RINGS.length;

/** A place on the wheel: a hue (0 to 23) and a ring (0 to 5), or the white middle (`ring` -1). */
export interface WheelCell {
  hue: number;
  ring: number;
}

/** `#RRGGBB` of hue `h` (degrees), saturation `s` and lightness `l` (0 to 1). */
export function hslHex(h: number, s: number, l: number): string {
  const a = s * Math.min(l, 1 - l);
  const part = (n: number) => {
    const k = (n + h / 30) % 12;
    const value = l - a * Math.max(-1, Math.min(k - 3, 9 - k, 1));
    return Math.round(value * 255)
      .toString(16)
      .padStart(2, "0");
  };
  return `#${part(0)}${part(8)}${part(4)}`.toUpperCase();
}

/** The color of a cell. */
export function cellColor(cell: WheelCell): string {
  return cell.ring < 0 ? "#FFFFFF" : hslHex(cell.hue * (360 / HUES), 1, RINGS[cell.ring] / 100);
}

/** The cell whose color is `hex`, or `null` when no cell has it (a color of a swatch or of the hex field). */
export function cellOf(hex: string): WheelCell | null {
  const wanted = hex.toUpperCase();
  if (wanted === "#FFFFFF") return { hue: 0, ring: -1 };
  for (let ring = 0; ring < RINGS.length; ring += 1) {
    for (let hue = 0; hue < HUES; hue += 1) if (cellColor({ hue, ring }) === wanted) return { hue, ring };
  }
  return null;
}

/** The cell nearest to `hex` (by hue and lightness): the start of the arrow keys for a color that no cell has. */
export function nearestCell(hex: string): WheelCell {
  const exact = cellOf(hex);
  if (exact) return exact;
  const [r, g, b] = [1, 3, 5].map((i) => parseInt(hex.slice(i, i + 2), 16) / 255);
  const max = Math.max(r, g, b);
  const min = Math.min(r, g, b);
  const light = (max + min) / 2;
  if (max - min < 0.08) return light > 0.85 ? { hue: 0, ring: -1 } : { hue: 0, ring: RINGS.length - 1 };
  const d = max - min;
  const h = max === r ? ((g - b) / d + 6) % 6 : max === g ? (b - r) / d + 2 : (r - g) / d + 4;
  const ring = RINGS.reduce((best, value, index) => (Math.abs(value / 100 - light) < Math.abs(RINGS[best] / 100 - light) ? index : best), 0);
  return { hue: Math.round(h * 60 / (360 / HUES)) % HUES, ring };
}

/** The cell after an arrow key: Left and Right turn the hue (`steps` at a time), Up goes to the lighter ring, Down to the darker ring. */
export function moveCell(cell: WheelCell, key: string, steps = 1): WheelCell | null {
  if (key === "ArrowLeft" || key === "ArrowRight") {
    if (cell.ring < 0) return null;
    const delta = key === "ArrowRight" ? steps : -steps;
    return { hue: (((cell.hue + delta) % HUES) + HUES) % HUES, ring: cell.ring };
  }
  if (key === "ArrowUp") return cell.ring < 0 ? null : { hue: cell.hue, ring: cell.ring - 1 };
  if (key === "ArrowDown") return cell.ring >= RINGS.length - 1 ? null : { hue: cell.hue, ring: cell.ring + 1 };
  return null;
}

/** A point at `radius` (a part of the wheel radius) and `angle` (degrees, 0 at the top, clockwise) in a box of 100 x 100. */
function point(radius: number, angle: number): string {
  const rad = (angle * Math.PI) / 180;
  const round = (n: number) => Math.round(n * 100) / 100;
  return `${round(50 + 50 * radius * Math.sin(rad))} ${round(50 - 50 * radius * Math.cos(rad))}`;
}

/** The shape of a cell in a box of 100 x 100: straight lines only (M, L and Z). */
export function cellPath(cell: WheelCell): string {
  const step = 360 / HUES;
  if (cell.ring < 0) {
    const corners = Array.from({ length: HUES }, (_, i) => point(MIDDLE, (i - 0.5) * step));
    return `M${corners.join("L")}Z`;
  }
  const inner = MIDDLE + RING * cell.ring;
  const outer = inner + RING;
  const from = (cell.hue - 0.5) * step;
  const to = (cell.hue + 0.5) * step;
  return `M${point(inner, from)}L${point(outer, from)}L${point(outer, to)}L${point(inner, to)}Z`;
}

/** Each cell of the wheel: the white middle, then each ring from the middle out. */
export const CELLS: WheelCell[] = [{ hue: 0, ring: -1 }, ...RINGS.flatMap((_, ring) => Array.from({ length: HUES }, (_, hue) => ({ hue, ring })))];

/** The words of a cell for a screen reader and for the data line: the hue in degrees and the lightness. */
export function cellText(cell: WheelCell): string {
  return cell.ring < 0 ? "White" : `Hue ${cell.hue * (360 / HUES)} · ${RINGS[cell.ring]}%`;
}
