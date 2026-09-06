import { useRef } from 'react'
import { formatSemester, isValidSemester } from './utils/format'

type SemesterSelectorProps = {
  id: string
  value: string
  suggestions: string[]
  onSelect: (semester: string) => boolean
}

export default function SemesterSelector({ id, value, suggestions, onSelect }: SemesterSelectorProps) {
  const inputRef = useRef<HTMLInputElement>(null)
  const listId = `${id}-suggestions`

  return (
    <form
      className="flex items-center gap-2"
      onSubmit={event => {
        event.preventDefault()
        const input = inputRef.current
        if (!input) return
        const semester = input.value.trim()
        if (!isValidSemester(semester)) {
          input.setCustomValidity('请输入连续学年的学期代码，例如 2026-20271；学期仅可为 1、2 或 3。')
          input.reportValidity()
          return
        }
        input.setCustomValidity('')
        if (semester !== value && !onSelect(semester)) input.value = value
      }}
    >
      <input
        key={value}
        ref={inputRef}
        defaultValue={value}
        list={listId}
        required
        aria-label="学期代码"
        title={value && isValidSemester(value) ? formatSemester(value) : '学期代码'}
        onInput={event => event.currentTarget.setCustomValidity('')}
        className="w-36 bg-zinc-900 border border-zinc-800 rounded-2xl px-4 py-3 text-xs font-black text-white hover:text-zinc-300 outline-none focus:border-blue-500 transition-all"
      />
      <datalist id={listId}>
        {suggestions.map(semester => (
          <option key={semester} value={semester}>{formatSemester(semester)}</option>
        ))}
      </datalist>
      <button
        type="submit"
        className="px-3 py-3 rounded-2xl bg-zinc-900 border border-zinc-800 text-[10px] font-black text-zinc-400 hover:text-white hover:border-zinc-600 transition-all"
      >
        应用
      </button>
    </form>
  )
}
