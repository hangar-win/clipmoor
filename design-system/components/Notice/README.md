The inline notice in both windows. It is an outlined box with no fill.

**Anatomy.** `control` text in `text`, padded `space-8` / `space-12`, 1px `frame`, `radius-control`, and an optional 12px icon (`triangle-alert`). The Settings notice now matches (it used to have a muted fill).

**Update.** The panel shows an available version as a notice under the header, in every layout: the text, a primary `control-sm` button and a 12px `x` that hides that version only. The buttons reach `space-4` into the block padding, so it stays one line of 34px. The list gives up that height; the Shelf window grows by it instead, so its cards keep their height. While it installs the buttons go; a failed install brings the `triangle-alert` icon and both buttons back. The collapsed bar never shows it.

**Use** for one sentence that explains a state and the way out. Don't use it for errors under a field (use the ShortcutField error line) or for success toasts (there are none).

| TR | EN |
|---|---|
| Win+V hâlâ Windows panosunu açıyor. Ayarlar › Kısayollar’dan devralın. | Win+V still opens the Windows clipboard. Take it over in Settings › Shortcuts. |
| Yeni sürüm: 0.1.6 · Güncelle | New version: 0.1.6 · Update |
