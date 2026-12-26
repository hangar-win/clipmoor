import { expect, test } from 'vitest'
import type { UpdateInfo } from '@/types/services/settings'
import { offeredUpdate } from './update-offer'

const found = (available: string | null, status: UpdateInfo['status'] = 'available'): UpdateInfo => ({ current: '0.1.5', available, status })

test('an update is offered until its version is dismissed, the next version is offered again', () => {
  expect(offeredUpdate(null, null)).toBeNull()
  expect(offeredUpdate(found(null, 'current'), null)).toBeNull()
  expect(offeredUpdate(found('0.1.6'), null)?.available).toBe('0.1.6')
  expect(offeredUpdate(found('0.1.6'), '0.1.6')).toBeNull()
  expect(offeredUpdate(found('0.1.7'), '0.1.6')?.available).toBe('0.1.7')
})
