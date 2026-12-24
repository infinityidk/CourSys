import { createContext, useContext, useMemo } from 'react'
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import { get, post } from './api'
import type { TeacherMark } from './bindings/TeacherMark'
import { indexMarks, markKey } from './marks'

const queryKey = ['teacher-marks']
const empty: TeacherMark[] = []

export function useTeacherMarks() {
  const cache = useQueryClient()
  const query = useQuery({
    queryKey, staleTime: Infinity,
    queryFn: ({ signal }) => get<TeacherMark[]>('/marks', signal),
  })
  const list = query.data ?? empty
  const index = useMemo(() => indexMarks(list), [list])
  const save = useMutation({
    mutationFn: async (item: TeacherMark): Promise<TeacherMark[]> => {
      const key = markKey(item.code,item.teacher)
      const previous = list.find(m => markKey(m.code,m.teacher) === key)
      return (await post('/marks', { ...(previous ?? item), marked: !previous })).json()
    },
    onSuccess: data => cache.setQueryData(queryKey, data),
  })
  return {
    list, index, toggle: save.mutate, loading: query.isPending, busy: !query.isSuccess || save.isPending,
    error: query.error ?? save.error, retry: query.isError ? query.refetch : undefined,
  }
}

export const MarkContext = createContext<ReturnType<typeof useTeacherMarks> | null>(null)

export function useMarks() {
  return useContext(MarkContext)!
}
