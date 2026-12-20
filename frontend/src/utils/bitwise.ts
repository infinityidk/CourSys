import type { Slot } from '../bindings/Slot'

export const WEEKS = 30
export const PERIODS = 11
const DAYS = 7

export function getBitIndex(week: number, day: number, period: number): bigint {
  if (![week, day, period].every(Number.isInteger) || week < 1 || week > WEEKS ||
      day < 1 || day > DAYS || period < 1 || period > PERIODS) return -1n
  return BigInt(((week - 1) * DAYS + day - 1) * PERIODS + period - 1)
}

export function createMask(slots: readonly Slot[]): bigint {
  let mask = 0n
  for (const { weeks, day, period: [start, end] } of slots) {
    if (getBitIndex(1, day, start) < 0n || !Number.isInteger(end) || end < start || end > PERIODS) continue
    const run = (1n << BigInt(end - start + 1)) - 1n
    for (const week of weeks) {
      const index = getBitIndex(week, day, start)
      if (index >= 0n) mask |= run << index
    }
  }
  return mask
}

export function hasConflict(a: bigint, b: bigint) {
  return (a & b) !== 0n
}
