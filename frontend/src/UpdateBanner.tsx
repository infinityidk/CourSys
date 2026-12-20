import { useEffect, useState } from 'react'
import { ArrowUpCircle } from 'lucide-react'

function newer(tag: string, current: string) {
  const version = tag.replace(/^v/, '').split('.').map(Number)
  const local = current.split('.').map(Number)
  const first = version.findIndex((n, i) => n !== local[i])
  return first !== -1 && version[first] > (local[first] ?? 0)
}

export default function UpdateBanner() {
  const [tag, setTag] = useState('')
  useEffect(() => {
    if (import.meta.env.DEV) return
    const controller = new AbortController()
    const timer = setTimeout(() => controller.abort(), 5000)
    fetch('https://api.github.com/repos/infinityidk/CourSys/releases/latest', { signal: controller.signal })
      .then(res => res.ok ? res.json() : null)
      .then(data => {
        if (data?.tag_name && newer(data.tag_name, import.meta.env.APP_VERSION)) setTag(data.tag_name)
      })
      .catch(() => {})
      .finally(() => clearTimeout(timer))
    return () => { clearTimeout(timer); controller.abort() }
  }, [])
  return tag && <a className="icon-btn" href="https://github.com/infinityidk/CourSys/releases/latest"
    title={'更新至 ' + tag} aria-label={'更新至 ' + tag} target="_blank" rel="noreferrer"><ArrowUpCircle /></a>
}
