import type { Slot } from '../bindings/Slot'

export type EventItem = {
  id: string
  name: string
  teacher: string | null
  slots: Slot[]
  color: number
  label?: string
}

type Lesson = { item: EventItem, slot: Slot }
type Cluster = { day: number, start: number, end: number, lessons: Lesson[] }

// In an all-weeks view the same cell can contain different courses. Stack
// overlapping ranges so each entry remains visible and individually clickable.
export function weekLayout(items: EventItem[], week: number) {
  const lessons = items.flatMap(item => item.slots
    .filter(slot => !week || slot.weeks.includes(week)).map(slot => ({ slot, item })))
  lessons.sort(({ slot: a }, { slot: b }) => a.day - b.day || a.period[0] - b.period[0] || a.period[1] - b.period[1])
  const clusters: Cluster[] = []
  for (const lesson of lessons) {
    const { day, period: [start, end] } = lesson.slot
    const previous = clusters.at(-1)
    if (previous && previous.day === day && start <= previous.end) {
      previous.end = Math.max(previous.end, end)
      previous.lessons.push(lesson)
    } else clusters.push({ day, start, end, lessons: [lesson] })
  }
  return clusters
}
