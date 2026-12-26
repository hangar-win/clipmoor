import * as stylex from '@stylexjs/stylex'
import { Funnel } from 'lucide-react'
import { t } from '@/lib/locale'
import { icon } from '@/lib/stylex-utils'
import { border, space } from '@/lib/constants.stylex'
import type { LayoutViewProps } from '@/types/panel-layout'
import { groupItems, pinAllIds } from '@/utils/date-groups'
import { sourceName } from '@/utils/label'
import { formatChord, navHint } from '@/utils/shortcuts'
import { ink } from '@/tokens.stylex'
import { CompactRow } from '../../compact-row'
import { FooterHints, closeHint, type Hint } from '../../footer-hints'
import { GroupPills } from '../../group-pills'
import { cardProps } from '../../item-parts'
import { ItemsFrame } from '../../items-frame'
import { ListCard } from '../../list-card'
import { GroupMenu } from '../../menus'
import { MoreMenu } from '../../more-menu'
import { PanelNotice, dragArea, dragHandle } from '../../panel-tools'
import { SearchField, headerButton } from '../../search-field'
import { SectionHeader } from '../../section-header'
import { SourceFilter } from '../../source-filter'
import { TypeTabs } from '../../type-tabs'

const s = stylex.create({
  root: { flexGrow: 1, minHeight: 0, display: 'flex', flexDirection: 'column' },
  head: { flexShrink: 0, display: 'flex', flexDirection: 'column', gap: space.s12, paddingTop: space.s14, paddingInline: space.s14, paddingBottom: space.s12 },
  body: { flexGrow: 1, minHeight: 0, display: 'flex', flexDirection: 'column', gap: space.s12, paddingInline: space.s14, paddingBottom: space.s12 },
  heading: { position: 'absolute', width: border.stroke, height: border.stroke, overflow: 'hidden', clipPath: 'inset(50%)' },
  search: { flexShrink: 0, display: 'flex', alignItems: 'center', gap: space.s8 },
  filters: { flexShrink: 0, display: 'flex', flexDirection: 'column', gap: space.s10, paddingBottom: space.s12, borderBottomWidth: border.stroke, borderBottomStyle: 'solid', borderBottomColor: ink.hairline },
  groups: { display: 'flex', alignItems: 'flex-start', gap: space.s8 },
  pills: { flexGrow: 1, minWidth: 0 },
})

export function ListView({ panel: c }: LayoutViewProps) {
  const { query, items } = c.state
  const { group } = query
  const filtersShown = !!c.state.filters || c.dragging
  const filterNames = [
    query.kind && t(query.kind),
    group.type === 'pinned' ? t('pinned') : group.type === 'group' && c.groups.find((g) => g.id === group.id)?.name,
    query.source && sourceName(query.source),
  ].filter(Boolean).join(' · ')
  const closedLabel = filtersShown ? '' : filterNames
  const Row = c.compact ? CompactRow : ListCard
  const paste = formatChord(c.shortcuts.paste)
  const hints: Hint[] = c.compact && c.keepOpen
    ? [{ keys: paste, label: 'paste' }, { keys: formatChord(c.shortcuts.pin), label: 'pin' }, closeHint(c)]
    : [{ keys: navHint(c.layout.nav, 'prev', 'next'), label: 'move' }, { keys: paste, label: 'paste' }, { keys: 'Tab', label: 'filters' }, closeHint(c)]

  return (
    <div {...stylex.props(s.root)}>
      <div {...dragHandle(c)} {...stylex.props(s.head)}>
        <h1 {...stylex.props(s.heading)}>{t('clipboard')}</h1>
        <div {...dragArea} {...stylex.props(s.search)}>
          <SearchField {...dragArea} text={query.text} selected={!!c.state.textSelected} />
          <button type="button" tabIndex={-1} aria-expanded={filtersShown} aria-label={filterNames ? `${t('filters')}: ${filterNames}` : t('filters')} title={t('filters')} onMouseDown={(e) => e.preventDefault()} onClick={c.toggleFilters} {...stylex.props(headerButton.toggle, closedLabel !== '' && headerButton.labeled, (filtersShown || filterNames !== '') && headerButton.on)}>
            <Funnel aria-hidden {...stylex.props(icon.md)} />
            {closedLabel && <span {...stylex.props(headerButton.name)}>{closedLabel}</span>}
          </button>
          <MoreMenu panel={c} />
        </div>
        {filtersShown && (
          <div {...dragArea} {...stylex.props(s.filters)}>
            <TypeTabs dense kind={query.kind} onPick={c.pickKind} />
            <div {...dragArea} {...stylex.props(s.groups)}>
              <GroupMenu groups={c.groups} shown={c.shown} style={s.pills} onLock={c.lockGroup} onRename={(group) => c.setDialog({ type: 'rename', group })} onDelete={(group) => c.setDialog({ type: 'delete', group })}>
                <GroupPills group={group} groups={c.groups} dragging={c.dragging} onPick={c.pickGroup} onDropItem={c.move} />
              </GroupMenu>
              <SourceFilter labeled source={query.source} options={c.sourceOptions} highlight={c.state.sourceMenu} onOpenChange={c.openSources} onHighlight={c.highlightSource} onPick={c.pickSource} />
            </div>
          </div>
        )}
      </div>
      <div {...stylex.props(s.body)}>
        <PanelNotice panel={c} />
        <ItemsFrame panel={c}>
          {groupItems(items, new Date(c.now * 1000)).map((section, i) => [
            <SectionHeader key={section.key} section={section.key} count={section.items.length} shown={c.shown} onPinAll={pinAllIds(section).length ? () => c.pinAll(pinAllIds(section)) : undefined} onClear={i === 0 && c.unpinned ? () => c.setDialog({ type: 'clear', count: c.unpinned }) : undefined} />,
            ...section.items.map((item, j) => <Row key={item.id} wrap {...cardProps(c, item, section.start + j)} />),
          ])}
        </ItemsFrame>
        <FooterHints hints={hints} />
      </div>
    </div>
  )
}
