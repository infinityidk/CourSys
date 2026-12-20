// Synthetic data for the local browser test. No TIS credentials or network.
const slot = (day, start, room, parity) => ({
  day, period: [start, Math.min(start + 1, 11)], room,
  weeks: Array.from({ length: 16 }, (_, i) => i + 1).filter(w => !parity || w % 2 === parity % 2),
})

const counts = {
  undergraduate_number: '37', undergraduate_capacity_number: '34', undergraduate_capacity: '40',
  graduate_number: '3', graduate_capacity_number: '3', graduate_capacity: '10',
  male_number: '19', male_capacity_number: '17', female_number: '21', female_capacity_number: '20', seats: '54',
}

const data = [
  ['CS203', '数据结构与算法分析', '计算机科学与工程系', '张老师', '4', [slot(1,1,'一教 203'), slot(3,5,'智华楼 302')]],
  ['MA213', '概率论与数理统计', '数学系', '陈老师', '3', [slot(1,3,'一教 102'), slot(4,7,'一教 211')]],
  ['PHY105', '大学物理实验', '物理系', '吴老师', '2', [slot(2,5,'实验楼 312',1)]],
  ['GE102', '中国现代文学选读', '人文科学中心', '林老师', '2', [slot(2,5,'二教 106',2), slot(1,9,'一教 103')]],
  ['CS205', 'C/C++ 程序设计', '计算机科学与工程系', '苏老师', '3', [slot(2,3,'智华楼 405'),slot(5,1,'智华楼 405')]],
  ['PE103', '体育与健康（羽毛球）', '体育中心', '赵老师', '1', [slot(4,3,'体育馆')]],
  ['EE104', '电路基础', '电子与电气工程系', '许老师', '3', [slot(3,9,'一教 301')]],
  ['BIO102', '生命科学概论', '生命科学学院', '徐老师', '3', [slot(5,7,'理学院 102')]],
  ['CS302', '操作系统', '计算机科学与工程系', '方老师', '3', [slot(1,7,'一教 201')]],
  ['MA212', '数学分析 II', '数学系', '梁老师', '4', [slot(1,1,'二教 208')]],
  ['HSS209', '建筑、城市与现代生活', '人文科学中心', '何老师', '2', [slot(3,11,'图书馆')]],
  ['ME303', '先进制造工程实验与工业设计专题', '机械与能源工程系', '孙老师', '2', []],
  ['CS208', '算法设计与分析', '计算机科学与工程系', '李老师', '3', [slot(2,1,'一教 202')]],
]
export const current = '2026-20271'
export const future = '2026-20272'
export const courses = data.map(([code,name,department,teacher,credits,slots],i) => {
  const groups = i === 0 ? [
    { id: code + '-A', seq: '1', slots: [slot(3,3,'实验楼 201',1)], teacher: '杨老师', counts },
    { id: code + '-B', seq: '2', slots: [slot(3,3,'实验楼 203',2)], teacher: '魏老师', counts: { ...counts, undergraduate_capacity_number: '40' } },
  ] : [{ id: code + '-1', seq: '0', slots: [], teacher: null, counts }]
  const cls = { seq: '01', slots, department, teacher, groups, allowed: null, denied: null, language: '中英双语', info: null, note: null }
  const classes = [cls]
  if (i === 0) classes.push({ ...cls, seq: '02', teacher: '刘老师', slots: [slot(4,1,'智华楼 306')],
    note: '项目制教学，含小组实践。', groups: [{ id: 'CS203-C', seq: '0', slots: [], teacher: null, counts }] })
  return { id: code, code, name, credits, department, classes, category: i % 3 === 0 ? '通识课程' : '专业基础课',
    nature: i % 3 === 1 ? '必修' : '选修', era: code.match(/\d/)[0],
    dependencies: i === 0 ? [[{ code: 'CS102', name: '计算机程序设计基础' }]] : i === 1 ? null : [] }
})

export function exampleSchedule() {
  const categories = ['专业核心课', '专业基础课', '通识必修课', '美育类', '专业选修课', '体育类', '专业基础课', '社科类']
  return {
    total_coin: 150, methods: [
      { code: 'bxxk', name: '通识必修选课', start: null, end: null, open: false },
      { code: 'xxxk', name: '通识选修选课', start: null, end: null, open: true },
    ],
    courses: courses.slice(0,8).map((c, i) => {
      const cls = c.classes[0]
      const group = cls.groups[0]
      return { ...c, ...cls, category: categories[i], id: group.id, class: '01', group: i ? null : '1', slots: [...cls.slots,...group.slots],
        grade_type: '百分制', coin: i % 3 ? '15' : '0', can_drop: i !== 0, effective: true, method: 'xxxk', counts }
    }),
  }
}

export const architecture = {
  ...courses[8], id: 'AI301', code: 'AI301', name: '体系结构', credits: '3.0',
  category: '专业核心课', nature: '必修',
  dependencies: [[{ code:'PHY102', name:'普通物理学（下）' }, { code:'PHY106', name:'大学物理（下）' }]],
  classes: [{
    ...courses[8].classes[0], slots: [slot(1,5,'一教 206'), slot(3,3,'智华楼 201')],
    groups: [{ id: 'AI301-1', seq: '0', slots: [], teacher: null, counts }],
  }],
}

export const grades = {
  gpa: 3.62, ranking: '24 / 182', summary_available: true,
  years: [
    { year: '2025-2026', year_gpa: 3.74, seasons: [
      { season_name: '2026夏季', season_gpa: null }, { season_name: '2026春季', season_gpa: 3.81 }, { season_name: '2025秋季', season_gpa: 3.67 },
    ] },
    { year: '2024-2025', year_gpa: 3.5, seasons: [
      { season_name: '2025春季', season_gpa: 3.56 }, { season_name: '2024秋季', season_gpa: 3.44 },
    ] },
  ],
  grades: courses.map((c, i) => ({
    code: c.code, name: c.name,
    ...(i === 2 && { code:'PHY106', name:'大学物理（下）' }),
    ...(i === 12 && { code:'CS102', name:'计算机程序设计基础' }),
    credits: Number(c.credits), department: c.department, nature: c.nature, category: c.category,
    ranking: String(5 + i), students: '54', score: String(95 - i), grade: ['A', 'A-', 'B+', 'B', 'P'][i % 5],
    semester: i < 6 ? '2025-20262' : '2025-20261',
  })),
}

export async function fakeApi(page, origin) {
  const catalog = [0,8,1,9,2,10,3,11,4,12,5,6,7].map(i => courses[i])
  const state = { loggedIn: false, marks: [], catalog, grades, dependencies: [], schedule: exampleSchedule(), reject: false, actions: [], errors: {}, exports: [] }
  await page.route('**/*', async route => {
    const req = route.request()
    const url = new URL(req.url())
    if (url.origin !== origin) return route.abort()
    if (!url.pathname.startsWith('/api/')) return route.continue()
    const path = url.pathname.slice(4)
    const term = url.searchParams.get('semester')
    const reply = (json, status = 200) => route.fulfill({ json, status })
    if (state.errors[path]) return reply({ message: '模拟查询失败' }, state.errors[path])
    if (path === '/login') {
      if (req.postDataJSON().password !== 'example') return reply({ message: '账号或密码错误，请检查后重试' }, 401)
      state.loggedIn = true
      return reply({ expires_in: 28800 })
    }
    if (!state.loggedIn) return reply({},401)
    if (path.startsWith('/syllabus/')) {
      if (!state.file) return reply({ message: '暂无课程大纲' }, 404)
      return route.fulfill({ body: state.file, contentType: 'application/octet-stream' })
    }
    switch (path) {
      case '/preview/doc':
        return route.fulfill({ body: state.word, contentType: 'text/plain; charset=utf-8' })
      case '/export/syllabus':
        state.saved = { data:req.postDataBuffer(), format:url.searchParams.get('extension') }
        return reply({})
      case '/meta': return reply({ current_semester: current })
      case '/user/info': return reply({ grade: '2024', level: '1', department: '计算机科学与工程系', major: '计算机科学与技术' })
      case '/marks': {
        if (req.method() === 'POST') {
          const { marked, ...item } = req.postDataJSON()
          state.marks = state.marks.filter(m => item.code !== m.code || item.teacher !== m.teacher)
          if (marked) state.marks.push(item)
        }
        return reply(state.marks)
      }
      case '/online': return reply({})
      case '/logout': state.loggedIn = false; return reply({})
      case '/schedule': return reply(term === current ? state.schedule : { total_coin: null, courses: [], methods: [] })
      case '/catalog': return reply({ courses: [current,future].includes(term) ? state.catalog : [], omitted: 0 })
      case '/update':
      case '/dependencies': state.dependencies.push(path); return reply([])
      case '/grades': return reply(state.grades)
      case '/select':
      case '/mod':
      case '/quit':
        state.actions.push({ path, ...Object.fromEntries(new URLSearchParams(req.postData())) })
        const action = state.actions.at(-1)
        if (!state.reject && !state.delayed && action.path === '/select') {
          const course = state.catalog.find(c => c.classes.some(s => s.groups.some(g => g.id === action.id)))
          state.schedule.courses.push({ ...course, ...course.classes[0], id:action.id, coin: action.coin, method:action.method,
            class:'01', group:null, grade_type:null, effective:false, can_drop:true, counts })
        }
        if (!state.reject && !state.delayed && action.path === '/quit') {
          state.schedule.courses = state.schedule.courses.filter(c => c.id !== action.id)
        }
        if (!state.reject && !state.delayed && action.path === '/mod') {
          state.schedule.courses.find(c => c.id === action.id).coin = action.coin
        }
        return state.reject ? reply({ message: '不在退课时间内，课程：示例课程' }, 400) : reply({})
      case '/export/planner':
      case '/export/image':
        state.exports.push(req.postDataJSON())
        return reply({})
      default: return reply({},404)
    }
  })
  return state
}
