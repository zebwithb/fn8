// The keys that move the playhead to a mark of the timeline of the editor: N and Shift+N for the
// highlights (design/v2/spec.md section 20.7), B and Shift+B for the presses of the mark key (WP-MD6).

/**
 * The time of the first mark after `playheadMs` (`step` 1) or of the last mark before it (`step` -1), or
 * `undefined` when there is none. A mark within 1 ms of the playhead counts as the playhead itself, so a
 * second press goes on to the next mark. `times` can be in any order.
 */
export function stepMark(times: readonly number[], playheadMs: number, step: 1 | -1): number | undefined {
  const sorted = [...times].sort((a, b) => a - b);
  return step > 0 ? sorted.find((ms) => ms > playheadMs + 1) : sorted.findLast((ms) => ms < playheadMs - 1);
}
