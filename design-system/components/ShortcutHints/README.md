The footer row of keycap-plus-verb hints, and the Keycap itself.

**Anatomy.** A 1px `hairline` rule above, `space-10` top padding, gaps of `space-6` (rows) and `space-14` (columns). A hint is a keycap and a `control` caption in `text-muted`, `space-5` apart. A keycap is `keycap` (11/14, sans), padded `space-1` / `space-5`, 1px `frame`, `radius-key`, in `text-control`. Enter, the arrows and ↑↓ are 12px Lucide icons inside the keycap. `.is-end` pushes a hint to the right (Esc in Palette). List ends the row with the clear button, which stays on the first line even if long custom shortcuts wrap the hints.

**Sets per layout.**

| Layout | TR | EN |
|---|---|---|
| List | ↑↓ Gez · ↵ Yapıştır · Tab Filtre · Esc Kapat | ↑↓ Move · ↵ Paste · Tab Filter · Esc Close |
| Compact (kept open) | ↵ Yapıştır · Ctrl P Pin · Esc Küçült | ↵ Paste · Ctrl P Pin · Esc Collapse |
| Palette | ↑↓ Seç · ↵ Yapıştır · Shift ↵ Düz yapıştır · Tab Tür filtresi · Esc Kapat | ↑↓ Select · ↵ Paste · Shift ↵ Paste as plain text · Tab Type filter · Esc Close |
