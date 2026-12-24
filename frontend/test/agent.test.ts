import assert from 'node:assert/strict'
import test, { type TestContext } from 'node:test'
import { setImmediate } from 'node:timers/promises'
import { connectCampus, keepAlive } from '../src/api.ts'
import { addOptions, optionsIn, previewOptions } from '../src/planner.ts'
import { courses } from './fixtures.ts'

function campus(t: TestContext) {
  t.mock.timers.enable({ apis: ['setInterval', 'setTimeout'] })
  const actions: string[] = [], states: string[] = []
  const app = new EventTarget()
  const ipc = { postMessage: (raw: string) => actions.push(JSON.parse(raw).action) }
  Object.assign(globalThis, { window: Object.assign(app, { ipc }) })
  t.after(() => { Reflect.deleteProperty(globalThis, 'window') })
  const send = (state: string, host = 'ncesnext.com') =>
    app.dispatchEvent(new CustomEvent('coursys-review', { detail: { state, host } }))
  const stop = connectCampus(({ state }) => states.push(state))!
  return { actions, states, send, stop, tick: (ms: number) => t.mock.timers.tick(ms) }
}

test('a redirect and a rendered NCES page do not count as successful sign-in', t => {
  const { actions, states, send, stop, tick } = campus(t)
  assert.deepEqual(actions, ['connect'])
  send('prompt', 'sso.cra.ac.cn')
  tick(300)
  send('loading')
  tick(900)
  send('ready')
  tick(6000)
  send('guest')
  tick(900)
  assert.deepEqual(states, [])
  assert.ok(actions.includes('probe'))
  send('signed-in')
  stop()
  const count = actions.length
  tick(31_000)
  assert.deepEqual(states, ['signed-in'])
  assert.ok(!actions.includes('cancel'))
  assert.equal(actions.length, count)
})

test('a manual CAS prompt keeps the same connection until verification finishes', t => {
  const { actions, states, send, stop, tick } = campus(t)
  send('prompt', 'cas.sustech.edu.cn')
  tick(1000)
  send('interactive')
  tick(31_000)
  assert.deepEqual(states, ['interactive'])
  send('signed-in')
  stop()
  assert.deepEqual(states, ['interactive', 'signed-in'])
  assert.deepEqual(actions.filter(s => s !== 'probe'), ['connect'])
})

test('an NCES header that stays signed out opens one interactive view', t => {
  const { states, send, stop, tick } = campus(t)
  for (let i = 0; i < 16; i++) {
    send('guest')
    tick(300)
  }
  assert.deepEqual(states, ['interactive'])
  stop()
})

test('closing a challenge cancels pending work and ignores late page events', t => {
  const { actions, states, send, stop, tick } = campus(t)
  send('interactive')
  stop()
  send('signed-in')
  tick(31_000)
  assert.deepEqual(states, ['interactive'])
  assert.deepEqual(actions, ['connect', 'cancel'])
})

test('opening a course during sign-in leaves the course window alone', t => {
  const { actions, states, send, stop, tick } = campus(t)
  send('prompt', 'cas.sustech.edu.cn')
  send('cancelled')
  stop()
  tick(30_000)
  assert.deepEqual(states, ['cancelled'])
  assert.deepEqual(actions, ['connect'])
})

test('a stalled background sign-in times out without opening a blank dialog', t => {
  const { states, send, stop, tick } = campus(t)
  send('loading')
  tick(30_000)
  assert.deepEqual(states, ['failed'])
  stop()
})

test('a preview resolves real sections in plan order and can be added without overwriting a draft', () => {
  const ids = ['MA213-1', 'CS203-A', 'PHY105-1', 'GE102-1']
  const preview = previewOptions(ids, courses, [])
  assert.deepEqual(preview?.map(o => o.id), ids)
  assert.equal(preview![1].slots.length, 3)
  const draft = addOptions({}, previewOptions(['CS203-C', 'HSS209-1'], courses, [])!)
  const before = structuredClone(draft)
  const next = addOptions(draft, preview!)
  assert.deepEqual(draft, before)
  assert.equal(optionsIn(next).size, 6)
  assert.equal(next.CS203.options.length, 2)
  assert.equal(addOptions(next, preview!), next)
})

test('missing, ambiguous, restricted, duplicate and conflicting classes invalidate previews', () => {
  for (const ids of [[], ['CS203-A', 'missing'], ['CS203-A', 'CS203-A'], ['CS203-A', 'CS203-C'], ['ME303-1']]) {
    assert.equal(previewOptions(ids, courses, []), undefined)
  }
  const id = ['CS203-A']
  assert.equal(previewOptions(id, courses, [{ code: 'CS203', slots: [] }]), undefined)
  assert.equal(previewOptions(id, courses, [{ code: 'OTHER', slots: courses[0].classes[0].groups[0].slots }]), undefined)
  assert.equal(previewOptions(id, [...courses, courses[0]], []), undefined)
  const changed = structuredClone(courses)
  changed[0].classes[0].restricted = true
  assert.equal(previewOptions(id, changed, []), undefined)
  changed[2].classes[0].slots = changed[3].classes[0].slots
  assert.equal(previewOptions(['PHY105-1', 'GE102-1'], changed, []), undefined)
})

function heartbeat(t: TestContext, responses: number[]) {
  t.mock.timers.enable({ apis: ['setTimeout'] })
  const offline: boolean[] = [], exits: string[] = []
  const calls = t.mock.method(globalThis, 'fetch', async (url: string, options: RequestInit) => {
    assert.equal(url, '/api/online')
    assert.equal(options.method, 'POST')
    const status = responses.shift()
    if (!status) throw new Error('network')
    return new Response(null, { status })
  })
  const stop = keepAlive(o => offline.push(o), message => exits.push(message))
  t.after(stop)
  const tick = async (delay: number) => {
    t.mock.timers.tick(delay)
    await setImmediate()
  }
  return { offline, exits, tick, calls, stop }
}

test('a single TIS timeout recovers without a flash of offline status', async t => {
  const { tick, offline, exits, calls } = heartbeat(t, [504, 204])
  await tick(290_000)
  await tick(4999)
  assert.deepEqual(offline, [])
  assert.equal(calls.mock.callCount(), 1)
  await tick(1)
  assert.deepEqual(offline, [false])
  assert.deepEqual(exits, [])
  await tick(289_999)
  assert.equal(calls.mock.callCount(), 2)
})

test('consecutive TIS failures display a warning and recovery clears it promptly', async t => {
  const { tick, offline, exits, stop, calls } = heartbeat(t, [0, 502, 204])
  await tick(290_000)
  await tick(5000)
  assert.deepEqual(offline, [true])
  await tick(30_000)
  assert.deepEqual(offline, [true, false])
  stop()
  await tick(300_000)
  assert.equal(calls.mock.callCount(), 3)
  assert.deepEqual(exits, [])
})

test('an expired login exits immediately and never schedules another heartbeat', async t => {
  const { tick, offline, exits, calls } = heartbeat(t, [401])
  await tick(290_000)
  assert.deepEqual(offline, [])
  assert.equal(exits.length, 1)
  await tick(300_000)
  assert.equal(calls.mock.callCount(), 1)
})
