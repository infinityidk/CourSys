import type { Course } from '../src/bindings/Course'
import type { Schedule } from '../src/bindings/Schedule'
import type { Slot } from '../src/bindings/Slot'

function slot(day: number, start: number, weeks = [1, 2]): Slot {
  return { day, period: [start, Math.min(start + 1, 11)], room: '', weeks }
}

const counts = {
  undergraduate_number: '37', undergraduate_capacity_number: '34', undergraduate_capacity: '40',
  graduate_number: '3', graduate_capacity_number: '3', graduate_capacity: '10',
  male_number: null, male_capacity_number: null, female_number: null, female_capacity_number: null, seats: null,
}

function course(code: string, name: string, credits: string, ...slots: Slot[]): Course {
  return {
    code, id: code, name, credits, era: '2', category: '专业基础课', nature: '必修',
    department: '计算机系', dependencies: null,
    classes: [{
      seq: '01', slots, department: '计算机系', teacher: null, restricted: false, allowed: null, denied: null,
      language: null, info: null, note: null,
      groups: [{ id: code + '-1', seq: '0', slots: [], teacher: null, counts }],
    }],
  }
}

const cs = course('CS203', '数据结构与算法分析', '4', slot(1, 1), slot(3, 5))
cs.dependencies = [[{ code: 'CS102', name: '计算机程序设计基础' }]]
cs.classes.push({ ...cs.classes[0], seq: '02', teacher: '刘老师', note: '项目制', slots: [slot(4, 1)],
  groups: [{ id: 'CS203-C', seq: '0', slots: [], teacher: null, counts }] })
cs.classes[0].teacher = '张老师'
cs.classes[0].groups = [
  { id: 'CS203-A', seq: '1', slots: [slot(3, 3, [1])], teacher: '杨老师', counts },
  { id: 'CS203-B', seq: '2', slots: [slot(3, 3, [2])], teacher: '魏老师', counts: { ...counts, undergraduate_capacity_number: '40' } },
]

export const courses = [
  cs,
  course('MA213', '概率论与数理统计', '3', slot(1, 3)),
  course('PHY105', '大学物理实验', '2', slot(2, 5, [1])),
  course('GE102', '中国现代文学选读', '2', slot(2, 5, [2])),
  course('HSS209', '建筑史', '2', slot(3, 11)),
  course('ME303', '机械设计', '2'),
]

export function exampleSchedule(): Schedule {
  return {
    total_coin: 150, methods: [],
    courses: courses.map((course, i) => {
      const section = course.classes[0]
      const group = section.groups[0]
      return { ...course, ...section, id: group.id, class: '01', group: null, counts,
        grade_type: null, coin: i ? '15' : '0', can_drop: true, effective: true, method: null }
    }),
  }
}
