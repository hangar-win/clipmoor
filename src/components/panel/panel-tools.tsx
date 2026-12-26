import type { PointerEvent } from 'react'
import * as stylex from '@stylexjs/stylex'
import { X } from 'lucide-react'
import { size, space } from '@/lib/constants.stylex'
import { Button } from '@/components/ui/button'
import { Notice } from '@/components/ui/notice'
import { t } from '@/lib/locale'
import { icon } from '@/lib/stylex-utils'
import { ink } from '@/tokens.stylex'
import type { UpdateInfo } from '@/types/services/settings'
import type { PanelController } from './use-panel-controller'
import { MoreMenu } from './more-menu'
import { SourceFilter } from './source-filter'

const s = stylex.create({
  tools: { flexShrink: 0, display: 'flex', gap: space.s8 },
  notice: { flexShrink: 0 },
  update: { paddingInlineEnd: space.s4 },
  actions: { flexShrink: 0, display: 'flex', gap: space.s4, marginBlock: `calc(-1 * ${space.s4})` },
  install: { borderColor: ink.activeEdge, color: ink.textOnActive },
  dismiss: { width: size.controlSm, paddingInline: 0 },
})

export const dragArea = { 'data-drag-area': '' }

export const startsDrag = (e: { button: number; target: EventTarget }) => e.button === 0 && (e.target as HTMLElement).dataset?.dragArea !== undefined

export const dragHandle = (c: PanelController) => ({
  ...dragArea,
  onPointerDown: (e: PointerEvent<HTMLElement>) => {
    if (!startsDrag(e)) return
    e.currentTarget.setPointerCapture(e.pointerId)
    c.drag('grab')
  },
  onPointerMove: (e: PointerEvent<HTMLElement>) => e.currentTarget.hasPointerCapture(e.pointerId) && c.drag('move'),
  onLostPointerCapture: () => c.drag('release'),
})

export function PanelTools({ panel: c }: { panel: PanelController }) {
  const { query } = c.state
  return (
    <div {...dragArea} {...stylex.props(s.tools)}>
      <SourceFilter source={query.source} options={c.sourceOptions} highlight={c.state.sourceMenu} onOpenChange={c.openSources} onHighlight={c.highlightSource} onPick={c.pickSource} />
      <MoreMenu panel={c} />
    </div>
  )
}

export function PanelNotice({ panel: c, style }: { panel: PanelController; style?: stylex.StyleXStyles }) {
  return (
    <>
      {c.notice && <Notice role="alert" variant="warning" style={[s.notice, style]}>{t(c.notice)}</Notice>}
      {c.update && <UpdateNotice panel={c} update={c.update} style={style} />}
    </>
  )
}

function UpdateNotice({ panel: c, update, style }: { panel: PanelController; update: UpdateInfo; style?: stylex.StyleXStyles }) {
  const installing = update.status === 'installing'
  const failed = update.status === 'installFailed'
  const actions = !installing && (
    <span {...stylex.props(s.actions)}>
      <Button variant="primary" size="sm" tabIndex={-1} onMouseDown={(e) => e.preventDefault()} onClick={c.installUpdate} style={s.install}>{t('upInstall')}</Button>
      <Button size="sm" tabIndex={-1} aria-label={t('upDismiss')} title={t('upDismiss')} onMouseDown={(e) => e.preventDefault()} onClick={c.dismissUpdate} style={s.dismiss}>
        <X aria-hidden {...stylex.props(icon.sm)} />
      </Button>
    </span>
  )
  return (
    <Notice role={failed ? 'alert' : 'status'} variant={failed ? 'warning' : 'info'} action={actions} style={[s.notice, !installing && s.update, style]}>
      {t(installing ? 'upInstalling' : failed ? 'upInstallFailed' : 'upAvailable').replace('{v}', update.available ?? '')}
    </Notice>
  )
}
