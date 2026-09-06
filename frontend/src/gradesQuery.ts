import type { GradeResponse } from './bindings/GradeResponse'
import type { GradesResponse } from './bindings/GradesResponse'
import { api } from './api'

export function gradesQueryOptions(level: string | undefined) {
  return {
    queryKey: ['grades', level] as const,
    queryFn: async (): Promise<GradesResponse> => (await api.get(`/grades?level=${level}`)).data,
    enabled: Boolean(level),
  }
}

export function getPassedCourseCodes(
  grades: readonly Pick<GradeResponse, 'code' | 'grade'>[] | undefined,
): Set<string> {
  return new Set(grades?.filter(grade => grade.grade !== 'F').map(grade => grade.code) ?? [])
}
