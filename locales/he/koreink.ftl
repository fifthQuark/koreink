# SPDX-License-Identifier: MIT OR Apache-2.0
# Hebrew. A first translation by Claude, to be checked by a person who speaks Hebrew (docs/15).
ctl-help =
    koreinkctl שולט ב־Kore Ink שרץ עכשיו.

    שימוש: koreinkctl <פקודה> [אפשרויות]

    פקודות:
      get-state                         הצגת הלוח, ההגדרות והחלונות
      subscribe                         הצגתם שוב בכל פעם שהם משתנים
      refresh                           ניקוי המסך כולו
      set-color auto|off                שימוש בצבע, או התייחסות ללוח כאל גווני אפור
      set-mode auto|quality|fast|fastest [--app ID]
      set-tone natural|vivid|gray [--strength N] [--contrast N] [--app ID]
      set-pen on|off [--app ID]          הכנת המסך לציור בעט מההתחלה
      set-pen-boost on|off              דיו מהיר יותר כשהעט קרוב, תמורת יותר סוללה
      set-app-size ID PERCENT           ציור אפליקציה אחת גדולה או קטנה יותר, 50 עד 300
      focus [ID]                        הבאת אפליקציה לקדמת המסך
      close [ID]                        בקשה מאפליקציה להיסגר
      home                              הצגת הבית
      set-size small|normal|large|larger|largest
                                        הגדלה או הקטנה של הכול יחד
      lock                              נעילה למצב קריאה. רק PIN או סיסמה
                                        שמוקלדים במכשיר פותחים אותה
      sleep                             שינה או התעוררות, כמו כפתור ההפעלה
      cover open|closed                 הדמיה של פתיחת הכיסוי או סגירתו
      key DEVICE CODE                   הדמיה של לחיצה על מקש בהתקן קלט
      touch down|move X Y, touch up     אצבע מדומה, בפיקסלים של המסך, לבדיקות
      pen near|down|move|up|away X Y    עט מדומה, בפיקסלים של המסך, לבדיקות
      mouse move X Y, mouse move-by DX DY, mouse press|release [left|right|middle], mouse scroll N
                                        עכבר מדומה, לבדיקות
      reload-buttons                    קריאה מחדש של קובצי לחצני הדפדוף
      reload-gestures                   קריאה מחדש של קובץ הגדרות המחוות
      reload-mouse                      קריאה מחדש של הגדרות העכבר ומשטח המגע
      set-sleep-after MINUTES           שינה אחרי זמן כזה בלי מגע; 0 אף פעם
      rotate [0|90|180|270]             סיבוב התמונה עם כיוון השעון, או ברבע סיבוב נוסף
      shot FILE [--source|--simulated]  שמירת המסך כתמונת PNG
      reading FILE                      מסירה ל־Kore Ink איזה ספר מוצג בקורא שבחזית
      page-turned                       מסירה ל־Kore Ink שהיישום שבחזית הפך דף
    אפשרויות:
      --help     הצגת הטקסט הזה
      --version  הצגת הגרסה
ctl-version = koreinkctl { $version }
ctl-no-command = לא ניתנה פקודה. מה אפשר לעשות מופיע ב־“koreinkctl --help”.
ctl-unknown-command = פקודה לא מוכרת: { $command }. מה אפשר לעשות מופיע ב־“koreinkctl --help”.
adapter-epdd-help =
    שימוש: koreink-adapter-epdd [--fifo PATH] [--socket PATH] [--clean] [--draw FIELDS]

    מוסר לשירות הלוח epdd באיזה מצב משתמשת האפליקציה שבחזית, דרך ה־FIFO שלו
    (‎/run/epd/app אלא אם ניתן --fifo). אפליקציה שהוגדרה לציור בעט מקבלת את מצב
    הציור של epdd; ‏--draw נותן לו שדות אחרים, כמו "motion=off". עם --clean, גם
    הפיכת דף, מעבר בין אפליקציות ויקיצה מבקשים מ־epdd לנקות את המסך.
adapter-epdd-unknown-option = אפשרות לא מוכרת: { $option }. האפשרויות מופיעות ב־“koreink-adapter-epdd --help”.
adapter-epdd-bad-fields = אי אפשר לשלוח ל־epdd את השדות האלה: { $fields }. יש להשתמש במילים של אותיות, ספרות ו־= . _ - עם רווח אחד ביניהן.
ctl-needs-value = { $option } צריך ערך.
ctl-bad-number = { $option } צריך מספר שלם בין 0 ל־100.
ctl-unknown-option = אפשרות לא מוכרת: { $option }. האפשרויות מופיעות ב־“koreinkctl --help”.
ctl-bad-arguments = ‏“{ $command }” קיבל ערכים שגויים. מה שהוא צריך מופיע ב־“koreinkctl --help”.
ctl-no-runtime-dir = אי אפשר למצוא את Kore Ink: ‏XDG_RUNTIME_DIR לא מוגדר.
ctl-not-running = Kore Ink לא פועל, או שאינו ב־{ $path }.
ctl-lost = החיבור ל־Kore Ink נותק. { $reason }
ctl-error-bad-request = Kore Ink לא הצליח לקרוא את הבקשה.
ctl-error-unknown-command = הגרסה הזו של Kore Ink לא מכירה את הפקודה הזו.
ctl-error-bad-value = Kore Ink דחה ערך בבקשה.
ctl-error-not-yet = הגרסה הזו של Kore Ink עדיין לא יכולה לעשות את זה.
ctl-error-no-window = אין חלון אפליקציה מתאים.
ctl-error-no-shell = המעטפת של Kore Ink לא פועלת.
ctl-error-locked = לא כשהמכשיר נעול במצב קריאה.
ctl-error-failed = Kore Ink לא הצליח לעשות את זה.
compositor-version = Kore Ink { $version }
compositor-help =
    koreink הוא המרכיב (compositor) של Kore Ink.

    שימוש: koreink [אפשרויות] [--] [פקודה ...]

    אם ניתנה פקודה, היא מופעלת בתוך Kore Ink.
    אפשרויות:
      --backend NAME   היכן להציג את המסך: headless, nested (חלון),
                       kms (המסך של המכשיר), או bridge (תוכנת גשר
                       להצגה, למכשירים בלי KMS)
      --panel NAME     פרופיל לוח, כמו mono16, ‏cfa או palette6. בלעדיו,
                       הפרופיל שמתאים למכשיר, או mono16
      --size WxH       גודל המסך בפיקסלים ל־headless, כמו 1404x1872
      --simulate       הצגה איך הלוח ייראה
      --socket NAME    שם שקע Wayland לאפליקציות
      --shell PROGRAM  המעטפת להפעלה, כמו koreink-shell. היא מופעלת
                       מחדש בכל פעם שהיא נעצרת
      --adapter PROGRAM  מתאם רענון להפעלה, כמו koreink-adapter-epdd,
                       שנשמר פועל באותה דרך. אפשר לתת יותר מאחד
      --locked         התחלה נעולה במצב קריאה, כפי שחייבת הפעלה
                       שנפתחה בלי PIN
      --safe           הפעלת המעטפת בבטחה, בלי התוספים וערכת העיצוב של
                       האדם, כי הפעלות קודמות לא הסתיימו
      --auth PROGRAM   התוכנית שבודקת PIN או סיסמה ליציאה ממצב קריאה.
                       בלעדיה, ‎/usr/libexec/koreink/koreink-auth
      --help           הצגת הטקסט הזה
      --version        הצגת הגרסה
compositor-needs-value = { $option } צריך ערך.
compositor-unknown-option = אפשרות לא מוכרת: { $option }. האפשרויות מופיעות ב־“koreink --help”.
compositor-bad-size = אי אפשר להשתמש בגודל “{ $value }”. יש לתת רוחב וגובה, כמו 1404x1872.
compositor-unknown-backend = אין backend בשם “{ $backend }”.
compositor-window-title = Kore Ink: { $panel }
compositor-no-window = אי אפשר לפתוח חלון ל־Kore Ink: { $reason }
compositor-no-screen = Kore Ink לא יכול להשתמש במסך של המכשיר: { $reason }
compositor-waiting-bridge = ממתין שגשר ההצגה יתחבר…
compositor-bad-bridge = אי אפשר להשתמש בגשר ההצגה: { $reason }
compositor-no-runtime-dir = ‏XDG_RUNTIME_DIR לא מוגדר, ולכן אין ל־Kore Ink היכן לשים את השקעים שלו.
compositor-cannot-read = אי אפשר לקרוא את { $path }.
compositor-cannot-start = Kore Ink לא הצליח להתחיל: { $reason }
compositor-control-in-use = Kore Ink לא הצליח להשתמש ב־{ $path }. האם הוא כבר פועל? ({ $reason })
compositor-gestures-skipped = Kore Ink דילג על "{ $key }" ב־{ $path }, שאותו לא הבין.
compositor-buttons-skipped = Kore Ink דילג על קובץ כפתורי הדפים { $path }, שאותו לא הבין.
compositor-running = Kore Ink פועל. אפליקציות יכולות להתחבר עם WAYLAND_DISPLAY={ $socket }.
compositor-gpu-fast = כדאי לצייר כאן עם ה-GPU: { $details }
compositor-gpu-slow = ה-GPU פועל אבל איטי כאן, ולכן רק אפליקציות שזקוקות לו משתמשות בו: { $details }
compositor-gpu-unusable = אפליקציות מציירות בלי ה-GPU: הבדיקה נכשלה. { $details }
compositor-cannot-run = אי אפשר להפעיל את { $command }: { $reason }
compositor-stopped = Kore Ink נעצר: { $reason }
compositor-kept-ended = { $program } נעצר אחרי { $seconds } שניות. הוא יופעל שוב בעוד { $wait } שניות.
compositor-kept-cannot-start = אי אפשר להפעיל את { $program }: { $reason }. ניסיון נוסף בעוד { $wait } שניות.
adapter-help =
    koreink-adapter-none הוא מתאם הרענון לבדיקות של Kore Ink.

    שימוש: koreink-adapter-none [אפשרויות]

    בלי אפשרויות הוא מציג כל רמז רענון ועונה עליו.
    אפשרויות:
      --present       פעולה כגשר הצגה ושמירת כל מסגרת כתמונת PNG
      --size WxH      גודל הלוח ל־--present, כמו 1404x1872
      --out DIR       תיקייה לתמונות
      --socket PATH   שקע המתאמים של Kore Ink
      --help          הצגת הטקסט הזה
adapter-needs-value = { $option } צריך ערך.
adapter-unknown-option = אפשרות לא מוכרת: { $option }. האפשרויות מופיעות ב־“koreink-adapter-none --help”.
adapter-bad-size = אי אפשר להשתמש בגודל “{ $value }”. יש לתת רוחב וגובה, כמו 1404x1872.
adapter-no-runtime-dir = אי אפשר למצוא את Kore Ink: ‏XDG_RUNTIME_DIR לא מוגדר.
adapter-no-compositor = Kore Ink לא פועל, או שאינו ב־{ $path }.
adapter-cannot-write = אי אפשר לכתוב את { $path }: { $reason }
adapter-lost = החיבור ל־Kore Ink נותק: { $reason }
shell-no-compositor = אין חיבור ל־Kore Ink. האם Kore Ink פועל?
shell-compositor-gone = Kore Ink נעצר, ולכן גם המעטפת נעצרת.
shell-action-failed = זה לא הצליח: { $reason }
shell-not-saved = לא היה אפשר לשמור את ההגדרה: { $reason }
shell-bar-title = הסרגל העליון
shell-home-title = בית
shell-no-apps = עדיין לא מותקנות אפליקציות.
shell-app-cannot-start = לא היה אפשר להפעיל את { $app }: { $reason }
shell-quick-title = הגדרות מהירות
shell-unknown-option = אפשרות לא מוכרת: { $option }
shell-missing-value = { $option } צריך ערך.
shell-bad-value = { $option } לא יכול להיות “{ $value }”.
shell-unknown-page = אין דף לדוגמה בשם “{ $page }”. אפשר להשתמש ב־list, ‏panel, ‏grid, ‏detail, ‏choice או message.
shell-no-display = אי אפשר לפתוח את המסך. האם Kore Ink פועל?
shell-no-icons = אי אפשר לטעון את הסמלים: { $error }
shell-unnamed-control = לפקד הזה אין שם: { $control }
shell-labels-checked = התוויות נבדקו: חסרות { $missing }.
shell-sample-title = דף לדוגמה של Kore Ink
shell-on = פועל
shell-off = כבוי
shell-next = הבא
shell-previous = הקודם
shell-page-of = { $page } מתוך { $pages }
shell-back = חזרה
shell-clock = ⁦{ $hours }:{ $minutes }⁩
shell-home = בית
shell-close-app = סגירה
shell-keyboard = מקלדת
shell-action-clean = ניקוי
shell-action-rotate = סיבוב
shell-percent = %{ $value }
shell-less = פחות: { $name }
shell-more = יותר: { $name }
shell-book-by = { $title }, מאת { $author }
shell-quick-settings = הגדרות מהירות
shell-tab-books = ספרים
shell-tab-library = ספרייה
shell-tab-catalog = קטלוג
shell-tab-apps = אפליקציות
shell-tab-settings = הגדרות
shell-tile-wifi = Wi-Fi
shell-tile-bluetooth = Bluetooth
shell-tile-airplane = מצב טיסה
shell-tile-color = צבע
shell-tile-dark = מצב כהה
shell-tile-fast = מצב מהיר
shell-front-light = תאורה קדמית
shell-warmth = חמימות
sample-group-home = בית וקריאה
sample-group-screen = מסך
sample-row-home-page = דף הבית
sample-value-book-list = רשימת ספרים
sample-default-reader = קורא ברירת המחדל
sample-reader-built-in = הקורא המובנה
sample-row-book-folders = תיקיות ספרים
sample-value-folders = { $count ->
    [one] תיקייה אחת
   *[other] { $count } תיקיות
}
sample-row-screen-modes = מצבי מסך
sample-value-modes = מאוזן, טבעי
sample-row-clean-every = ניקוי מלא כל
sample-value-pages = { $count ->
    [one] דף אחד
   *[other] { $count } דפים
}
sample-action-clean = ניקוי
sample-action-rotate = סיבוב
sample-action-sleep = שינה
sample-action-screen = מסך
sample-book-1 = Salt Road
sample-book-2 = North Light
sample-book-3 = Field Notes
sample-book-4 = Paper Birds
sample-book-title = Low Tide
sample-book-6 = Ninth Mile
sample-book-7 = Letters to a Cartographer
sample-book-8 = Glass Hill
sample-author-1 = Tomas Vey
sample-book-author = Ines Calloway
sample-all-apps = כל האפליקציות
sample-installing = מתקין, %{ $percent }
sample-app-browser = דפדפן
sample-app-koreader = KOReader
sample-app-dictionary = מילון
sample-app-files = קבצים
sample-app-stats = סטטיסטיקת קריאה
sample-app-drawing = ציור
sample-app-search = חיפוש
sample-app-weather = מזג אוויר
sample-book-details = פרטי הספר
sample-book-file = EPUB, ‏1.4 MB
sample-book-added = נוסף ב־18 בדצמבר 2026
sample-read = קריאה
sample-open-with = פתיחה בקורא אחר
sample-row-series = סדרה
sample-value-series = Tidewater, ספר 2
sample-collections = אוספים
sample-value-collections = קיץ, ים
sample-row-status = מצב
sample-value-finished = הסתיים
sample-remove = הסרה מהמכשיר
sample-format-epub = EPUB
sample-format-pdf = PDF
sample-format-comics = קומיקס
sample-format-other = אחר
sample-reader-built-in-note = פשוט ומהיר, לספרי EPUB
sample-reader-koreader-note = הרבה פורמטים והגדרות מפורטות
sample-ask-each-time = לשאול בכל פעם
sample-ask-each-time-note = בחירה בכל פעם שנפתח ספר
sample-find-readers = מציאת קוראים נוספים
sample-new-collection = אוסף חדש
sample-new-collection-words = ספרים שמוסיפים לאוסף מוצגים יחד בספרייה.
sample-collection-name = שם
sample-collection-hint = למשל קריאת קיץ
sample-create = יצירה
sample-cancel = ביטול
cli-help =
    inkmap-cli ממיר תמונה ללוח דיו אלקטרוני, כמו ש־Kore Ink עושה.

    שימוש: inkmap-cli in.png out.png --panel PANEL [אפשרויות]

    PANEL הוא קובץ פרופיל, או שם כמו mono16, ‏cfa או palette6.
    אפשרויות:
      --simulate         הצגה איך הלוח ייראה, במקום הערכים שנשלחים אליו
      --fast             שתי רמות בלבד, כמו בזמן גלילה
      --tone MODE        natural, ‏vivid או gray
      --strength N       עוצמת הצבע, 0 עד 100. ‏50 לא משנה דבר
      --contrast N       ניגודיות, 0 עד 100. ‏50 לא משנה דבר
cli-usage = שימוש: inkmap-cli in.png out.png --panel PANEL. פרטים נוספים ב־“inkmap-cli --help”.
cli-unknown-option = אפשרות לא מוכרת: { $option }. האפשרויות מופיעות ב־“inkmap-cli --help”.
cli-bad-number = { $option } צריך מספר שלם בין 0 ל־100.
cli-bad-tone = ‏--tone צריך natural, ‏vivid או gray.
profile-not-found = לא נמצא פרופיל לוח בשם “{ $name }”.
cli-cannot-read = אי אפשר לקרוא את { $path }.
cli-cannot-write = אי אפשר לכתוב את { $path }.
cli-bad-png = { $path } אינו תמונת PNG שאפשר לקרוא.
profile-problem = בפרופיל הלוח { $path } יש בעיה: { $problem }
profile-problem-line = בפרופיל הלוח { $path } יש בעיה בשורה { $line }: { $problem }
profile-too-large = הקובץ גדול מדי.
profile-bad-line = השורה הזו אינה הגדרה.
profile-bad-section = שם המקטע לא נסגר ב־“]”.
profile-bad-value = אי אפשר לקרוא את הערך של “{ $key }”.
profile-repeated = ‏“{ $key }” מוגדר פעמיים.
profile-missing = ‏“{ $key }” חסר.
profile-out-of-range = הערך של “{ $key }” מחוץ לטווח.
profile-no-out = הדיו “{ $ink }” צריך ערך “out.{ $ink }”.
profile-singular = הצבעים האדום, הירוק והכחול דומים מדי זה לזה.
opds-field-url = כתובת הקטלוג
opds-field-title = שם (לא חובה)
opds-field-user = שם משתמש, אם צריך
opds-field-password = סיסמה
opds-field-plain = שליחת הסיסמה בלי הצפנה. רק ברשת שלך.
opds-action-remove = הסרת הקטלוג
opds-action-edit = עריכת הקטלוג
opds-progress-reading = קורא את הקטלוג
opds-progress-download = מוריד
opds-error-offline = אין חיבור לקטלוג. כדאי לבדוק את הרשת ולנסות שוב.
opds-error-sign-in = הקטלוג דורש כניסה, או שלא קיבל אותה.
opds-error-not-found = זה כבר לא נמצא בקטלוג.
opds-error-gone = זה הוסר מהקטלוג.
opds-error-server = בקטלוג הייתה בעיה ({ $code }). כדאי לנסות שוב מאוחר יותר.
opds-error-too-big = הקטלוג שלח יותר ממה שאפשר לקרוא.
opds-error-redirects = הקטלוג העביר את הבקשה יותר מדי פעמים.
opds-error-certificate = תעודת האבטחה של הקטלוג לא התקבלה.
opds-error-not-feed = הכתובת הזו אינה קטלוג OPDS.
opds-error-address = יש להקליד כתובת אינטרנט, כמו https://books.example.org/opds.
opds-error-plain-password = הקטלוג הזה לא משתמש בהצפנה, ולכן הסיסמה תישלח בגלוי. כדאי להשתמש בכתובת שמתחילה ב־https://.
opds-error-already = הקטלוג הזה כבר נוסף.
opds-error-too-many = אי אפשר להוסיף עוד קטלוגים. קודם צריך להסיר אחד.
opds-error-save = לא היה אפשר לשמור. ייתכן שהמכשיר מלא.
opds-error-unknown = כדי לראות את זה צריך לפתוח את הקטלוג שוב.
opds-error-no-search = אי אפשר לחפש באף אחד מהקטלוגים שלך.
opds-error-no-cover = לספר הזה אין תמונה.
opds-error-no-file = לספר הזה אין קובץ שאפשר לקרוא כאן.
opds-error-not-book = הקטלוג שלח משהו שאינו הספר הזה.
opds-error-other = משהו השתבש בקטלוג.
shell-catalog-search = חיפוש בכל המקורות
shell-catalog-sources = מקורות
shell-catalog-add-source = הוספת מקור
shell-catalog-hold-hint = כדי לערוך או להסיר מקור, יש ללחוץ עליו לחיצה ארוכה.
shell-catalog-kind-opds = קטלוג OPDS
shell-catalog-none = עדיין אין קטלוגים. אפשר להוסיף אחד כדי להשיג ספרים.
shell-catalog-wait = רגע…
shell-catalog-stopped = המקור הזה הפסיק לעבוד.
shell-catalog-again = לנסות שוב
shell-catalog-empty = אין כאן כלום.
shell-catalog-not-found = לא נמצא דבר עבור “{ $query }”.
shell-catalog-add-title = הוספת קטלוג
shell-catalog-add = הוספה
shell-catalog-save = שמירה
shell-catalog-confirm-title = { $action }?
shell-catalog-confirm-words = אי אפשר לבטל את זה עבור { $name }. ספרים שקיבלת ממנו יישארו בספרייה.
shell-catalog-unfenced = במכשיר הזה קטלוגים פועלים בלי גדר, כך שהם יכולים לקרוא את הקבצים שלך. הרשת שקטלוג אומר שהוא משתמש בה לא נבדקת.
shell-catalog-code = במכשיר אחר, יש להיכנס ל־{ $url } ולהקליד { $code }.
shell-catalog-download = הורדה
shell-catalog-saved = נשמר בספרים שלך.
shell-catalog-open = פתיחה
shell-catalog-cannot-save = לא היה אפשר לשמור את הספר: { $reason }
shell-catalog-not-book = המקור שלח משהו שאינו ספר.
shell-catalog-format = פורמט
shell-catalog-series = { $series }, ספר { $number }
shell-catalog-size = { $megabytes } MB
shell-no-control = לא מוצג פקד בשם “{ $name }”.
shell-books-continue = המשך
shell-books-continue-book = להמשיך את { $title }
shell-books-recent = אחרונים
shell-books-newest = ספרים חדשים
shell-books-continue-reading = להמשיך לקרוא
shell-books-recent-books = ספרים אחרונים
shell-books-empty = עדיין אין ספרים. אפשר להעתיק ספרים לתיקייה Books בתיקיית הבית, או להשיג אותם מהקטלוג.
shell-books-cannot-read = לא היה אפשר לקרוא את הספרים: { $reason }
shell-books-cannot-open = לא היה אפשר לפתוח את { $title }: { $reason }
shell-books-library = { $count ->
    [one] ספר אחד
   *[other] { $count } ספרים
}
shell-library-view-title = כותר
shell-library-view-author = סופר
shell-library-view-series = סדרה
shell-library-view-collections = אוספים
shell-library-view-opened = נפתחו
shell-library-books = { $count ->
    [one] ספר אחד
   *[other] { $count } ספרים
}
shell-library-authors = { $count ->
    [one] סופר אחד
   *[other] { $count } סופרים
}
shell-library-series-count = { $count ->
    [one] סדרה אחת
   *[other] { $count } סדרות
}
shell-library-collections-count = { $count ->
    [one] אוסף אחד
   *[other] { $count } אוספים
}
shell-library-last-opened = נפתח לאחרונה
shell-library-search = חיפוש
shell-library-search-field = חיפוש לפי כותר, סופר, סדרה או אוסף
shell-library-search-none = אין ספרים מתאימים.
shell-library-no-author = ללא סופר
shell-library-no-series = לא בסדרה
shell-library-read-of = נקראו { $read } מתוך { $count }
shell-library-series-about-by = סדרה מאת { $author }. { $count ->
    [one] ספר אחד
   *[other] { $count } ספרים
}, נקראו { $read }.
shell-library-series-about = { $count ->
    [one] ספר אחד
   *[other] { $count } ספרים
}, נקראו { $read }.
shell-library-series-note = הסדרות נלקחות מהפרטים שבכל ספר.
shell-library-new-collection = אוסף חדש
shell-library-new-collection-words = ספרים שמוסיפים לאוסף מוצגים יחד בספרייה.
shell-library-collection-name = שם
shell-library-collection-hint = למשל קריאת קיץ
shell-library-create = יצירה
shell-library-cancel = ביטול
shell-library-in-collections = ‏{ $title } נמצא באוספים האלה.
shell-library-no-collections = עדיין אין אוספים.
shell-library-collections-note = אוספים הם קבוצות משלך. ספר יכול להיות בהרבה אוספים. הם לא משנים את הסדרה שלו.
shell-library-book-details = פרטי הספר
shell-library-read = קריאה
shell-library-open-with = פתיחה בקורא אחר
shell-library-readers = קוראים
shell-library-no-readers = אף אפליקציה מותקנת לא פותחת קבצים מהסוג הזה.
shell-library-format-size = { $format }, ‏{ $megabytes } MB
shell-library-added = נוסף ב־{ $date }
shell-library-row-series = סדרה
shell-library-series-book = { $series }, ספר { $number }
shell-library-row-collections = אוספים
shell-library-in-none = אין
shell-library-row-status = מצב
shell-status-not-started = טרם התחיל
shell-status-reading = בקריאה
shell-status-paused = מושהה
shell-status-finished = הסתיים
shell-status-did-not-finish = לא הושלם
shell-library-cannot-change = לא היה אפשר לשנות את הספרייה: { $reason }
shell-library-sort-filter = מיון וסינון
shell-library-sort-by = מיון לפי
shell-library-sort-title = כותר
shell-library-sort-author = סופר
shell-library-sort-author-note = שם משפחה קודם
shell-library-sort-series = סדרה
shell-library-sort-series-note = ואז מספר הספר
shell-library-sort-opened = נפתח לאחרונה
shell-library-sort-added = תאריך הוספה
shell-library-sort-year = שנת הוצאה
shell-library-order = סדר
shell-library-a-to-z = א עד ת
shell-library-z-to-a = ת עד א
shell-library-newest-first = החדשים קודם
shell-library-oldest-first = הישנים קודם
shell-library-look = תצוגה
shell-library-covers = עטיפות
shell-library-list = רשימה
shell-library-show-only = להציג רק
shell-library-filter-status = מצב
shell-library-filter-format = פורמט
shell-library-filter-language = שפה
shell-library-all = הכול
shell-library-removed = הוסרו
shell-library-showing = מוצג: { $what }
shell-library-remove = הסרה מהמכשיר
shell-library-remove-title = להסיר את { $title }?
shell-library-remove-words = הוא נשמר 30 יום, כך שאפשר להחזיר אותו. ההערות, המקום והמצב שלו נשמרים.
shell-library-remove-button = הסרה
shell-library-removed-note = { $title } הוסר.
shell-library-undo = ביטול
shell-library-removed-on = הוסר ב־{ $date }
shell-library-bring-back = החזרה
shell-library-delete-now = מחיקה עכשיו
shell-library-delete-title = למחוק את { $title } עכשיו?
shell-library-delete-words = הקובץ יימחק ואי אפשר יהיה להחזיר אותו. המצב והאוספים שלו נשמרים.
shell-library-delete-button = מחיקה
shell-library-delete-notes = למחוק גם את ההערות וההדגשות של KOReader
shell-library-delete-sync = להסיר גם מ־CrossPoint Sync
shell-library-sync-failed = לא ניתן היה להגיע ל־CrossPoint Sync, ולכן הספר לא נמחק. כדאי לנסות שוב כשה־Wi-Fi פועל.
shell-library-none-removed = אין ספרים שהוסרו.
shell-library-removed-count = { $count ->
    [one] ספר אחד שהוסר
   *[other] { $count } ספרים שהוסרו
}
shell-language-name = עברית
shell-settings-home-reading = בית וקריאה
shell-settings-screen = מסך
shell-settings-device = המכשיר הזה
shell-settings-connections = חיבורים
shell-wifi-none = לא נמצא במכשיר Wi-Fi ש־Kore Ink יכול להשתמש בו.
shell-wifi-looking = מחפש רשתות.
shell-wifi-networks = רשתות
shell-wifi-look-again = חיפוש מחדש
shell-wifi-connected = מחובר
shell-wifi-saved = שמורה
shell-wifi-open = בלי סיסמה
shell-wifi-password = סיסמה
shell-password-show = הצגת הסיסמה
shell-password-hide = הסתרת הסיסמה
shell-wifi-join = הצטרפות
shell-wifi-join-title = להצטרף אל { $network }?
shell-wifi-join-words = הסיסמה נשמרת, כך שבפעם הבאה המכשיר יצטרף לרשת הזו מעצמו.
shell-wifi-forget-title = לשכוח את { $network }?
shell-wifi-forget-words = המכשיר יעזוב את הרשת הזו וישכח את הסיסמה שלה.
shell-wifi-forget = לשכוח
shell-wifi-joining = מצטרף אל { $network }…
shell-wifi-joined = מחובר אל { $network }.
shell-wifi-not-joined = לא ניתן היה להצטרף אל { $network }. כדאי לבדוק את הסיסמה ולנסות שוב.
shell-wifi-failed = לא ניתן היה להצטרף אל { $network }: { $reason }
shell-wifi-state = חיבור
shell-wifi-signal = עוצמת אות
shell-wifi-strength = { $percent }%
shell-wifi-auto-join = הצטרפות אוטומטית
shell-wifi-change-password = שינוי סיסמה
shell-wifi-leave = ניתוק
shell-wifi-left = המכשיר התנתק מ־{ $network }. הרשת נשארת שמורה, והמכשיר יצטרף אליה שוב כשתקישו על הצטרפות.
shell-wifi-gone = { $network } לא בטווח כרגע.
shell-wifi-change-failed = לא ניתן היה לשנות את { $network }: { $reason }
shell-wifi-password-title = סיסמה חדשה ל־{ $network }
shell-wifi-password-words = המכשיר יצטרף עם הסיסמה החדשה וישמור אותה במקום הישנה.
shell-settings-default-reader = קורא ברירת המחדל
shell-settings-home-page = דף הבית
shell-settings-library-covers = עטיפות בספרייה
shell-covers-small = קטנות
shell-covers-medium = בינוניות
shell-covers-large = גדולות
shell-covers-words = כמה גדולות עטיפות הספרים בספרייה. בעטיפות קטנות יותר נכנסים יותר ספרים בכל דף.
shell-home-book-list = רשימת ספרים
shell-home-current-book = הספר הנוכחי
shell-home-built-in = מובנה
shell-home-sections = חלקים
shell-home-order = שינוי הסדר
shell-home-move-up = להזיז את { $section } למעלה
shell-home-move-down = להזיז את { $section } למטה
shell-home-not-saved = לא היה אפשר לשמור את דף הבית. אפשר לנסות שוב.
shell-settings-book-folders = תיקיות ספרים
shell-settings-folders-count = { $count ->
    [one] תיקייה אחת
   *[other] { $count } תיקיות
}
shell-settings-dark = מצב כהה
shell-settings-language = שפה
shell-settings-storage = אחסון ושעה
shell-settings-about = אודות
shell-settings-version = גרסה { $version }
shell-settings-format-epub = EPUB
shell-settings-format-pdf = PDF
shell-settings-format-comics = קומיקס
shell-settings-format-other = אחר
shell-settings-folder-main = ספרים שהורדו נכנסים לכאן
shell-settings-folder-missing = לא נמצאת כרגע
shell-settings-folder-remove = הסרה
shell-settings-folder-remove-named = הסרת { $folder }
shell-settings-folder-add = הוספת תיקייה
shell-settings-folders-note = ספרים בתיקיות האלה ובתיקיות שבתוכן מוצגים בספרים ובספרייה. הסרת תיקייה כאן משאירה את הקבצים שלה במקומם.
shell-settings-folder-home = תיקיית הבית
shell-settings-folder-use = להשתמש בתיקייה הזו
shell-settings-folder-none-inside = אין תיקיות בתוך התיקייה הזו.
shell-settings-language-note = ‏Kore Ink יתחיל מחדש בשפה שבחרת. אפליקציות ישתמשו בה בפעם הבאה שייפתחו.
shell-settings-storage-heading = אחסון
shell-settings-free = פנוי
shell-settings-size = גודל
shell-settings-time-heading = שעה
shell-settings-time = תאריך ושעה
shell-settings-zone = אזור זמן
shell-settings-time-note = השעה נקבעת על ידי המערכת. היא מתעדכנת מעצמה כשהמכשיר מתחבר לאינטרנט.
shell-settings-gb = { $size } GB
shell-settings-gb-tenths = { $whole }.{ $tenths } GB
shell-settings-mb = { $size } MB
shell-settings-about-name = Kore Ink
shell-settings-about-build = גרסת בנייה

## Updates from a file (D82, docs/04 "System updates")

shell-update-title = עדכון Kore Ink
shell-update-words = ‏Kore Ink יכול להתקין עדכון מקובץ במכשיר הזה או בכרטיס זיכרון. שם של קובץ עדכון מתחיל ב־koreink-update והסיומת שלו היא tar או zip.
shell-update-choose = בחירת קובץ עדכון
shell-update-choose-other = בחירת קובץ אחר
shell-update-none-here = אין כאן תיקיות או קובצי עדכון.
shell-update-checking = בודקים את העדכון…
shell-update-replaces = מה מתעדכן
shell-update-version = עדכון
shell-update-from-to = { $to } במקום { $from }
shell-update-before = ‏Kore Ink נשאר פתוח בזמן ההתקנה. כדאי לחבר את המכשיר למטען. אם ההתקנה נעצרת באמצע, ייתכן שיהיה צורך במחשב כדי לתקן את המכשיר.
shell-update-install = התקנה
shell-update-charge-words = צריך לטעון את הסוללה לפני ההתקנה: נדרשים { $needs }%, או { $charging }% כשהמטען מחובר. עכשיו היא ב־{ $now }%.
shell-update-charge-first = קודם לטעון
shell-update-installing = מתקינים את העדכון. נא להשאיר את המכשיר דלוק ומחובר למטען. הדף הזה ישתנה כשההתקנה תסתיים.
shell-update-done = ‏Kore Ink עודכן ל־{ $version }. כדי להשתמש בו צריך להפעיל את המכשיר מחדש.
shell-update-start-again = הפעלה מחדש
shell-update-restarting = המכשיר מופעל מחדש.
shell-update-restart-failed = לא היה אפשר להפעיל את המכשיר מחדש: { $reason }. כדי להשתמש בעדכון, יש לכבות ולהדליק אותו בכפתור ההפעלה.
shell-update-restart-late = המכשיר לא הופעל מחדש. כדי להשתמש בעדכון, יש לכבות ולהדליק אותו בכפתור ההפעלה.
shell-update-nothing-changed = שום דבר במכשיר לא השתנה.
shell-update-stopped-halfway = ההתקנה נעצרה בזמן החלפת קבצים, כך שחלקים מסוימים אולי עודכנו ואחרים לא. כדאי להתקין את העדכון שוב.
shell-update-try-again = לנסות שוב
shell-update-unreadable = לא היה אפשר לקרוא את הקובץ.
shell-update-too-large = הקובץ הזה גדול מדי בשביל עדכון.
shell-update-not-an-update = הקובץ הזה אינו עדכון של Kore Ink.
shell-update-damaged = העדכון פגום: חלק ממנו לא תואם. כדאי להעתיק אותו שוב למכשיר.
shell-update-not-signed = העדכון לא חתום במפתח שהמכשיר הזה סומך עליו, ולכן אי אפשר להתקין אותו.
shell-update-no-checker = אי אפשר לבדוק את החתימה של העדכון, כי openssl לא מותקן.
shell-update-wrong-system = העדכון הזה מיועד לסוג אחר של מכשיר או מערכת.
shell-update-nothing-new = כל מה שבעדכון הזה כבר מותקן.
shell-update-older = העדכון הזה ישן יותר ממה שמותקן ({ $name }), ולכן אי אפשר להתקין אותו.
shell-update-no-space = אין מספיק מקום פנוי כדי להתקין את העדכון.
shell-update-not-allowed = המכשיר לא התיר את העדכון. התקנת עדכונים דורשת את polkit וחשבון של מנהל מערכת.
shell-update-busy = עדכון אחר מותקן עכשיו. אפשר לנסות שוב כשיסתיים.
shell-update-install-failed = מנהל החבילות של המערכת נכשל בלי לומר למה. אפשר לנסות שוב; אם זה נכשל שוב, הפרטים ביומן העדכון.
shell-update-package-failed = לא ניתן היה להתקין את { $package }, ולכן העדכון נעצר. מנהל החבילות אמר: { $why }
shell-update-install-failed-why = מנהל החבילות של המערכת עצר את העדכון. הוא אמר: { $why }
shell-update-site-heading = מ־{ $site }
shell-update-site-looking = מחפשים גרסה חדשה ב־{ $site }…
shell-update-site-none = עדיין אין ב־{ $site } עדכון למכשיר הזה.
shell-update-new-version = גרסה חדשה
shell-update-size = גודל ההורדה
shell-update-downloading = מורידים את העדכון: { $percent }%.
shell-update-stop = עצירה
shell-update-look-again = לחפש שוב
shell-update-site-offline = ‏Kore Ink לא הצליח להתחבר ל־{ $site }. כדאי לבדוק ש־Wi-Fi פועל ולחפש שוב.
shell-update-site-not-a-list = ‏{ $site } לא שלח רשימת עדכונים ש־Kore Ink יכול לקרוא.
shell-update-site-not-signed = רשימת העדכונים ב־{ $site } לא חתומה במפתח שהמכשיר הזה סומך עליו, ולכן Kore Ink לא השתמש בה.
shell-update-site-damaged = ההורדה לא תואמת את רשימת העדכונים, ולכן היא לא נשמרה. אפשר לחפש שוב כדי להוריד אותה מחדש.
shell-update-site-write = לא היה אפשר לשמור את ההורדה במכשיר הזה. ייתכן שאין מספיק מקום פנוי.
shell-update-site-stopped = ההורדה נעצרה.
shell-update-file-heading = מקובץ
shell-update-from-site = הורד מ־{ $site }
shell-update-product-koreink = Kore Ink
shell-update-product-reader = Kore Ink Reader
shell-update-installed = מותקנת
shell-update-none-newer = אין חדשה יותר
shell-update-download-named = הורדת { $name }
shell-update-all-current = הכול מעודכן. אין ב־{ $site } גרסה חדשה יותר.
shell-update-done-reader = ‏Kore Ink Reader עודכן ל־{ $version }. הגרסה החדשה תפעל בפעם הבאה שהוא ייפתח.
shell-update-look-for-more = חיפוש עדכונים אחרים
shell-settings-about-reader = Kore Ink Reader
shell-update-channel = ערוץ עדכונים
shell-update-channel-normal = רגיל
shell-update-channel-testing = בדיקות
shell-update-channel-normal-note = מוכנות לכולם
shell-update-channel-testing-note = עוד לא מוכנות
shell-update-channel-warning = גרסאות בדיקה מגיעות לפני שהן מוכנות. תקלות בהן עלולות למחוק הגדרות, או למנוע מהמכשיר לעלות עד שמתקנים אותו בעזרת מחשב. חזרה לרגיל לא מתקינה גרסה ישנה יותר: גרסת בדיקה נשארת עד שיוצאת גרסה רגילה חדשה ממנה.
shell-update-testing-on = המכשיר הזה מקבל גם גרסאות בדיקה, שייתכנו בהן תקלות.
shell-update-ahead = ‏{ $name } { $installed } חדשה מהגרסה החדשה ביותר ב־{ $site }, { $newest }, כמו אחרי גרסת בדיקה. היא נשארת מותקנת, והגרסה הבאה שחדשה ממנה תוצע כאן.
shell-credits-title = רישיונות וקרדיטים
shell-problems-kore-ink = Kore Ink
shell-problems-one = { $program } הפסיק לעבוד
shell-problems-many = { $count } תוכנות הפסיקו לעבוד
shell-problems-kept = דוח תקלה נשמר במכשיר. שום דבר לא נשלח לשום מקום.
shell-problems-read = קריאת הדוח
shell-problems-title = דוחות תקלות
shell-problems-count = { $count ->
    [one] דוח אחד
   *[other] { $count } דוחות
}
shell-problems-none = אין תקלות עד כה. כשתוכנה קורסת, נשמר כאן דוח עליה.
shell-problems-where = הדוחות נשארים במכשיר, בתיקייה { $folder }. שום דבר לא נשלח לשום מקום, כך שאפשר להעביר דוח ביד.
shell-problems-delete-all = מחיקת הכול
shell-problems-delete = מחיקה
shell-credits-intro = ‏Kore Ink היא תוכנה חופשית, ברישיון MIT או Apache 2.0. היא נשענת על העבודה של המיזמים האלה. תודה.
shell-credits-save = שמירת הכול כקובץ
shell-credits-saved = נשמר בשם { $file }.
shell-credits-mit-apache = MIT או Apache 2.0
shell-credits-version = גרסה
shell-credits-website = אתר
shell-credits-koreink = הממשק הזה
shell-credits-smithay = מצייר ומנהל את המסך
shell-credits-gtk = כפתורים, רשימות וטקסט
shell-credits-layer-shell = הסרגל העליון וההגדרות המהירות מעל אפליקציות
shell-credits-phosphor = כל הסמלים
shell-credits-atkinson = הגופן של Kore Ink
shell-credits-literata = גופן לספרים
shell-credits-noto-cjk = טקסט בסינית, יפנית וקוריאנית
shell-credits-reader = דפי הספר בקורא המובנה
shell-credits-koreader = הרבה פורמטים והגדרות מפורטות
shell-credits-squeekboard = מקלדת על המסך
shell-setup-step-count = שלב { $step } מתוך { $steps }
shell-setup-tour-count = סיור, { $slide } מתוך { $slides }
shell-setup-skip = דילוג
shell-setup-skip-hold = לחיצה ארוכה מדלגת על הכול.
shell-setup-back = חזרה
shell-setup-next = הבא
shell-setup-start-reading = להתחיל לקרוא
shell-setup-language-title = בחירת שפה
shell-setup-language-words = אפשר לשנות כל דבר כאן אחר כך בהגדרות.
shell-setup-wifi-title = חיבור ל־Wi-Fi
shell-setup-sync-title = סנכרון הקריאה
shell-setup-sync-words = כדאי להתחבר לשרת KOReader Sync או CrossPoint Sync משלך, כדי שהמקום, הסימניות וההדגשות יהיו זהים בכל מכשיר. אפשר לעשות את זה גם אחר כך בהגדרות > חשבונות.
shell-setup-sync-signed-in = מחובר בתור { $user } בשרת { $server }.
shell-setup-wifi-on = הפעלת Wi-Fi
shell-setup-catalogs-title = מאיפה מגיעים הספרים שלך?
shell-setup-catalogs-words = כדאי להפעיל את מה שבשימוש. אפשר להוסיף עוד בקטלוג.
shell-setup-free-books = ספרים חינם
shell-setup-free-books-note = נחלת הכלל, בלי חשבון
shell-setup-own-server = השרת שלי
shell-setup-own-server-note = כתובת OPDS
shell-setup-own-title = הוספת השרת שלך
shell-setup-own-added = השרת שלך נוסף. אפשר למצוא אותו בקטלוג.
shell-setup-comfort-title = שיהיה נוח
shell-setup-comfort-words = כך ייראו הספרים שלך.
shell-setup-sample = השעון שמעל משרד הנמל פיגר כבר אחת עשרה שנים, ואיש בעיירה לא הסכים לשמוע על תיקונו. סירות יצאו לפיו. ילדים נקראו הביתה לפיו. כשמנהלת הנמל החדשה עלתה במדרגות ובידה מפתח, כל הרציף יצא לראות.
shell-setup-text-size = גודל הטקסט
shell-setup-size-value = { $size }
shell-setup-font = גופן
shell-setup-look = מראה
shell-setup-light = בהיר
shell-setup-dark = כהה
shell-tour-home = בית
shell-tour-home-words = ספרים מראה את מה שקוראים עכשיו. בספרייה יש את כל הספרים שלך, ממוינים כרצונך.
shell-tour-settings = הגדרות
shell-tour-settings-words = גלגל השיניים בסוף הלשוניות פותח את ההגדרות.
shell-tour-quick = הגדרות מהירות
shell-tour-quick-words = הקשה על הסרגל העליון. מצב כהה והגדרות המסך נמצאים שם.
shell-tour-reading = תפריט הקריאה
shell-tour-reading-words = הקשה באמצע הדף. הניווט למעלה. מראה הדף למטה.
shell-settings-text-size = טקסט וגודל
shell-settings-fonts = גופנים
shell-fonts-title = גופנים
shell-fonts-koreink = Kore Ink
shell-fonts-font = גופן
shell-fonts-bold = טקסט מודגש
shell-fonts-book-bold = טקסט מודגש בספרים
shell-fonts-text-size = גודל הטקסט
shell-fonts-small = קטן
shell-fonts-normal = רגיל
shell-fonts-large = גדול
shell-fonts-larger = גדול יותר
shell-fonts-books = ספרים ומאמרים
shell-fonts-offer = להציע את הגופן הזה לקוראים
shell-fonts-readers = קוראים
shell-fonts-uses-this = משתמש בגופן הזה
shell-fonts-uses-own = משתמש בהגדרה משלו
shell-fonts-not-installed = הגופן { $wanted } לא מותקן במכשיר הזה, ולכן נעשה שימוש בגופן { $used }.
shell-fonts-ui-title = גופן ל־Kore Ink
shell-fonts-book-title = גופן לספרים ולמאמרים
shell-fonts-note-clear = אותיות ברורות
shell-fonts-note-dyslexia = מיועד לדיסלקציה
shell-fonts-note-easier = קל יותר לקריאה
shell-fonts-note-languages = רוב השפות
shell-settings-everything = גודל הכול
shell-size-words = מגדיל יחד כפתורים, סמלים וטקסט, כאן ובאפליקציות. קל יותר להקיש, עם פחות בכל דף.
shell-size-largest = הכי גדול
shell-size-smallest = הכי קטן
shell-size-small-note = בגודל הזה חלק מהכפתורים קטנים מכדי להקיש עליהם בקלות.
shell-size-text-only = רק גודל הטקסט
shell-size-books-note = לספרים יש גודל טקסט משלהם, שנקבע בתפריט הקריאה.
shell-settings-sleep-battery = שינה וסוללה
shell-sleep-title = במצב שינה
shell-sleep-group = שינה
shell-sleep-after = שינה אחרי
shell-sleep-never = אף פעם
shell-sleep-minutes = { $minutes ->
    [one] דקה אחת
   *[other] { $minutes } דקות
}
shell-sleep-hour = שעה אחת
shell-sleep-cover-sleeps = שינה כשהכיסוי נסגר
shell-sleep-cover-wakes = התעוררות כשהכיסוי נפתח
shell-sleep-battery-group = סוללה
shell-sleep-battery-now = עכשיו
shell-battery-title-window = סוללה חלשה
shell-battery-title = סוללה %{ $percent }
shell-battery-soon-again = כדאי להטעין בקרוב. הודעה נוספת תופיע ב־%{ $again }.
shell-battery-soon = כדאי להטעין בקרוב. המכשיר נכבה מעצמו ב־3%.
shell-battery-change = לשנות את זה
shell-battery-keep = להמשיך לקרוא
shell-battery-charge = יש להטעין כדי להמשיך
shell-battery-low-group = סוללה חלשה
shell-battery-notices = הודעות על סוללה חלשה
shell-battery-first = הודעה ראשונה ב־
shell-battery-again = הודעה שנייה ב־
shell-sleep-screen = מסך שינה
shell-sleep-picture-cover = עטיפת הספר
shell-sleep-picture-cover-alone = עטיפת הספר בלבד
shell-sleep-picture-page = הדף שבו הייתי
shell-sleep-picture-page-note = כל מי שלידך יכול לקרוא אותו.
shell-sleep-picture-blank = ריק
shell-sleep-picture-photo = תמונה משלי
shell-sleep-photo-none = עדיין לא נבחרה תמונה.
shell-sleep-photo-choose = בחירת תמונה
shell-sleep-photo-change = בחירת תמונה אחרת
shell-sleep-photo-none-here = אין תמונות בתיקייה הזו.
shell-sleep-photo-cannot = לא ניתן להשתמש בתמונה הזו: { $reason }
shell-sleep-fit-photo = התמונה על המסך
shell-sleep-fit-fit-photo = תמונה שלמה
shell-sleep-no-cover-found = בספר אין תמונת כריכה
shell-sleep-no-cover-log = אין תמונת כריכה של { $title } במסך השינה: { $reason }
shell-sleep-fit = הכריכה על המסך
shell-sleep-fit-crop = מילוי
shell-sleep-fit-fit = כריכה שלמה
shell-sleep-fit-stretch = מתיחה
shell-sleep-fit-original = גודל מקורי
shell-sleep-extra = מידע נוסף
shell-sleep-extra-title = שם הספר
shell-sleep-extra-wake = איך להעיר
shell-sleep-extra-battery = סוללה
shell-sleep-extra-time = מתי נכנס לשינה
shell-sleep-extra-journal = יומן קריאה משרת הסנכרון
shell-sleep-wake-power = יש ללחוץ על כפתור ההפעלה כדי להעיר
shell-sleep-wake-cover = יש לפתוח את הכיסוי כדי להעיר
shell-sleep-battery = סוללה %{ $percent }
shell-sleep-since = במצב שינה מאז { $time }

shell-dict-title = מילונים
shell-dict-count = { $count ->
    [0] אין
    [one] מילון אחד
   *[other] { $count } מילונים
}
shell-dict-on-device = במכשיר הזה
shell-dict-add = הוספה
shell-dict-none = עדיין אין מילונים. כדי לחפש מילה בלחיצה ארוכה עליה בספר, צריך להוסיף מילון.
shell-dict-words = { $count ->
    [one] מילה אחת
   *[other] { $count } מילים
}
shell-dict-move-up = העברת { $name } למעלה
shell-dict-looking-up = חיפוש מילים
shell-dict-first-for = הראשון לספרים ב{ $language }
shell-dict-lang-en = אנגלית
shell-dict-lang-he = עברית
shell-dict-first-none = אין
shell-dict-similar = גם מילים דומות
shell-dict-history = לשמור רשימה של המילים שחיפשתי
shell-dict-clear-history = ניקוי רשימת המילים
shell-dict-history-cleared = רשימת המילים שחיפשת נוקתה.
shell-dict-not-saved = לא ניתן היה לשמור את הגדרות המילונים.
shell-dict-add-title = הוספת מילון
shell-dict-from-file = הוספה מקובץ
shell-dict-stardict = StarDict
shell-dict-add-this = הוספת { $name }
shell-dict-add-none-here = אין מילון בתיקייה הזו
shell-dict-added = { $name } נוסף.
shell-dict-already = המילון הזה כבר נמצא במכשיר.
shell-dict-not-copied = לא ניתן היה להעתיק את קובצי המילון.

shell-action-sync = סנכרון
shell-action-syncing = מסנכרן…
shell-action-screen = מסך
shell-action-power = הפעלה
shell-power-restart = הפעלה מחדש
shell-power-off = כיבוי
shell-screen-title = מסך
shell-screen-close = סגירת לוח המסך
shell-screen-refresh = רענון
shell-screen-crisp = חד
shell-screen-balanced = מאוזן
shell-screen-fast = מהיר
shell-screen-fastest = הכי מהיר
shell-screen-crisp-about = לתמונות
shell-screen-balanced-about = לקריאה
shell-screen-fast-about = לגלילה
shell-screen-fastest-about = לציור ולווידאו
shell-screen-color = צבע
shell-screen-natural = טבעי
shell-screen-vivid = חי
shell-screen-gray = אפור
shell-screen-natural-about = קרוב למקור
shell-screen-vivid-about = חזק יותר, פחות מדויק
shell-screen-gray-about = בלי צבע
shell-screen-contrast = ניגודיות
shell-screen-strength = עוצמת הצבע
shell-screen-pen = ציור בעט
shell-screen-pen-boost = עט מהיר יותר, צריכת סוללה גבוהה יותר
shell-screen-app-size = גודל האפליקציה
shell-screen-gpu = שימוש ב-GPU בפתיחה הבאה
shell-screen-clean-every = ניקוי מלא כל
shell-screen-pages = { $count ->
    [one] עמוד אחד
   *[other] { $count } עמודים
}
shell-screen-this-app = רק לאפליקציה הזו
shell-screen-all-apps = לכל האפליקציות

shell-dict-language = שפה: { $language }
shell-dict-language-title = שפת המילון
shell-dict-any = כל שפה
shell-dict-pair = { $from }–{ $to }
shell-dict-licence-size = { $licence }, { $size }
shell-licence-gpl = GNU GPL { $version }
shell-licence-fdl = GNU FDL { $version }
shell-licence-by-sa = CC BY-SA { $version }
shell-licence-or-later = רישיון { $licence } או מאוחר יותר
shell-licence-and = { $first } ו־{ $second }
shell-dict-on-device-short = במכשיר
shell-dict-downloading = מוריד…
shell-dict-download = הורדה
shell-dict-download-this = הורדת { $name }
shell-dict-none-to-download = אין מילון להורדה בשפות האלה.
shell-dict-offline = לא ניתן היה להוריד את { $name }. כדאי לבדוק ש־Wi-Fi פועל ולנסות שוב.
shell-dict-server = לא ניתן להוריד את { $name } כרגע. כדאי לנסות שוב מאוחר יותר.
shell-dict-not-the-file = ההורדה של { $name } לא הייתה הקובץ הצפוי, ולכן לא נוסף.
shell-lang-afr = אפריקאנס
shell-lang-ara = ערבית
shell-lang-ast = אסטורית
shell-lang-bre = ברטונית
shell-lang-bul = בולגרית
shell-lang-cat = קטלאנית
shell-lang-ces = צ׳כית
shell-lang-ckb = כורדית סוראנית
shell-lang-cym = ולשית
shell-lang-dan = דנית
shell-lang-deu = גרמנית
shell-lang-ell = יוונית
shell-lang-eng = אנגלית
shell-lang-fra = צרפתית
shell-lang-gla = גאלית סקוטית
shell-lang-gle = אירית
shell-lang-hin = הינדי
shell-lang-hrv = קרואטית
shell-lang-hun = הונגרית
shell-lang-isl = איסלנדית
shell-lang-ita = איטלקית
shell-lang-jpn = יפנית
shell-lang-kha = קאסי
shell-lang-kmr = כורדית כורמנג׳ית
shell-lang-kur = כורדית
shell-lang-lat = לטינית
shell-lang-lit = ליטאית
shell-lang-mkd = מקדונית
shell-lang-nld = הולנדית
shell-lang-nno = נורווגית נינורשק
shell-lang-nob = נורווגית בוקמול
shell-lang-oci = אוקסיטנית
shell-lang-pol = פולנית
shell-lang-por = פורטוגזית
shell-lang-rom = רומנית
shell-lang-rus = רוסית
shell-lang-san = סנסקריט
shell-lang-slk = סלובקית
shell-lang-slv = סלובנית
shell-lang-spa = ספרדית
shell-lang-srp = סרבית
shell-lang-swe = שוודית
shell-lang-swh = סווהילית
shell-lang-tur = טורקית
shell-lang-wol = וולוף

shell-buttons-title = לחצני דפדוף
shell-buttons-reversed = הפוכים
shell-buttons-standard = רגילים
shell-buttons-this-device = המכשיר הזה
shell-buttons-reverse = היפוך הלחצנים
shell-buttons-follow = לפי איך שאני מחזיק
shell-buttons-setup = הגדרה בלחיצה
shell-buttons-remote-about = למדפדף או למכשיר אחר עם מקשים, אפשר להשתמש בהגדרה בלחיצה. ההגדרה נשמרת לפעם הבאה שהוא מתחבר.
shell-buttons-press-next = יש ללחוץ על הלחצן לעמוד הבא
shell-buttons-press-previous = עכשיו יש ללחוץ על הלחצן לעמוד הקודם
shell-buttons-got-next = העמוד הבא הוגדר, ב־{ $device }.
shell-buttons-done = הלחצנים הוגדרו
shell-buttons-saved = הם נשמרו עבור { $device }, ופועלים מעכשיו.
shell-buttons-same-device = יש ללחוץ על לחצן אחר באותו מכשיר.
shell-buttons-not-saved = לא ניתן היה לשמור את הגדרות הלחצנים.
shell-buttons-remote = שלט
shell-buttons-next-page = עמוד הבא
shell-buttons-previous-page = עמוד קודם
shell-buttons-turn = סיבוב המכשיר
shell-buttons-setup-title = הגדרת לחצנים
shell-buttons-step = שלב { $step } מתוך 2
shell-buttons-cancel = ביטול
shell-buttons-finished = סיום
shell-pen-title = עט
shell-pen-row-value = בדיקה וכיול
shell-pen-draw = ציירו כאן לבדיקה
shell-pen-clear = ניקוי
shell-pen-pressure = לחץ
shell-pen-tilt = הטיה
shell-pen-tool = כלי
shell-pen-button = לחצן
shell-pen-degrees = °{ $value }
shell-pen-tool-pen = עט
shell-pen-tool-eraser = מחק
shell-pen-button-none = אין
shell-pen-button-pressed = לחוץ
shell-pen-calibrate = כיול המיקום
shell-pen-not-done = עוד לא בוצע
shell-pen-done = בוצע
shell-pen-reset = איפוס המיקום
shell-pen-soft = רך
shell-pen-normal = רגיל
shell-pen-firm = קשה
shell-pen-ignore-hand = התעלמות מהיד בזמן כתיבה
shell-pen-side-button = לחצן הצד
shell-pen-side-erase = מחיקה
shell-pen-side-right-click = לחיצה ימנית
shell-pen-side-nothing = כלום
shell-pen-not-saved = לא ניתן היה לשמור את הגדרות העט.
shell-pen-calibrate-title = כיול העט
shell-pen-cross-title = הקישו על מרכז הצלב
shell-pen-cross-text = צלב { $n } מתוך 5. החזיקו את העט כמו בכתיבה.
shell-pen-cross-again = ההקשה הזאת הייתה רחוקה ביותר מ־3 מ״מ מהאחרות. הקישו שוב על צלב { $n }.
shell-pen-measured = העט נמדד
shell-pen-measured-text = הוא סטה בממוצע ב־{ $before } מ״מ, ועכשיו הוא סוטה ב־{ $after } מ״מ. כדי לשמור, הקישו על שמירה עם העט תוך 15 שניות.
shell-pen-save = שמירה
shell-pen-try-again = ניסיון נוסף
shell-pen-cancel = ביטול
shell-pen-save-with-pen = הקישו על שמירה עם העט. כך רואים שהמיקום החדש עובד.
shell-pen-not-kept-title = המיקום הקודם חזר
shell-pen-not-kept = לא הקשתם על שמירה עם העט תוך 15 שניות, ולכן שום דבר לא השתנה.
shell-pen-cannot-title = אי אפשר לכייל את העט עכשיו
shell-pen-cannot = נסו שוב מאוחר יותר, או הפעילו מחדש את המכשיר.
shell-mouse-title = עכבר ומשטח מגע
shell-mouse-speed = מהירות הסמן
shell-mouse-slow = איטית
shell-mouse-normal = רגילה
shell-mouse-fast = מהירה
shell-mouse-main-button = הכפתור הראשי
shell-mouse-left = שמאלי
shell-mouse-right = ימני
shell-mouse-natural = גלילה טבעית
shell-mouse-tap = הקשה ללחיצה
shell-mouse-edges = דחיפת הסמן אל מעבר לקצה העליון או התחתון עושה את מה שעושה החלקה מאותו קצה.
shell-mouse-wheel = בדפים של Kore Ink הגלגלת מדפדפת, ולחיצה ימנית עושה את מה שעושה לחיצה ארוכה.
shell-keyboard-title = מקלדת
shell-keyboard-on-screen = מקלדת על המסך
shell-keyboard-app = אפליקציית מקלדת
shell-keyboard-none = בלי
shell-keyboard-about-squeekboard = רגילה. שפות רבות, והגודל והשפות שלה נקבעים כאן.
shell-keyboard-about-wvkbd = קטנה ופשוטה. עם הגדרות משלה.
shell-keyboard-about-none = למקלדת אמיתית. בלעדיה נפתחת Squeekboard.
shell-keyboard-app-about = הגודל, השפות והפריסות נקבעים בעמוד המקלדת.
shell-keyboard-open-on-tap = פתיחה בהקשה על שדה טקסט
shell-keyboard-size = גודל
shell-keyboard-small = קטנה
shell-keyboard-normal = רגילה
shell-keyboard-large = גדולה
shell-keyboard-own-settings = לאפליקציית המקלדת הזו יש הגדרות משלה לגודל ולשפות.
shell-keyboard-fell-back = אפליקציית המקלדת שנבחרה הפסיקה לעבוד שלוש פעמים, ולכן משתמשים ב־Squeekboard במקומה.
shell-keyboard-languages = שפות
shell-keyboard-add = הוספה
shell-keyboard-languages-none = המקלדת משתמשת בשפת המערכת. אפשר להוסיף שפה כדי לבחור.
shell-keyboard-standard = רגילה
shell-keyboard-own = ערוכה
shell-keyboard-add-title = הוספת שפה
shell-keyboard-move-up = העברה למעלה
shell-keyboard-remove = הסרה
shell-keyboard-other = מקלדות אחרות
shell-keyboard-real = מקלדות חיצוניות
shell-keyboard-system = ברירת המחדל של המערכת
shell-keyboard-and = { $first } ו{ $second }
shell-keyboard-switch = מעבר עם Alt ו־Shift
shell-keyboard-try = ניסיון
shell-keyboard-try-field = הקלדה כאן
shell-keyboard-try-hint = כל מה שרוצים
shell-keyboard-not-saved = לא ניתן היה לשמור את הגדרות המקלדת.
shell-lang-heb = עברית
shell-lang-ukr = אוקראינית
shell-recents-title = אפליקציות פתוחות
shell-recents-close = סגירת רשימת האפליקציות הפתוחות
shell-recents-none = אין אפליקציות פתוחות.
shell-recents-more = { $count ->
    [one] ועוד אחת
   *[other] ועוד { $count }
}
shell-recents-open = מעבר אל { $name }
shell-recents-close-app = סגירת { $name }

shell-accounts-title = חשבונות
shell-accounts-not-signed-in = לא מחובר
shell-accounts-about = התחברות לשרת סנכרון משלך, שמדבר KOReader Sync או CrossPoint Sync, כדי לסנכרן מקומות קריאה, סימניות, הדגשות וסטטיסטיקת קריאה באמצעות תיקיות ‎.sdr של KOReader.
shell-accounts-server-address = כתובת השרת
shell-accounts-user = שם משתמש
shell-accounts-password = סיסמה
shell-accounts-create = יצירת חשבון
shell-accounts-sign-in = התחברות
shell-accounts-sign-out = התנתקות
shell-accounts-sign-out-title = להתנתק מ־{ $user }?
shell-accounts-sign-out-words = הספרים, ההדגשות וההערות נשארים במכשיר הזה. הסנכרון ייעצר עד שתתחברו שוב.
shell-accounts-signed-out = התנתקת.
shell-accounts-signed-in = התחברת. הסנכרון פועל עכשיו.
shell-accounts-checking = בודק את החשבון…
shell-accounts-fill-in = יש להזין שם משתמש וסיסמה תקינים.
shell-accounts-bad-server = יש להזין כתובת שרת שמתחילה ב־https:// או ב־http://.
shell-accounts-group = חשבון
shell-accounts-sync = סנכרון
shell-accounts-server = שרת
shell-accounts-syncs = מה מסונכרן
shell-accounts-kind-full = מיקום, הדגשות וסטטיסטיקה
shell-accounts-kind-place = מיקום בלבד
shell-accounts-last-sync = סנכרון אחרון
shell-accounts-never = אף פעם
shell-accounts-every = סנכרון מעצמו
shell-accounts-every-never = אף פעם
shell-accounts-every-minutes = כל { $minutes } דק׳
shell-accounts-every-hour = כל שעה
shell-accounts-on-sleep = סנכרון לפני שינה
shell-accounts-what-heading = מה לסנכרן
shell-accounts-highlights = הדגשות וסימניות
shell-accounts-stats = סטטיסטיקת קריאה
shell-accounts-share-sdr = שיתוף ‎.sdr עם KOReader
shell-accounts-sync-now = סנכרון עכשיו
shell-accounts-syncing = מסנכרן את הספרייה…
shell-accounts-sdr-note = ההערות נשמרות בפורמט ‎.sdr של KOReader, המשותף לקורא המובנה ול־KOReader. קבצים קודמים נשמרים כגיבוי ‎.old, ושדות לא מוכרים אינם משתנים.
shell-accounts-offline = לא ניתן להגיע לשרת. כדאי לבדוק את החיבור ולנסות שוב.
shell-accounts-certificate = תעודת האבטחה של השרת לא התקבלה.
shell-accounts-wrong = שם המשתמש או הסיסמה לא התקבלו.
shell-accounts-taken = שם המשתמש הזה כבר תפוס.
shell-accounts-forbidden = השרת לא אישר את הבקשה הזו.
shell-accounts-server-error = השרת החזיר שגיאה ({ $code }).
shell-accounts-bad-response = השרת החזיר תשובה ש־Kore Ink לא הצליח לקרוא.
shell-accounts-up-to-date = { $books ->
    [one] הכול מעודכן (ספר אחד נבדק).
   *[other] הכול מעודכן ({ $books } ספרים נבדקו).
}
shell-accounts-synced = { $books ->
    [one] סונכרן ספר אחד: התקבלו { $pulled } מיקומים, נשלחו { $pushed }, סונכרנו { $notes } הערות וסימניות, הועלו { $sessions } סשנים.
   *[other] סונכרנו { $books } ספרים: התקבלו { $pulled } מיקומים, נשלחו { $pushed }, סונכרנו { $notes } הערות וסימניות, הועלו { $sessions } סשנים.
}

shell-plugins-title = תוספים
shell-plugins-count = { $count ->
    [0] אין
    [one] אחד מותקן
   *[other] { $count } מותקנים
}
shell-plugins-none = אין תוספים מותקנים.
shell-plugins-yours = הותקן על ידך
shell-plugins-built-in = מובנה
shell-plugins-installed = מותקן
shell-plugins-install = התקנת תוסף
shell-plugins-about = תוסף מוסיף ל־Kore Ink, למשל מקור של ספרים. כדי להתקין תוסף, קודם מעתיקים את הקובץ שלו, שמסתיים ב־‎.tar, ב־‎.tar.xz או ב־‎.zip, למכשיר הזה, למשל לתיקיית הספרים.
shell-plugins-choose = בחירת קובץ תוסף
shell-plugins-none-here = אין כאן קובצי תוספים. קובצי תוספים מסתיימים ב־‎.tar, ב־‎.tar.xz או ב־‎.zip.
shell-plugins-gone = התוסף הזה כבר לא מותקן.
shell-plugins-remove = הסרה
shell-plugins-remove-title = להסיר את { $name }?
shell-plugins-remove-words = ספרים שהוא כבר הוסיף נשארים בספרייה. ההגדרות שלו נשמרות למקרה שיותקן שוב.
shell-plugins-removed = { $name } הוסר.
shell-plugins-built-in-words = התוסף הזה הגיע עם Kore Ink או עם המערכת, ומוסר יחד איתן.
shell-plugins-checking = בודק את הקובץ…
shell-plugins-ready = בקובץ הזה נמצא { $name }.
shell-plugins-replaces = הוא מחליף את העותק שהתקנת קודם.
shell-plugins-replaces-built-in = הוא ישמש במקום התוסף המובנה מאותו סוג.
shell-plugins-warning = תוסף הוא תוכנה. כדאי להתקין רק תוספים מאנשים שסומכים עליהם.
shell-plugins-install-button = התקנה
shell-plugins-installed-now = { $name } הותקן.
shell-plugins-adds = מה הוא מוסיף
shell-plugins-sources = מקורות תוספים
shell-plugins-sources-count = { $count ->
    [0] אין
    [one] מקור אחד
   *[other] { $count } מקורות
}
shell-plugins-sources-none = עדיין אין מקורות תוספים.
shell-plugins-sources-about = מקור תוספים הוא כתובת אינטרנט של רשימת תוספים להורדה. ב־Kore Ink אין מקור מובנה: כדאי להוסיף רק מקורות שסומכים עליהם.
shell-plugins-source-add = הוספת מקור
shell-plugins-source-address = כתובת המקור
shell-plugins-source-add-about = לדוגמה, plugins.example.org, או כתובת של מאגר GitHub ציבורי עם תיקיות תוספים. כתובת ברשת שלך יכולה להתחיל ב־http://‎.
shell-plugins-source-add-button = הוספה
shell-plugins-source-reading = קורא את הרשימה…
shell-plugins-source-bad-address = יש להקליד כתובת כמו plugins.example.org. רק כתובות ברשת שלך יכולות להתחיל ב־http://‎.
shell-plugins-source-offline = לא ניתן להגיע למקור. כדאי לבדוק את ה־Wi-Fi ואת הכתובת.
shell-plugins-source-not-a-list = אין רשימת תוספים בכתובת הזו.
shell-plugins-source-not-the-file = ההורדה אינה הקובץ שהרשימה מתארת, ולכן לא נעשה בה שימוש.
shell-plugins-source-empty = אין תוספים ברשימה הזו.
shell-plugins-source-remove = הסרת המקור הזה
shell-plugins-name-version = { $name } { $version }
shell-plugins-get-button = הורדה
shell-plugins-again-button = הורדה מחדש
shell-plugins-downloading = מוריד…
shell-plugins-adds-books = מקור של ספרים
shell-plugins-adds-search = חיפוש במקור הזה
shell-plugins-adds-opens = פתיחת קבצים מהסוגים האלה: { $types }
shell-plugins-adds-home = מקטע או עמוד בלשונית הספרים
shell-plugins-adds-reader = פקודות בקורא המובנה
shell-plugins-adds-nothing = שום דבר שהגרסה הזו של Kore Ink משתמשת בו
shell-plugins-network-none = לדבריו הוא לא משתמש ברשת. Kore Ink לא בודק את זה.
shell-plugins-network-any = לדבריו הוא עשוי להתחבר לכל מקום ברשת. Kore Ink לא בודק את זה.
shell-plugins-network = לדבריו הוא מתחבר אל { $places }. Kore Ink לא בודק את זה.
shell-plugins-kept-apart = הוא רץ בנפרד מהקבצים שלך: הוא רואה רק את התיקיות שלו ואת תיקיית ההורדות.
shell-plugins-not-kept-apart = הוא יכול לקרוא את הקבצים שלך, כי bubblewrap לא מותקן כדי להפריד תוספים.
shell-plugins-not-a-plugin = הקובץ הזה אינו תוסף ש־Kore Ink יכול להתקין. ייתכן שהוא פגום, או שיש בו קישורים או דברים אחרים שאסור שיהיו בתוסף.
shell-plugins-no-manifest = אין בקובץ הזה plugin.toml, ולכן הוא אינו תוסף.
shell-plugins-bad-manifest = אי אפשר לקרוא את ה־plugin.toml של התוסף הזה.
shell-plugins-newer = התוסף הזה צריך גרסה חדשה יותר של Kore Ink.
shell-plugins-no-program = התוכנה שהתוסף הזה צריך לא נמצאת בקובץ.
shell-plugins-too-large = הקובץ הזה גדול מדי בשביל תוסף.
shell-plugins-no-space = אין מספיק מקום במכשיר.
shell-plugins-unreadable = לא ניתן היה לקרוא את הקובץ, או לכתוב לתיקיית התוספים.

## Reading stats (docs/10, Stats.png).

shell-stats-title = סטטיסטיקת קריאה
shell-stats-week = 7 הימים האחרונים
shell-stats-month = 4 שבועות
shell-stats-year = השנה
shell-stats-time-read = זמן קריאה
shell-stats-finished = הסתיימו
shell-stats-days-read = ימי קריאה
shell-stats-days-of = { $read } מתוך { $days }
shell-stats-per-day = דקות ביום
shell-stats-per-week = דקות בשבוע
shell-stats-per-month = שעות בחודש
shell-stats-bar-value = { $when }: { $time }
shell-stats-today = היום
shell-stats-minutes = { $minutes } דק׳
shell-stats-hours = { $hours } שע׳
shell-stats-hours-minutes = { $hours } שע׳ { $minutes } דק׳
shell-stats-nothing = עדיין לא נקרא דבר בזמן הזה.
shell-stats-row-value = { $time } ב־7 ימים
shell-library-row-time-read = זמן קריאה

## Themes

shell-theme-title = ערכת נושא
shell-theme-built-in = מובנית
shell-theme-built-in-color = מובנית, בצבע
shell-theme-made = נוצרה על ידך
shell-theme-added = נוספה מקובץ
shell-theme-in-use = בשימוש
shell-theme-corrected = חלק מהטקסט בערכה הזו יהיה חלש מדי במסך הזה, ולכן הוא מוצג בשחור או בלבן.
shell-theme-customize = התאמה של { $name }
shell-theme-rename-delete = שינוי שם או מחיקה
shell-theme-delete = מחיקת הערכה
shell-theme-delete-button = מחיקה
shell-theme-add = הוספה מקובץ
shell-theme-tap-control = יש להקיש על פקד ואז לבחור את הצבע שלו.
shell-theme-corners = פינות
shell-theme-borders = מסגרות
shell-theme-shading = הצללה
shell-theme-spacing = ריווח
shell-theme-square = ישרות
shell-theme-round = מעוגלות
shell-theme-rounder = עגולות יותר
shell-theme-thin = דקות
shell-theme-medium = בינוניות
shell-theme-thick = עבות
shell-theme-none = בלי
shell-theme-light = קלה
shell-theme-medium-shade = בינונית
shell-theme-heavy = כבדה
shell-theme-compact = צפוף
shell-theme-normal = רגיל
shell-theme-roomy = מרווח
shell-theme-readable = קל לקריאה במסך הזה, וגם בשחור־לבן.
shell-theme-share = שיתוף כקובץ
shell-theme-save = שמירה
shell-theme-shared = נשמר בשם { $file }. אפשר להעתיק את הקובץ כדי לשתף את הערכה.
shell-theme-saved = { $name } נשמרה ונמצאת בשימוש.
shell-theme-new-name = שם לערכה החדשה
shell-theme-new-name-about = ערכות מובנות נשארות כמו שהן, ולכן השינויים ב־{ $name } נשמרים כערכה חדשה.
shell-theme-name = שם
shell-theme-name-not-allowed = אי אפשר להשתמש בשם הזה. אפשר להשתמש באותיות, מספרים ורווחים.
shell-theme-delete-title = למחוק את { $name }?
shell-theme-delete-words = הערכה תימחק מהמכשיר, וייעשה שוב שימוש בערכה הפשוטה.
shell-theme-deleted = { $name } נמחקה.
shell-theme-choose = בחירת קובץ ערכה
shell-theme-none-here = אין כאן קובצי ערכות. שמות של קובצי ערכות מסתיימים ב־.koretheme.
shell-theme-added-done = { $name } נוספה ונמצאת בשימוש.
shell-theme-added-with-problems = { $name } נוספה ונמצאת בשימוש. { $count ->
    [one] הגדרה אחת לא נקראה, ולכן היא כמו בערכה הפשוטה.
   *[other] { $count } הגדרות לא נקראו, ולכן הן כמו בערכה הפשוטה.
}
shell-theme-too-large = הקובץ גדול מדי בשביל ערכה. ערכה היא לכל היותר 64KB.
shell-theme-not-theme = הקובץ הזה אינו ערכה.
shell-theme-green = ירוק
shell-theme-blue = כחול
shell-theme-violet = סגול
shell-theme-pink = ורוד
shell-theme-orange = כתום
shell-theme-yellow = צהוב
shell-theme-gray = אפור
shell-theme-white = לבן
shell-tab-unlock = ביטול נעילה
shell-pin-line = יש ללחוץ { $button } בסיום
shell-pin-password-line = יש להקליד את הסיסמה ואז ללחוץ { $button }
shell-pin-password-field = סיסמה
shell-pin-typed =
    { $count ->
        [0] לא הוקלד דבר
        [one] הוקלדה ספרה אחת
       *[other] הוקלדו { $count } ספרות
    }
shell-pin-erase = מחיקה
shell-pin-digit = { $digit }
shell-pin-use-pin = שימוש ב-PIN
shell-pin-use-password = שימוש בסיסמה
shell-pin-open = פתיחה
shell-pin-password-only = יותר מדי ניסיונות שגויים. הפעם יש להשתמש בסיסמה, ואחר כך ה-PIN יעבוד שוב.
shell-pin-wait =
    PIN שגוי. אפשר לנסות שוב בעוד { $seconds } שניות. { $left ->
        [one] נשאר ניסיון אחד לפני שרק הסיסמה תעבוד.
       *[other] נשארו { $left } ניסיונות לפני שרק הסיסמה תעבוד.
    }
shell-pin-wrong =
    PIN שגוי. { $left ->
        [one] נשאר ניסיון אחד לפני שרק הסיסמה תעבוד.
       *[other] נשארו { $left } ניסיונות לפני שרק הסיסמה תעבוד.
    }
shell-pin-wrong-password = זה לא נכון. אפשר לנסות שוב.
shell-pin-cannot-check = אי אפשר לבדוק כרגע. אפשר לנסות שוב או להפעיל מחדש את המכשיר.
shell-users-title = משתמשים
shell-users-count =
    { $count ->
        [one] אדם אחד
       *[other] { $count } אנשים
    }
shell-users-people = אנשים
shell-users-add = הוספה
shell-users-you-admin = את/ה. יכול/ה לשנות את המכשיר
shell-users-you = את/ה. ספרים והגדרות משלך
shell-users-admin = יכול/ה לשנות את המכשיר
shell-users-standard = ספרים והגדרות משלו/ה
shell-users-gone = האדם הזה כבר לא במכשיר.
shell-users-name = שם
shell-users-user-name = שם משתמש
shell-users-can-change = יכול/ה לשנות את המכשיר
shell-users-last-admin = תמיד צריך להיות אדם אחד שיכול לשנות את המכשיר, ולכן ההגדרה הזו נשארת.
shell-users-account = חשבון
shell-users-pin = PIN
shell-users-change-password = שינוי סיסמה
shell-users-signing-in = כניסה
shell-users-reading-open = פתיחה בלי PIN, לקריאה בלבד
shell-wake-heading = כשהמכשיר מתעורר או נדלק
shell-wake-ask = לבקש PIN
shell-wake-as-left-words = שום דבר לא נשאל. התקנה, עדכון ושינוי משתמשים עדיין דורשים את הסיסמה.
shell-wake-reading-words = הספרים שלך נפתחים בלי PIN. כל השאר דורש אותו.
shell-wake-ask-words = רק לוח ה־PIN מוצג, ואין מה לקרוא לפניו.
shell-users-what-stays-open = מה נשאר פתוח
shell-reading-title = מצב קריאה
shell-reading-lock-now = נעילה למצב קריאה עכשיו
shell-users-remove = הסרת המשתמש
shell-users-not-allowed = לא שונה: זה לא הותר, או שלא ניתנה סיסמה.
shell-users-failed = לא שונה: שירות המשתמשים של המכשיר לא ענה.
shell-reading-open-heading = פתוח בלי PIN
shell-reading-open-words = הספרים, ההערות, ההדגשות והמקום שלך. מילונים, עיצוב עמוד, האור ומצב כהה.
shell-reading-also-open = פתוח גם
shell-reading-books = ספרים
shell-reading-books-all = כולם
shell-reading-books-folder = תיקייה אחת
shell-reading-catalog = קבלת ספרים מהקטלוג
shell-reading-plugins = שימוש בתוספים בתוך ספר
shell-reading-new-wifi = הצטרפות לרשתות Wi-Fi חדשות
shell-reading-always-locked = תמיד נעול
shell-reading-locked-words = אפליקציות, קבצים, מחיקת ספרים וכל שאר ההגדרות דורשים את ה-PIN. התקנה ושינוי משתמשים דורשים את הסיסמה.
shell-reading-limits = מצב קריאה הוא נעילה על ההפעלה שלך, כמו מסך נעילה של טלפון. הכול עדיין רץ בשמך, ולכן תקלה חמורה ב-Kore Ink או בקובץ ספר עלולה להגיע לקבצים שלך, והמכשיר לא מוצפן. כדי להשאיל אותו, כדאי לבחור תיקייה אחת או להוסיף משתמש לאדם הזה.
shell-reading-built-in-reader = מצב קריאה תמיד פותח ספרים בקורא של Kore Ink, שאפשר לנעול. קוראים אחרים יכולים לפתוח קבצים ואפליקציות.
shell-reading-after-sleep = אחרי שינה
shell-reading-as-left = כפי שהשארתי
shell-reading-ask = לשאול
shell-pin-about = PIN הוא 4 עד 8 ספרות. הוא מכניס אותך במכשיר הזה ופותח את מצב הקריאה. התקנה, עדכון ושינוי משתמשים תמיד דורשים את הסיסמה.
shell-pin-change = שינוי PIN
shell-pin-set = הגדרת PIN
shell-pin-remove = הסרת PIN
shell-pin-not-same = שני ה-PIN לא היו זהים. יש להקליד שוב את ה-PIN החדש.
shell-pin-new = PIN חדש
shell-pin-again = הקלדה נוספת
shell-pin-rules = 4 עד 8 ספרות
shell-pin-next = הבא
shell-pin-too-simple = קל מדי לנחש את ה-PIN הזה, כמו 1234 או 0000. כדאי לבחור אחר.
shell-password-about = הסיסמה נדרשת להתקנה, לעדכון ולשינוי משתמשים, והיא עובדת בכל מקום שה-PIN עובד.
shell-password-new = סיסמה חדשה
shell-password-again = שוב הסיסמה החדשה
shell-password-save = שמירה
shell-password-not-same = שתי הסיסמאות לא היו זהות.
shell-users-add-title = הוספת משתמש
shell-setup-user-words = פעולה זו יוצרת משתמש Linux רגיל, כמו בכל מחשב.
shell-password-title = סיסמה
shell-users-need-name = יש להקליד שם.
shell-users-bad-user-name = שם משתמש מורכב מאותיות לטיניות קטנות, ספרות, ‎-‎ ו-_, ומתחיל באות.
shell-users-taken = שם המשתמש הזה כבר בשימוש במכשיר.
shell-users-need-password = יש להקליד סיסמה.
shell-users-remove-title = להסיר את { $name }?
shell-users-remove-words = האדם לא יוכל עוד להיכנס. הספרים וההערות נשארים בתיקייה שלו במכשיר.
shell-permission-title = הרשאה
shell-permission-who = הסיסמה של מי
shell-permission-words = זה משנה את המכשיר. נדרשת הסיסמה של מי שיכול לעשות זאת.
shell-permission-allow = אישור
shell-permission-root = מנהל המערכת
shell-permission-wrong = הסיסמה הזו לא עבדה. אפשר לנסות שוב.
shell-tour-settings-words-locked = גלגל השיניים בסוף הלשוניות פותח את ההגדרות. במצב קריאה הוא מנעול, שנפתח עם ה-PIN.
shell-greeter-window = כניסה
shell-greeter-title = מי קורא?
shell-greeter-reading = נפתח במצב קריאה
shell-greeter-pin = PIN או סיסמה
shell-greeter-password = סיסמה
shell-greeter-sleep = שינה
shell-greeter-nobody = עדיין אין מי שיכול להיכנס במכשיר הזה. אפשר להוסיף אדם ממחשב אחר, או להגדיר את המכשיר מחדש.
shell-greeter-failed = לא ניתן להיכנס. אפשר לנסות שוב, או לכבות ולהדליק את המכשיר.
shell-greeter-failed-log = הכניסה נכשלה: { $reason }
shell-greeter-no-service = הכניסה פועלת רק כשהמכשיר עולה.
shell-users-this-device = המכשיר הזה
shell-start-title = כשהמכשיר עולה
shell-start-reading = פתיחת הספרים שלי במצב קריאה
shell-start-reading-note = מומלץ. הספרים שלך נפתחים מיד, וכל השאר דורש את ה-PIN שלך.
shell-start-ask = לשאול מי קורא
shell-start-ask-note = כל אחד לוחץ קודם על השם שלו.
shell-start-everything = פתיחת הכול
shell-start-everything-note = כל מי שמחזיק את המכשיר יכול להשתמש בכולו, בלי PIN ובלי סיסמה.
shell-start-value-reading = { $name }, מצב קריאה
shell-start-value-everything = { $name }, הכול
shell-start-someone-else = עכשיו: { $now }. בחירה כאן תהפוך את זה לשלך.
shell-switch-user = החלפת משתמש
shell-switch-user-title = לצאת?
shell-switch-user-words = האפליקציות שלך ייסגרו, והמכשיר ישאל מי קורא. הספרים שומרים על המקום.
shell-switch-user-sign-out = יציאה
shell-switch-user-failed = לא ניתן לצאת. אפשר לכבות ולהדליק את המכשיר.
shell-setup-pin-title = חדש: PIN
shell-setup-pin-words = Kore Ink עודכן. הספרים וההגדרות שלך כאן. יש שני דברים חדשים, ואפשר לדלג על שניהם.
shell-setup-pin-done = ה-PIN שלך נקבע. אפשר לשנות אותו בהגדרות, משתמשים.
shell-setup-reading-words = אפשר להשאיל את המכשיר או להשאיר אותו בחוץ: רק הספרים שלך נפתחים בלי PIN. אפשר לשנות את זה בהגדרות, משתמשים.
shell-setup-me-title = למי המכשיר הזה?
shell-setup-me-words = השם והסיסמה שלך שומרים על הספרים וההגדרות שלך. אפשר להוסיף אנשים אחרים אחר כך.
shell-setup-me-skip = דילוג יוצר משתמש בשם קורא בלי סיסמה. עד שמישהו יבחר סיסמה, כל מי שמחזיק את המכשיר יכול לבחור סיסמה ולקחת אותו.
shell-setup-reader-name = קורא
shell-setup-password-again = שוב את הסיסמה
shell-setup-start-words = ומה נפתח אחרי שינה. אפשר לשנות את שניהם בהגדרות, משתמשים.
shell-setup-finish-failed = לא ניתן לסיים את ההגדרה. אפשר לכבות ולהדליק את המכשיר כדי לנסות שוב.
shell-setup-pin-new-title = PIN
shell-setup-pin-new-words = אפשר להקליד כמה ספרות במקום הסיסמה, רק במכשיר הזה. אפשר לדלג על זה.

## עריכת פרטי ספר ושינוי כמה ספרים יחד

shell-library-choose = בחירת ספרים
shell-library-edit-details = עריכת פרטים
shell-edit-field-title = שם הספר
shell-edit-field-author = סופר
shell-edit-field-sort = מיון הסופר לפי
shell-edit-field-series = סדרה
shell-edit-field-number = מספר בסדרה
shell-edit-field-language = שפה
shell-edit-field-year = שנה
shell-edit-cover = כריכה
shell-edit-only-here = רק במכשיר הזה.
shell-edit-only-here-words = קובץ הספר, והשרת או הקטלוג שממנו הגיע, עשויים עדיין להציג את הפרטים הישנים.
shell-edit-use-own = הפרטים של הספר עצמו
shell-edit-save = שמירה
shell-edit-own-value = בספר עצמו: { $value }
shell-edit-own-none = בספר עצמו: אין
shell-edit-no-title = לספר צריך להיות שם.
shell-edit-not-a-number = המספר בסדרה הוא מספר, כמו 2 או 1.5.
shell-edit-not-a-year = השנה היא מספר, כמו 2019.
shell-edit-not-a-language = יש לבחור את השפה מהרשימה.
shell-edit-not-a-picture = אי אפשר להשתמש בתמונה הזאת. יש לבחור תמונת PNG,‏ JPEG,‏ GIF או WebP עד 8 MB.
shell-edit-no-language = בלי שפה
shell-edit-cover-title = בחירת תמונה
shell-edit-cover-none = אין תמונות בתיקיית התמונות או בתיקיות הספרים.
shell-edit-cover-own = הכריכה של הספר עצמו
shell-edit-cover-chosen = { $name }, נבחרה
shell-choose-title = בחירת ספרים
shell-choose-add-to-series = הוספה לסדרה { $series }
shell-choose-count = { $count ->
    [0] לא נבחרו ספרים
    [one] נבחר ספר אחד
   *[other] נבחרו { $count } ספרים
}
shell-choose-next = המשך
shell-choose-add = הוספה לסדרה
shell-chosen-set-series = קביעת סדרה
shell-chosen-set-author = קביעת סופר
shell-chosen-add-collection = הוספה לאוסף
shell-chosen-status = שינוי מצב
shell-name-series-words = { $count ->
    [one] הסדרה של ספר אחד. אפשר להשאיר ריק כדי שלא יהיה בסדרה.
   *[other] הסדרה של { $count } ספרים. אפשר להשאיר ריק כדי שלא יהיו בסדרה.
} כדאי לבחור שם מהרשימה למטה, כדי שסדרה אחת לא תהפוך לשתיים.
shell-name-author-words = { $count ->
    [one] הסופר של ספר אחד.
   *[other] הסופר של { $count } ספרים.
} בין שני שמות יש לשים פסיק.
shell-name-rename-words = כל הספרים בסדרה { $series } יעברו לשם החדש, רק במכשיר הזה.
shell-series-add-books = הוספת ספרים
shell-series-rename = שינוי שם הסדרה

## הגדרות > מחוות

shell-gestures-title = מחוות
shell-gestures-in-use = { $count ->
    [one] אחת בשימוש
   *[other] { $count } בשימוש
}
shell-gesture-edge-top = החלקה למטה מהקצה העליון
shell-gesture-edge-bottom = החלקה למעלה מהקצה התחתון
shell-gesture-edge-bottom-hold = החלקה למעלה והחזקה
shell-gesture-corner-right = החלקה למעלה מהפינה הימנית התחתונה
shell-gesture-corner-left = החלקה למעלה מהפינה השמאלית התחתונה
shell-gesture-two-down = החלקה למטה בשתי אצבעות
shell-gesture-two-up = החלקה למעלה בשתי אצבעות
shell-gesture-two-tap = הקשה בשתי אצבעות
shell-gesture-slide-left = החלקה לאורך הקצה השמאלי
shell-gesture-do-none = כלום
shell-gesture-do-home = דף הבית
shell-gesture-do-back = חזרה
shell-gesture-do-recents = אפליקציות אחרונות
shell-gesture-do-quick-settings = הגדרות מהירות
shell-gesture-do-screen-panel = מצבי מסך
shell-gesture-do-clean = ניקוי המסך
shell-gesture-do-next-refresh = מצב הרענון הבא
shell-gesture-do-light = תאורה קדמית
shell-gesture-do-dark = מצב כהה
shell-gesture-do-rotate = סיבוב
shell-gesture-do-sleep = שינה
shell-gesture-do-light-level = עוצמת התאורה
shell-gesture-do-warmth-level = חמימות
shell-gesture-do-reading-mode = מצב קריאה
shell-gesture-do-app = פתיחת אפליקציה
shell-gesture-on-or-off = הפעלה או כיבוי
shell-gesture-follows = לפי תנועת האצבע
shell-gesture-choose = בחירה
shell-gesture-no-apps = אין עדיין אפליקציות לפתיחה.
shell-gestures-in-apps = מחוות גם בתוך אפליקציות
shell-gestures-edge = רוחב הקצה
shell-gestures-edge-small = צר
shell-gestures-edge-normal = רגיל
shell-gestures-edge-large = רחב
shell-gestures-edge-mm = { $mm } מ״מ מהקצה
shell-gestures-edge-note = מקצה רחב קל יותר להתחיל, והוא לוקח יותר מהמסך מהאפליקציות.
shell-gestures-standard = החזרת המחוות הרגילות
shell-gestures-standard-done = המחוות הרגילות חזרו.
shell-gestures-not-saved = לא ניתן היה לשמור את השינוי.

## הגדרות > מסך > הסרגל העליון

shell-topbar-title = הסרגל העליון
shell-topbar-preview = תצוגה מקדימה
shell-topbar-clock = שעון
shell-topbar-wifi = Wi-Fi
shell-topbar-light = תאורה קדמית
shell-topbar-battery = סוללה
shell-topbar-always = תמיד
shell-topbar-when-on = כשפועל
shell-topbar-hidden = מוסתר
shell-topbar-percent = אחוזים
shell-topbar-icon = סמל
shell-topbar-choice = { $part }: { $choice }
shell-topbar-note = התצוגה המקדימה מראה הכול פועל. הקשה על הסרגל העליון תמיד פותחת את ההגדרות המהירות, גם כשהכול מוסתר.

## Editing a keyboard layout

shell-layout-edit = עריכת הפריסה
shell-layout-title = פריסת { $language }
shell-layout-none = אי אפשר לערוך את הפריסה הזאת.
shell-layout-broken = אי אפשר לקרוא את הפריסה ששמרת, ולכן זו הפריסה הרגילה. שמירה תחליף אותה.
shell-layout-letters = אותיות
shell-layout-capitals = אותיות גדולות
shell-layout-symbols = סמלים
shell-layout-key = מקש: { $key }
shell-layout-move-left = הזזה שמאלה
shell-layout-move-right = הזזה ימינה
shell-layout-add = הוספת מקש
shell-layout-remove = הסרה
shell-layout-types = המקש מקליד
shell-layout-width = רוחב
shell-layout-width-choice = רוחב: { $choice }
shell-layout-narrow = צר
shell-layout-normal = רגיל
shell-layout-wide = רחב
shell-layout-standard = חזרה לרגילה
shell-layout-undo = ביטול
shell-layout-standard-done = הפריסה הרגילה חזרה. ביטול יחזיר את שלך.
shell-layout-undone = הפריסה שלך חזרה.
shell-layout-save = שמירה
shell-layout-saved = נשמר. המקלדת תשתמש בה בפעם הבאה שתיפתח.
shell-layout-not-saved = לא היה אפשר לשמור את הפריסה: { $reason }
shell-layout-empty-row = לא נשמר: באחת השורות אין מקשים.
shell-layout-empty-key = לא נשמר: אחד המקשים לא מקליד כלום. אפשר להקליד בו משהו או להסיר אותו.
shell-layout-missing = לא נשמר: בכל תצוגה צריך את { $key }.
shell-layout-note = נשמר כקובץ שאפשר להעתיק למכשיר אחר.
shell-key-shift = Shift
shell-key-delete = מחיקה
shell-key-enter = Enter
shell-key-space = רווח
shell-key-symbols = 123
shell-key-letters = אבג
shell-key-language = שפה


## שחזור (docs/23)
shell-recovery-title = שחזור
shell-recovery-start-normally = הפעלה רגילה
shell-recovery-start-safely = הפעלה בטוחה
shell-recovery-go-back = חזרה לגרסה { $version }
shell-recovery-reset = איפוס המכשיר
shell-recovery-about = הפעלה בטוחה מפעילה את Kore Ink בלי התוספים וערכת העיצוב שלך, כדי לבדוק אם אחד מהם גורם לבעיה. שום דבר לא נמחק.
shell-recovery-safe-now = כרגע Kore Ink פועל בהפעלה בטוחה: התוספים וערכת העיצוב שלך כבויים. הפעלה רגילה מחזירה אותם.
shell-safe-title = הפעלה בטוחה
shell-safe-starts = בזמן ההפעלה Kore Ink נעצר, ולכן הופעל בלי התוספים וערכת העיצוב שלך.
shell-safe-crashed = מכיוון ש-Kore Ink נעצר שוב ושוב, הוא הופעל מחדש בלי התוספים וערכת העיצוב שלך.
shell-safe-chosen = הפעלת את Kore Ink בלי התוספים וערכת העיצוב שלך.
shell-safe-kept = הספרים, ההערות, ההגדרות והאפליקציות שלך נשמרו. אם תוסף שהוספת לאחרונה גורם לבעיה, אפשר להסיר אותו בתוספים.
shell-safe-keep = המשך בהפעלה בטוחה
shell-safe-plugins = הפעלה בטוחה: התוספים שלך כבויים עד הפעלה רגילה של Kore Ink. עדיין אפשר להסיר תוסף כאן.
shell-safe-theme = הפעלה בטוחה: ערכת העיצוב הפשוטה בשימוש עד הפעלה רגילה של Kore Ink.
shell-went-back-title = חזרה לגרסה קודמת של Kore Ink
shell-went-back = גרסה { $from } לא הופעלה, ולכן הותקנה שוב גרסה { $to }. הספרים וההגדרות שלך נשמרו.
shell-recovery-ok = אישור
shell-recovery-go-back-title = חזרה לגרסה קודמת
shell-recovery-back-words = תותקן שוב גרסה { $version } של Kore Ink, הגרסה האחרונה שעבדה במכשיר הזה. הספרים וההגדרות נשמרים. נדרשת הסיסמה של מי שיכול לשנות את המכשיר.
shell-recovery-go-back-button = חזרה
shell-recovery-going-back = חוזרים לגרסה הקודמת. יש להשאיר את המכשיר דלוק.
shell-recovery-back-done = גרסה { $version } הותקנה. יש להפעיל את המכשיר מחדש כדי להשתמש בה.
shell-recovery-back-nothing = אין במכשיר גרסה קודמת לחזור אליה.
shell-recovery-back-damaged = הגרסה הקודמת שנשמרה במכשיר לא עברה את הבדיקות, ולכן לא הותקנה.
shell-recovery-back-failed = החזרה לגרסה הקודמת לא הצליחה. אפשר לנסות שוב, או להתקין את העדכון שוב.
shell-recovery-hold = להחזיק כדי לאפס
shell-recovery-holding = להמשיך להחזיק: { $seconds }
shell-reset-goes = כל מי שבמכשיר יוסר, עם ההערות, מקומות הקריאה, ההגדרות, קודי ה-PIN וקודי השחזור. רשתות Wi-Fi שמורות יישכחו. אחר כך המכשיר יופעל מחדש עם ההגדרה הראשונית.
shell-reset-stays = אפליקציות שהותקנו לכולם וגרסת Kore Ink נשארות.
shell-reset-keep-books = לשמור את הספרים
shell-reset-button = איפוס
shell-reset-hold-keeping = יש להחזיק את הכפתור 5 שניות כדי לאפס. הספרים נשמרים ועוברים לאדם הראשון שיוגדר אחר כך.
shell-reset-hold-all = יש להחזיק את הכפתור 5 שניות כדי לאפס. הכול נמחק, גם הספרים.
shell-reset-asking = מבקשים את האיפוס…
shell-reset-restarting = המכשיר מופעל מחדש עכשיו ומתאפס.
shell-reset-failed = לא ניתן היה להתחיל את האיפוס. שום דבר לא נמחק.
shell-code-title = קוד שחזור
shell-code-about = קוד שחזור מאפשר לקבוע סיסמה חדשה אם שכחת את שלך. יש בו 16 ספרות, שכדאי לרשום ולשמור הרחק מהמכשיר. הוא עובד פעם אחת.
shell-code-have = יש לך קוד שחזור.
shell-code-none = אין לך קוד שחזור.
shell-code-make = יצירת קוד שחזור
shell-code-make-new = יצירת קוד חדש
shell-code-remove = הסרת הקוד
shell-code-write-down = כדאי לרשום את הקוד עכשיו:
shell-code-digits = קוד שחזור: { $digits }
shell-code-once = הוא מוצג רק פעם אחת. קוד קודם כבר לא עובד.
shell-code-written = רשמתי אותו
shell-users-set-password = קביעת סיסמה חדשה
shell-password-for = סיסמה חדשה עבור { $name }. כדאי למסור אותה, ואפשר לשנות אותה אחר כך.
shell-forgot-button = שכחת את הסיסמה?
shell-forgot-title = שכחת את הסיסמה?
shell-forgot-ask-heading = לבקש עזרה
shell-forgot-ask = אפשר לבקש מ-{ $names } לקבוע לך סיסמה חדשה בהגדרות > משתמשים.
shell-forgot-no-admin = אין במכשיר הזה מישהו אחר שיכול לקבוע לך סיסמה חדשה.
shell-forgot-code = אם רשמת את קוד השחזור, אפשר לקבוע איתו סיסמה חדשה.
shell-forgot-use-code = שימוש בקוד השחזור
shell-forgot-no-code = אין לך קוד שחזור.
shell-forgot-reset = אם שום דבר אחר לא עוזר, אפשר לאפס את המכשיר. הכול נמחק, גם הספרים.
shell-reset-forgotten-goes = כל מה שבמכשיר יימחק: כל מי שבו, הספרים, ההערות, ההגדרות, קודי ה-PIN וקודי השחזור, ורשתות Wi-Fi שמורות. אחר כך המכשיר יופעל מחדש עם ההגדרה הראשונית.
shell-forgot-type-code = יש להקליד את 16 הספרות של קוד השחזור.
shell-forgot-next = הבא
shell-forgot-code-length = בקוד שחזור יש 16 ספרות.
shell-forgot-new-password = סיסמה חדשה
shell-forgot-code-wrong =
    הקוד לא עבד. { $left ->
        [one] נשאר ניסיון אחד, ואחריו צריך לחכות שעה.
       *[other] נשארו { $left } ניסיונות, ואחריהם צריך לחכות שעה.
    }
shell-forgot-code-wait = אפשר לנסות שוב בעוד { $seconds } שניות.
shell-forgot-code-refused = יותר מדי קודים שגויים. אפשר לנסות שוב בעוד { $minutes } דקות.
shell-forgot-code-failed = לא ניתן היה לקבוע את הסיסמה. אפשר לנסות שוב.
shell-forgot-password-set = הסיסמה שלך שונתה. אפשר להקליד אותה כדי לפתוח.

shell-backup-title = גיבוי
shell-backup-last = נוצר לאחרונה ב־{ $date }
shell-backup-never = עדיין לא נוצר
shell-backup-words = שמירת הספרים, ההערות, פרטי הספרים, האוספים, זמני הקריאה, ההגדרות, הקטלוגים והתוספים בקובץ אחד. אפשר לשמור אותו בכרטיס זיכרון, בכונן USB או במחשב, ולהחזיר אותו כאן או במכשיר אחר.
shell-backup-looking = בודק את הספרים וההגדרות…
shell-backup-holds = מה יש בגיבוי
shell-backup-part-books = ספרים
shell-backup-part-notes = הערות ומקומות
shell-backup-part-library = ספרייה
shell-backup-part-settings = הגדרות ומראה
shell-backup-part-sources = קטלוגים ותוספים
shell-backup-part-dictionaries = מילונים
shell-backup-part-size = { $files ->
    [one] קובץ אחד, { $size }
   *[other] { $files } קבצים, { $size }
}
shell-backup-include-books = כולל קובצי הספרים
shell-backup-size = גודל הגיבוי
shell-backup-left-out-heading = מה לא נכלל בגיבוי
shell-backup-left-out = סיסמאות והתחברויות, ה־PIN שלך, רשתות Wi-Fi, קבצים של אנשים אחרים, אפליקציות מותקנות וספרים בכרטיסי זיכרון. הקובץ לא נעול בסיסמה: כל מי שמחזיק בו יכול לקרוא את ההערות שלך, לכן כדאי לשמור אותו במקום בטוח.
shell-backup-folders-left-out = תיקיות הספרים האלה נשארות במקומן: { $folders }
shell-backup-make = יצירת גיבוי
shell-backup-bring-back = החזרת גיבוי
shell-backup-moving-heading = מעבר למכשיר אחר
shell-backup-moving = יוצרים גיבוי בכרטיס זיכרון או בכונן USB, או מעתיקים אותו למחשב. במכשיר השני מחזירים אותו בהגדרות, גיבוי, או בהפעלה הראשונה שלו. אחר כך מתחברים שוב במקומות ש־Kore Ink מבקש.
shell-backup-where = איפה לשמור את הגיבוי
shell-backup-save-here = שמירה כאן
shell-backup-choose = בחירת גיבוי
shell-backup-none-here = אין גיבויים בתיקייה הזאת.
shell-backup-making = יוצר את הגיבוי… { $percent }%
shell-backup-stop = עצירה
shell-backup-made = הגיבוי מוכן: { $file } בתיקייה { $folder }.
shell-backup-sign-in-later = אחרי ההחזרה צריך להתחבר שוב אל
shell-backup-keep-safe = כדאי לשמור את הקובץ במקום בטוח. הוא לא נעול בסיסמה.
shell-backup-done = סיום
shell-backup-no-room = אין מספיק מקום: צריך { $needed } ופנויים { $free }.
shell-backup-unwritable = לא ניתן לשמור את הגיבוי שם. כדאי לבדוק שכרטיס הזיכרון או הכונן מחוברים ולא מלאים, או לבחור תיקייה אחרת.
shell-backup-unreadable = לא ניתן לקרוא את הקובץ הזה, ולכן לא נוצר גיבוי: { $file }
shell-backup-stopped = נעצר. שום דבר לא נשמר.
shell-backup-checking = בודק כל קובץ בגיבוי… { $percent }%
shell-backup-whose = הגיבוי של { $person }, מ־{ $date }.
shell-backup-books-here = ספרים שכבר כאן
shell-backup-needs = מקום נדרש
shell-backup-no-book-files = בגיבוי הזה אין קובצי ספרים. ההערות והפרטים יחזרו, וימצאו כל ספר כשהוא יחזור לכאן.
shell-backup-what-happens = קבצים שלך שונים יישמרו בצד ולא יימחקו, ואף ספר לא יוסר. Kore Ink יופעל מחדש בסוף.
shell-backup-bring-back-now = החזרה
shell-backup-choose-other = בחירה אחרת
shell-backup-restoring = מחזיר את הגיבוי… { $percent }%
shell-backup-restored = הגיבוי של { $person } חזר. { $books ->
    [one] ספר אחד חזר.
   *[other] { $books } ספרים חזרו.
}
shell-backup-kept-aside = קבצים שהיו כאן והיו שונים נשמרו בתיקיית הגיבוי של Kore Ink.
shell-backup-sign-in-now = צריך להתחבר שוב אל
shell-backup-sign-in-catalog = קטלוג
shell-backup-sign-in-sync = חשבון סנכרון
shell-backup-sign-in-plugin = תוסף, להגדיר מחדש
shell-backup-start-again-words = כדאי להפעיל את Kore Ink מחדש כדי שכל הדפים יקראו את מה שחזר.
shell-backup-partly = חלק מהקבצים חזרו לפני העצירה. הקבצים שהוחלפו נשמרו בתיקיית הגיבוי של Kore Ink. כדי לסיים, יש להחזיר את הגיבוי שוב.
shell-backup-nothing-changed = שום דבר במכשיר לא השתנה.
shell-backup-cannot-read = לא ניתן לקרוא את הקובץ הזה.
shell-backup-not-a-backup = זה לא גיבוי של Kore Ink.
shell-backup-newer = הגיבוי הזה נוצר בגרסה חדשה יותר של Kore Ink. צריך לעדכן את Kore Ink קודם.
shell-backup-damaged = הגיבוי הזה פגום או חסר. כדאי להעתיק אותו שוב ולנסות שוב.
shell-backup-cannot-write = לא ניתן לכתוב קבצים במכשיר.
shell-setup-restore-title = להחזיר גיבוי?
shell-setup-restore-words = אם השתמשת ב־Kore Ink במכשיר אחר, אפשר להעביר את הספרים, ההערות וההגדרות מהגיבוי שלו. אחרת, אפשר לדלג על השלב הזה.
shell-setup-restore-none = לא נמצא גיבוי בכרטיס זיכרון, בכונן USB או בתיקיית הבית. אפשר לחבר אחד ולחפש שוב, או לדלג על השלב הזה.
shell-setup-restore-look-again = חיפוש חוזר
## Wi-Fi with a sign-in page

shell-portal-window = כניסה לרשת Wi-Fi
shell-portal-title = כניסה לרשת { $network }
shell-portal-text = לרשת הזו יש דף כניסה משלה. הוא ייפתח בדפדפן. אפשר לחזור לכאן כשיופיע שיש חיבור לאינטרנט.
shell-portal-not-now = לא עכשיו
shell-portal-open = פתיחת הדפדפן
shell-portal-online-title = מחובר לרשת { $network }
shell-portal-online-text = יש חיבור לאינטרנט. אפשר לסגור את דף הכניסה.
shell-portal-stay = להישאר כאן
shell-portal-back = חזרה ל-Kore Ink
shell-portal-no-browser = לרשת הזו יש דף כניסה משלה, אבל לא מותקן דפדפן שיכול לפתוח אותו. אפשר להתקין דפדפן מהאפליקציות, או לבחור רשת אחרת.
shell-portal-ok = אישור
shell-portal-needed = כדי להשתמש ברשת { $network } צריך להיכנס בדף הכניסה שלה.
shell-portal-sign-in = כניסה
shell-portal-row = צריך כניסה

shell-update-koreink-heading = Kore Ink
shell-system-heading = עדכוני מערכת
shell-system-words = עדכון של כל התוכנות במכשיר, כולל Kore Ink, מהחבילות החתומות של המערכת עצמה. הכול מורד ונבדק לפני שמשהו מוחלף.
shell-system-look = חיפוש עדכוני מערכת
shell-system-looking = מחפשים עדכוני מערכת…
shell-system-up-to-date = המערכת מעודכנת.
shell-system-count = { $count ->
    [one] עדכון אחד
   *[other] { $count } עדכונים
}
shell-system-more = { $count ->
    [one] ועוד אחד
   *[other] ועוד { $count }
}
shell-system-new-package = חדש, { $version }
shell-system-before = קודם מורידים את העדכונים. אחר כך המסך מראה כמה מההתקנה הושלם, והמכשיר לא נכנס לשינה. אם החשמל נקטע בזמן ההתקנה, המכשיר משלים את העדכון בפעם הבאה שהוא מופעל.
shell-system-install = הורדה והתקנה
shell-system-downloading = מורידים את העדכונים: %{ $percent }.
shell-system-installing-title = מעדכנים את המערכת
shell-system-installing-percent = מתקינים: %{ $percent }
shell-system-finishing-percent = משלימים את העדכון: %{ $percent }
shell-system-keep-plugged-in = נא להשאיר את המכשיר מחובר למטען ולא לכבות אותו. אפשר להמשיך להשתמש במכשיר: התראה תודיע כשהעדכון יסתיים.
shell-system-done-title = המערכת עודכנה
shell-system-stopped-title = עדכון המערכת נעצר
shell-system-done = { $count ->
    [one] תוכנה אחת עודכנה. כדי להשתמש בגרסאות החדשות צריך להפעיל את המכשיר מחדש.
   *[other] { $count } תוכנות עודכנו. כדי להשתמש בגרסאות החדשות צריך להפעיל את המכשיר מחדש.
}
shell-system-stopped = עדכון נעצר לפני שהסתיים. החבילות שהורדו עדיין במכשיר, כך שאפשר להשלים אותו בלי רשת.
shell-system-finish = השלמת העדכון
shell-system-offline = לא הצלחנו להוריד את העדכונים. כדאי לבדוק שה־Wi-Fi פועל ולחפש שוב. מה שכבר הורד נשמר.
shell-system-cancelled = ההתקנה לא התחילה. מה שהורד נשמר לפעם הבאה.
shell-system-low-battery = הסוללה מתחת ל־%{ $needs }, ולכן העדכון לא התחיל. כדאי לטעון אותה ולנסות שוב.

shell-tour-g-edge-top = החלקה מלמעלה למטה
shell-tour-g-edge-bottom = החלקה מלמטה למעלה
shell-tour-g-edge-bottom-hold = החלקה מלמטה למעלה והחזקה
shell-tour-g-corner-right = החלקה למעלה מהפינה הימנית התחתונה
shell-tour-g-corner-left = החלקה למעלה מהפינה השמאלית התחתונה
shell-tour-g-two-down = החלקה למטה בשתי אצבעות
shell-tour-g-two-up = החלקה למעלה בשתי אצבעות
shell-tour-g-two-tap = הקשה בשתי אצבעות
shell-tour-g-slide-left = החלקה לאורך הקצה השמאלי
shell-tour-quick-gesture = { $gesture }, או הקשה על הסרגל העליון. האור, ה-Wi-Fi ומצב כהה נמצאים שם.
shell-tour-back-home = חזרה לבית
shell-tour-back-home-gesture = { $gesture } כדי לחזור לבית מכל אפליקציה.
shell-tour-back-home-twice = החלקה מלמטה למעלה פעמיים כדי לחזור לבית מכל אפליקציה.
shell-tour-screen = מצבי מסך
shell-tour-screen-gesture = { $gesture } כדי לבחור איך המסך מתרענן, או לנקות אותו.
shell-tour-screen-words = מסך בהגדרות המהירות בוחר איך המסך מתרענן, או מנקה אותו.
shell-tour-words = מילים והדגשות
shell-tour-words-words = לחיצה ארוכה על מילה מחפשת אותה או מדגישה אותה. לחיצה ארוכה וגרירה בוחרת יותר.
shell-tour-sample-text = השעון מעל משרד הנמל טעה כבר אחת עשרה שנים, ואיש בעיירה לא רצה לשמוע על תיקונו. סירות יצאו לפיו. ילדים נקראו הביתה לפיו.
shell-tour-contents = תוכן
shell-tour-search = חיפוש
shell-tour-bookmarks = סימניות
shell-tour-place = עמוד 87 מתוך 240
shell-tour-text = טקסט
shell-tour-spacing = ריווח
shell-tour-page = עמוד
shell-tour-highlight = הדגשה
shell-tour-note = הערה
shell-tour-dictionary = מילון
## Notifications

shell-notify-window = התראה
shell-notify-locked = צריך לבטל את הנעילה כדי לקרוא
shell-notify-held = { $count ->
    [one] התראה אחת בזמן הקריאה
   *[other] { $count } התראות בזמן הקריאה
}
shell-notify-held-open = אפשר להקיש כדי לראות אותן.
shell-notify-named = התראה: { $title }
shell-notify-heading = { $count ->
    [one] התראה אחת
   *[other] { $count } התראות
}
shell-notify-clear = ניקוי הכול
shell-notify-more = ועוד { $count }

## SD cards

shell-card-added = נוסף כרטיס
shell-card-added-free = { $free } פנויים
shell-card-pulled = הכרטיס הוצא בזמן שהיה בשימוש
shell-card-pulled-text = בפעם הבאה כדאי ללחוץ על הוצאה, כדי שאף ספר לא ייפגע.
shell-card-heading = כרטיסים
shell-card-name = כרטיס SD
shell-card-space = { $free } פנויים מתוך { $size }
shell-card-eject = הוצאה
shell-card-eject-named = הוצאת { $card }
shell-card-ejected = אפשר להוציא את הכרטיס עכשיו.
shell-card-busy = ספר מהכרטיס עדיין פתוח. צריך לסגור אותו ואז ללחוץ שוב על הוצאה.
shell-card-eject-failed = לא היה אפשר להוציא את הכרטיס. אפשר לחכות רגע ולנסות שוב.
shell-settings-folder-card = בכרטיס, כל עוד הוא בפנים
shell-settings-downloads-card = שמירת הורדות בכרטיס

## Time zone

shell-zone-city-country = { $city }, { $country }
shell-zone-set = אזור הזמן הוא עכשיו { $city }.
shell-zone-not-set = לא היה אפשר לשנות את אזור הזמן.
shell-zone-auto = הגדרה אוטומטית
shell-zone-auto-note = כשה-Wi-Fi מתחבר לרשת חדשה, השמות של הרשתות הקרובות נשלחים לשירות מיקום, BeaconDB, כדי למצוא את העיר. השינוי של אזור הזמן ייעשה רק אחרי שאלה.
shell-zone-search = חיפוש ערים וארצות
shell-zone-none = אין עיר או ארץ בשם הזה.
shell-zone-ask = נראה שהמכשיר נמצא ב{ $city }
shell-zone-ask-text = לעבור לשעון של { $city }? השעון מראה עכשיו את השעה של { $now }.
shell-zone-change = שינוי
shell-zone-not-now = לא עכשיו

## Screenshots (docs/25, D112)

# Quick settings button that saves a picture of the screen.
shell-action-screenshot = צילום מסך
# Gesture action: saves a picture of the screen.
shell-gesture-do-screenshot = צילום מסך
# Settings > Screen: the row and page title for how screenshots are saved.
shell-shot-title = צילומי מסך
# Screenshots page: save the colors apps drew.
shell-shot-original = הצבעים המקוריים
# Screenshots page, under Original Colors.
shell-shot-original-note = כפי שהאפליקציה ציירה, לשיתוף
# Screenshots page: save what the e-ink panel shows.
shell-shot-eink = מראה דיו אלקטרוני
# Screenshots page, under E-ink Look.
shell-shot-eink-note = כפי שהמסך הזה מציג
# Screenshots page: where they are kept.
shell-shot-where = צילומי המסך נשמרים בתיקיית „צילומי מסך” שבתוך „תמונות”.
# A screenshot's file name, without .png. Keep the date and time as they are.
shell-shot-file = צילום מסך { $date } { $time }
# Notification after a screenshot is saved; the file name is under it.
shell-shot-saved = צילום המסך נשמר
# Button on that notification: opens the picture.
shell-shot-open = פתיחה
# Notification when a screenshot was not taken because of what is on the screen.
shell-shot-off = לא צולם המסך
# Under it.
shell-shot-off-text = לא מצלמים את המסך במצב קריאה או כשמתבקש קוד PIN.
# Notification when saving a screenshot did not work.
shell-shot-failed = לא ניתן היה לשמור את צילום המסך

## Settings > USB (docs/25, D113)

# Settings > This Device: the row, and the page's title. Also the name of the window that shows while a computer has the books.
shell-usb-title = USB
# Settings > USB, at the top.
shell-usb-intro = מה המכשיר עושה כשכבל למחשב מחובר. מטען אף פעם לא משנה דבר.
# Settings > USB: a choice. MTP is the name computers show; keep it.
shell-usb-mtp = MTP
# Under MTP.
shell-usb-mtp-note = המחשב רואה את הספרים והכרטיסים, ואפשר להמשיך לקרוא
# Settings > USB: a choice.
shell-usb-mass-storage = אחסון USB
# Under USB Mass Storage.
shell-usb-mass-storage-note = מהיר ואמין יותר; הספרים לא זמינים כאן כל עוד הכבל מחובר
# Settings > USB: a choice.
shell-usb-network = רשת USB
# Under USB Network.
shell-usb-network-note = רשת קטנה דרך הכבל, והאינטרנט של המחשב אם הוא משתף אותו
# Settings > USB: a choice, only on a device with a pen.
shell-usb-tablet = לוח ציור
# Under Drawing Tablet.
shell-usb-tablet-note = העט מצייר באפליקציות של המחשב
# Under a choice an installed app or plugin added.
shell-usb-other-note = נוסף על ידי אפליקציה מותקנת
# Settings > USB: a choice.
shell-usb-charge = טעינה בלבד
# Under Charge Only.
shell-usb-charge-note = המחשב רק מטעין את המכשיר
# Settings > USB, while USB Network is on. $address is like 10.55.0.1.
shell-usb-network-address = ברשת של הכבל, הכתובת של המכשיר היא { $address }.
# Settings > USB, while a computer is connected.
shell-usb-computer = מחשב מחובר.
# Settings > USB, while nothing is connected.
shell-usb-no-computer = אין מחשב מחובר.
# Settings > USB, at the bottom.
shell-usb-reading = במצב קריאה המכשיר רק נטען, עד שפותחים אותו.
# Settings > USB, when this device cannot do the choice.
shell-usb-cannot-here = המכשיר הזה לא יכול לעשות את זה.
# Settings > USB, under MTP greyed out: why it cannot be chosen.
shell-usb-needs-umtprd = דורש את החבילה umtprd, שאינה מותקנת.
# Settings > USB, under USB Mass Storage greyed out: why it cannot be chosen.
shell-usb-needs-books = דורש מחיצת ספרים, והמכשיר הזה לא מגדיר כזו.
# Settings > USB, when the choice was refused.
shell-usb-not-allowed = לשם כך צריך מנהל.
# Settings > USB, when setting the port up did not work.
shell-usb-failed = זה לא עבד. אפשר לנסות שוב, או לבחור משהו אחר.
# The page while a computer has the books (USB Mass Storage).
shell-usb-books-title = הספרים שלך נמצאים במחשב
# Under it.
shell-usb-books-text = בסיום, אפשר לנתק את המכשיר במחשב או ללחוץ על „סיום”. הספרים יחזרו לכאן.
# Button that ends USB Mass Storage or the drawing tablet.
shell-usb-done = סיום
# Notification when the books could not be given to the computer.
shell-usb-books-busy = הספרים בשימוש
# Under it.
shell-usb-books-busy-text = אפשר לסגור את הספר שקוראים ולחבר את הכבל שוב.
# The drawing tablet's page, at the top.
shell-usb-tablet-drawing = העט מצייר במחשב. האזור המסומן הוא המסך שלו.
# The drawing tablet's page: before the screen shapes.
shell-usb-tablet-shape = מסך
# A screen shape, such as 16:9.
shell-usb-tablet-ratio = { $width }:{ $height }
shell-usb-tablet-blank = להחשיך את המסך
shell-usb-tablet-blank-name = המסך ריק בזמן שהעט מצייר במחשב. לחיצה על כפתור ההפעלה מחזירה אותו.
shell-usb-tablet-buttons = כפתורים
shell-usb-tablet-buttons-words = מה כל כפתור שולח למחשב בזמן שהמכשיר משמש כלוח ציור. כפתור ההפעלה תמיד מחזיר את הדף הזה.
shell-usb-button-previous = כפתור העמוד הקודם
shell-usb-button-next = כפתור העמוד הבא
shell-usb-button-volume-up = הגברת עוצמה
shell-usb-button-volume-down = הנמכת עוצמה
shell-usb-key-nothing = כלום
shell-usb-key-undo = ביטול
shell-usb-key-redo = ביצוע חוזר
shell-usb-key-zoom-in = הגדלת התצוגה
shell-usb-key-zoom-out = הקטנת התצוגה
shell-usb-key-smaller = מכחול קטן יותר
shell-usb-key-bigger = מכחול גדול יותר
shell-usb-key-pan = הזזת הבד
shell-usb-key-control = Control
shell-usb-key-shift = Shift

## Phones and Computers, over KDE Connect (docs/22, D115)

# Settings > Connections: the row, the page's title and its switch.
shell-connect-title = טלפונים ומחשבים
# The row's value while it is off.
shell-connect-off = כבוי
# The row's value while it is on and nothing is connected.
shell-connect-on = פועל
# A device's name as shown: always in quotes, as KDE Connect asks. Use your language's quotes.
# It starts with a right-to-left mark, so a Latin name keeps its Hebrew quotes on the right sides.
shell-connect-quoted = ‏„{ $name }”
# Phones and Computers: this device's name on the network.
shell-connect-this-device = המכשיר הזה
# Under the switch.
shell-connect-about = עובד עם KDE Connect, ‏GSConnect ו־Valent. טלפונים ומחשבים יכולים להגיע למכשיר כשהוא ער.
# Heading over paired devices.
shell-connect-paired-heading = מצומדים
# Heading over devices in reach that are not paired.
shell-connect-available = זמינים
# When no device is paired or in reach.
shell-connect-none = אין טלפון או מחשב בטווח. אפשר לפתוח בו את KDE Connect, באותה רשת Wi-Fi, וללחוץ על „רענון”.
# A paired device that is connected now.
shell-connect-connected = מחובר
# A paired device that is not in reach now.
shell-connect-away = לא בטווח
# Beside a device while it is asked to pair. $code is 8 letters and digits.
shell-connect-waiting-code = ממתין, קוד { $code }
# Button beside an available device.
shell-connect-pair = צימוד
# The same button, for screen readers.
shell-connect-pair-with = צימוד עם { $name }
# Button: add a device by its address.
shell-connect-add = הוספה לפי כתובת
# Button: look for devices again.
shell-connect-refresh = רענון
# Add by Address, at the top.
shell-connect-add-about = לרשתות שבהן מכשירים לא מוצאים זה את זה. ב־KDE Connect שבטלפון או במחשב מופיעה הכתובת שלו. המכשיר הזה יזכור אותה.
# Add by Address: the field.
shell-connect-address = כתובת או שם, למשל 192.168.1.20
# Add by Address: the button.
shell-connect-add-button = הוספה
# Add by Address: what was typed is not an address.
shell-connect-address-bad = זו לא כתובת. יש להקליד ארבעה מספרים עם נקודות ביניהם, או את שם המחשב.
# A paired device's page: whether it is connected.
shell-connect-state = עכשיו
# A paired device's page: its battery.
shell-connect-battery = סוללה
# Its charge. $percent is a number.
shell-connect-battery-left = %{ $percent }
# Its charge while charging.
shell-connect-battery-charging = %{ $percent }, בטעינה
# A paired device's page: makes the other device show a notice.
shell-connect-ping-button = פינג
# After Ping.
shell-connect-ping-sent = הפינג נשלח.
# A paired device's page: forget it.
shell-connect-unpair = ביטול צימוד
# When a paired device's page opens for a device no longer known.
shell-connect-gone = המכשיר הזה כבר לא מצומד.
# The pairing dialog's title.
shell-connect-pair-title = לצמד עם { $name }?
# The pairing dialog.
shell-connect-pair-check = יש לבדוק שהמכשיר השני מציג את אותו קוד.
# The pairing dialog.
shell-connect-pair-why = מכשיר מצומד יכול לשלוח קבצים, להקליד ולהריץ פקודות. אישור יבקש את קוד ה־PIN שלך.
# The pairing dialog, at the bottom.
shell-connect-pair-after = יידחה מעצמו אחרי 30 שניות
# Button: refuse pairing.
shell-connect-decline = דחייה
# Button: accept pairing.
shell-connect-accept = אישור
# The code, for screen readers: its characters one by one.
shell-connect-code = קוד { $code }
# The PIN pad after Accept.
shell-connect-pin-why = יש להקליד את קוד ה־PIN כדי לצמד עם { $name }.
# Notification: paired.
shell-connect-paired = הצימוד עם „{ $name }” הושלם
# Notification: our request was declined or not answered.
shell-connect-not-paired = הצימוד עם „{ $name }” לא הושלם
# Notification: a device asked to pair while Reading mode was locked.
shell-connect-unlock-first = ‏„{ $name }” ביקש להתצמד
# Under it.
shell-connect-unlock-first-text = יש לפתוח את המכשיר הזה, ואז לבקש צימוד שוב מהמכשיר השני.
# Notification: a ping.
shell-connect-ping = פינג מ„{ $name }”
# Notification: a paired device's battery is low.
shell-connect-battery-low = הסוללה של „{ $name }” חלשה

shell-plugins-version = גרסה
shell-plugins-update-from-file = עדכון מקובץ
shell-plugins-updates = הוא מעדכן את גרסה { $old } לגרסה { $new }.
shell-plugins-installed-version = מותקנת: { $version }
shell-plugins-update-button = עדכון
shell-plugins-use-folder = שימוש בתיקיית התוסף הזאת

## Phones and Computers: files, links and text (docs/22, part 2)

# A paired device's page: while a file arrives. $file is its name.
shell-connect-receiving = מקבל את { $file }
# While a file is sent.
shell-connect-sending = שולח את { $file }
# A paired device's page: a switch.
shell-connect-open-books = לפתוח ספרים כשהם מגיעים
# A paired device's page, at the bottom.
shell-connect-send-how = כדי לשלוח ספר, יש לפתוח את הפרטים שלו בספרייה.
# Notification: a file arrived. $file is its name.
shell-connect-received = { $file } התקבל
# Under it, for a book. $name is the device's name.
shell-connect-received-book = מ„{ $name }”. הוא בתיקיית הספרים שלך.
# Under it, for any other file.
shell-connect-received-other = מ„{ $name }”. הוא בתיקיית ההורדות.
# Button on that notification.
shell-connect-open = פתיחה
# Notification: a file was sent.
shell-connect-sent = { $file } נשלח אל „{ $name }”
# Notification: a file did not arrive.
shell-connect-not-received = { $file } לא התקבל
# Notification: a file was not sent.
shell-connect-not-sent = { $file } לא נשלח
# Why: no room.
shell-connect-why-space = אין מספיק מקום במכשיר הזה.
# Why: the folder could not be written.
shell-connect-why-folder = לא ניתן היה לכתוב לתיקייה.
# Why: the other device did not take it.
shell-connect-why-no-answer = ‏„{ $name }” לא קיבל אותו תוך דקה.
# Why: the connection broke.
shell-connect-why-network = החיבור אל „{ $name }” נקטע. אפשר לנסות שוב כששני המכשירים באותה רשת Wi-Fi.
# Notification: a link arrived and opened.
shell-connect-link = קישור מ„{ $name }”
# Notification: text arrived and was copied.
shell-connect-text = טקסט מ„{ $name }”, הועתק
# Notification: something was sent while Reading mode was locked.
shell-connect-share-locked = ‏„{ $name }” שלח משהו
# Under it.
shell-connect-share-locked-text = קבצים, קישורים וטקסט לא מתקבלים כשמצב קריאה פועל. יש לפתוח את הנעילה ולשלוח שוב.
# Book details: a row for each paired phone or computer in reach. $name is in quotes already.
shell-library-send-to = שליחה אל { $name }
# Notification after that tap. $title is the book's title; $name is in quotes already.
shell-library-sending = שולח את { $title } אל { $name }

## Phones and Computers: notifications, calls and messages (docs/22, part 3)

# A paired device's page: a switch, on at first.
shell-connect-notes-here = ההתראות שלו כאן
# A switch, off at first: this device's notifications go to the phone or computer.
shell-connect-notes-there = ההתראות של המכשיר הזה שם
# A switch, on at first: calls to the phone show here, even while reading.
shell-connect-calls = השיחות שלו כאן
# A paired phone's page: the button, and the Messages page's title.
shell-connect-messages = הודעות
# Messages: under the title. $name is in quotes already.
shell-connect-through = דרך { $name }
# Messages: while none have come from the phone yet.
shell-connect-messages-none = מבקש מהטלפון את ההודעות שלו. הן יופיעו כאן בעוד רגע.
# A message that is a picture or another file.
shell-connect-picture = תמונה
# A conversation's row, for screen readers. $who is who it is with, $last its newest message.
shell-connect-conversation-with = { $who }: { $last }
# A conversation: the field.
shell-connect-message = הודעה
# A conversation: the button.
shell-connect-send = שליחה
# A conversation: after Send.
shell-connect-message-sent = נשלחה דרך הטלפון.
# The notification list: which device a notification came from. $name is its name.
shell-connect-note-app = ‏„{ $name }”
# A phone's notification's title: the app, then the notification's own title.
shell-connect-note-title = { $app }: { $title }
# A phone's notification while Reading mode is locked: only that there is one.
shell-connect-note-locked = התראה ב„{ $name }”
# A call. $caller is a name or a number.
shell-connect-call-ringing = שיחה מ{ $caller }
# A call while Reading mode is locked, or from a hidden number.
shell-connect-call-ringing-unknown = שיחה ב„{ $name }”
# Under a call.
shell-connect-call-on = ב„{ $name }”
# The button on a call: silences the phone.
shell-connect-mute = השתקת הצלצול
# A missed call.
shell-connect-call-missed = שיחה שלא נענתה מ{ $caller }
# A missed call while Reading mode is locked, or from a hidden number.
shell-connect-call-missed-unknown = שיחה שלא נענתה ב„{ $name }”

# Phones and Computers: after a new name for this device is typed and Enter pressed.
shell-connect-name-saved = השם נשמר. טלפונים ומחשבים רואים אותו עכשיו.
# When the name typed is empty or only punctuation.
shell-connect-name-empty = יש להקליד שם למכשיר הזה.

## Phones and Computers: clipboard, commands, lock and finding (docs/22, part 4)

# Phones and Computers: the row that opens which actions phones may run.
shell-connect-commands = פקודות לטלפונים
# Its value when none is on.
shell-connect-commands-none = אין
# Its value otherwise. $count is a number.
shell-connect-commands-some = { $count ->
    [one] אחת פועלת
   *[other] { $count } פועלות
}
# Commands for Phones, at the top.
shell-connect-commands-about = טלפון או מחשב מצומדים יכולים להפעיל את הפעולות שמופעלות כאן. במצב קריאה פועלות רק העברות עמוד.
# The actions.
shell-connect-action-next = העמוד הבא
# An action: turn to the previous page.
shell-connect-action-previous = העמוד הקודם
# An action: clean the e-ink screen.
shell-connect-action-clean = ניקוי המסך
# An action: lock to Reading mode.
shell-connect-action-lock = נעילה למצב קריאה
# An action: sleep.
shell-connect-action-sleep = שינה
# A paired phone's page: its mobile signal.
shell-connect-signal = קליטה
# Its value. $kind is such as 4G, $bars 0 to 4.
shell-connect-signal-value = { $kind }, { $bars } מתוך 4
# A switch, off at first: the device's clipboard is taken by itself.
shell-connect-clipboard-auto = לקבל את לוח ההעתקה שלו מעצמו
# Buttons on a paired device's page.
shell-connect-ring = איתור
# Button: send this device's clipboard.
shell-connect-send-clipboard = שליחת לוח ההעתקה
# Button, for a computer: lock it.
shell-connect-lock-it = נעילה
# Button and page title, for a computer: the commands it offers.
shell-connect-their-commands = הפקודות שלו
# After Find It.
shell-connect-ringing = ביקשנו ממנו לצלצל.
# After Send Clipboard.
shell-connect-clipboard-sent = לוח ההעתקה נשלח.
# Its Commands, while none have come.
shell-connect-their-commands-none = מבקש את הפקודות שלו. אפשר להוסיף פקודות ב־KDE Connect שבמחשב.
# After a tap on one of its commands.
shell-connect-command-sent = נשלח. הפקודה רצה במחשב.
# Notification: a paired device locked this one.
shell-connect-locked-by = ‏„{ $name }” נעל את המכשיר הזה
# Here I am: the window's name.
shell-connect-here-title = אני כאן
# Here I am: the big words.
shell-connect-here-big = אני כאן
# Under them.
shell-connect-here-who = ‏„{ $name }” מחפש את המכשיר הזה.
# At the bottom.
shell-connect-here-stop = נגיעה בכל מקום עוצרת
# The clock with 12 hours. $hours is 1 to 12, $minutes two digits, $ampm the next message.
shell-clock-12 = ⁦{ $hours }:{ $minutes }⁩ { $ampm }
# Before noon, with 12 hours.
shell-clock-am = לפנה״צ
# From noon, with 12 hours.
shell-clock-pm = אחה״צ
# Settings > Screen > Top Bar: the row that chooses 24 or 12 hours.
shell-topbar-hours = שעות
# Its choices.
shell-topbar-24 = 24 שעות
# With AM and PM.
shell-topbar-12 = 12 שעות
# Top Bar: the battery drawn with the number inside it, beside Percent and Icon, so both in one.
shell-topbar-icon-percent = שניהם

## Phones and Computers: touchpad, keyboard and presenter (docs/22, part 5)

# A paired device's page: a switch, on at first, letting the device move the pointer and type here.
shell-connect-input-here = לאפשר לו להשתמש כאן בסמן ובמקשים
# Buttons on a computer's page: use this device as its touchpad, or as its presenter remote.
shell-connect-touchpad = משטח מגע
# The presenter remote's button and page title.
shell-connect-presenter = שלט מצגת
# Touchpad page, at the top.
shell-connect-touchpad-about = הזזת אצבע מזיזה את הסמן. הקשה לוחצת. שתי אצבעות גוללות.
# Touchpad page: the box's name for screen readers.
shell-connect-touchpad-area = אזור משטח המגע
# Touchpad page: buttons under the box.
shell-connect-left-click = לחיצה שמאלית
# Touchpad page: a button under the box.
shell-connect-right-click = לחיצה ימנית
# Touchpad page: the field to type into; the text goes to the computer.
shell-connect-type-there = הקלדה למחשב
# Touchpad page: sends what was typed.
shell-connect-type-send = שליחה
# Touchpad page: key buttons.
shell-connect-key-backspace = מחיקה לאחור
# Touchpad page: a key button.
shell-connect-key-enter = Enter
# Touchpad page: a key button.
shell-connect-key-escape = Esc
# Presenter page: the large buttons, previous and next slide.
shell-connect-present-back = הקודם
# Presenter page: the next slide.
shell-connect-present-next = הבא
# Presenter page, above the pointer box.
shell-connect-present-about = גם לחצני העברת העמוד עובדים. החזקת העט מעט מעל המסך מזיזה את הסמן.
# Touchpad page title. $name is the computer's name, quoted.
shell-connect-touchpad-for = ‏משטח מגע ל„{ $name }”
# Presenter page title.
shell-connect-presenter-for = ‏שלט מצגת ל„{ $name }”
# Touchpad page: shows or hides the field for typing on the computer.
shell-connect-keyboard = מקלדת
# Presenter page: the button that goes back.
shell-connect-present-done = סיום
