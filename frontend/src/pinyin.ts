import { pinyin } from 'pinyin-pro'
import type { MatchPinyin } from './catalog'

export function pinyinMatcher(): MatchPinyin {
  const cache = new Map<string, string>()
  return (text, query) => {
    if (!/^[a-z]+$/.test(query) || !/\p{Script=Han}/u.test(text)) return false
    let terms = cache.get(text)
    if (!terms) {
      const parts = pinyin(text, { toneType: 'none', type: 'array', nonZh: 'removed' })
      terms = parts.join('') + ' ' + parts.map(word => word[0]).join('')
      cache.set(text, terms)
    }
    return terms.includes(query)
  }
}
