# Screen designs

Pictures of every screen, for building Kore Ink's own interface. Made from the design canvas on 2026-12-23 (canvas version 1798029004-bd54).

| Folder | What |
|---|---|
| `light/` | Every screen in light mode, 1200 x 1600 pixels, for a page of 600 x 800 |
| `dark/` | The same screens in dark mode, same file names |
| `source/` | The canvas file behind each light picture, for exact sizes, spacing, words and icons |

## How to use them

- **Pictures decide how a screen looks and what it says. The documents decide what it does. `docs/20` decides when it is built.** If two of them disagree, ask the owner. Do not choose quietly.
- Look at the light and dark picture before building a screen. Afterwards take a screenshot at 600 x 800 and compare the two side by side.
- **Do not copy code from `source/`.** It is made for a web page. Rebuild the screen in GTK with the shared components and theme tokens from `docs/10` and `docs/11`.
- Sizes are for a page of 600 x 800. Real sizes follow the panel and "Size of everything" (`docs/10`). Match proportions, not pixels.
- Pictures show the design before it is mapped to a panel. Check the real result in the mono16 and cfa profiles too.
- Books, names, numbers and dates are samples. Covers are sample art, not files to ship.
- A row with "leave out" shows something from a later version. Close the gap, do not leave an empty space.
- `source/` files contain icon shapes from Phosphor (MIT). Ship the icons from the pinned Phosphor package, not from here.
- The canvas may be newer than these pictures. Ask the owner for a new export if a screen seems out of date.


## Everyday screens

| File | Screen | Version | Documents | In version 1 |
|---|---|---|---|---|
| `Main` | Books | 1 | `docs/10`, `docs/19` | Home page Book list. Leave out the stats icon |
| `Apps` | Apps | 1 | `docs/08` | Leave out Get apps |
| `Settings` | Settings | 1 | `docs/10`, `docs/20` | Rows as listed in docs/20. Dark mode in place of Theme |
| `QuickSettings` | Quick settings | 1 | `docs/04` | Leave out the Bluetooth tile |
| `Catalog` | Catalog | 1 | `docs/12` | Only OPDS sources |
| `CatalogSearch` | Search every source | 1 | `docs/12` | Only OPDS sources |
| `ScreenPanel` | Screen modes, swipe up from bottom right | 1 | `docs/04`, `docs/03` | As shown |
| `QuickSettingsColor` | Quick settings in a colored theme | 2 | `docs/11` | Not built. A color theme |
| `SettingsMore` | Settings, page 2 | 1 | `docs/10`, `docs/20` | Rows as listed in docs/20 |
| `SettingsLast` | Settings, page 3 | 1 | `docs/10`, `docs/20` | Rows as listed in docs/20 |
| `Stats` | Reading stats | 2 | `docs/10` | Not built |
| `Typing` | Typing with the on-screen keyboard | 1 | `docs/15` | As shown |
| `Library` | Library, by title, author, series, collections or last opened | 1 | `docs/19` | As shown |

## One level down

| File | Screen | Version | Documents | In version 1 |
|---|---|---|---|---|
| `BookDetails` | Book details | 1 | `docs/19`, `docs/07` | Leave out Edit details and Time read |
| `DefaultReader` | Default reader | 1 | `docs/07` | Leave out Share notes with KOReader |
| `Theme` | Theme | 2 | `docs/11` | Not built |
| `Sleep` | Sleep picture | 1 | `docs/04` | As shown |
| `TopBar` | Top bar | 2 | `docs/04` | Not built |
| `SleepSettings` | Sleep screen settings | 1 | `docs/04` | As shown |
| `PickPicture` | Choose a picture | 1 | `docs/04` | As shown |
| `HomeSettings` | Home page settings | 1 | `docs/10` | The two built-in pages. Leave out rows from plugins |
| `ThemeEditor` | Customize a theme | 2 | `docs/11` | Not built |
| `Pen` | Pen test and settings (stylus devices only) | 2 | `docs/06` | Not built |
| `PenCalibrate` | Calibrate the pen (stylus devices only) | 2 | `docs/06` | Not built |
| `Gestures` | Gestures | 2 | `docs/04` | Not built |
| `GestureAction` | Choose what a gesture does | 2 | `docs/04` | Not built |
| `AppDetails` | App details, hold an icon in Apps | 2 | `docs/08` | Not built |
| `BookStatus` | Book status | 1 | `docs/10` | As shown |
| `Fonts` | Fonts | 1 | `docs/15` | As shown |
| `ReadingFont` | Font for books and articles | 1 | `docs/15` | As shown |
| `Language` | Language | 1 | `docs/15` | As shown |
| `Dictionaries` | Dictionaries | 1 | `docs/17` | As shown |
| `GetDictionaries` | Add a dictionary | 1 | `docs/17` | As shown |
| `Plugins` | Plugins | 2 | `docs/12`, `docs/13` | Not built |
| `Buttons` | Page turn buttons (only with buttons or a remote) | 1 | `docs/04` | Leave out Remote |
| `ButtonsSetup` | Set up buttons by pressing | 1 | `docs/04` | As shown |
| `Keyboard` | Keyboard settings | 1 | `docs/15` | Leave out Edited by you |
| `KeyboardApp` | Choose the keyboard app | 1 | `docs/15` | As shown |
| `KeyboardEdit` | Edit a keyboard layout | 2 | `docs/15` | Not built |
| `Users` | Users | 2 | `docs/18` | Not built |
| `ReadingMode` | Reading mode | 2 | `docs/18` | Not built |
| `AppsSettings` | Apps settings | 2 | `docs/08` | Not built |
| `UserPage` | One user, with Reading mode | 2 | `docs/18` | Not built |
| `LibrarySort` | Sort and filter | 1 | `docs/19` | As shown |
| `SeriesBooks` | A series | 1 | `docs/19` | Only the list. Changing a series is version 2 |
| `AddToCollection` | Collections for a book | 1 | `docs/19` | As shown |
| `EditBook` | Edit a book's details | 2 | `docs/19` | Not built |
| `PowerSettings` | Sleep and battery | 1 | `docs/04` | Leave out Use by app |
| `SizeSettings` | Size of everything | 1 | `docs/10` | As shown |
| `UiFont` | Font for Kore Ink | 1 | `docs/15` | As shown |
| `Updates` | About and updates | 1 | `docs/04`, `docs/14` | Only About: version, tour, licenses |
| `LowBattery` | Low battery | 1 | `docs/04` | As shown |
| `WifiSignIn` | Wi-Fi with a sign-in page | 2 | `docs/18` | Not built |
| `Licenses` | Licenses and credits | 1 | `docs/14` | As shown |
| `LicenseText` | One license | 1 | `docs/14` | As shown |

## Other home pages and black and white

| File | Screen | Version | Documents | In version 1 |
|---|---|---|---|---|
| `HomeCurrentBook` | Home page: current book | 1 | `docs/10` | As shown |
| `MorningPaper` | Home page from a plugin | 2 | `docs/13` | Not built |
| `BooksMono` | Books on a black and white screen | 1 | `docs/02` | The same page on a black-and-white panel |
| `AppsMono` | Apps on a black and white screen | 1 | `docs/08`, `docs/02` | The same page on a black-and-white panel |

## Reading a book

| File | Screen | Version | Documents | In version 1 |
|---|---|---|---|---|
| `Reader` | Reading | 1 | `docs/17` | As shown |
| `ReaderMenu` | Reading menu, tap the middle of the page | 1 | `docs/17` | As shown |
| `ReaderSelect` | Hold and drag to select | 1 | `docs/17` | Leave out the Anki button |
| `ReaderDictionary` | Hold a word to look it up | 1 | `docs/17` | Leave out the Anki button |
| `ReaderContents` | Contents | 1 | `docs/17` | As shown |
| `ReaderNotes` | Notes and bookmarks | 1 | `docs/17` | As shown |
| `ReaderPages` | Pages | 1 | `docs/17` | As shown |
| `ReaderSearch` | Search in the book | 1 | `docs/17` | As shown |
| `ReaderGoTo` | Go to | 1 | `docs/17` | As shown |
| `ReaderMore` | More for this book | 1 | `docs/17` | Leave out From plugins |
| `ReaderStatus` | Status line | 1 | `docs/17` | As shown |
| `ReaderTaps` | Taps and page turns | 1 | `docs/17` | As shown |

## First start, users and permission

| File | Screen | Version | Documents | In version 1 |
|---|---|---|---|---|
| `SetupLanguage` | 1 Language | 1 | `docs/18` | As shown |
| `SetupKeyboard` | 2 Keyboards | 1 | `docs/18` | As shown |
| `SetupUser` | 3 User | 2 | `docs/18` | Not built |
| `SetupStart` | 4 When the device starts | 2 | `docs/18` | Not built |
| `SetupWifi` | 5 Wi-Fi | 1 | `docs/18` | Leave out the line about Reading mode |
| `SetupCatalogs` | 6 Catalogs | 1 | `docs/18` | Free books and own server only. Leave out the line about a cable |
| `SetupButtons` | 7 Turning pages | 1 | `docs/18` | As shown |
| `SetupReading` | 8 Reading comfort | 1 | `docs/18` | As shown |
| `Tour` | 9 Tour, press Next | 1 | `docs/18` | Slide 2: leave out the sentence about Reading mode |
| `Login` | Who is reading | 2 | `docs/18` | Not built |
| `Pin` | Enter your PIN | 2 | `docs/18` | Not built |
| `InstallApp` | Who is this app for | 2 | `docs/08` | Not built |
| `AskPassword` | Asking for permission | 2 | `docs/18` | Not built |
| `ReadingHome` | Books in Reading mode, locked | 2 | `docs/18` | Not built |
| `ReadingCatalog` | Catalog in Reading mode, locked | 2 | `docs/18` | Not built |
| `ReadingLibrary` | Library in Reading mode, locked | 2 | `docs/18` | Not built |

## Extra states

Light only.

| File | Shows |
|---|---|
| `Buttons-turned-180` | Upside down |
| `Buttons-turned-270` | Turned three quarters clockwise |
| `Buttons-turned-90` | Page turn buttons with the device turned a quarter clockwise |
| `Library-Author` | Library by author |
| `Library-Collections` | Library by collections |
| `Library-Opened` | Library by last opened |
| `Library-Series` | Library by series |
| `SizeSettings-Largest` | Size of everything, at Largest |
| `Tour-2` | Tour, slide 2 |
| `Tour-3` | Tour, slide 3 |
| `Tour-4` | Tour, slide 4 |
| `Tour-5` | Tour, slide 5 |
| `Tour-6` | Tour, slide 6 |
| `Tour-7` | Tour, slide 7 |
| `Updates-Ready` | An update that can be installed (version 2) |
