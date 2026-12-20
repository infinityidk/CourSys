import type { Course } from './bindings/Course'
import type { CartOption } from './planner'
import type { TeacherMark } from './bindings/TeacherMark'

export type Marks = ReadonlySet<string>

export function names(teacher: string | null) {
  return teacher?.split(/[、，,；;\n]/).map(n => n.trim()).filter(n => n && n !== '待定' && n !== '教师待定') ?? []
}

export function teachersOf(course: Course) {
  const lecturers = course.classes.flatMap(s => names(s.teacher))
  const assistants = course.classes.flatMap(s => s.groups.flatMap(g => names(g.teacher)))
  return Array.from(new Set([...lecturers, ...assistants]))
}

export const markKey = (code: string, name: string) => code.trim().toUpperCase() + '\0' + name.normalize('NFKC').trim().toLowerCase()

export function indexMarks(list: TeacherMark[]) {
  return new Set(list.map(m => markKey(m.code, m.teacher)))
}

export function marked(marks: Marks | undefined, code: string, ...teachers: (string | null)[]) {
  return !!marks?.size && teachers.some(t => names(t).some(n => marks.has(markKey(code,n))))
}

export function skipOption(marks: Marks, option: CartOption) {
  return marked(marks, option.code, option.classTeacher, option.groupTeacher)
}
