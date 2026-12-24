import assert from 'node:assert/strict'
import test, { type TestContext } from 'node:test'
import { setImmediate } from 'node:timers/promises'
import { keepAlive } from '../src/api.ts'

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
