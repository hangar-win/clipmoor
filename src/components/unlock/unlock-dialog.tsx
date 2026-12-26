import { useEffect, useRef, useState, type FormEvent } from 'react'
import * as stylex from '@stylexjs/stylex'
import { Button } from '@/components/ui/button'
import { Dialog, DialogContent, DialogDescription, DialogFooter, DialogInput, DialogTitle } from '@/components/ui/dialog'
import { Notice } from '@/components/ui/notice'
import { space } from '@/lib/constants.stylex'
import { t } from '@/lib/locale'
import { answerHelloService, answerPasswordService, cancelUnlockService } from '@/services/unlock'
import type { UnlockAsk, UnlockRefusal } from '@/types/services/unlock'

const s = stylex.create({
  form: { display: 'flex', flexDirection: 'column', gap: space.s12 },
})

const refusalText = (code: string) => (code === 'passwordWrong' ? t(code) : code === 'lockKeyMissing' ? t('unlockHelloMissing') : t('unlockFailed'))

function UnlockForm({ ask, onClose, onCancel }: { ask: UnlockAsk; onClose: () => void; onCancel: () => void }) {
  const input = useRef<HTMLInputElement>(null)
  const [password, setPassword] = useState('')
  const [error, setError] = useState('')
  const [busy, setBusy] = useState(false)
  const [until, setUntil] = useState(() => Date.now() + ask.wait * 1000)
  const [now, setNow] = useState(Date.now)
  const wait = Math.max(0, Math.ceil((until - now) / 1000))

  useEffect(() => {
    if (!wait) return
    const timer = setTimeout(() => setNow(Date.now()), 250)
    return () => clearTimeout(timer)
  }, [wait, now])

  useEffect(() => {
    if (!busy) input.current?.focus()
  }, [busy])

  const send = (answer: Promise<void>) => {
    setBusy(true)
    setError('')
    answer.then(onClose, (r: UnlockRefusal) => {
      if (r.code === 'lockCanceled') return setBusy(false)
      setNow(Date.now())
      setUntil(Date.now() + r.wait * 1000)
      if (r.code !== 'passwordWait') setError(refusalText(r.code))
      setBusy(false)
    })
  }
  const submit = (e: FormEvent) => {
    e.preventDefault()
    if (!password || busy || wait) return
    setPassword('')
    send(answerPasswordService(password))
  }
  const message = wait ? t('passwordWait').replace('{n}', String(wait)) : error

  return (
    <form onSubmit={submit} {...stylex.props(s.form)}>
      <DialogInput ref={input} autoFocus type="password" autoComplete="off" aria-label={t('password')} placeholder={t('password')} disabled={busy} value={password} onChange={(e) => setPassword(e.target.value)} />
      {message && <Notice role={wait ? 'status' : 'alert'} variant="warning">{message}</Notice>}
      <DialogFooter>
        <Button onClick={onCancel}>{t('cancel')}</Button>
        {ask.hello && <Button disabled={busy} onClick={() => send(answerHelloService())}>{t('unlockWithHello')}</Button>}
        <Button type="submit" variant="primary" disabled={!password || busy || wait > 0}>{t('unlockSubmit')}</Button>
      </DialogFooter>
    </form>
  )
}

export function UnlockDialog({ ask, onClose }: { ask: UnlockAsk | null; onClose: () => void }) {
  const cancel = () => {
    cancelUnlockService().catch(console.error)
    onClose()
  }
  return (
    <Dialog open={ask !== null} onOpenChange={(open) => !open && cancel()}>
      <DialogContent>
        <DialogTitle>{t('unlockTitle')}</DialogTitle>
        <DialogDescription>{t('unlockHint')}</DialogDescription>
        {ask && <UnlockForm ask={ask} onClose={onClose} onCancel={cancel} />}
      </DialogContent>
    </Dialog>
  )
}
