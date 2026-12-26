The default panel layout, 380×520: a search row, the filter area, date-grouped ListCards, and footer hints.

**Order.** Search row (SearchField, filter button, ⋮) → filter area (TypeTabs over GroupPills, with the source picker at the right end of the pill row; hidden until the filter button, Tab or Ctrl+K) → list (Pinler, Bugün, Dün… with SectionHeader) → ShortcutHints. There is no visible title; a visually hidden `h1` names the panel. Spacing follows the panel inset (`space-14` / `space-12`) and section gap `space-12`.

**Filter button.** A `control-icon` ghost button with the 16px `funnel` icon. It takes the `strip` fill while the area is open or any type, group or source filter is set. When the area is closed with filters set, it also names them ("Link · Outlook"), up to `menu-min-w` with an ellipsis.

**Source picker.** "Kaynak: Tümü" with a 12px `chevron-down`, in the GroupPill anatomy; active like an active pill. It opens the same source menu as the icon button of Shelf and Palette.

**Long text.** Line 1 of a ListCard wraps downward here instead of ending in an ellipsis: the card grows in height, the width never changes. An item longer than the 300 characters the panel receives ends in "…". Compact rows stay one line.

**Clear.** "Pin olmayanları sil" is a ghost text button with the 12px `list-x` icon at the right end of the first section header (Pinler when there are pins). The label stays visible, because an icon alone on the Pinler row would read as "clear pins". It opens the confirm dialog and is hidden when there is nothing to clear.

**Drag.** The panel drags from the search field and from the header's empty areas.

| | TR | EN |
|---|---|---|
| Filter button | Filtre | Filter |
| Source picker | Kaynak: Tümü | Source: All |
| Clear | Pin olmayanları sil | Clear unpinned |
