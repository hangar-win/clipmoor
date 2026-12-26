import { useState, type FormEvent } from 'react'
import * as stylex from '@stylexjs/stylex'
import { Button } from '@/components/ui/button'
import { Dialog, DialogContent, DialogDescription, DialogFooter, DialogInput, DialogTitle } from '@/components/ui/dialog'
import { Notice } from '@/components/ui/notice'
import { space } from '@/lib/constants.stylex'
import { t } from '@/lib/locale'
import type { LockMethod } from '@/types/services/settings'
import { Choice, Row } from './controls'

const PASSWORD_MIN = 8

const s = stylex.create({
  form: { display: 'flex', flexDirection: 'column', gap: space.s12 },
})

type Change = { method: LockMethod; newPassword: boolean }

function ChangeForm({ change, onSubmit, onCancel }: { change: Change; onSubmit: (password: string | null) => void; onCancel: () => void }) {
  const [password, setPassword] = useState('')
  const [repeat, setRepeat] = useState('')
  const [error, setError] = useState('')
  const submit = (e: FormEvent) => {
    e.preventDefault()
    if (!change.newPassword) return onSubmit(null)
    if ([...password].length < PASSWORD_MIN) return setError(t('passwordShort'))
    if (password !== repeat) return setError(t('passwordMismatch'))
    onSubmit(password)
  }
  return (
    <form onSubmit={submit} {...stylex.props(s.form)}>
      {change.newPassword && (
        <>
          <DialogInput autoFocus type="password" autoComplete="off" aria-label={t('passwordNew')} placeholder={t('passwordNew')} value={password} onChange={(e) => setPassword(e.target.value)} />
          <DialogInput type="password" autoComplete="off" aria-label={t('passwordRepeat')} placeholder={t('passwordRepeat')} value={repeat} onChange={(e) => setRepeat(e.target.value)} />
        </>
      )}
      {error && <Notice role="alert" variant="warning">{error}</Notice>}
      <DialogFooter>
        <Button autoFocus={!change.newPassword} onClick={onCancel}>{t('cancel')}</Button>
        <Button type="submit" variant="primary">{t(change.newPassword ? 'save' : 'continue')}</Button>
      </DialogFooter>
    </form>
  )
}

export function LockMethodRows({ method, onChange }: { method: LockMethod; onChange: (method: LockMethod, password: string | null) => void }) {
  const [change, setChange] = useState<Change | null>(null)
  const pick = (next: LockMethod) => {
    if (next === method) return
    // losing the password as the only way in is said before it is saved, never after
    if (next === 'password' || method === 'hello') setChange({ method: next, newPassword: method === 'hello' })
    else onChange(next, null)
  }
  return (
    <>
      <Choice label="lockMethod" hint="lockMethodHint" value={method} options={[['hello', 'lockHello'], ['password', 'lockPassword'], ['both', 'lockBoth']]} onChange={pick} />
      {method !== 'hello' && (
        <Row label="passwordChange" hint="passwordChangeHint">
          <Button onClick={() => setChange({ method, newPassword: true })}>{t('passwordChange')}</Button>
        </Row>
      )}
      <Dialog open={change !== null} onOpenChange={(open) => !open && setChange(null)}>
        <DialogContent>
          <DialogTitle>{t(change?.newPassword === false ? 'passwordOnlyTitle' : 'passwordSetTitle')}</DialogTitle>
          <DialogDescription>{t(change?.method === 'both' ? 'passwordBothWarning' : 'passwordOnlyWarning')}</DialogDescription>
          {change && (
            <ChangeForm
              change={change}
              onCancel={() => setChange(null)}
              onSubmit={(password) => {
                setChange(null)
                onChange(change.method, password)
              }}
            />
          )}
        </DialogContent>
      </Dialog>
    </>
  )
}
