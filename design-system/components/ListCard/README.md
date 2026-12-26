The two-line item card of the default List layout and of the Palette list: content on line 1, the grey type name and time on line 2.

**Anatomy.** A `band-slim-w` (4px) band beside a body padded `space-6` / `space-12`. Line 1 is `body` (or `code`), one line with an ellipsis in Palette, wrapping downward in List. Line 2 is `control` in `text-muted`: `<type name> · <time>`, with an optional 12px lock or pin icon in front.

**States.** Default `card` with a `hairline` edge. Hover fills `strip`. Selected shows the `selection` ring and `selection-edge`, with no hover fill.

**Card buttons.** While the pointer is over a card, pin/unpin (`pin`, `pin-off`) and delete (`trash-2`) appear at its right, over the quick-number hint: `control-sm` ghost buttons with 12px icons on a `card` backing, vertically centred, or on the meta line when line 1 wraps. They do what the same context-menu items do, never paste, never start a drag and never move the content. CompactRow does the same over the time; ShelfCard puts them in its top right corner.

**Consumer provides** type, line-1 text, type name (TR/EN), relative time, and flags.

**Rules.** The type name on line 2 is **never** in the type hue (the screenshots' coloured names are superseded): the band already says it. Use `code` on line 1 for code and colour items.

| | TR | EN |
|---|---|---|
| Meta | Kod · 2 dk | Code · 2 min |
| Locked | Kilitli öğe · Kilitli · dün | Locked item · Locked · yesterday |
