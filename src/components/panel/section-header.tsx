import * as stylex from '@stylexjs/stylex'
import { ListX, Pin } from 'lucide-react'
import { ContextMenu, ContextMenuContent, ContextMenuItem, ContextMenuTrigger } from '@/components/ui/context-menu'
import { t } from '@/lib/locale'
import { icon } from '@/lib/stylex-utils'
import { fontSize, fontWeight, lineHeight, size, space } from '@/lib/constants.stylex'
import type { SectionKey } from '@/utils/date-groups'
import { ink, radius } from '@/tokens.stylex'

const s = stylex.create({
  head: { flexShrink: 0, display: 'flex', alignItems: 'center', gap: space.s6, paddingTop: space.s6, paddingInline: space.s3, fontSize: fontSize.controlStrong, lineHeight: lineHeight.controlStrong, fontWeight: fontWeight.controlStrong, color: ink.textMuted },
  count: { fontWeight: fontWeight.control, fontVariantNumeric: 'tabular-nums' },
  actions: { marginInlineStart: 'auto', display: 'flex', alignItems: 'center', gap: space.s8 },
  clear: { display: 'flex', alignItems: 'center', gap: space.s5, height: size.iconMd, paddingInline: space.s5, borderRadius: radius.item, fontWeight: fontWeight.control, cursor: 'default', color: { default: ink.textMuted, ':hover': ink.text }, backgroundColor: { default: 'transparent', ':hover': ink.strip } },
  pinAll: { flexShrink: 0, display: 'grid', placeItems: 'center', width: size.iconMd, height: size.iconMd, borderRadius: radius.item, cursor: 'default', color: { default: ink.textMuted, ':hover': ink.text }, backgroundColor: { default: 'transparent', ':hover': ink.strip } },
})

type Props = { section: SectionKey; count: number; shown?: number; onPinAll?: () => void; onClear?: () => void }

export function SectionHeader({ section, count, shown, onPinAll, onClear }: Props) {
  const content = [
    section === 'pinned' && <Pin key="icon" aria-hidden {...stylex.props(icon.sm)} />,
    t(section),
    <span key="count" {...stylex.props(s.count)}>({count})</span>,
    (onPinAll || onClear) && (
      <span key="actions" {...stylex.props(s.actions)}>
        {onClear && (
          <button type="button" tabIndex={-1} onMouseDown={(e) => e.preventDefault()} onClick={onClear} {...stylex.props(s.clear)}>
            <ListX aria-hidden {...stylex.props(icon.sm)} />
            {t('clearUnpinned')}
          </button>
        )}
        {onPinAll && (
          <button type="button" tabIndex={-1} aria-label={t('pinAll')} title={t('pinAll')} onMouseDown={(e) => e.preventDefault()} onClick={onPinAll} {...stylex.props(s.pinAll)}>
            <Pin aria-hidden {...stylex.props(icon.sm)} />
          </button>
        )}
      </span>
    ),
  ]
  if (!onPinAll) return <li role="presentation" {...stylex.props(s.head)}>{content}</li>
  return (
    <ContextMenu key={shown}>
      <ContextMenuTrigger render={<li role="presentation" />} style={s.head}>
        {content}
      </ContextMenuTrigger>
      <ContextMenuContent>
        <ContextMenuItem onClick={onPinAll}>{t('pinAll')}</ContextMenuItem>
      </ContextMenuContent>
    </ContextMenu>
  )
}
