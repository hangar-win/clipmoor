import type { UpdateInfo } from '@/types/services/settings'

export const offeredUpdate = (update: UpdateInfo | null, dismissed: string | null): UpdateInfo | null => (update?.available && update.available !== dismissed ? update : null)

const DISMISSED_KEY = 'panel.dismissedUpdate'

export function loadDismissed(): string | null {
  try {
    return localStorage.getItem(DISMISSED_KEY)
  } catch {
    return null
  }
}

export function saveDismissed(version: string): void {
  try {
    localStorage.setItem(DISMISSED_KEY, version)
  } catch {}
}
