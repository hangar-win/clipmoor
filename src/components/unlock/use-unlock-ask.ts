import { useEffect, useState } from 'react'
import { onUnlockAsk } from '@/services/unlock'
import { getWindowLabelService } from '@/services/windows'
import type { UnlockAsk } from '@/types/services/unlock'

export function useUnlockAsk() {
  const [ask, setAsk] = useState<UnlockAsk | null>(null)
  useEffect(() => {
    // the event reaches every window; only the one named in it asks
    const off = onUnlockAsk((a) => setAsk(a?.host === getWindowLabelService() ? a : null))
    return () => void off.then((f) => f())
  }, [])
  return { ask, closeAsk: () => setAsk(null) }
}
