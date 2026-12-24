// Independent, same-origin course pages in the private member view. Keep
// browser sign-in inside NCES. Only read the rendered cards after sign-in.
((expected, key, account) => {
  const url = new URL(expected)
  if (location.origin !== url.origin) return { error: 'login' }
  const state = account(document)
  if (!state) return null
  if (state !== 'member') return { error: state }
  let frame = document.getElementById(key)
  if (!frame) {
    frame = document.createElement('iframe')
    frame.id = key
    frame.src = expected
    frame.inert = true
    frame.style.cssText = 'position:fixed;left:-2000px;top:0;width:1280px;height:960px;border:0'
    document.body.appendChild(frame)
    // A cancelled request no longer polls the view.
    setTimeout(() => frame.remove(), 20000)
    return null
  }
  const read = doc => {
    if (!doc || doc.location.href === 'about:blank') return null
    if (doc.location.pathname.startsWith('/signin')) return { error: 'login' }
    const alert = doc.querySelector('main .ant-alert-error')
    if (/429|too many requests|请求过于频繁|访问过于频繁/i.test(doc.title + (alert?.innerText || ''))) {
      return { error: 'limited' }
    }
    const state = account(doc)
    if (!state) return null
    if (state !== 'member') return { error: state }
    if (doc.location.href !== expected) return { error: 'failed' }
    const root = doc.querySelector('main')
    if (!root || root.querySelector('.ant-spin-spinning')) return null
    if (alert) return { error: 'failed' }
    const text = (el, selector) => el.querySelector(selector)?.innerText.trim() || ''
    const number = s => {
      const value = s.match(/\d+(?:\.\d+)?/)
      return value ? Number(value[0]) : null
    }
    const more = !!root.querySelector('.pager .ant-pagination-next:not(.ant-pagination-disabled)')
    if (['/search', '/courses'].includes(doc.location.pathname.replace(/\/$/, ''))) {
      const rows = Array.from(root.querySelectorAll('a.course-list-row'))
      if (!rows.length && !root.querySelector('.ant-empty')) return null
      return { more, items: rows.map(el => {
        const rating = text(el, '.course-card-rating')
        const metrics = Array.from(el.querySelectorAll('.course-card-metric-head'), n => number(n.innerText))
        return {
          id: Number(el.pathname.split('/')[2]), name: text(el, '.course-card-title'),
          course_code: text(el, '.course-card-heading .ant-tag'), teacher_names: text(el, '.muted-line'),
          difficulty_score: metrics[0], homework_score: metrics[1], grading_score: metrics[2], gain_score: metrics[3],
          rate_average: number(rating.split('(')[0]), review_count: number(rating.split('(')[1] || '') || 0,
        }
      }) }
    }
    const course_code = text(root, '.page-title .ant-tag')
    const cards = Array.from(root.querySelectorAll('.item-list .review-card[id^="review-"]'))
    if (!course_code || (!cards.length && !root.querySelector('.ant-tabs .ant-empty'))) return null
    const teacher_names = text(root, '.page-title .ant-space-item:nth-child(3)')
    return { course_code, more, items: cards.map(el => {
      const hidden = /隐藏|屏蔽/.test(text(el, '.review-status-tags'))
      const body = hidden ? '' : text(el, '.html-content-body')
      const metrics = Array.from(el.querySelectorAll('.review-metric-value'), n => n.innerText.trim())
      return {
        id: Number(el.id.slice(7)), course: { course_code, teacher_names },
        rate: number(text(el, '.rating-value')), term_display: text(el, '.review-term-tag'),
        difficulty_display: metrics[0], homework_display: metrics[1], grading_display: metrics[2], gain_display: metrics[3],
        content: body, is_hidden: hidden, is_blocked: false,
        only_visible_to_student: false,
      }
    }) }
  }
  const page = read(frame.contentDocument)
  if (page && page.error !== 'login') frame.remove()
  return page
})
