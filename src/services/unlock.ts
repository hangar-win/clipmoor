import { invoke } from '@tauri-apps/api/core'
import { listen, type UnlistenFn } from '@tauri-apps/api/event'
import type { UnlockAsk } from '@/types/services/unlock'

export const answerPasswordService = (password: string) => invoke<void>('answer_password', { password })
export const answerHelloService = () => invoke<void>('answer_hello')
export const cancelUnlockService = () => invoke<void>('cancel_unlock')
export const onUnlockAsk = (cb: (ask: UnlockAsk | null) => void): Promise<UnlistenFn> => listen<UnlockAsk | null>('unlock-ask', (e) => cb(e.payload))
