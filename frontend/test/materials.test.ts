import test from 'node:test'
import assert from 'node:assert/strict'
import { strToU8, zipSync } from 'fflate'
import { documentFormat } from '../src/documents.ts'
import { marked, names, indexMarks, skipOption, teachersOf } from '../src/marks.ts'
import { cartOption } from '../src/planner.ts'
import { filterCatalog } from '../src/catalog.ts'
import { courses } from './fixtures.ts'

function docxFixture() {
  return Buffer.from(zipSync({
    '[Content_Types].xml': strToU8('<Types/>'),
    'word/document.xml': strToU8('<w:document/>'),
  }))
}

test('syllabus type uses content, including the Word package structure', () => {
  assert.equal(documentFormat(Buffer.from('%PDF-1.4')),'pdf')
  assert.equal(documentFormat(Buffer.from('\ufeff\n%PDF-1.7')),'pdf')
  assert.equal(documentFormat(docxFixture()),'docx')
  assert.equal(documentFormat(Buffer.from('d0cf11e0a1b11ae1', 'hex')),'doc')
  for (const other of [Buffer.from(''), Buffer.from('PK'), Buffer.from('<html>'),
    zipSync({'[Content_Types].xml':strToU8('x'), 'xl/workbook.xml':strToU8('x')}),
    zipSync({'word/document.xml':strToU8('x')})]) assert.equal(documentFormat(other), 'bin')
})

test('oversized Word packages are not inflated for preview', () => {
  const bytes = docxFixture()
  const centralDirectory = bytes.indexOf(Buffer.from([80,75,1,2]))
  bytes.writeUInt32LE(0x60000000,centralDirectory + 24)
  assert.equal(documentFormat(bytes), 'bin')
})

const cs = courses[0]
const user = { level:'1',grade:'2024',department:null,major:null }
const mark = (teacher:string) => indexMarks([{ code:'CS203', name:cs.name, teacher }])
const hide = (teacher:string) => filterCatalog([cs], '', { hide:['marked'] }, {user, marks:mark(teacher)}).courses[0].classes

test('course marks distinguish a lecturer, a practice teacher and a different course', () => {
  assert.deepEqual(teachersOf(cs),['张老师','刘老师','杨老师','魏老师'])
  assert.deepEqual(hide('张老师').map(c => c.seq), ['02'])
  assert.deepEqual(hide('杨老师').flatMap(c => c.groups.map(g => g.id)),['CS203-B','CS203-C'])
  assert.deepEqual(hide('其他').map(c => c.seq),['01','02'])
  assert.equal(marked(mark('张老师'),'CS205','张老师'),false)
  assert.equal(marked(mark('张老师'),'cs203','李老师、 张老师 '),true)
  assert.equal(marked(mark('张老师'),'cs203','张老师甲'),false)
  assert.equal(marked(mark('张老师'),'cs203',null),false)
  assert.deepEqual(names('李一,陈二；John Smith，张三'), ['李一','陈二','John Smith','张三'])
})

test('marked teachers are skipped while the original choices stay intact', () => {
  const first = cs.classes[0]
  const option = cartOption(cs,first,first.groups[0])
  assert.equal(skipOption(mark('张老师'),option),true)
  assert.equal(skipOption(mark('杨老师'),option),true)
  assert.equal(skipOption(mark('刘老师'),option),false)
  assert.equal(first.groups.length,2)
})
