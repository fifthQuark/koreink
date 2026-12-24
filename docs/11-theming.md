# 11 Theming

A theme changes how the shell looks, never how it is laid out. It is a small data file of choices.
It holds no code and no raw CSS, so any theme stays readable on e-ink and safe to share.

## What a theme can set

| Group | Setting | Values |
|---|---|---|
| Color | background, text, accent, text on accent, selected, border | Color, with an optional separate set for black-and-white |
| Control colors | one per control: `wifi`, `bluetooth`, `airplane`, `color`, `dark`, `fast`, `front_light`, `warmth`, and `on` for any other | Color, used when the control is on or as the filled part of a slider |
| Corners | style | `square`, `rounded`, `cut` |
| | size | 0 to 4 mm |
| Borders | style | `solid`, `double`, `dashed`, `none` |
| | width | 0.15 to 1 mm, at least 2 pixels |
| | where | all sides, bottom only, or none, set separately for buttons, rows, tiles and panels |
| Shading | amount | `none`, `light`, `medium`, `heavy` |
| | kind | `flat`, `dots`, `lines`, `hatch` |
| | where | selected items, panels, title row, buttons |
| Depth | shadow | `none`, or `hard` (a solid offset block with no blur) |
| Dividers | style | `line`, `dotted`, `space` |
| Lists | rows | `panel` (default: grouped in a bordered box) or `open` (lines only) |
| Text | font, bold headings | Any installed font. A font chosen in Settings wins. Scripts it lacks use the fallback fonts in `docs/15` |
| Spacing | density | `compact`, `normal`, `roomy` |
| Icons | icon theme | Phosphor by default (`docs/10`), or any installed freedesktop icon theme |

Fixed for every theme: touch target minimums, page templates, no blur, no gradients, no animation.

## Shading on e-ink

An ordinary gray usually falls between two panel levels and is drawn as scattered dots, which makes
text on top look dirty. So a theme names an *amount* and the shell chooses the actual value:

- `flat` picks the nearest **real gray level of the panel**, so it needs no dithering.
- On panels with only black and white, or fixed inks, `flat` becomes `dots`.
- `dots`, `lines` and `hatch` are fixed pixel patterns, aligned to the panel, so moving a selection
  redraws only what changed.
- The shell reads the real levels from the compositor (`get-state`). It never guesses.

## File format

```toml
name = "Soft"
base = "plain"            # missing values come from here

[color]
accent = "#1f3a5f"

[color.mono]
accent = "#000000"

[controls]
on = "#cccccc"            # any control without its own color
bluetooth = "#84b8f4"
fast = "#f8d233"

[corners]
style = "rounded"
size_mm = 2.0

[border]
style = "solid"
width_mm = 0.25
rows = "bottom"

[shading]
amount = "light"
kind = "flat"
where = ["selected", "panels"]
```

Themes live in `/usr/share/koreink/themes/` and `~/.local/share/koreink/themes/`. Installing one means
copying a file. An invalid value is reported with its line and falls back to the base theme.

## Readability check

Every text and background pair is checked **after** `inkmap` maps it to the current panel, because
colors that differ on a monitor can turn into the same gray. Below 4.5:1 contrast, the shell keeps
the theme but replaces the text color with black or white, and says so on the theme page.

## Included themes

| Theme | Look |
|---|---|
| Plain (default) | Slightly rounded corners (1.5 mm), solid borders, no shading |
| Soft | Rounder corners (3 mm), light flat shading, line under rows |
| Print | Square corners, double borders, hatch shading, serif headings |
| Signal | A color for each control: green Wi-Fi, blue Bluetooth, orange Airplane, pink Color, violet Dark mode, yellow Fast mode |
| Harbor | Blue controls, with orange and yellow for Airplane and Fast mode |
| Garden | Green and amber, rounder corners |
| Bold | Square corners, thick borders, hard shadow, largest contrast |

Colors for Signal: `#7ccf9a` `#84b8f4` `#f9ab66` `#f3a6cd` `#c3b2ef` `#f8d233`. Run through the reference color math with
its placeholder panel, black text on each keeps a contrast of at least 4.6:1. The panel keeps only about half of their
strength, so darker or duller colors would look like gray. Check again with a measured profile.

**A control's color is decoration.** Icon, name, bold text and the word On carry the meaning. On a black-and-white
panel, or with color off, every control color becomes the same flat gray.

Dark mode works with every theme; see below.

## Dark mode

- Background becomes black; text, borders and lines become white. The accent becomes light blue (`#8fc0ea`).
- **Shaded and colored tiles stay as light as in light mode, with black text and icons.** Measured on the placeholder
  panel, black on the light shade is 6.7:1, while the dark grays tried reached only 3.9:1 with white text.
- The rule in both modes: map the fill with `inkmap`, then use black or white text, whichever contrasts more.
- Covers, photos and app icons are not inverted (`docs/08`).
- Large black areas show more ghosting and are slower to clean on many panels. Keep separate `[refresh]` values for dark
  mode, and tune them on the real device.
- Turned on by the tile, a gesture, or a schedule in Settings. Changing it causes one `full` refresh.

## Themes made by users

People can make, keep and share themes. They appear on the Theme page next to the included ones, marked "Made by you"
or "Added from a file".

- **On the device:** Customize starts from any theme. Tap a control, choose its color, then set corners, borders, shading
  and spacing, with the result shown at once. Included themes are never changed: saving asks for a new name.
- **Colors offered** are a small set known to work on e-ink. Other colors can be typed as a code, and are shown as this
  panel will display them.
- **Share as a file** writes one `.koretheme` file, the format above. **Add from a file** opens one from any folder, and so
  does opening it in a file manager.
- **By hand:** put the file in `~/.local/share/koreink/themes/`. The page picks it up without a restart.
- User themes can be renamed, copied and deleted. Deleting the one in use returns to Plain.
- A theme with the name of another gets a number added. It never replaces one silently.
- An added theme is untrusted: size limit of 64 KB, known settings only, no paths, addresses or scripts. A font or icon
  theme that is not installed falls back to the default, and the page says so.
- A setting this version does not know is ignored but kept when the file is saved again.

There is no theme store. Themes are not plugins and not apps: they are data files.

## How it is built

- Theme file, then a list of tokens, then generated GTK CSS. Components use tokens only.
- **The tokens exist from M4**, with Plain as the only theme. Otherwise M7 becomes a rewrite.
- GTK CSS has no cut corners. Draw them with a small generated `border-image`.
- Changing the theme reloads the stylesheet and causes one full redraw.
- **Settings > Screen > Theme**: a Choice page with a live sample of a button, a row, a selected row
  and a cover. Below it, Customize lets people change corners, borders and shading, saved as their
  own theme.
- The current tokens are also written to `~/.cache/koreink/theme.json`, and the stylesheet to `~/.cache/koreink/koreink.css`, each time they change, so the built-in reader can match. The reader uses the same `ki-` classes. `theme.json` also carries the font for books offered in Settings > Fonts, as `reading_font` (`null` when it is not offered) and `reading_bold` (`docs/15`).
  Other apps keep their own look.

## Acceptance checks

- [ ] All included themes on mono16, cfa, cfa with color off, and palette6, light and dark
- [ ] Flat shading in mono16 contains exactly one gray level, with no dither dots
- [ ] A theme with yellow text on white is corrected and reported
- [ ] A broken or hostile theme file cannot crash the shell or load outside files
- [ ] A theme made on one device, shared and added on another looks the same
- [ ] Black-and-white panel: Signal, Harbor and Garden show no difference between control colors, and stay readable
- [ ] Included themes cannot be changed or deleted
- [ ] No page changes its layout between themes, apart from density
