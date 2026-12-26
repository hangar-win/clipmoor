import { useEffect, useState } from 'react'
import { t } from '@/lib/locale'
import { deleteAllService, deleteHistoryService, getRecentSourcesService } from '@/services/items'
import { checkUpdateService, getAppInfoService, getSettingsService, getUpdateService, installUpdateService, onLockError, onSettingsChanged, onUpdateChanged, openWindowsClipboardSettingsService, saveSettingsService, setAutostartService, setLockMethodService } from '@/services/settings'
import type { AppInfo, LockMethod, Settings, UpdateInfo } from '@/types/services/settings'
import { loadSection, reasonSection, saveSection, type Section } from '@/utils/sections'
import { useUnlockAsk } from '@/components/unlock/use-unlock-ask'
import { useShortcutRecording } from './use-shortcut-recording'

export type SettingsController = ReturnType<typeof useSettingsController>

const errorText = (e: unknown) => (e === 'lockCanceled' || e === 'lockKeyMissing' || e === 'helloUnavailable' || e === 'passwordShort' ? t(e) : t('saveFailed').replace('{e}', String(e)))

export function useSettingsController() {
  const [cfg, setCfg] = useState<Settings | null>(null)
  const [info, setInfo] = useState<AppInfo | null>(null)
  const [updates, setUpdates] = useState<UpdateInfo | null>(null)
  const [recent, setRecent] = useState<string[]>([])
  const [status, setStatus] = useState('')
  const [confirm, setConfirm] = useState(false)
  const unlock = useUnlockAsk()
  const [section, setSection] = useState<Section>(loadSection)

  const go = (to: Section) => {
    setSection(to)
    saveSection(to)
  }
  const refreshInfo = () => getAppInfoService().then(setInfo, console.error)

  useEffect(() => {
    getSettingsService().then(setCfg, console.error)
    const offSettings = onSettingsChanged(setCfg)
    getUpdateService().then(setUpdates, console.error)
    const offUpdate = onUpdateChanged(setUpdates)
    getRecentSourcesService().then(setRecent, console.error)
    getAppInfoService().then((i) => {
      setInfo(i)
      const why = reasonSection(i)
      if (why) go(why)
    }, console.error)
    addEventListener('focus', refreshInfo)
    const off = onLockError((code) => {
      refreshInfo()
      if (code === 'lockKeyMissing') go('security')
    })
    return () => {
      removeEventListener('focus', refreshInfo)
      off.then((f) => f())
      offSettings.then((f) => f())
      offUpdate.then((f) => f())
    }
  }, [])

  const update = (patch: Partial<Settings>) => {
    if (!cfg) return
    const next = { ...cfg, ...patch }
    setCfg(next)
    setStatus('')
    saveSettingsService(next).catch((e) => setStatus(errorText(e))).finally(refreshInfo)
  }
  const run = (p: Promise<unknown>) => p.then(() => setStatus(t('done')), (e) => setStatus(errorText(e))).finally(refreshInfo)
  const shortcuts = useShortcutRecording(cfg, update)
  const excluded = (name: string) => !!cfg?.excludedApps.some((a) => a.toLowerCase() === name.toLowerCase())

  return {
    cfg,
    info,
    updates,
    status,
    confirm,
    section,
    unlock,
    shortcuts,
    suggestions: recent.filter((r) => !excluded(r)),
    go,
    update,
    setConfirm,
    exclude: (name: string) => {
      const n = name.trim()
      if (cfg && n && !excluded(n)) update({ excludedApps: [...cfg.excludedApps, n] })
    },
    include: (name: string) => cfg && update({ excludedApps: cfg.excludedApps.filter((x) => x !== name) }),
    setAutostart: (on: boolean) => setAutostartService(on).catch((e) => setStatus(errorText(e))).finally(refreshInfo),
    deleteHistory: () => run(deleteHistoryService()),
    deleteAll: () => {
      setConfirm(false)
      run(deleteAllService())
    },
    setLockMethod: (method: LockMethod, password: string | null) => {
      setStatus('')
      setLockMethodService(method, password)
        .then(() => setStatus(t('lockMethodSaved')), (e) => setStatus(e === 'lockCanceled' ? t('lockMethodKept') : errorText(e)))
        .finally(refreshInfo)
    },
    openWindowsSettings: () => openWindowsClipboardSettingsService().catch(console.error),
    checkUpdate: () => checkUpdateService().then(setUpdates, console.error),
    installUpdate: () => installUpdateService().catch(console.error),
  }
}
