# SPDX-License-Identifier: MIT OR Apache-2.0
#
# Kore Ink's English messages. Every other language falls back to these.
# Each message has a comment saying where it appears (docs/15).

## koreinkctl, the command-line control program

# Shown by "koreinkctl --help". Command and option names are not translated.
ctl-help =
    koreinkctl controls the running Kore Ink compositor.

    Usage: koreinkctl <command> [options]

    Commands:
      get-state                         Show the panel, settings and windows
      subscribe                         Show them again whenever they change
      refresh                           Clean the whole screen
      set-color auto|off                Use color, or treat the panel as grayscale
      set-mode auto|quality|fast|fastest [--app ID]
      set-tone natural|vivid|gray [--strength N] [--contrast N] [--app ID]
      set-pen on|off [--app ID]          Ready the screen for pen drawing from the start
      set-pen-boost on|off              Faster ink while the pen is near, for more battery
      set-app-size ID PERCENT           Draw one app larger or smaller, 50 to 300
      focus [ID]                        Bring an app to the front
      close [ID]                        Ask an app to close
      home                              Show Home
      set-size small|normal|large|larger|largest
                                        Make everything larger or smaller together
      lock                              Lock to Reading mode. Only a PIN or
                                        password typed on the device opens it
      sleep                             Sleep or wake, as the power key does
      cover open|closed                 Pretend the cover opened or closed
      key DEVICE CODE                   Pretend a key was pressed on an input device
      touch down|move X Y, touch up     Pretend a finger, in panel pixels, for tests
      pen near|down|move|up|away X Y    Pretend a pen, in panel pixels, for tests
      mouse move X Y, mouse move-by DX DY, mouse press|release [left|right|middle], mouse scroll N
                                        Pretend a mouse, for tests
      reload-buttons                    Read the page buttons' files again
      reload-gestures                   Read the gestures settings file again
      reload-mouse                      Read the mouse and touchpad settings again
      set-sleep-after MINUTES           Sleep after this long without a touch; 0 never
      rotate [0|90|180|270]             Turn the picture clockwise, or a further quarter turn
      shot FILE [--source|--simulated]  Save the screen as a PNG picture
      reading FILE                      Tell Kore Ink which book the reader in front shows
      page-turned                       Tell Kore Ink the app in front turned a page
    Options:
      --help     Show this text
      --version  Show the version

# Shown by "koreinkctl --version". { $version } is a number such as 0.1.0.
ctl-version = koreinkctl { $version }

# Shown when koreinkctl is started without a command.
ctl-no-command = No command given. Run “koreinkctl --help” to see what it can do.

# Shown when koreinkctl gets a command it does not know. { $command } is what was typed.
ctl-unknown-command = Unknown command: { $command }. Run “koreinkctl --help” to see what it can do.

# Shown by "koreink-adapter-epdd --help".
adapter-epdd-help =
    Usage: koreink-adapter-epdd [--fifo PATH] [--socket PATH] [--clean] [--draw FIELDS]

    Tells the epdd panel daemon which mode the app in front uses, through its
    FIFO (/run/epd/app unless --fifo is given). An app set for pen drawing gets
    epdd's draw mode; --draw gives other fields for it, such as "motion=off".
    With --clean, page turns, app changes and waking also ask epdd to clean the
    screen.

# Shown for an option koreink-adapter-epdd does not know. { $option } is what was typed.
adapter-epdd-unknown-option = Unknown option: { $option }. Run “koreink-adapter-epdd --help” to see the options.

# Shown when --draw is given fields epdd could not take. { $fields } is what was typed.
adapter-epdd-bad-fields = These fields can't be sent to epdd: { $fields }. Use words of letters, numbers and = . _ - with one space between them.

# Shown when an option needs a value. { $option } is the option, such as --app.
ctl-needs-value = { $option } needs a value.

# Shown when --strength or --contrast is not a whole number from 0 to 100. { $option } is the option.
ctl-bad-number = { $option } needs a whole number from 0 to 100.

# Shown for an option koreinkctl does not know. { $option } is what was typed.
ctl-unknown-option = Unknown option: { $option }. Run “koreinkctl --help” to see the options.

# Shown when a command gets the wrong values. { $command } is the command, such as set-color.
ctl-bad-arguments = “{ $command }” was given the wrong values. Run “koreinkctl --help” to see what it needs.

# Shown when XDG_RUNTIME_DIR is not set, so the control socket cannot be found.
ctl-no-runtime-dir = Cannot find Kore Ink: XDG_RUNTIME_DIR is not set.

# Shown when nothing answers on the control socket. { $path } is the socket.
ctl-not-running = Kore Ink is not running, or not at { $path }.

# Shown when the connection to Kore Ink breaks. { $reason } is a technical detail in English, maybe empty.
ctl-lost = The connection to Kore Ink was lost. { $reason }

# Shown by koreinkctl when Kore Ink could not read the request at all.
ctl-error-bad-request = Kore Ink could not read the request.

# Shown by koreinkctl when the running Kore Ink is older and lacks the command.
ctl-error-unknown-command = This version of Kore Ink does not know that command.

# Shown by koreinkctl when Kore Ink refused a value, such as a file path that is not allowed.
ctl-error-bad-value = Kore Ink refused a value in the request.

# Shown by koreinkctl for a command that a later version of Kore Ink will do, such as home before the shell exists.
ctl-error-not-yet = This version of Kore Ink cannot do that yet.

# Shown by koreinkctl focus or close when no app window matches.
ctl-error-no-window = No app window matches.

# Shown by koreinkctl home when the shell is not running.
ctl-error-no-shell = The Kore Ink shell is not running.
# Shown by koreinkctl when a command is not allowed while the device is locked in Reading mode.
ctl-error-locked = Not while the device is locked in Reading mode.

# Shown by koreinkctl when Kore Ink understood the request but failed, for example writing a picture.
ctl-error-failed = Kore Ink could not do that.

## koreink, the compositor

# Shown by "koreink --version". { $version } is a number such as 0.1.0.
compositor-version = Kore Ink { $version }

# Shown by "koreink --help".
compositor-help =
    koreink is the Kore Ink compositor.

    Usage: koreink [options] [--] [command ...]

    The command, if given, is started inside Kore Ink.
    Options:
      --backend NAME   Where to show the screen: headless, nested (a window),
                       kms (the device's own screen), or bridge (a presenter
                       bridge program, for devices without KMS)
      --panel NAME     Panel profile, such as mono16, cfa or palette6. Without it,
                       the profile that fits this device, or mono16
      --size WxH       Screen size in pixels for headless, such as 1404x1872
      --simulate       Show how the panel would look
      --socket NAME    Name of the Wayland socket for apps
      --shell PROGRAM  The shell to start, such as koreink-shell. It is started
                       again whenever it stops
      --adapter PROGRAM  A refresh adapter to start, such as
                       koreink-adapter-epdd, kept running the same way. Can be
                       given more than once
      --locked         Start locked in Reading mode, as a session opened
                       without a PIN must
      --safe           Start the shell safely, without the person's plugins and
                       theme, because earlier starts did not finish
      --auth PROGRAM   What checks a PIN or password to leave Reading mode.
                       Without it, /usr/libexec/koreink/koreink-auth
      --help           Show this text
      --version        Show the version

# Shown when the shell or another program Kore Ink keeps running has stopped. { $program } is its name, { $seconds } how long it ran, { $wait } seconds until it starts again.
compositor-kept-ended = { $program } stopped after { $seconds } seconds. Starting it again in { $wait } seconds.

# Shown when the shell or another kept program cannot be started. { $reason } is a technical detail in English, { $wait } seconds until the next try.
compositor-kept-cannot-start = { $program } cannot be started: { $reason }. Trying again in { $wait } seconds.

# Shown when an option needs a value and none was given. { $option } is the option, such as --panel.
compositor-needs-value = { $option } needs a value.

# Shown for an option koreink does not know. { $option } is what was typed.
compositor-unknown-option = Unknown option: { $option }. Run “koreink --help” to see the options.

# Shown when --size is not two numbers such as 1404x1872. { $value } is what was typed.
compositor-bad-size = The size “{ $value }” cannot be used. Give width and height, such as 1404x1872.

# Shown when --backend names something koreink cannot show on. { $backend } is what was typed.
compositor-unknown-backend = There is no backend called “{ $backend }”.

# Title of the development window that shows the panel. { $panel } is the panel profile's name.
compositor-window-title = Kore Ink: { $panel }

# Shown when the development window cannot open. { $reason } is a technical detail in English.
compositor-no-window = Cannot open a window for Kore Ink: { $reason }

# Shown when --backend kms cannot take over the screen, for example when another program already
# has it or the user may not use the seat. { $reason } is a technical detail in English.
compositor-no-screen = Kore Ink cannot use this device's screen: { $reason }

# Shown with --backend bridge while koreink waits for the bridge program to connect.
compositor-waiting-bridge = Waiting for the presenter bridge to connect…

# Shown when the presenter bridge connects but cannot be used. { $reason } is a technical detail in English.
compositor-bad-bridge = The presenter bridge cannot be used: { $reason }

# Shown when XDG_RUNTIME_DIR is not set, so Kore Ink has nowhere to put its sockets.
compositor-no-runtime-dir = XDG_RUNTIME_DIR is not set, so Kore Ink has nowhere to put its sockets.

# Shown when a file cannot be read. { $path } is the file.
compositor-cannot-read = Cannot read { $path }.

# Shown when the compositor fails while starting. { $reason } is a technical detail in English.
compositor-cannot-start = Kore Ink could not start: { $reason }

# Shown when another Kore Ink already uses the control socket. { $path } is the socket, { $reason } a technical detail.
compositor-control-in-use = Kore Ink could not use { $path }. Is it already running? ({ $reason })

# A line in the gestures settings file was not understood and is left out; the rest still works.
# { $key } is the setting's name, empty when the whole file could not be read.
compositor-gestures-skipped = Kore Ink skipped "{ $key }" in { $path }, which it did not understand.

# A page button data file could not be read and is left out. { $path } is the file.
compositor-buttons-skipped = Kore Ink skipped the page button file { $path }, which it did not understand.

# Shown on start, for people running koreink by hand. { $socket } is a name such as wayland-1.
compositor-running = Kore Ink is running. Apps can connect with WAYLAND_DISPLAY={ $socket }.

# Logged at the start, after measuring whether apps gain from drawing with the GPU, the graphics processor. { $details } is technical, and can be empty.
compositor-gpu-fast = Drawing with the GPU is worth it here: { $details }
# Logged at the start instead, when the GPU works but the main processor is quicker. { $details } is technical.
compositor-gpu-slow = The GPU works but is slow here, so only apps that need it use it: { $details }
# Logged at the start instead, when the GPU does not work. { $details } is technical, and can be empty.
compositor-gpu-unusable = Apps draw without the GPU: the check failed. { $details }

# Shown when the command given to koreink cannot be started. { $command } is the program, { $reason } a technical detail.
compositor-cannot-run = Cannot start { $command }: { $reason }

# Shown when the compositor stops because of an error. { $reason } is a technical detail in English.
compositor-stopped = Kore Ink stopped: { $reason }

## koreink-adapter-none, the test refresh adapter

# Shown by "koreink-adapter-none --help".
adapter-help =
    koreink-adapter-none is the refresh adapter used for testing Kore Ink.

    Usage: koreink-adapter-none [options]

    Without options it shows each refresh hint and answers it.
    Options:
      --present       Act as a presenter bridge and save each frame as a PNG picture
      --size WxH      Panel size for --present, such as 1404x1872
      --out DIR       Folder for the pictures
      --socket PATH   Kore Ink's adapter socket
      --help          Show this text

# Shown when an option needs a value. { $option } is the option, such as --out.
adapter-needs-value = { $option } needs a value.

# Shown for an option the adapter does not know. { $option } is what was typed.
adapter-unknown-option = Unknown option: { $option }. Run “koreink-adapter-none --help” to see the options.

# Shown when --size is not two numbers such as 1404x1872. { $value } is what was typed.
adapter-bad-size = The size “{ $value }” cannot be used. Give width and height, such as 1404x1872.

# Shown when XDG_RUNTIME_DIR is not set, so Kore Ink's socket cannot be found.
adapter-no-runtime-dir = Cannot find Kore Ink: XDG_RUNTIME_DIR is not set.

# Shown when Kore Ink does not answer within ten seconds. { $path } is the socket.
adapter-no-compositor = Kore Ink is not running, or not at { $path }.

# Shown when a picture or folder cannot be written. { $path } is the file, { $reason } a technical detail.
adapter-cannot-write = Cannot write { $path }: { $reason }

# Shown when the connection to Kore Ink breaks. { $reason } is a technical detail in English.
adapter-lost = The connection to Kore Ink was lost: { $reason }

## koreink-shell

# Shown when the shell cannot reach the compositor's control socket.
shell-no-compositor = Cannot reach Kore Ink. Is Kore Ink running?

# Shown when the compositor stops while the shell is running.
shell-compositor-gone = Kore Ink has stopped, so the shell stops too.

# Shown when a quick settings button could not do its job. { $reason } is a technical detail in English.
shell-action-failed = That did not work: { $reason }

# Shown when Dark mode could not be saved for next time. { $reason } is a technical detail in English.
shell-not-saved = The setting could not be saved: { $reason }

# Window title of the top bar, read by screen readers.
shell-bar-title = Top Bar

# Window title of Home, read by screen readers.
shell-home-title = Home

# Shown on the Apps tab when no app is installed.
shell-no-apps = No apps are installed yet.

# Shown when an app could not be started. { $app } is its name, { $reason } a technical detail in English.
shell-app-cannot-start = { $app } could not be started: { $reason }

# Window title of the quick settings panel, read by screen readers.
shell-quick-title = Quick Settings

# Shown for an option the shell does not know. { $option } is what was typed.
shell-unknown-option = Unknown option: { $option }

# Shown when an option needs a value and none was given. { $option } is the option.
shell-missing-value = { $option } needs a value.

# Shown when an option's value cannot be used. { $option } is the option, { $value } what was typed.
shell-bad-value = { $option } cannot be “{ $value }”.

# Shown when --sample names a page that does not exist. { $page } is what was typed.
shell-unknown-page = There is no sample page called “{ $page }”. Use list, panel, grid, detail, choice or message.

# Shown when the shell cannot reach the screen.
shell-no-display = Cannot open the screen. Is Kore Ink running?

# Shown when the built-in icons cannot be loaded. { $error } is a technical detail in English.
shell-no-icons = The icons cannot be loaded: { $error }

# Shown by --check-labels for each control without a name. { $control } is its widget type, for developers.
shell-unnamed-control = This control has no name: { $control }

# Shown by --check-labels when it has finished. { $missing } is how many controls had no name.
shell-labels-checked = Labels checked: { $missing } missing.

# Window title of the sample page, read by screen readers.
shell-sample-title = Kore Ink sample page

## Shell components, used on every page

# The word for a switch or tile that is on.
shell-on = On

# The word for a switch or tile that is off.
shell-off = Off

# Footer button to the next page of a list.
shell-next = Next

# Footer button to the previous page of a list.
shell-previous = Previous

# Footer text: which page of how many, such as "2 of 5".
shell-page-of = { $page } of { $pages }

# Name of the back arrow at the start of a page's title row.
shell-back = Back

# The clock in the top bar. { $hours } and { $minutes } are two digits each, such as 09 and 05.
shell-clock = { $hours }:{ $minutes }

# Quick settings button that shows Home over the app in front.
shell-home = Home

# Quick settings button that closes the app in front.
shell-close-app = Close

# Quick settings button that opens the on-screen keyboard.
shell-keyboard = Keyboard

# Quick settings action: a full clean refresh of the screen, to remove ghosting.
shell-action-clean = Clean

# Quick settings action: turn the screen a quarter turn.
shell-action-rotate = Rotate

# A percentage, such as battery or front light. { $value } is a number from 0 to 100.
shell-percent = { $value }%

# Name of the minus button beside a number. { $name } is what the number is.
shell-less = Less: { $name }

# Name of the plus button beside a number. { $name } is what the number is.
shell-more = More: { $name }

# Name of a book's cover tile, read by screen readers.
shell-book-by = { $title }, by { $author }

# Name of the top bar, which opens quick settings when tapped.
shell-quick-settings = Quick Settings

# Home tab with recent books.
shell-tab-books = Books

# Home tab with every book.
shell-tab-library = Library

# Home tab with book sources.
shell-tab-catalog = Catalog

# Home tab with apps.
shell-tab-apps = Apps

# Name of the gear icon at the end of the Home tabs.
shell-tab-settings = Settings

# Quick settings tile.
shell-tile-wifi = Wi-Fi

# Quick settings tile.
shell-tile-bluetooth = Bluetooth

# Quick settings tile; turns Wi-Fi and Bluetooth off.
shell-tile-airplane = Airplane

# Quick settings tile; shows colors on a color panel.
shell-tile-color = Color

# Quick settings tile and settings row.
shell-tile-dark = Dark Mode

# Quick settings tile; quicker, rougher screen updates.
shell-tile-fast = Fast Mode

# Slider for the screen's light.
shell-front-light = Front Light

# Slider for the light's color.
shell-warmth = Warmth

## The sample page (docs/05, M4). Books, names and numbers are samples, like the design pictures.

# Settings group heading.
sample-group-home = Home and Reading

# Settings group heading.
sample-group-screen = Screen

# Settings row.
sample-row-home-page = Home Page

# Sample value of the Home page row.
sample-value-book-list = Book List

# Settings row, and the title of its page.
sample-default-reader = Default Reader

# The reader that comes with Kore Ink.
sample-reader-built-in = Built-in Reader

# Settings row.
sample-row-book-folders = Book Folders

# Sample value of the Book folders row.
sample-value-folders = { $count ->
    [one] { $count } folder
   *[other] { $count } folders
}

# Settings row.
sample-row-screen-modes = Screen Modes

# Sample value of the Screen modes row: refresh mode and color mode.
sample-value-modes = Balanced, Natural

# Settings row: how often the whole screen is cleaned while reading.
sample-row-clean-every = Full Clean Every

# Sample value of the Full clean every row.
sample-value-pages = { $count ->
    [one] { $count } page
   *[other] { $count } pages
}

# Quick settings action: clean the screen.
sample-action-clean = Clean

# Quick settings action: turn the screen.
sample-action-rotate = Rotate

# Quick settings action: go to sleep.
sample-action-sleep = Sleep

# Quick settings action: opens the Screen panel.
sample-action-screen = Screen

# Sample book title.
sample-book-1 = Salt Road

# Sample book title.
sample-book-2 = North Light

# Sample book title.
sample-book-3 = Field Notes

# Sample book title.
sample-book-4 = Paper Birds

# Sample book title, also on the Book details sample.
sample-book-title = Low Tide

# Sample book title.
sample-book-6 = Ninth Mile

# Sample book title.
sample-book-7 = Letters to a Cartographer

# Sample book title.
sample-book-8 = Glass Hill

# Sample author.
sample-author-1 = Tomas Vey

# Sample author, on the Book details sample.
sample-book-author = Ines Calloway

# Heading on the Apps tab.
sample-all-apps = All Apps

# Shown under an app that is being installed. { $percent } is a number from 0 to 100.
sample-installing = Installing, { $percent }%

# Sample app name.
sample-app-browser = Browser

# App name, also a reader choice.
sample-app-koreader = KOReader

# Sample app name.
sample-app-dictionary = Dictionary

# Sample app name.
sample-app-files = Files

# Sample app name.
sample-app-stats = Reading Stats

# Sample app name.
sample-app-drawing = Drawing

# Sample app name.
sample-app-search = Search

# Sample app name.
sample-app-weather = Weather

# Title of a book's page.
sample-book-details = Book Details

# Sample file facts of a book.
sample-book-file = EPUB, 1.4 MB

# Sample date a book was added.
sample-book-added = Added 18 December 2026

# Main button on a book's page.
sample-read = Read

# Button on a book's page.
sample-open-with = Open with Another Reader

# Book details row.
sample-row-series = Series

# Sample value of the Series row.
sample-value-series = Tidewater, book 2

# Book details row, and the title of the collections page.
sample-collections = Collections

# Sample value of the Collections row.
sample-value-collections = Summer, Sea

# Book details row.
sample-row-status = Status

# A book's status.
sample-value-finished = Finished

# Button at the bottom of a book's page.
sample-remove = Remove from Device

# File format choice on the Default reader page.
sample-format-epub = EPUB

# File format choice on the Default reader page.
sample-format-pdf = PDF

# File format choice on the Default reader page.
sample-format-comics = Comics

# File format choice on the Default reader page.
sample-format-other = Other

# Under the Built-in reader choice.
sample-reader-built-in-note = Simple and fast, for EPUB books

# Under the KOReader choice.
sample-reader-koreader-note = Many formats and detailed controls

# Default reader choice.
sample-ask-each-time = Ask Each Time

# Under the Ask each time choice.
sample-ask-each-time-note = Choose whenever a book is opened

# Button under the reader choices.
sample-find-readers = Find More Readers

# Title of the message for making a collection.
sample-new-collection = New Collection

# Words in the message for making a collection.
sample-new-collection-words = Books you add to a collection are shown together in the Library.

# Name of the text field for a collection's name.
sample-collection-name = Name

# Hint inside the empty collection name field.
sample-collection-hint = Such as Summer reading

# Main button of the message: makes the collection.
sample-create = Create

# Button that closes a message without doing anything.
sample-cancel = Cancel

## inkmap-cli, the color mapping test program

# Shown by "inkmap-cli --help".
cli-help =
    inkmap-cli maps a picture for an e-ink panel, as Kore Ink would.

    Usage: inkmap-cli in.png out.png --panel PANEL [options]

    PANEL is a profile file, or a name such as mono16, cfa or palette6.
    Options:
      --simulate         Show how the panel would look, instead of the values sent to it
      --fast             Two levels only, as used while scrolling
      --tone MODE        natural, vivid or gray
      --strength N       Color strength, 0 to 100. 50 changes nothing
      --contrast N       Contrast, 0 to 100. 50 changes nothing

# Shown when inkmap-cli is started without the files and panel it needs.
cli-usage = Usage: inkmap-cli in.png out.png --panel PANEL. Run “inkmap-cli --help” for more.

# Shown for an option inkmap-cli does not know. { $option } is what was typed.
cli-unknown-option = Unknown option: { $option }. Run “inkmap-cli --help” to see the options.

# Shown when --strength or --contrast is not a whole number from 0 to 100. { $option } is the option.
cli-bad-number = { $option } needs a whole number from 0 to 100.

# Shown when --tone is not one of the three modes.
cli-bad-tone = --tone needs natural, vivid or gray.

# Shown when no panel profile has the given name. { $name } is what was typed.
profile-not-found = No panel profile called “{ $name }” was found.

# Shown when a file cannot be read. { $path } is the file.
cli-cannot-read = Cannot read { $path }.

# Shown when the output picture cannot be written. { $path } is the file.
cli-cannot-write = Cannot write { $path }.

# Shown when the input is not a PNG that can be read. { $path } is the file.
cli-bad-png = { $path } is not a PNG picture that can be read.

# Shown when a panel profile has a problem not tied to one line. { $problem } is one of the profile- messages.
profile-problem = The panel profile { $path } has a problem: { $problem }

# Shown when a panel profile has a problem on one line. { $line } is the line number.
profile-problem-line = The panel profile { $path } has a problem on line { $line }: { $problem }

## Problems in a panel profile, used inside profile-problem and profile-problem-line

# The file is larger than 64 KB.
profile-too-large = The file is too large.

# A line is neither a [section], a "key = value" pair nor a comment.
profile-bad-line = This line is not a setting.

# A [section] line does not close with ].
profile-bad-section = The section name is not closed with “]”.

# A value cannot be read. { $key } is the setting's name.
profile-bad-value = The value of “{ $key }” cannot be read.

# A setting appears twice. { $key } is the setting's name.
profile-repeated = “{ $key }” is set twice.

# A required setting is missing. { $key } is its name, such as color.black.
profile-missing = “{ $key }” is missing.

# A value is outside its allowed range. { $key } is the setting's name.
profile-out-of-range = The value of “{ $key }” is out of range.

# A palette ink has no output value. { $ink } is the ink's name.
profile-no-out = The ink “{ $ink }” needs an “out.{ $ink }” value.

# The red, green and blue colors of a filtered color panel cannot be told apart.
profile-singular = The red, green and blue colors are too similar to work with.

## OPDS catalogs (crates/koreink-opds). Shown by the shell on its pages for sources.

# Add catalog page: the field for the catalog's web address.
opds-field-url = Catalog Address
# Add catalog page: an optional name for the catalog.
opds-field-title = Name (Optional)
# Add catalog page: user name, for catalogs that need a sign-in.
opds-field-user = User Name, If Needed
# Add catalog page: password, for catalogs that need a sign-in.
opds-field-password = Password
# Add catalog page: a switch shown only for a catalog on the home network without encryption.
opds-field-plain = Send the password without encryption. Only do this on your own network.
# A command on a catalog in the list of catalogs.
opds-action-remove = Remove Catalog
# Action on a catalog, shown when it is pressed and held: change its address, name or sign-in.
opds-action-edit = Edit Catalog
# Shown while a catalog page loads.
opds-progress-reading = Reading the catalog
# Shown while a book or cover downloads.
opds-progress-download = Downloading
# Error: the catalog could not be reached.
opds-error-offline = The catalog cannot be reached. Check the network and try again.
# Error: the catalog wants a sign-in, or refused the one given.
opds-error-sign-in = The catalog needs a sign-in, or did not accept it.
# Error: the catalog no longer has this page or book.
opds-error-not-found = The catalog does not have this anymore.
# Error: the catalog removed this page or book.
opds-error-gone = This was removed from the catalog.
# Error: the catalog answered with an error. { $code } is the server's number for it.
opds-error-server = The catalog had a problem ({ $code }). Try again later.
# Error: a page or file is over the size limit.
opds-error-too-big = The catalog sent more than can be read.
# Error: the catalog sent the request on too many times, or to an address that is not a web page.
opds-error-redirects = The catalog sent the request on too many times.
# Error: the catalog's security certificate was refused.
opds-error-certificate = The catalog’s security certificate was not accepted.
# Error: the address does not lead to an OPDS catalog.
opds-error-not-feed = This address is not an OPDS catalog.
# Error: the address typed is not a web address.
opds-error-address = Type a web address, such as https://books.example.org/opds.
# Error: a password would go to a catalog on the internet without encryption.
opds-error-plain-password = This catalog does not use encryption, so the password would be sent openly. Use an address that starts with https://.
# Error: the catalog was added before.
opds-error-already = This catalog is already added.
# Error: the limit of catalogs is reached.
opds-error-too-many = No more catalogs can be added. Remove one first.
# Error: a file could not be saved on the device.
opds-error-save = Could not save. The device may be full.
# Error: a book or folder was not seen since the catalog list was cleared.
opds-error-unknown = Open the catalog again to see this.
# Error: no catalog that was added can be searched.
opds-error-no-search = None of your catalogs can be searched.
# Error: a book has no picture.
opds-error-no-cover = This book has no picture.
# Error: a book has no file in a format that can be read here.
opds-error-no-file = This book has no file that can be read here.
# Error: the file downloaded is not the book it should be, for example a sign-in page.
opds-error-not-book = The catalog sent something that is not this book.
# Error: anything else went wrong.
opds-error-other = Something went wrong with the catalog.

## The Catalog tab (crates/koreink-shell/src/catalog.rs).

# Catalog tab: the search field across every source.
shell-catalog-search = Search every source
# Catalog tab: heading above the list of sources.
shell-catalog-sources = Sources
# Catalog tab: button that opens the page for adding a source.
shell-catalog-add-source = Add Source
# Under the list of sources: holding a source shows what can be done with it (D86).
shell-catalog-hold-hint = Press and hold a source to edit or remove it.
# Catalog tab: the second line of a source in the list.
shell-catalog-kind-opds = OPDS Catalog
# Catalog tab: shown when no source was added yet.
shell-catalog-none = No catalogs yet. Add one to get books.
# Catalog pages: shown while a source answers.
shell-catalog-wait = One moment…
# Catalog pages: the source's program crashed or stopped answering (docs/12).
shell-catalog-stopped = This source stopped working.
# Catalog tab: button to try loading the sources again after an error.
shell-catalog-again = Try Again
# A folder of a source with nothing in it.
shell-catalog-empty = Nothing here.
# Search results with nothing in them. { $query } is what the person searched for.
shell-catalog-not-found = Nothing found for “{ $query }”.
# Title of the page for adding a catalog.
shell-catalog-add-title = Add Catalog
# Button that adds the catalog with the answers given.
shell-catalog-add = Add
# Button at the end of the page that changes a source, such as a catalog's address.
shell-catalog-save = Save
# Question before a source's action that cannot be taken back, such as removing it. { $action } is the
# action's own name, such as "Remove Catalog".
shell-catalog-confirm-title = { $action }?
# Under the question: { $name } is the source's name.
shell-catalog-confirm-words = This can’t be undone for { $name }. Books you got from it stay in your Library.
# Add catalog page, when bubblewrap is not installed (docs/12).
shell-catalog-unfenced = Catalogs run without a fence on this device, so they could read your files. The network a catalog says it uses is not checked.
# Add catalog page, for a source that signs in on another device. { $url } is a web address, { $code } a code.
shell-catalog-code = On another device, go to { $url } and type { $code }.
# Book page: button that downloads the book into the book folder.
shell-catalog-download = Download
# Book page: the line shown once the book is in the book folder.
shell-catalog-saved = Saved in your books.
# Book page: button that opens the downloaded book in the chosen reader.
shell-catalog-open = Open
# Book page: the book could not be put in the book folder. { $reason } is the system's reason.
shell-catalog-cannot-save = The book could not be saved: { $reason }
# Book page: the downloaded file is not a book file.
shell-catalog-not-book = The source sent something that is not a book.
# Book page: heading above the choice of file formats.
shell-catalog-format = Format
# Book page: a book's series and its number in it.
shell-catalog-series = { $series }, book { $number }
# Book page: the file's size. { $megabytes } is a number such as 1.4.
shell-catalog-size = { $megabytes } MB
# Developer option --press: no control with this name is shown. { $name } is the name given.
shell-no-control = No control named “{ $name }” is shown.

# Books tab: the button beside the book being read, which opens it where it was left.
shell-books-continue = Continue
# Books tab: the name of the Continue button for screen readers, with the book's title.
shell-books-continue-book = Continue { $title }
# Books tab: heading above the books opened lately.
shell-books-recent = Recent
# Books tab: heading above the newest books, when no book has been opened yet.
shell-books-newest = New Books
# Book list home page: the words above the last opened book's title, on the row that opens it.
shell-books-continue-reading = Continue Reading
# Book list home page: heading above the grid of books opened lately; also a section in Settings > Home Page.
shell-books-recent-books = Recent Books
# Books tab when the book folder has no books.
shell-books-empty = No books yet. Copy books into the Books folder in your home folder, or get them from Catalog.
# Log line when the library could not be read. $reason is the system's own words.
shell-books-cannot-read = Could not read the books: { $reason }
# Log line when a book could not be opened. $reason is the system's own words.
shell-books-cannot-open = Could not open { $title }: { $reason }
# Books tab: the row at the bottom that opens the Library tab. { $count } is how many books there are.
shell-books-library = { $count ->
    [one] 1 book
   *[other] { $count } books
}

## Library tab (docs/19)

# The five views of the Library tab, in the row of choices under the tabs.
shell-library-view-title = Title
# Library view: books by author.
shell-library-view-author = Author
# Library view: books by series.
shell-library-view-series = Series
# Library view: the person's own collections.
shell-library-view-collections = Collections
# Library view: books by when they were last opened.
shell-library-view-opened = Opened
# Heading of the Title view and of a group of books: how many books.
shell-library-books = { $count ->
    [one] 1 book
   *[other] { $count } books
}
# Heading of the Author view.
shell-library-authors = { $count ->
    [one] 1 author
   *[other] { $count } authors
}
# Heading of the Series view.
shell-library-series-count = { $count ->
    [one] 1 series
   *[other] { $count } series
}
# Heading of the Collections view.
shell-library-collections-count = { $count ->
    [one] 1 collection
   *[other] { $count } collections
}
# Heading of the Opened view.
shell-library-last-opened = Last Opened
# Button beside the heading that opens search.
shell-library-search = Search
# Search page: the field, also its title.
shell-library-search-field = Search title, author, series or collection
# Search page when nothing matches.
shell-library-search-none = No books match.
# The last group in the Author view, for books with no author.
shell-library-no-author = No Author
# The last group in the Series view.
shell-library-no-series = Not in a Series
# Series row: how many of its books are Finished.
shell-library-read-of = { $read } of { $count } read
# Series page: the line under the title, when the series has an author.
shell-library-series-about-by = Series by { $author }. { $count ->
    [one] 1 book
   *[other] { $count } books
}, { $read } read.
# Series page: the line under the title, when the series has no author.
shell-library-series-about = { $count ->
    [one] 1 book
   *[other] { $count } books
}, { $read } read.
# Series page: note at the bottom.
shell-library-series-note = Series come from the details in each book.
# Button at the end of the Collections view and on a book's collections page.
shell-library-new-collection = New Collection
# Words in the message for making a collection.
shell-library-new-collection-words = Books you add to a collection are shown together in the Library.
# Name of the text field for a collection's name.
shell-library-collection-name = Name
# Hint inside the empty collection name field.
shell-library-collection-hint = Such as Summer reading
# Main button of the message: makes the collection.
shell-library-create = Create
# Button that closes a message without doing anything.
shell-library-cancel = Cancel
# A book's collections page: the line at the top. { $title } is the book's title.
shell-library-in-collections = { $title } is in these collections.
# A book's collections page, when there are no collections yet.
shell-library-no-collections = There are no collections yet.
# A book's collections page: note at the bottom.
shell-library-collections-note = Collections are your own groups. A book can be in many. They do not change its series.
# Title of the Book details page.
shell-library-book-details = Book Details
# Book details: main button, opens the book.
shell-library-read = Read
# Book details: button that opens the book in a reader chosen next.
shell-library-open-with = Open with Another Reader
# Title of the page that lists readers for a book.
shell-library-readers = Readers
# Readers page, when no installed app opens this kind of file.
shell-library-no-readers = No installed app opens this kind of file.
# Book details: the file's format and size, such as "EPUB, 1.4 MB".
shell-library-format-size = { $format }, { $megabytes } MB
# Book details: when the book was found on the device. { $date } is a date such as 18 December 2026.
shell-library-added = Added { $date }
# Book details: the Series row.
shell-library-row-series = Series
# Book details: the Series row's value, with the book's number.
shell-library-series-book = { $series }, book { $number }
# Book details: the Collections row.
shell-library-row-collections = Collections
# Book details: the Collections row's value when the book is in none.
shell-library-in-none = None
# Book details: the Status row, also the title of the status page.
shell-library-row-status = Status
# A book's status (docs/10, Book status).
shell-status-not-started = Not Started
# A book's status.
shell-status-reading = Reading
# A book's status.
shell-status-paused = Paused
# A book's status.
shell-status-finished = Finished
# A book's status.
shell-status-did-not-finish = Did Not Finish
# Log line when the library could not be changed. $reason is the system's own words.
shell-library-cannot-change = Could not change the library: { $reason }
# Library: button beside Search, and the title of its page.
shell-library-sort-filter = Sort and Filter
# Sort and filter: heading above the sort choices.
shell-library-sort-by = Sort By
# Sort choice.
shell-library-sort-title = Title
# Sort choice.
shell-library-sort-author = Author
# Under the Author sort choice.
shell-library-sort-author-note = Last name first
# Sort choice.
shell-library-sort-series = Series
# Under the Series sort choice.
shell-library-sort-series-note = Then book number
# Sort choice.
shell-library-sort-opened = Last Opened
# Sort choice.
shell-library-sort-added = Date Added
# Sort choice.
shell-library-sort-year = Year Published
# Sort and filter: the Order row.
shell-library-order = Order
# Order choice for names: the usual order.
shell-library-a-to-z = A to Z
# Order choice for names: reversed.
shell-library-z-to-a = Z to A
# Order choice for dates and years: the usual order.
shell-library-newest-first = Newest First
# Order choice for dates and years: reversed.
shell-library-oldest-first = Oldest First
# Sort and filter: the Look row.
shell-library-look = Look
# Look choice: a grid of covers.
shell-library-covers = Covers
# Look choice: a list with small covers.
shell-library-list = List
# Sort and filter: heading above the filters.
shell-library-show-only = Show Only
# Show only: the Status row.
shell-library-filter-status = Status
# Show only: the Format row.
shell-library-filter-format = Format
# Show only: the Language row.
shell-library-filter-language = Language
# Show only: the value when nothing is left out.
shell-library-all = All
# Show only > Status: books removed from the device, kept for 30 days.
shell-library-removed = Removed
# Under the view heading while a filter is on. { $what } lists what is shown, such as Reading, EPUB.
shell-library-showing = Showing: { $what }
# Book details: the last button.
shell-library-remove = Remove from Device
# Title of the message before removing a book. { $title } is the book's title.
shell-library-remove-title = Remove { $title }?
# Words in that message.
shell-library-remove-words = It is kept for 30 days, so you can bring it back. Its notes, place and status are kept.
# Main button of that message.
shell-library-remove-button = Remove
# Line shown after a book is removed. { $title } is the book's title.
shell-library-removed-note = Removed { $title }.
# Button beside that line, which brings the book back.
shell-library-undo = Undo
# Removed books list: when the book was removed. { $date } is a date such as 24 December 2026.
shell-library-removed-on = Removed { $date }
# Removed books list: button that puts the book back where it was.
shell-library-bring-back = Bring Back
# Removed books list: button that deletes the book now.
shell-library-delete-now = Delete Now
# Title of the message before deleting a removed book. { $title } is the book's title.
shell-library-delete-title = Delete { $title } now?
# Words in that message.
shell-library-delete-words = The file is deleted and cannot be brought back. Its status and collections are kept.
# Main button of that message.
shell-library-delete-button = Delete
# Tick box in that message, shown only when KOReader has notes for the book. Off unless ticked.
shell-library-delete-notes = Also Delete KOReader's Notes and Highlights
# Tick box in that message, shown only when the reader is signed in to CrossPoint Sync. Off unless ticked.
shell-library-delete-sync = Also Remove from CrossPoint Sync
# Removed books page, when CrossPoint Sync could not be reached; the book was kept.
shell-library-sync-failed = CrossPoint Sync could not be reached, so the book was not deleted. Try again when Wi-Fi is on.
# Removed books list when there are none.
shell-library-none-removed = No books are removed.
# Heading of the removed books list.
shell-library-removed-count = { $count ->
    [one] 1 removed book
   *[other] { $count } removed books
}

## Settings tab (docs/10 "Home: Settings tab", docs/20 "Settings in version 1", Settings.png)

# The language's own name, as listed on Settings > Language. Translators: the name of your language, in your language.
shell-language-name = English
# Settings group heading.
shell-settings-home-reading = Home and Reading
# Settings group heading.
shell-settings-screen = Screen
# Settings group heading.
shell-settings-device = This Device
# Settings list: heading of the group with Wi-Fi.
shell-settings-connections = Connections
# Wi-Fi page: shown when the device has no Wi-Fi that Kore Ink can use.
shell-wifi-none = No Wi-Fi was found on this device.
# Wi-Fi page: shown while Wi-Fi is on and no network has been found yet.
shell-wifi-looking = Looking for networks.
# Wi-Fi page: heading above the networks in range.
shell-wifi-networks = Networks
# Wi-Fi page: button that looks for networks again.
shell-wifi-look-again = Look Again
# Wi-Fi page: beside the network in use.
shell-wifi-connected = Connected
# Wi-Fi page: beside a network joined before, whose password is kept.
shell-wifi-saved = Saved
# Wi-Fi page: beside a network that needs no password.
shell-wifi-open = No Password
# Joining a network: the password field.
shell-wifi-password = Password
# The eye at the end of a password field, for screen readers: shows what is typed.
shell-password-show = Show Password
# The same eye while the password shows: hides it again.
shell-password-hide = Hide Password
# Joining a network: the main button.
shell-wifi-join = Join
# Title of the message for joining a network. { $network } is its name.
shell-wifi-join-title = Join { $network }?
# Words in that message.
shell-wifi-join-words = The password is kept, so the device joins this network by itself next time.
# Title of the message for forgetting the network in use. { $network } is its name.
shell-wifi-forget-title = Forget { $network }?
# Words in that message.
shell-wifi-forget-words = The device leaves this network and forgets its password.
# Main button of that message.
shell-wifi-forget = Forget
# Wi-Fi page, while joining. { $network } is the network's name.
shell-wifi-joining = Joining { $network }…
# Wi-Fi page, after joining.
shell-wifi-joined = Connected to { $network }.
# Wi-Fi page, when joining did not work after a few seconds.
shell-wifi-not-joined = Could not join { $network }. Check the password and try again.
# Wi-Fi page, when the system refused at once. { $reason } is a technical detail in English.
shell-wifi-failed = Could not join { $network }: { $reason }
# A saved network's page: the row that says whether it is in use.
shell-wifi-state = Connection
# A saved network's page: the row with its signal strength.
shell-wifi-signal = Signal
# Value of that row. { $percent } is a number from 0 to 100.
shell-wifi-strength = { $percent }%
# A saved network's page: switch for joining it by itself whenever it is in range.
shell-wifi-auto-join = Join by Itself
# A saved network's page: row that opens the message for a new password.
shell-wifi-change-password = Change Password
# A saved network's page: button that leaves the network in use and keeps it saved.
shell-wifi-leave = Leave
# Wi-Fi page, after leaving a network. { $network } is its name.
shell-wifi-left = Left { $network }. It stays saved, and the device joins it again when you tap Join.
# A saved network's page, when it is no longer in range or was forgotten. { $network } is its name.
shell-wifi-gone = { $network } is not in range now.
# A saved network's page, when a change was refused. { $reason } is a technical detail in English.
shell-wifi-change-failed = Could not change { $network }: { $reason }
# Title of the message for a saved network's new password. { $network } is its name.
shell-wifi-password-title = New Password for { $network }
# Words in that message.
shell-wifi-password-words = The device joins with the new password and keeps it instead of the old one.
# Settings row and page title: which app opens each kind of book.
shell-settings-default-reader = Default Reader
# Settings row and page title: what the Books tab shows.
shell-settings-home-page = Home Page
# Settings row and page title: how large book covers are in the Library tab's grid.
shell-settings-library-covers = Library Covers
# Library Covers: a size.
shell-covers-small = Small
# Library Covers: a size, the usual one.
shell-covers-medium = Medium
# Library Covers: a size, as large as on the Books tab.
shell-covers-large = Large
# Library Covers: the words under the title.
shell-covers-words = How large book covers are in the Library. Smaller covers fit more books on each page.
# Settings > Home Page: the page with Continue Reading and a grid of recent books.
shell-home-book-list = Book List
# Settings > Home Page: the page with the book being read, large, and four recent books.
shell-home-current-book = Current Book
# Settings > Home Page: under a page's name, where the page comes from.
shell-home-built-in = Built In
# Settings > Home Page: heading above the switches for each part of the home page.
shell-home-sections = Sections
# Settings > Home Page: row and page title for putting the sections in another order.
shell-home-order = Change the Order
# Change the Order: name of the button that moves a section one place up.
shell-home-move-up = Move { $section } Up
# Change the Order: name of the button that moves a section one place down.
shell-home-move-down = Move { $section } Down
# Settings > Home Page, when the choice could not be saved.
shell-home-not-saved = Could not save the home page. Try again.
# Settings row and page title: the folders books are found in.
shell-settings-book-folders = Book Folders
# Settings > Book folders row value: how many folders. { $count } is a number.
shell-settings-folders-count = { $count ->
    [one] 1 folder
   *[other] { $count } folders
}
# Settings row: dark mode, a switch.
shell-settings-dark = Dark Mode
# Settings row and page title: the interface language.
shell-settings-language = Language
# Settings list: the group with fonts and the size of everything.
shell-settings-text-size = Text and Size
# Settings list: the row that opens the Fonts page. Its value is Kore Ink's font.
shell-settings-fonts = Fonts
# Settings list and page title: makes everything larger or smaller together (docs/10).
shell-settings-everything = Size of Everything
# Size of everything: the words under the title.
shell-size-words = Makes buttons, icons and text larger together, here and in apps. Easier to tap, with less on each page.
# Size of everything: the largest size, 150% of Normal.
shell-size-largest = Largest
# Size of everything and text size: the smallest size, 80% of Normal.
shell-size-smallest = Smallest
# Size of everything: shown when Small or Smallest is chosen.
shell-size-small-note = At this size some buttons are smaller than is easy to tap.
# Size of everything: row that opens Fonts, for making only the text larger.
shell-size-text-only = Text Size Only
# Size of everything: note at the bottom.
shell-size-books-note = Books keep their own text size, set in the reading menu.
# Settings list and page title: sleep, the cover and the battery.
shell-settings-sleep-battery = Sleep and Battery
# Title of the sleep screen window, for screen readers.
shell-sleep-title = Asleep
# Sleep and battery: heading of the sleep group.
shell-sleep-group = Sleep
# Sleep and battery: row and page title for how long without a touch before sleeping.
shell-sleep-after = Sleep After
# Sleep after: never sleep by itself.
shell-sleep-never = Never
# Sleep after: a number of minutes.
shell-sleep-minutes = { $minutes ->
    [one] 1 minute
   *[other] { $minutes } minutes
}
# Sleep after: one hour.
shell-sleep-hour = 1 Hour
# Sleep and battery: switch, shown only on devices with a cover.
shell-sleep-cover-sleeps = Sleep When the Cover Closes
# Sleep and battery: switch, shown only on devices with a cover.
shell-sleep-cover-wakes = Wake When the Cover Opens
# Sleep and battery: heading of the battery group.
shell-sleep-battery-group = Battery
# Sleep and battery: the battery's charge now.
shell-sleep-battery-now = Now
# Window title of the low battery notice, read by screen readers.
shell-battery-title-window = Low Battery
# Low battery notice: its title. { $percent } is the battery's charge, such as 20.
shell-battery-title = Battery { $percent }%
# Low battery notice, the first time. { $again } is when the next notice comes, such as 10.
shell-battery-soon-again = Charge soon. You will be told again at { $again }%.
# Low battery notice, the last time.
shell-battery-soon = Charge soon. The device turns off by itself at 3%.
# Low battery notice: button that opens Settings > Sleep and Battery.
shell-battery-change = Change This
# Low battery notice: button that closes the notice.
shell-battery-keep = Keep Reading
# On the sleep picture when the battery is empty and the device turns off.
shell-battery-charge = Charge to continue
# Sleep and battery: heading of the low battery group.
shell-battery-low-group = Low Battery
# Sleep and battery: switch for the low battery notices.
shell-battery-notices = Low Battery Notices
# Sleep and battery: when the first notice comes, in percent.
shell-battery-first = First At
# Sleep and battery: when the second notice comes, in percent; always lower than First At.
shell-battery-again = Again At
# Settings list and page title: what the screen shows while asleep.
shell-sleep-screen = Sleep Screen
# Sleep screen: the cover of the book being read.
shell-sleep-picture-cover = Book Cover
# Sleep screen: the cover of the book being read, filling the screen, with no words over it.
shell-sleep-picture-cover-alone = Book Cover Alone
# Sleep screen: the screen stays as it was.
shell-sleep-picture-page = The Page I Was On
# Sleep screen: note under The page I was on.
shell-sleep-picture-page-note = Anyone nearby can read it.
# Sleep screen: a white screen.
shell-sleep-picture-blank = Blank
# Sleep screen: a picture of the owner's own, chosen from a file (D85).
shell-sleep-picture-photo = A Picture of My Own
# Under that choice, when no picture has been chosen yet.
shell-sleep-photo-none = No picture chosen yet.
# Title of the page for choosing the picture file.
shell-sleep-photo-choose = Choose a Picture
# Button under the choices, to choose another picture file.
shell-sleep-photo-change = Choose Another Picture
# In the file chooser, when a folder holds no picture files.
shell-sleep-photo-none-here = No pictures in this folder.
# When a chosen file cannot be used. { $reason } is the system's own words.
shell-sleep-photo-cannot = That picture could not be used: { $reason }
# Words above the choice of how the owner's picture fills the sleep screen.
shell-sleep-fit-photo = Picture on the Screen
# Choice, for the owner's picture: the whole picture, as large as fits.
shell-sleep-fit-fit-photo = Whole Picture
# In the log only: the book names no cover picture.
shell-sleep-no-cover-found = the book names no cover picture
# In the log only, when the sleep screen draws a cover because the picture cannot be shown.
shell-sleep-no-cover-log = No cover picture for { $title } on the sleep screen: { $reason }
# Words above the choice of how the book's cover fills the sleep screen.
shell-sleep-fit = Cover on the Screen
# Choice: the cover fills the screen; edges of a cover of another shape are cut off.
shell-sleep-fit-crop = Fill, Cut Edges
# Choice: the whole cover, as large as fits, with the page around it.
shell-sleep-fit-fit = Whole Cover
# Choice: the cover fills the screen, stretched to its shape.
shell-sleep-fit-stretch = Stretch
# Choice: the cover's own size, or smaller if it is larger than the screen.
shell-sleep-fit-original = Own Size
# Sleep screen: switch for the box of information on the picture.
shell-sleep-extra = Extra Information
# Sleep screen: show the book's title.
shell-sleep-extra-title = Book Title
# Sleep screen: show how to wake the device.
shell-sleep-extra-wake = How to Wake
# Sleep screen: show the battery.
shell-sleep-extra-battery = Battery
# Sleep screen: show when it went to sleep.
shell-sleep-extra-time = When It Went to Sleep
# Sleep screen: show the reading journal drawn by the CrossPoint Sync server, with reading totals from every device.
shell-sleep-extra-journal = Reading Journal from Sync Server
# On the sleep picture: how to wake.
shell-sleep-wake-power = Press power to wake
# On the sleep picture, after the cover closed: how to wake.
shell-sleep-wake-cover = Open the cover to wake
# On the sleep picture: the battery.
shell-sleep-battery = Battery { $percent }%
# On the sleep picture: when it went to sleep, such as 22:40.
shell-sleep-since = Asleep since { $time }
# Fonts page: title.
shell-fonts-title = Fonts
# Fonts page: heading of the group for Kore Ink's own text.
shell-fonts-koreink = Kore Ink
# Fonts page: the row that opens a list of fonts.
shell-fonts-font = Font
# Fonts page: switch that makes text bold.
shell-fonts-bold = Bold Text
# Fonts page: the bold switch for books, named for screen readers.
shell-fonts-book-bold = Bold Text for Books
# Fonts page: row with the sizes of Kore Ink's text.
shell-fonts-text-size = Text Size
# Fonts page and size of everything: a size, 90% of Normal.
shell-fonts-small = Small
# Fonts page: the usual text size.
shell-fonts-normal = Normal
# Fonts page: a text size, 115%.
shell-fonts-large = Large
# Fonts page: a text size, 130%.
shell-fonts-larger = Larger
# Fonts page: heading of the group for the font of books and articles.
shell-fonts-books = Books and Articles
# Fonts page: switch that tells readers which font to use for books.
shell-fonts-offer = Offer This Font to Readers
# Fonts page: heading of the list of installed readers.
shell-fonts-readers = Readers
# Fonts page: beside a reader that uses the font chosen here.
shell-fonts-uses-this = Uses this font
# Fonts page: beside a reader that has its own font setting.
shell-fonts-uses-own = Uses its own setting
# Under a font list, when the chosen font is not on this device (D88). { $wanted } is that font, { $used } the one used instead.
shell-fonts-not-installed = { $wanted } is not installed on this device, so { $used } is used.
# Title of the list of fonts for Kore Ink.
shell-fonts-ui-title = Font for Kore Ink
# Title of the list of fonts for books and articles.
shell-fonts-book-title = Font for Books and Articles
# Note beside Atkinson Hyperlegible.
shell-fonts-note-clear = Clear letters
# Note beside OpenDyslexic. A choice, not a treatment (docs/15).
shell-fonts-note-dyslexia = Made for dyslexia
# Note beside Lexend.
shell-fonts-note-easier = Easier to read
# Note beside Noto Sans.
shell-fonts-note-languages = Most languages
# Settings row and page title: free space, and the date and time.
shell-settings-storage = Storage and Time
# Settings row and page title: the Kore Ink version.
shell-settings-about = About
# Settings > About: the version, as in "Version 1.5". { $version } is the version.
shell-settings-version = Version { $version }
# Settings > Default reader: a segment for EPUB books.
shell-settings-format-epub = EPUB
# Settings > Default reader: a segment for PDF files.
shell-settings-format-pdf = PDF
# Settings > Default reader: a segment for comic books (CBZ).
shell-settings-format-comics = Comics
# Settings > Default reader: a segment for other book formats, such as FB2, MOBI and DjVu.
shell-settings-format-other = Other
# Settings > Book folders: under the main folder, where downloads go.
shell-settings-folder-main = Downloaded books go here
# Settings > Book folders: under a folder that is not there now, such as a card taken out.
shell-settings-folder-missing = Not found now
# Settings > Book folders: the button that stops using a folder. The files stay.
shell-settings-folder-remove = Remove
# Settings > Book folders: the Remove button's name for screen readers. { $folder } is the folder.
shell-settings-folder-remove-named = Remove { $folder }
# Settings > Book folders: the button that adds a folder, and the title of the page that chooses it.
shell-settings-folder-add = Add a Folder
# Settings > Book folders: the note under the list.
shell-settings-folders-note = Books in these folders and the folders inside them show in Books and Library. Removing a folder here leaves its files where they are.
# Add a folder: the first choice, the person's own folder.
shell-settings-folder-home = Home Folder
# Add a folder: the button that adds the folder shown.
shell-settings-folder-use = Use This Folder
# Add a folder: when the folder shown has no folders inside.
shell-settings-folder-none-inside = There are no folders inside this one.
# Settings > Language: the note under the list.
shell-settings-language-note = Kore Ink starts again in the language you choose. Apps use it the next time they open.
# Settings > Storage and time: group heading.
shell-settings-storage-heading = Storage
# Settings > Storage and time: free space.
shell-settings-free = Free
# Settings > Storage and time: the size of the storage.
shell-settings-size = Size
# Settings > Storage and time: group heading.
shell-settings-time-heading = Time
# Settings > Storage and time: the date and time now.
shell-settings-time = Date and Time
# Settings > Storage and time: the time zone, such as Asia/Jerusalem.
shell-settings-zone = Time Zone
# Settings > Storage and time: the note under the list.
shell-settings-time-note = The time is set by the system. It changes by itself when the device connects to the internet.
# A size in gigabytes, as in "21 GB". { $size } is a number.
shell-settings-gb = { $size } GB
# A size in gigabytes with one decimal, as in "2.5 GB". { $whole } and { $tenths } are numbers.
shell-settings-gb-tenths = { $whole }.{ $tenths } GB
# A size in megabytes, as in "800 MB". { $size } is a number.
shell-settings-mb = { $size } MB
# Settings > About: the first row, Kore Ink's name; its value is the version.
shell-settings-about-name = Kore Ink
# Settings > About (D98): the row under Kore Ink's version with the installed packages' own version, such as 0.1.0-r13.
shell-settings-about-build = Build

## Updates from a file (D82, docs/04 "System updates")

# Settings row in This Device (D97; under About before), and the title of its page. Its value is the update channel.
shell-update-title = Update Kore Ink
# Update page: the words before a file is chosen.
shell-update-words = Kore Ink can install an update from a file on this device or a memory card. An update file's name starts with koreink-update and ends in .tar or .zip.
# Update page: the button that opens the file picker, and the picker's title.
shell-update-choose = Choose an Update File
# Update page: the button that picks a different file.
shell-update-choose-other = Choose Another File
# File picker: when the folder shown has no folders and no update files.
shell-update-none-here = There are no folders or update files in this one.
# Update page: while the chosen file is read and checked.
shell-update-checking = Checking the update…
# Update page: heading over what the update replaces.
shell-update-replaces = What It Updates
# Update page: the row with the update's version; its value is the version.
shell-update-version = Update
# Update page: a package's value, as in "0.1.0-r2 to 0.1.0-r3". { $from } is the version installed now, { $to } the one the update brings.
shell-update-from-to = { $from } to { $to }
# Update page: above the Install button.
shell-update-before = Kore Ink stays open while the update installs. Keep the device plugged in if you can. If installing stops halfway, the device may need a computer to repair.
# Update page: the button that installs the update.
shell-update-install = Install
# Update page: when the battery is too low. { $needs } and { $charging } are percentages, { $now } is the battery level now.
shell-update-charge-words = Charge the battery before installing: it needs { $needs }%, or { $charging }% with the charger connected. It is at { $now }% now.
# Update page: the button shown, not usable, while the battery is too low.
shell-update-charge-first = Charge First
# Update page: while installing.
shell-update-installing = Installing the update. Keep the device on and plugged in. This page changes when it is done.
# Update page: after installing. { $version } is the version.
shell-update-done = Kore Ink is updated to { $version }. Start the device again to use it.
# Update page: the button that restarts the device after an update.
shell-update-start-again = Start Again
# Update page: after Start Again was tapped, while the device restarts.
shell-update-restarting = The device is starting again.
# Update page: the device could not be restarted. { $reason } is why, as the system said it, often in English.
shell-update-restart-failed = The device could not start again: { $reason }. Turn it off and on with its power button to use the update.
# Update page: the device was asked to restart, but is still on half a minute later.
shell-update-restart-late = The device has not started again. Turn it off and on with its power button to use the update.
# Update page: after installing stopped before anything was replaced.
shell-update-nothing-changed = Nothing on the device was changed.
# Update page: after installing stopped while packages were being replaced.
shell-update-stopped-halfway = It stopped while replacing files, so some parts may be updated and others not. Install the update again.
# Update page: the button that installs the same file again.
shell-update-try-again = Try Again
# Why an update was not installed: the file could not be read.
shell-update-unreadable = The file could not be read.
# Why an update was not installed: the file is too large.
shell-update-too-large = This file is too large to be an update.
# Why an update was not installed: not an update file.
shell-update-not-an-update = This file is not a Kore Ink update.
# Why an update was not installed: a part does not match.
shell-update-damaged = The update is damaged: a part of it does not match. Copy it to the device again.
# Why an update was not installed: no trusted signature.
shell-update-not-signed = The update is not signed by a key this device trusts, so it cannot be installed.
# Why an update was not installed: openssl, which checks signatures, is missing. Keep the name openssl.
shell-update-no-checker = The update's signature cannot be checked, because openssl is not installed.
# Why an update was not installed: made for another distribution or processor.
shell-update-wrong-system = This update is for another kind of device or system.
# Why an update was not installed: everything in it is installed already.
shell-update-nothing-new = Everything in this update is installed already.
# Why an update was not installed: it is older than what is installed. { $name } is a package.
shell-update-older = This update is older than what is installed ({ $name }), so it cannot be installed.
# Why an update was not installed: not enough free space.
shell-update-no-space = There is not enough free space to install the update.
# Why an update was not installed: polkit is missing or said no. Keep the name polkit.
shell-update-not-allowed = This device did not allow the update. Installing updates needs polkit and an administrator's account.
# Why an update was not installed: another update is being installed.
shell-update-busy = Another update is being installed. Try again when it is done.
# Why an update was not installed: apk or apt failed and said nothing about why.
shell-update-install-failed = The system's package manager failed without saying why. Try again; if it fails again, the update's log has the details.
# Why an update was not installed: apk or apt failed while installing one package. $why is the package manager's own line, in English.
shell-update-package-failed = { $package } could not be installed, so the update stopped. The package manager said: { $why }
# Why an update was not installed: apk or apt failed, naming no package. $why is its own line, in English.
shell-update-install-failed-why = The system's package manager stopped the update. It said: { $why }
# Update page (D90): the heading over the part about Kore Ink's web site. { $site } is its name, such as koreink.org.
shell-update-site-heading = From { $site }
# Update page: while the site's list of updates is read.
shell-update-site-looking = Looking for a new version on { $site }…
# Update page: the site has no update for this kind of device.
shell-update-site-none = { $site } has no update for this device yet.
# Update page: the row with the new version on the site, or "None newer".
shell-update-new-version = New Version
# Update page: the row with the download's size.
shell-update-size = Download Size
# Update page: while downloading. Changes at most every 2 seconds.
shell-update-downloading = Downloading the update: { $percent }%.
# Update page: the button that stops a download.
shell-update-stop = Stop
# Update page: the button that reads the site's list again.
shell-update-look-again = Look Again
# Update page: the site could not be reached.
shell-update-site-offline = Kore Ink could not reach { $site }. Check that Wi-Fi is on, then look again.
# Update page: the site sent something that is not a list of updates.
shell-update-site-not-a-list = { $site } did not send a list of updates that Kore Ink can read.
# Update page: the site's list is not signed by a trusted key.
shell-update-site-not-signed = The list of updates on { $site } is not signed by a key this device trusts, so Kore Ink did not use it.
# Update page: the download did not match the list.
shell-update-site-damaged = The download does not match the list of updates, so it was not kept. Look again to download it again.
# Update page: the download could not be saved.
shell-update-site-write = The download could not be saved on this device. There may not be enough free space.
# Update page: the person stopped the download.
shell-update-site-stopped = The download was stopped.
# Update page: the heading over the part about update files.
shell-update-file-heading = From a File
# Update page, when the update was downloaded: where it came from, in place of a file's name.
shell-update-from-site = Downloaded from { $site }
# Update page (D90): the heading over Kore Ink's own entry, for the system. Each entry has its own update.
shell-update-product-koreink = Kore Ink
# Update page: the heading over Kore Ink Reader's entry, for the built-in reader.
shell-update-product-reader = Kore Ink Reader
# Update page: the row with the version installed now.
shell-update-installed = Installed
# Update page: the value of New Version when the site has nothing newer.
shell-update-none-newer = None newer
# Update page: the button that downloads one entry's update. { $name } is Kore Ink or Kore Ink Reader.
shell-update-download-named = Download { $name }
# Update page: nothing newer on the site for anything installed.
shell-update-all-current = Everything is up to date. { $site } has nothing newer.
# Update page: after installing an update of Kore Ink Reader alone.
shell-update-done-reader = Kore Ink Reader is updated to { $version }. It uses the new version the next time it opens.
# Update page: the button after that, back to the list of updates.
shell-update-look-for-more = Look for Other Updates
# Settings > About: the row with Kore Ink Reader's version, shown when it is installed.
shell-settings-about-reader = Kore Ink Reader
# Update page (D97): the row at its top that chooses which updates it offers, and that row's page title.
shell-update-channel = Update Channel
# Update Channel: released versions. Also the row's value.
shell-update-channel-normal = Normal
# Update Channel: early versions, to try what comes next. Also the row's value.
shell-update-channel-testing = Testing
# Update Channel: the line under Normal.
shell-update-channel-normal-note = Ready for everyone
# Update Channel: the line under Testing.
shell-update-channel-testing-note = Not ready yet
# Update Channel: the warning under the choices, shown whichever is chosen, and what going back to Normal does.
shell-update-channel-warning = Testing versions come before they are ready. Their mistakes can lose settings, or keep the device from starting until it is repaired with a computer. Going back to Normal does not install an older version: a testing version stays until a newer normal one comes out.
# Update page: under the site's heading while Testing is chosen.
shell-update-testing-on = This device gets testing versions too, which can have mistakes.
# Update page: the installed version is newer than any on the site, as after going back to Normal from Testing. { $name } is Kore Ink or Kore Ink Reader, { $installed } and { $newest } are versions, { $site } is the site's name.
shell-update-ahead = { $name } { $installed } is newer than the newest version on { $site }, { $newest }, as after a testing version. It stays installed, and the next version newer than it will be offered here.

## Licenses and credits (docs/14, Licenses.png, LicenseText.png)

# Settings > About row, and the title of its page.
shell-credits-title = Licenses and Credits
# Problem reports: Kore Ink's own name, for a report of the compositor or the shell.
shell-problems-kore-ink = Kore Ink
# Notification when one program stopped by a crash. { $program } is its name.
shell-problems-one = { $program } stopped
# Notification when several programs stopped by crashes. { $count } is how many.
shell-problems-many = { $count } programs stopped
# Words in that notification.
shell-problems-kept = A problem report was kept on this device. Nothing was sent anywhere.
# That notification's button, which opens the reports.
shell-problems-read = Read Report
# Settings > About row and page title: the reports the crash catcher kept.
shell-problems-title = Problem Reports
# Value of that row. { $count } is how many reports there are.
shell-problems-count = { $count ->
    [one] 1 report
   *[other] { $count } reports
}
# Problem Reports page, when there are none.
shell-problems-none = No problems so far. When a program stops by a crash, a report about it is kept here.
# Problem Reports page, under the list. { $folder } is the folder the reports are in.
shell-problems-where = Reports stay on this device, in { $folder }. Nothing is sent anywhere, so you can pass one on by hand.
# Problem Reports page: button that deletes every report.
shell-problems-delete-all = Delete All
# One report's page: button that deletes it.
shell-problems-delete = Delete
# Licenses and credits: the words above the list.
shell-credits-intro = Kore Ink is free software, under the MIT or Apache 2.0 license. It stands on the work of these projects. Thank you.
# Licenses and credits: the button that writes every license into one text file.
shell-credits-save = Save All as a File
# Licenses and credits: shown after saving. { $file } is where the file is.
shell-credits-saved = Saved as { $file }.
# Licenses and credits: Kore Ink's license, in short.
shell-credits-mit-apache = MIT or Apache 2.0
# One project's page: its version.
shell-credits-version = Version
# One project's page: its website.
shell-credits-website = Website
# What Kore Ink is used for, under its name in the list.
shell-credits-koreink = This interface
# What Smithay is used for.
shell-credits-smithay = Draws and manages the screen
# What GTK is used for.
shell-credits-gtk = Buttons, lists and text
# What gtk4-layer-shell is used for.
shell-credits-layer-shell = The top bar and quick settings over apps
# What Phosphor Icons are used for.
shell-credits-phosphor = All icons
# What the Atkinson Hyperlegible font is used for.
shell-credits-atkinson = Kore Ink's font
# What the Literata font is used for.
shell-credits-literata = Font for books
# What the Noto Sans CJK font is used for.
shell-credits-noto-cjk = Chinese, Japanese and Korean text
# What the built-in reader is used for.
shell-credits-reader = Book pages in the built-in reader
# What KOReader is used for.
shell-credits-koreader = Many formats and detailed controls
# What Squeekboard is used for.
shell-credits-squeekboard = On-screen keyboard

## First start (docs/18, SetupLanguage.png, SetupCatalogs.png, SetupReading.png, Tour.png)

# Top of each first start step. { $step } and { $steps } are numbers.
shell-setup-step-count = Step { $step } of { $steps }
# Top of each tour slide. { $slide } and { $slides } are numbers.
shell-setup-tour-count = Tour, { $slide } of { $slides }
# The button that skips this step.
shell-setup-skip = Skip
# Said by screen readers about Skip.
shell-setup-skip-hold = Hold to skip everything.
# The button to the step before.
shell-setup-back = Back
# The button to the next step.
shell-setup-next = Next
# The last button of the tour, which ends first start.
shell-setup-start-reading = Start Reading
# Step: language, title.
shell-setup-language-title = Choose Your Language
# Step: language, under the title.
shell-setup-language-words = You can change everything here later in Settings.
# Step: Wi-Fi, title.
shell-setup-wifi-title = Connect to Wi-Fi
# Step: Wi-Fi, the button shown while Wi-Fi is off.
shell-setup-wifi-on = Turn On Wi-Fi
# Step: sync, title (D85).
shell-setup-sync-title = Sync Your Reading
# Step: sync, under the title.
shell-setup-sync-words = Sign in to your own KOReader Sync or CrossPoint Sync server to keep your place, bookmarks, and highlights the same on every device. You can also do this later in Settings > Accounts.
# Step: sync, once signed in. { $user } is the user name, { $server } the server's address without https://.
shell-setup-sync-signed-in = Signed in as { $user } at { $server }.
# Step: catalogs, title.
shell-setup-catalogs-title = Where do your books come from?
# Step: catalogs, under the title.
shell-setup-catalogs-words = Turn on what you use. More can be added in Catalog.
# Step: catalogs, a row: free books.
shell-setup-free-books = Free Books
# Step: catalogs, under Free books.
shell-setup-free-books-note = Public domain, no account
# Step: catalogs, a row: the person's own OPDS server.
shell-setup-own-server = My Own Server
# Step: catalogs, under My own server.
shell-setup-own-server-note = OPDS address
# Setup step: adding the owner's own OPDS server, title (D86).
shell-setup-own-title = Add Your Server
# Setup step: once the owner's server was added.
shell-setup-own-added = Your server was added. You'll find it in Catalog.
# Step: reading comfort, title.
shell-setup-comfort-title = Make It Comfortable
# Step: reading comfort, under the title.
shell-setup-comfort-words = This is how your books will look.
# Step: reading comfort, the sample text, in the font and size chosen.
shell-setup-sample = The clock over the harbor office had been wrong for eleven years, and nobody in the town would hear of mending it. Boats left by it. Children were called home by it. When the new harbormaster climbed the stair with a key in her hand, the whole quay came out to watch.
# Step: reading comfort, a row: text size of books.
shell-setup-text-size = Text Size
# Step: reading comfort, a text size as a plain number, as in "22", in the unit the built-in reader
# and KOReader use, so it has no unit after it. { $size } is a number.
shell-setup-size-value = { $size }
# Step: reading comfort, a row: the font of books.
shell-setup-font = Font
# Step: reading comfort, a row: light or dark.
shell-setup-look = Look
# Step: reading comfort, black text on white.
shell-setup-light = Light
# Step: reading comfort, white text on black.
shell-setup-dark = Dark
# Tour slide title: Home.
shell-tour-home = Home
# Tour slide words: Home.
shell-tour-home-words = Books shows what you read now. Library has all your books, sorted your way.
# Tour slide title: Settings.
shell-tour-settings = Settings
# Tour slide words: Settings.
shell-tour-settings-words = The gear at the end of the tabs opens Settings.
# Tour slide title: quick settings.
shell-tour-quick = Quick Settings
# Tour slide words: quick settings.
shell-tour-quick-words = Tap the top bar. Dark mode and the screen's settings are there.
# Tour slide title: the reading menu.
shell-tour-reading = The Reading Menu
# Tour slide words: the reading menu.
shell-tour-reading-words = Tap the middle of a page. Getting around is at the top. How the page looks is at the bottom.

# Settings row and page title: dictionaries for looking up words in books (docs/17).
shell-dict-title = Dictionaries
# Value of that row: how many are installed.
shell-dict-count = { $count ->
    [0] None
    [one] 1 dictionary
   *[other] { $count } dictionaries
}
# Dictionaries page heading over the installed ones.
shell-dict-on-device = On This Device
# Dictionaries page button: add one.
shell-dict-add = Add
# Dictionaries page when none is installed.
shell-dict-none = No dictionaries yet. Add one to look up words by holding them in a book.
# Under a dictionary's name: how many words it has.
shell-dict-words = { $count ->
    [one] 1 word
   *[other] { $count } words
}
# Button on a dictionary, for screen readers. { $name } is the dictionary's name.
shell-dict-move-up = Move { $name } Up
# Dictionaries page heading.
shell-dict-looking-up = Looking Up Words
# Row and page title: the first dictionary for books in a language. { $language } is that language's name.
shell-dict-first-for = First for Books in { $language }
# Language name for that row.
shell-dict-lang-en = English
# Language name for that row.
shell-dict-lang-he = Hebrew
# Value and choice when no dictionary comes first.
shell-dict-first-none = None
# Switch: show similar words when the word itself is not found.
shell-dict-similar = Similar Words Too
# Switch: keep a list of words looked up.
shell-dict-history = Keep a List of Words I Look Up
# Button: delete that list.
shell-dict-clear-history = Clear the List of Words
# After clearing it.
shell-dict-history-cleared = The list of words looked up is cleared.
# When the settings file could not be written.
shell-dict-not-saved = The dictionary settings could not be saved.
# Page title: adding a dictionary.
shell-dict-add-title = Add a Dictionary
# Row, and the folder picker's title: add a dictionary from files on this device.
shell-dict-from-file = Add from a File
# Value of that row: the file format.
shell-dict-stardict = StarDict
# Folder picker's button. { $name } is the dictionary in the folder shown.
shell-dict-add-this = Add { $name }
# Folder picker's button when the folder holds no dictionary.
shell-dict-add-none-here = No Dictionary in This Folder
# After adding one. { $name } is its name.
shell-dict-added = { $name } is added.
# When one with the same name is already installed.
shell-dict-already = That dictionary is already on this device.
# When the files could not be copied.
shell-dict-not-copied = The dictionary's files could not be copied.

# Quick settings action: opens the Screen panel.
shell-action-screen = Screen
# Quick settings action: sync reading places and notes now (Settings > Accounts).
shell-action-sync = Sync
# The Sync action while a sync runs.
shell-action-syncing = Syncing…
# Quick settings action: shows Restart and Turn Off to choose from, or hides them again.
shell-action-power = Power
# Quick settings, after Power: turns the device off and on again.
shell-power-restart = Restart
# Quick settings, after Power: turns the device off.
shell-power-off = Turn Off
# Screen panel title, and its window's name.
shell-screen-title = Screen
# Screen panel close button, for screen readers.
shell-screen-close = Close the Screen Panel
# Screen panel heading: the refresh mode.
shell-screen-refresh = Refresh
# Refresh modes: best quality, the usual one, faster with some ghosting, fastest for scrolling and drawing.
shell-screen-crisp = Crisp
# Refresh modes: best quality, the usual one, faster with some ghosting, fastest for scrolling and drawing.
shell-screen-balanced = Balanced
# Refresh modes: best quality, the usual one, faster with some ghosting, fastest for scrolling and drawing.
shell-screen-fast = Fast
# Refresh modes: best quality, the usual one, faster with some ghosting, fastest for scrolling and drawing.
shell-screen-fastest = Fastest
# What each refresh mode is for, beside the heading.
shell-screen-crisp-about = For pictures
# What each refresh mode is for, beside the heading.
shell-screen-balanced-about = For reading
# What each refresh mode is for, beside the heading.
shell-screen-fast-about = For scrolling
# What each refresh mode is for, beside the heading.
shell-screen-fastest-about = For drawing and video
# Screen panel heading: how color is shown, on color panels.
shell-screen-color = Color
# Color modes.
shell-screen-natural = Natural
# Color modes.
shell-screen-vivid = Vivid
# Color modes.
shell-screen-gray = Gray
# What each color mode does, beside the heading.
shell-screen-natural-about = Close to the original
# What each color mode does, beside the heading.
shell-screen-vivid-about = Stronger, less exact
# What each color mode does, beside the heading.
shell-screen-gray-about = No color
# Screen panel sliders.
shell-screen-contrast = Contrast
# Screen panel sliders.
shell-screen-strength = Color Strength
# Screen panel switch: the screen is ready for pen drawing as soon as the app is in front, instead of switching at each pen stroke.
shell-screen-pen = Pen Drawing
# Screen panel switch: Kore Ink runs faster while the pen is near, so ink follows the pen more closely, but the battery empties sooner.
shell-screen-pen-boost = Faster Pen, More Battery Use
# Screen panel row: how large the app in front is drawn, compared with everything else. Its value is a percentage.
shell-screen-app-size = App Size
# Screen panel switch: the app in front draws with the GPU, the graphics processor. It takes effect when the app is closed and opened again.
shell-screen-gpu = Use the GPU When Next Opened
# Screen panel row: a full clean of the screen every few page turns in readers.
shell-screen-clean-every = Full Clean Every
# Its value. { $count } is a number of page turns.
shell-screen-pages = { $count ->
    [one] 1 page
   *[other] { $count } pages
}
# Screen panel: changes apply to the app in front, or to all apps.
shell-screen-this-app = Only This App
# Screen panel: changes apply to the app in front, or to all apps.
shell-screen-all-apps = All Apps

# Dictionary download list: the one choice, a language; the list shows every dictionary with it on either side. { $language } is a language, or Any.
shell-dict-language = Language: { $language }
# Title of the page that chooses that language.
shell-dict-language-title = Dictionary Language
# Dictionary download list: any language.
shell-dict-any = Any
# A dictionary on the download list, such as "English to French".
shell-dict-pair = { $from } to { $to }
# Under a dictionary on the download list: its licence and size, such as "GNU GPL 2.0 or Later, 1 MB".
shell-dict-licence-size = { $licence }, { $size }
# Licence names. { $version } is a number such as 2.0.
shell-licence-gpl = GNU GPL { $version }
# Licence names. { $version } is a number such as 1.2.
shell-licence-fdl = GNU FDL { $version }
# Licence names. { $version } is a number such as 3.0.
shell-licence-by-sa = CC BY-SA { $version }
# A licence that also allows its later versions.
shell-licence-or-later = { $licence } or Later
# Two licences that both apply.
shell-licence-and = { $first } and { $second }
# Dictionary download list: a dictionary already on this device.
shell-dict-on-device-short = On Device
# Dictionary download list: a dictionary being downloaded.
shell-dict-downloading = Downloading…
# Dictionary download list: the button.
shell-dict-download = Download
# Name of a Download button, for screen readers. { $name } is a dictionary such as English to French.
shell-dict-download-this = Download { $name }
# Dictionary download list: no dictionary for the languages chosen.
shell-dict-none-to-download = No dictionary to download for these languages.
# A download failed for lack of a network.
shell-dict-offline = { $name } could not be downloaded. Check that Wi-Fi is on and try again.
# A download failed at the server.
shell-dict-server = { $name } could not be downloaded right now. Try again later.
# A download was not the file listed, so it was not added.
shell-dict-not-the-file = The download of { $name } was not the file expected, so it was not added.
# Language name, on the dictionary download list.
shell-lang-afr = Afrikaans
# Language name, on the dictionary download list.
shell-lang-ara = Arabic
# Language name, on the dictionary download list.
shell-lang-ast = Asturian
# Language name, on the dictionary download list.
shell-lang-bre = Breton
# Language name, on the dictionary download list.
shell-lang-bul = Bulgarian
# Language name, on the dictionary download list.
shell-lang-cat = Catalan
# Language name, on the dictionary download list.
shell-lang-ces = Czech
# Language name, on the dictionary download list.
shell-lang-ckb = Sorani Kurdish
# Language name, on the dictionary download list.
shell-lang-cym = Welsh
# Language name, on the dictionary download list.
shell-lang-dan = Danish
# Language name, on the dictionary download list.
shell-lang-deu = German
# Language name, on the dictionary download list.
shell-lang-ell = Greek
# Language name, on the dictionary download list.
shell-lang-eng = English
# Language name, on the dictionary download list.
shell-lang-fra = French
# Language name, on the dictionary download list.
shell-lang-gla = Scottish Gaelic
# Language name, on the dictionary download list.
shell-lang-gle = Irish
# Language name, on the dictionary download list.
shell-lang-hin = Hindi
# Language name, on the dictionary download list.
shell-lang-hrv = Croatian
# Language name, on the dictionary download list.
shell-lang-hun = Hungarian
# Language name, on the dictionary download list.
shell-lang-isl = Icelandic
# Language name, on the dictionary download list.
shell-lang-ita = Italian
# Language name, on the dictionary download list.
shell-lang-jpn = Japanese
# Language name, on the dictionary download list.
shell-lang-kha = Khasi
# Language name, on the dictionary download list.
shell-lang-kmr = Kurmanji Kurdish
# Language name, on the dictionary download list.
shell-lang-kur = Kurdish
# Language name, on the dictionary download list.
shell-lang-lat = Latin
# Language name, on the dictionary download list.
shell-lang-lit = Lithuanian
# Language name, on the dictionary download list.
shell-lang-mkd = Macedonian
# Language name, on the dictionary download list.
shell-lang-nld = Dutch
# Language name, on the dictionary download list.
shell-lang-nno = Norwegian Nynorsk
# Language name, on the dictionary download list.
shell-lang-nob = Norwegian Bokmål
# Language name, on the dictionary download list.
shell-lang-oci = Occitan
# Language name, on the dictionary download list.
shell-lang-pol = Polish
# Language name, on the dictionary download list.
shell-lang-por = Portuguese
# Language name, on the dictionary download list.
shell-lang-rom = Romanian
# Language name, on the dictionary download list.
shell-lang-rus = Russian
# Language name, on the dictionary download list.
shell-lang-san = Sanskrit
# Language name, on the dictionary download list.
shell-lang-slk = Slovak
# Language name, on the dictionary download list.
shell-lang-slv = Slovenian
# Language name, on the dictionary download list.
shell-lang-spa = Spanish
# Language name, on the dictionary download list.
shell-lang-srp = Serbian
# Language name, on the dictionary download list.
shell-lang-swe = Swedish
# Language name, on the dictionary download list.
shell-lang-swh = Swahili
# Language name, on the dictionary download list.
shell-lang-tur = Turkish
# Language name, on the dictionary download list.
shell-lang-wol = Wolof

# Settings row and page title.
shell-buttons-title = Page Turn Buttons
# Settings row value: the buttons are reversed.
shell-buttons-reversed = Reversed
# Settings row value: the buttons are as they come.
shell-buttons-standard = Standard
# Page Turn Buttons: the group for the device's own buttons.
shell-buttons-this-device = This Device
# Page Turn Buttons switch: next page becomes the upper or left button.
shell-buttons-reverse = Reverse the Buttons
# Page Turn Buttons switch: the buttons change roles when the screen turns.
shell-buttons-follow = Follow How I Hold It
# Page Turn Buttons row, and the title of its page.
shell-buttons-setup = Set Up by Pressing
# Page Turn Buttons page, about remotes.
shell-buttons-remote-about = For a page turner or another device with keys, use Set Up by Pressing. It is remembered when it connects again.
# Set Up by Pressing: the first step.
shell-buttons-press-next = Press the button for next page
# Set Up by Pressing: the second step.
shell-buttons-press-previous = Now press the button for previous page
# Set Up by Pressing: which device the first button was on. { $device } is its name.
shell-buttons-got-next = Next page is set, on { $device }.
# Set Up by Pressing: finished.
shell-buttons-done = The buttons are set up
# Set Up by Pressing: where they were saved. { $device } is the device's name.
shell-buttons-saved = They are saved for { $device }, and used from now on.
# Set Up by Pressing: the second button came from another device, or was the same one.
shell-buttons-same-device = Press a different button on the same device.
# Page turn button settings could not be saved.
shell-buttons-not-saved = The button settings could not be saved.
# Page Turn Buttons: the tab for page turners and other devices with keys.
shell-buttons-remote = Remote
# Page Turn Buttons picture key: the filled button.
shell-buttons-next-page = Next Page
# Page Turn Buttons picture key: the outlined button.
shell-buttons-previous-page = Previous Page
# Page Turn Buttons: turns the picture of the device a quarter turn.
shell-buttons-turn = Turn the Device
# Title of the page that sets up buttons by pressing them.
shell-buttons-setup-title = Set Up Buttons
# Set Up Buttons: which step. { $step } is 1 or 2.
shell-buttons-step = Step { $step } of 2
# Set Up Buttons: leave without saving.
shell-buttons-cancel = Cancel
# Set Up Buttons: leave once finished.
shell-buttons-finished = Done
# Settings row and page title (docs/06).
shell-pen-title = Pen
# Settings row value for Pen.
shell-pen-row-value = Test and Calibrate
# Pen page: heading over the area to draw in, and that area's name.
shell-pen-draw = Draw Here to Test
# Pen page: wipes the test area.
shell-pen-clear = Clear
# Pen page value name, and the Pressure row: how hard the pen presses.
shell-pen-pressure = Pressure
# Pen page value name: how far the pen leans.
shell-pen-tilt = Tilt
# Pen page value name: pen or eraser.
shell-pen-tool = Tool
# Pen page value name: the pen's side button.
shell-pen-button = Button
# Pen page value: tilt in degrees.
shell-pen-degrees = { $value }°
# Pen page value: the tool is the pen's tip.
shell-pen-tool-pen = Pen
# Pen page value: the tool is the eraser.
shell-pen-tool-eraser = Eraser
# Pen page value: no button held.
shell-pen-button-none = None
# Pen page value: a button is held.
shell-pen-button-pressed = Pressed
# Pen page row: opens calibration.
shell-pen-calibrate = Calibrate Position
# Calibrate Position value: never calibrated.
shell-pen-not-done = Not Done Yet
# Calibrate Position value: calibrated.
shell-pen-done = Done
# Pen page row: forget the calibration.
shell-pen-reset = Reset Position
# Pressure choice: a light touch counts for more.
shell-pen-soft = Soft
# Pressure choice: as the pen reports it.
shell-pen-normal = Normal
# Pressure choice: it takes a firmer press.
shell-pen-firm = Firm
# Pen page switch: touches are ignored while the pen is near the screen.
shell-pen-ignore-hand = Ignore Hand While Writing
# Pen page row and page title: what the pen's side button does.
shell-pen-side-button = Side Button
# Side Button choice: the pen erases while it is held.
shell-pen-side-erase = Erase
# Side Button choice.
shell-pen-side-right-click = Right Click
# Side Button choice: it does nothing.
shell-pen-side-nothing = Nothing
# Pen settings could not be saved.
shell-pen-not-saved = The pen settings could not be saved.
# Title of the calibration screen.
shell-pen-calibrate-title = Calibrate the Pen
# Calibration: what to do.
shell-pen-cross-title = Tap the center of the cross
# Calibration: which cross. { $n } is 1 to 5.
shell-pen-cross-text = Cross { $n } of 5. Hold the pen the way you write.
# Calibration: a tap was far from the others. { $n } is 1 to 5.
shell-pen-cross-again = That tap was more than 3 mm from the others. Tap cross { $n } again.
# Calibration: finished measuring.
shell-pen-measured = Pen measured
# Calibration result. { $before } and { $after } are millimeters, such as 1.8.
shell-pen-measured-text = It was off by { $before } mm on average, and is now off by { $after } mm. Tap Save with the pen within 15 seconds to keep it.
# Calibration: keep the new position.
shell-pen-save = Save
# Calibration: start again from the first cross.
shell-pen-try-again = Try Again
# Calibration: leave without changing anything.
shell-pen-cancel = Cancel
# Calibration: Save was tapped with a finger.
shell-pen-save-with-pen = Tap Save with the pen. That shows the new position works.
# Calibration: the new position was not kept.
shell-pen-not-kept-title = The old position is back
# Calibration: why.
shell-pen-not-kept = Save was not tapped with the pen within 15 seconds, so nothing changed.
# Calibration could not start or finish.
shell-pen-cannot-title = The pen cannot be calibrated now
# Calibration could not start or finish: what to do.
shell-pen-cannot = Try again later, or restart the device.

# Settings row and page title, shown while a mouse or touchpad is connected.
shell-mouse-title = Mouse and Touchpad
# Mouse and Touchpad: the heading over the speed choices.
shell-mouse-speed = Pointer Speed
# Mouse and Touchpad: a pointer speed.
shell-mouse-slow = Slow
# Mouse and Touchpad: a pointer speed.
shell-mouse-normal = Normal
# Mouse and Touchpad: a pointer speed.
shell-mouse-fast = Fast
# Mouse and Touchpad: the heading over which button is the main one.
shell-mouse-main-button = Main Button
# Mouse and Touchpad: the left button is the main one.
shell-mouse-left = Left
# Mouse and Touchpad: the right button is the main one.
shell-mouse-right = Right
# Mouse and Touchpad switch: content moves the way the fingers or the wheel move.
shell-mouse-natural = Natural Scrolling
# Mouse and Touchpad switch, shown with a touchpad: a tap is a click.
shell-mouse-tap = Tap to Click
# Mouse and Touchpad: how a mouse reaches what edge swipes do.
shell-mouse-edges = Push the pointer on past the top or bottom edge to do what a swipe from that edge does.
# Mouse and Touchpad: what the wheel does in Kore Ink's own pages.
shell-mouse-wheel = In Kore Ink's pages the wheel turns the page, and a right click does what press and hold does.
# Settings row and page title.
shell-keyboard-title = Keyboard
# Keyboard page heading.
shell-keyboard-on-screen = On-Screen Keyboard
# Keyboard row, and the title of the page that chooses it.
shell-keyboard-app = Keyboard App
# Keyboard app choice: no on-screen keyboard.
shell-keyboard-none = None
# Under the Squeekboard choice.
shell-keyboard-about-squeekboard = Standard. Many languages, and its size and languages are set here.
# Under the wvkbd choice.
shell-keyboard-about-wvkbd = Small and simple. Uses its own settings.
# Under the None choice.
shell-keyboard-about-none = For a real keyboard. Without one, Squeekboard opens.
# Keyboard App page, under the choices.
shell-keyboard-app-about = Size, languages and layouts are set on the Keyboard page.
# Keyboard switch: the keyboard opens by itself.
shell-keyboard-open-on-tap = Open When I Tap a Text Field
# Keyboard row: the keyboard's height.
shell-keyboard-size = Size
# Keyboard size choices.
shell-keyboard-small = Small
# Keyboard size choices.
shell-keyboard-normal = Normal
# Keyboard size choices.
shell-keyboard-large = Large
# Keyboard page, when the app has its own settings.
shell-keyboard-own-settings = This keyboard app has its own settings for size and languages.
# Keyboard page, after the chosen app failed three times.
shell-keyboard-fell-back = The chosen keyboard app stopped working three times, so Squeekboard is used instead.
# Keyboard page heading: the on-screen keyboard's languages.
shell-keyboard-languages = Languages
# Keyboard page: adds a language.
shell-keyboard-add = Add
# Keyboard page, with no languages chosen.
shell-keyboard-languages-none = The keyboard uses the system's language. Add one to choose.
# Keyboard language row value: the layout as it comes.
shell-keyboard-standard = Standard
# Keyboard language row value: a layout the person edited.
shell-keyboard-own = Edited
# Title of the page that adds a keyboard language.
shell-keyboard-add-title = Add a Language
# Keyboard language page: move it up the list.
shell-keyboard-move-up = Move Up
# Keyboard language page: remove it.
shell-keyboard-remove = Remove
# Keyboard page heading.
shell-keyboard-other = Other Keyboards
# Keyboard row, and the title of its page.
shell-keyboard-real = Bluetooth and USB Keyboards
# Real keyboard layout choice: the system's own.
shell-keyboard-system = System Standard
# Two keyboard languages together, such as "English and Hebrew".
shell-keyboard-and = { $first } and { $second }
# Under the choice with several languages.
shell-keyboard-switch = Switch with Alt and Shift
# Keyboard row, and the title of its page.
shell-keyboard-try = Try It
# Try It page: the field's label.
shell-keyboard-try-field = Type Here
# Try It page: the hint in the empty field.
shell-keyboard-try-hint = Anything you like
# Keyboard settings could not be saved.
shell-keyboard-not-saved = The keyboard settings could not be saved.
# Language name, on the dictionary download list and keyboard languages.
shell-lang-heb = Hebrew
# Language name, on the dictionary download list and keyboard languages.
shell-lang-ukr = Ukrainian
# Recents: its title.
shell-recents-title = Open Apps
# Recents: close the list, for screen readers.
shell-recents-close = Close the List of Open Apps
# Recents with no app open.
shell-recents-none = No apps are open.
# Recents: apps left off the list. { $count } is a number.
shell-recents-more = { $count ->
    [one] And 1 more
   *[other] And { $count } more
}
# Recents row, for screen readers. { $name } is the window's title.
shell-recents-open = Go to { $name }
# Recents close button, for screen readers. { $name } is the window's title.
shell-recents-close-app = Close { $name }

## Accounts and CrossPoint Sync (Settings > Accounts)

# Settings row and Accounts page title.
shell-accounts-title = Accounts
# Settings Accounts row value when no account is signed in.
shell-accounts-not-signed-in = Not Signed In
# Accounts page description when signed out.
shell-accounts-about = Sign in to your own sync server, one that speaks KOReader Sync or CrossPoint Sync, to sync your reading places, bookmarks, highlights, and reading stats using KOReader .sdr folders.
# Label for the server URL field. There is no built-in server.
shell-accounts-server-address = Server Address
# Label for the username field and row.
shell-accounts-user = User Name
# Label for the password field.
shell-accounts-password = Password
# Secondary button to register a new account.
shell-accounts-create = Create Account
# Primary button to sign in to an existing account.
shell-accounts-sign-in = Sign In
# Button and confirmation action to sign out.
shell-accounts-sign-out = Sign Out
# Confirmation title when signing out. { $user } is the username.
shell-accounts-sign-out-title = Sign out of { $user }?
# Confirmation text when signing out.
shell-accounts-sign-out-words = Your books, highlights, and notes stay on this device. Sync stops until you sign in again.
# Status shown after signing out.
shell-accounts-signed-out = Signed out.
# Status shown after signing in.
shell-accounts-signed-in = Signed in. Sync is now on.
# Status shown while verifying credentials.
shell-accounts-checking = Checking your account…
# Error shown when username or password is missing or invalid.
shell-accounts-fill-in = Enter a valid user name and password.
# Error shown when the custom server URL is invalid.
shell-accounts-bad-server = Enter a server address starting with https:// or http://.
# Heading above the signed-in account rows.
shell-accounts-group = Account
# Switch row turning sync on or off.
shell-accounts-sync = Sync
# Info row label for the server.
shell-accounts-server = Server
# Info row label for what the server supports.
shell-accounts-syncs = Syncs
# Value when connected to a CrossPoint Sync compatible server.
shell-accounts-kind-full = Place, highlights, and stats
# Value when connected to a plain KOReader Sync server.
shell-accounts-kind-place = Place only
# Info row label for the last sync time.
shell-accounts-last-sync = Last Synced
# Value when no sync has finished yet.
shell-accounts-never = Never
# Words above the choice of how often sync runs by itself.
shell-accounts-every = Sync by itself
# Choice: sync never runs by itself.
shell-accounts-every-never = Never
# Choice: sync runs every so many minutes. { $minutes } is 15 or 30.
shell-accounts-every-minutes = Every { $minutes } min
# Choice: sync runs every hour.
shell-accounts-every-hour = Every Hour
# Switch row: sync before the device sleeps.
shell-accounts-on-sleep = Sync Before Sleep
# Heading above the sync content options.
shell-accounts-what-heading = What to Sync
# Switch row for syncing bookmarks and highlights.
shell-accounts-highlights = Highlights and Bookmarks
# Switch row for uploading reading stats.
shell-accounts-stats = Reading Stats
# Switch row for writing .sdr folders beside books for KOReader.
shell-accounts-share-sdr = Share .sdr with KOReader
# Primary button to run a sync now.
shell-accounts-sync-now = Sync Now
# Status shown while a sync is running.
shell-accounts-syncing = Syncing your library…
# Explanation under the Accounts page controls when signed in.
shell-accounts-sdr-note = Notes stay in KOReader’s .sdr format, shared with the built-in reader and KOReader. Earlier files are kept as .old backups, and unknown fields are left untouched.
# Error when the server cannot be reached.
shell-accounts-offline = Could not reach the server. Check your connection and try again.
# Error when TLS certificate check fails.
shell-accounts-certificate = The server’s security certificate was not accepted.
# Error when username or password is rejected.
shell-accounts-wrong = The user name or password was not accepted.
# Error when creating an account with an existing username.
shell-accounts-taken = That user name is already taken.
# Error when registration is disabled or request was refused.
shell-accounts-forbidden = The server did not allow that request.
# Error for other HTTP error codes. { $code } is the status code.
shell-accounts-server-error = The server returned an error ({ $code }).
# Error when server response cannot be parsed.
shell-accounts-bad-response = The server sent an answer Kore Ink could not read.
# Summary when nothing needed syncing. { $books } is the number of books checked.
shell-accounts-up-to-date = { $books ->
    [one] Everything is up to date (1 book checked).
   *[other] Everything is up to date ({ $books } books checked).
}
# Summary after a sync made changes.
shell-accounts-synced = { $books ->
    [one] Synced 1 book: { $pulled } places received, { $pushed } sent, { $notes } notes and bookmarks synced, { $sessions } sessions uploaded.
   *[other] Synced { $books } books: { $pulled } places received, { $pushed } sent, { $notes } notes and bookmarks synced, { $sessions } sessions uploaded.
}

## Plugins (Settings > Plugins, D84)

# Settings row and page title.
shell-plugins-title = Plugins
# Settings row value: how many plugins are installed.
shell-plugins-count = { $count ->
    [0] None
    [one] 1 Installed
   *[other] { $count } Installed
}
# Shown when no plugin is installed.
shell-plugins-none = No plugins are installed.
# Where a plugin came from: installed by the person.
shell-plugins-yours = Installed by You
# Where a plugin came from: part of Kore Ink or the system.
shell-plugins-built-in = Built In
# Row label on a plugin's page: where it came from.
shell-plugins-installed = Installed
# Button: choose a plugin file to install.
shell-plugins-install = Install a Plugin
# Words under the list.
shell-plugins-about = A plugin adds to Kore Ink, such as a source of books. To install one, copy its file, ending in .tar, .tar.xz or .zip, to this device first, for example into your Books folder.
# Title of the file picker, and a button to choose another file.
shell-plugins-choose = Choose a Plugin File
# The picker found no plugin files in this folder.
shell-plugins-none-here = No plugin files here. Plugin files end in .tar, .tar.xz or .zip.
# The plugin's page when it was removed meanwhile.
shell-plugins-gone = This plugin is no longer installed.
# Button and confirmation: remove a plugin.
shell-plugins-remove = Remove
# Confirmation title. { $name } is the plugin's name.
shell-plugins-remove-title = Remove { $name }?
# Confirmation words.
shell-plugins-remove-words = Books it already added stay in your library. Its settings are kept in case you install it again.
# Note after removing. { $name } is the plugin's name.
shell-plugins-removed = { $name } was removed.
# On a built-in plugin's page.
shell-plugins-built-in-words = This plugin came with Kore Ink or the system, and is removed with them.
# While a file is checked.
shell-plugins-checking = Checking the file…
# A checked file. { $name } is the plugin's name.
shell-plugins-ready = This file holds { $name }.
# The plugin would replace one installed before.
shell-plugins-replaces = It replaces the copy you installed before.
# The plugin would be used in place of a built-in one with the same id.
shell-plugins-replaces-built-in = It will be used in place of the built-in plugin of the same kind.
# Warning before installing.
shell-plugins-warning = A plugin is a program. Install only plugins from people you trust.
# Button: install the checked plugin.
shell-plugins-install-button = Install
# After installing. { $name } is the plugin's name.
shell-plugins-installed-now = { $name } is installed.
# Heading of the list of what a plugin adds.
shell-plugins-adds = What It Adds
# Settings > Plugins: the row that opens the plugin sources (D86).
shell-plugins-sources = Plugin Sources
# Value on that row. { $count } is how many sources.
shell-plugins-sources-count = { $count ->
    [0] None
    [one] 1 source
   *[other] { $count } sources
}
# Plugin Sources page, when there are none.
shell-plugins-sources-none = No plugin sources yet.
# Plugin Sources page: under the list.
shell-plugins-sources-about = A plugin source is a web address of a list of plugins to download. Kore Ink has none built in: add the ones you trust.
# Button: add a plugin source; also the page's title.
shell-plugins-source-add = Add a Source
# Field: the address of a plugin source.
shell-plugins-source-address = Address of the Source
# Add a Source page: under the field.
shell-plugins-source-add-about = For example, plugins.example.org, or the address of a public GitHub repository of plugin folders. An address on your own network may start with http://.
# Button on the Add a Source page.
shell-plugins-source-add-button = Add
# While a source's list is read.
shell-plugins-source-reading = Reading the list…
# The address typed cannot be used.
shell-plugins-source-bad-address = Type an address such as plugins.example.org. Only addresses on your own network may start with http://.
# The source could not be reached.
shell-plugins-source-offline = Could not reach the source. Check Wi-Fi and the address.
# The source answered with something that is not a list of plugins.
shell-plugins-source-not-a-list = There is no list of plugins at that address.
# A download is not the file the list describes.
shell-plugins-source-not-the-file = The download is not the file the list describes, so it was not used.
# A source's list has no plugins.
shell-plugins-source-empty = This list has no plugins.
# Button: remove a plugin source.
shell-plugins-source-remove = Remove This Source
# A listed plugin: its name and version.
shell-plugins-name-version = { $name } { $version }
# Button: download a listed plugin and show it before installing.
shell-plugins-get-button = Get
# Button: download a listed plugin that is installed already, to install it again.
shell-plugins-again-button = Get Again
# On a listed plugin's button while it downloads.
shell-plugins-downloading = Downloading…
# What a plugin adds: a source of books.
shell-plugins-adds-books = A source of books
# What a plugin adds: searching its source.
shell-plugins-adds-search = Searching that source
# { $types } is a list of file types, such as application/x-example.
shell-plugins-adds-opens = Opening files of these types: { $types }
# What a plugin adds: a section or page on the Books tab.
shell-plugins-adds-home = A section or page on the Books tab
# What a plugin adds: commands in the built-in reader.
shell-plugins-adds-reader = Commands in the built-in reader
# What a plugin adds, when it adds nothing this version uses.
shell-plugins-adds-nothing = Nothing that this version of Kore Ink uses
# The network a plugin says it uses. Kore Ink does not check it.
shell-plugins-network-none = It says it uses no network. Kore Ink does not check this.
# The plugin says it may connect anywhere.
shell-plugins-network-any = It says it may connect anywhere on the network. Kore Ink does not check this.
# { $places } is a list of web addresses.
shell-plugins-network = It says it connects to { $places }. Kore Ink does not check this.
# Whether the plugin is kept apart from the person's files (bubblewrap).
shell-plugins-kept-apart = It runs apart from your files: it sees only its own folders and the download folder.
# Without bubblewrap, the plugin can read the person's files.
shell-plugins-not-kept-apart = It can read your files, because bubblewrap is not installed to keep plugins apart.
# Reasons a file cannot be installed.
shell-plugins-not-a-plugin = This file is not a plugin Kore Ink can install. It may be damaged, or hold links or other things a plugin may not.
# Install refused: no plugin.toml in the file.
shell-plugins-no-manifest = This file has no plugin.toml, so it is not a plugin.
# Install refused: plugin.toml cannot be read.
shell-plugins-bad-manifest = This plugin’s plugin.toml cannot be read.
# Install refused: the plugin needs a newer protocol.
shell-plugins-newer = This plugin needs a newer Kore Ink.
# Install refused: the program is missing from the file.
shell-plugins-no-program = The program this plugin needs is not in the file.
# Install refused: the file is too large.
shell-plugins-too-large = This file is too large for a plugin.
# Install refused: the disk is full.
shell-plugins-no-space = There is not enough room on this device.
# Install refused: the file or folder could not be read or written.
shell-plugins-unreadable = The file could not be read, or the plugins folder could not be written.

## Reading stats (docs/10, Stats.png).

# Title of the Reading stats page, the chart button on Books, and its row in Settings.
shell-stats-title = Reading Stats
# Reading stats: the three choices at the top.
shell-stats-week = Last 7 Days
# Reading stats: the three choices at the top.
shell-stats-month = 4 Weeks
# Reading stats: the three choices at the top.
shell-stats-year = This Year
# Reading stats: the names under the three numbers.
shell-stats-time-read = Time Read
# Reading stats: the names under the three numbers.
shell-stats-finished = Finished
# Reading stats: the names under the three numbers.
shell-stats-days-read = Days Read
# Reading stats: days with reading out of the days in the period, such as "6 of 7".
shell-stats-days-of = { $read } of { $days }
# Reading stats: the chart's heading for each period.
shell-stats-per-day = Minutes a Day
# Reading stats: the chart's heading for each period.
shell-stats-per-week = Minutes a Week
# Reading stats: the chart's heading for each period.
shell-stats-per-month = Hours a Month
# Reading stats: the chosen bar's value beside the chart's heading, such as "Today: 65 min" or "Mon: 40 min". $when is "Today" or the label under the bar.
shell-stats-bar-value = { $when }: { $time }
# Reading stats: the bar for today.
shell-stats-today = Today
# A time read, in whole minutes, such as "40 min".
shell-stats-minutes = { $minutes } min
# A time read in whole hours, such as "2 h".
shell-stats-hours = { $hours } h
# A time read, such as "5 h 40 min".
shell-stats-hours-minutes = { $hours } h { $minutes } min
# Reading stats: in place of the book list when nothing was read in the period.
shell-stats-nothing = Nothing read in this time yet.
# Settings: the Reading Stats row's value, the time read in the last 7 days, such as "5 h 40 min in 7 days".
shell-stats-row-value = { $time } in 7 days
# Book details: the row with the time read on every device.
shell-library-row-time-read = Time Read

## Themes (docs/11, D94)

# Settings row and page title: the theme, which changes how Kore Ink looks.
shell-theme-title = Theme
# Theme page: under a theme's name, a theme that comes with Kore Ink.
shell-theme-built-in = Built In
# Theme page: under a theme's name, a theme that comes with Kore Ink and colors the controls.
shell-theme-built-in-color = Built In, Color
# Theme page: under a theme's name, a theme the owner made on this device.
shell-theme-made = Made by You
# Theme page: under a theme's name, a theme the owner added from a file.
shell-theme-added = Added from a File
# Theme page: under the name of the theme in use.
shell-theme-in-use = In Use
# Theme page and editor: some text colors were replaced because they were too faint on this screen.
shell-theme-corrected = Some text in this theme would be too faint on this screen, so it shows in black or white.
# Theme page row: opens the theme editor on the theme in use. { $name } is the theme's name.
shell-theme-customize = Customize { $name }
# Theme page row and page title: for the owner's own theme in use, a new name or deleting it.
shell-theme-rename-delete = Rename or Delete
# Button on the Rename or Delete page: deletes the owner's own theme in use, after asking.
shell-theme-delete = Delete This Theme
# Button on the page that asks before deleting a theme.
shell-theme-delete-button = Delete
# Theme page: the card that adds a theme from a file, and the file chooser's purpose.
shell-theme-add = Add from a File
# Theme editor: the line above the controls.
shell-theme-tap-control = Tap a control, then choose its color.
# Theme editor: the row that chooses corners.
shell-theme-corners = Corners
# Theme editor: the row that chooses border width.
shell-theme-borders = Borders
# Theme editor: the row that chooses how much shading.
shell-theme-shading = Shading
# Theme editor: the row that chooses spacing.
shell-theme-spacing = Spacing
# Theme editor: square corners.
shell-theme-square = Square
# Theme editor: slightly rounded corners.
shell-theme-round = Round
# Theme editor: more rounded corners.
shell-theme-rounder = Rounder
# Theme editor: thin borders.
shell-theme-thin = Thin
# Theme editor: medium borders.
shell-theme-medium = Medium
# Theme editor: thick borders.
shell-theme-thick = Thick
# Theme editor: no shading.
shell-theme-none = None
# Theme editor: light shading.
shell-theme-light = Light
# Theme editor: medium shading.
shell-theme-medium-shade = Medium
# Theme editor: heavy shading.
shell-theme-heavy = Heavy
# Theme editor: less space.
shell-theme-compact = Compact
# Theme editor: normal space.
shell-theme-normal = Normal
# Theme editor: more space.
shell-theme-roomy = Roomy
# Theme editor: the theme passes the readability check here and in black and white.
shell-theme-readable = Easy to read on this screen, and in black and white.
# Theme editor button: writes the theme to one file that can be copied to another device.
shell-theme-share = Share as a File
# Theme editor button: saves the theme and uses it.
shell-theme-save = Save
# After Share as a File. { $file } is where the file was written, such as ~/evening-desk.koretheme.
shell-theme-shared = Saved as { $file }. Copy this file to share the theme.
# After saving a theme. { $name } is its name.
shell-theme-saved = { $name } is saved and in use.
# Page title: naming a theme made from an included one.
shell-theme-new-name = Name the New Theme
# Above the name field. { $name } is the included theme that was changed.
shell-theme-new-name-about = Included themes stay as they are, so your changes to { $name } are saved as a new theme.
# The name field's label.
shell-theme-name = Name
# A name that has characters a theme name cannot have, or none at all.
shell-theme-name-not-allowed = This name cannot be used. Use letters, numbers and spaces.
# Title of the page that asks before deleting a theme. { $name } is its name.
shell-theme-delete-title = Delete { $name }?
# Under that title.
shell-theme-delete-words = The theme is deleted from this device, and Plain is used again.
# After deleting a theme. { $name } is its name.
shell-theme-deleted = { $name } was deleted.
# Title of the file chooser when adding a theme.
shell-theme-choose = Choose a Theme File
# In the file chooser, when a folder holds no theme files.
shell-theme-none-here = No theme files here. Theme files end in .koretheme.
# After adding a theme from a file. { $name } is its name.
shell-theme-added-done = Added { $name }, and it is in use.
# After adding a theme from a file with settings that could not be read. { $name } is its name.
shell-theme-added-with-problems = Added { $name }, and it is in use. { $count ->
    [one] One setting could not be read, so it is as in Plain.
   *[other] { $count } settings could not be read, so they are as in Plain.
}
# The chosen file is over the 64 KB a theme may be.
shell-theme-too-large = This file is too large to be a theme. A theme is at most 64 KB.
# The chosen file could not be read as a theme.
shell-theme-not-theme = This file is not a theme.
# Theme editor: the name of a color offered for a control.
shell-theme-green = Green
# Theme editor: the name of a color offered for a control.
shell-theme-blue = Blue
# Theme editor: the name of a color offered for a control.
shell-theme-violet = Violet
# Theme editor: the name of a color offered for a control.
shell-theme-pink = Pink
# Theme editor: the name of a color offered for a control.
shell-theme-orange = Orange
# Theme editor: the name of a color offered for a control.
shell-theme-yellow = Yellow
# Theme editor: the name of a color offered for a control.
shell-theme-gray = Gray
# Theme editor: the name of a color offered for a control.
shell-theme-white = White

# In Reading mode, the tab in the gear's place: a lock and this word. Opens the PIN pad.
shell-tab-unlock = Unlock

# Under the person's name on the PIN pad. { $button } is the button's name, such as Open.
shell-pin-line = Press { $button } when done

# Under the person's name when typing the password instead of the PIN. { $button } is the button's name.
shell-pin-password-line = Type your password, then press { $button }

# The password field on the PIN pad, for screen readers.
shell-pin-password-field = Password

# For screen readers: how many digits of the PIN are typed. The digits are never read out.
shell-pin-typed =
    { $count ->
        [0] Nothing Typed
        [one] One Digit Typed
       *[other] { $count } Digits Typed
    }

# The key that removes the last digit typed.
shell-pin-erase = Erase

# A digit key on the PIN pad. { $digit } is 0 to 9.
shell-pin-digit = { $digit }

# Button under the password field: back to the PIN pad.
shell-pin-use-pin = Use PIN

# Button under the PIN pad: type the password instead.
shell-pin-use-password = Use Password

# The PIN pad's main key, which sends what was typed to leave Reading mode.
shell-pin-open = Open

# After five wrong PINs: only the password works, until it is used once.
shell-pin-password-only = Too many wrong tries. Use your password this time, and the PIN works again after.

# After a wrong PIN, while the next try must wait. { $seconds } is the wait, { $left } tries left.
shell-pin-wait =
    Wrong PIN. Try again in { $seconds } seconds. { $left ->
        [one] One try left before only the password works.
       *[other] { $left } tries left before only the password works.
    }

# After a wrong PIN. { $left } is how many tries are left.
shell-pin-wrong =
    Wrong PIN. { $left ->
        [one] One try left before only the password works.
       *[other] { $left } tries left before only the password works.
    }

# After a wrong password, or a wrong PIN for someone with no PIN status.
shell-pin-wrong-password = That is not right. Try again.

# When what was typed cannot be checked at all, such as when the checking program is missing.
shell-pin-cannot-check = It cannot be checked right now. Try again, or restart the device.

# Settings row and page title: the people on the device.
shell-users-title = Users

# Value of the Users row: how many people use the device.
shell-users-count =
    { $count ->
        [one] One Person
       *[other] { $count } People
    }

# Heading of the list of people on the Users page.
shell-users-people = People

# Button on the Users page, and the main button of its page: add a person.
shell-users-add = Add

# Under the person's own name on the Users page, when they are an administrator.
shell-users-you-admin = You. Can change the device

# Under the person's own name on the Users page.
shell-users-you = You. Own books and settings

# Under another administrator's name.
shell-users-admin = Can change the device

# Under a standard user's name.
shell-users-standard = Own books and settings

# When a person's page is opened but the user no longer exists.
shell-users-gone = This person is no longer on the device.

# Row on a person's page, and its page: the name shown.
shell-users-name = Name

# Row on a person's page: the Linux user name, which cannot change.
shell-users-user-name = User Name

# Switch on a person's page: an administrator, who may install, update and change users.
shell-users-can-change = Can Change the Device

# Under the switch when this person is the only administrator.
shell-users-last-admin = There must always be one person who can change the device, so this one stays.

# Group heading on a person's page.
shell-users-account = Account

# Row on a person's own page, and its page: the PIN.
shell-users-pin = PIN

# Row on a person's own page, and its page.
shell-users-change-password = Change Password

# Group heading on a person's own page.
shell-users-signing-in = Signing In

# Switch on a person's own page: Reading mode is offered.
shell-users-reading-open = Open Without a PIN, for Reading Only

# Heading on a person's own page: what opens when the device wakes, and when it starts by itself (D147).
shell-wake-heading = When the Device Wakes or Starts

# Choice under When the Device Wakes or Starts: only the PIN pad shows.
shell-wake-ask = Ask for the PIN

# Under When the Device Wakes or Starts, for As I Left It.
shell-wake-as-left-words = Nothing is asked. Installing, updating and changing users still need your password.

# Under When the Device Wakes or Starts, for Reading Mode.
shell-wake-reading-words = Your books open without the PIN. Everything else needs it.

# Under When the Device Wakes or Starts, for Ask for the PIN.
shell-wake-ask-words = Only the PIN pad shows, with nothing to read before it.

# Row on a person's own page: opens the Reading Mode page.
shell-users-what-stays-open = What Stays Open

# Page title, group heading and a choice for After sleep: Reading mode, the lock you can read on.
shell-reading-title = Reading Mode

# Row and button: lock the session to Reading mode at once.
shell-reading-lock-now = Lock to Reading Mode Now

# Button on another person's page, and in the question that follows.
shell-users-remove = Remove This User

# When a change to a user or the PIN was not allowed, or no password was given.
shell-users-not-allowed = Not changed: it was not allowed, or no password was given.

# When a change to a user or the PIN could not be made for another reason.
shell-users-failed = Not changed: the device's user service did not answer.

# Heading on the Reading Mode page.
shell-reading-open-heading = Open Without a PIN

# Under Open Without a PIN on the Reading Mode page.
shell-reading-open-words = Your books, notes, highlights and place. Dictionaries, page formatting, the light and dark mode.

# Group heading on the Reading Mode page: what the person may also leave open.
shell-reading-also-open = Also Open

# Row on the Reading Mode page: which books show.
shell-reading-books = Books

# Choice: every book shows in Reading mode.
shell-reading-books-all = All

# Choice: only the books in one folder show in Reading mode. Also the title of the folder chooser for it.
shell-reading-books-folder = One Folder

# Switch on the Reading Mode page.
shell-reading-catalog = Get Books from Catalog

# Switch on the Reading Mode page.
shell-reading-plugins = Use Plugins Inside a Book

# Switch on the Reading Mode page.
shell-reading-new-wifi = Join New Wi-Fi Networks

# Heading on the Reading Mode page.
shell-reading-always-locked = Always Locked

# Under Always Locked on the Reading Mode page.
shell-reading-locked-words = Apps, files, deleting books and all other settings need your PIN. Installing and changing users need your password.

# Said plainly on the Reading Mode page: what Reading mode cannot do (docs/18).
shell-reading-limits = Reading mode is a lock on your own session, like a phone's lock screen. Everything still runs as you, so a serious fault in Kore Ink or in a book file could reach your files, and the device is not encrypted. To lend it, choose One Folder, or add a user for that person.

# On the Reading Mode page when another reader is the default.
shell-reading-built-in-reader = Reading mode always opens books in Kore Ink's own reader, which can be locked. Other readers can open files and apps.

# Heading on the Reading Mode page: what opens when the device wakes.
shell-reading-after-sleep = After Sleep

# Choice for After Sleep: nothing is asked.
shell-reading-as-left = As I Left It

# Choice for After Sleep: the full lock screen.
shell-reading-ask = Ask

# At the top of the PIN page.
shell-pin-about = A PIN is 4 to 8 digits. It signs you in on this device and opens Reading mode. Installing, updating and changing users always need your password.

# Main button on the PIN page when a PIN is set.
shell-pin-change = Change PIN

# Main button on the PIN page when no PIN is set.
shell-pin-set = Set a PIN

# Button on the PIN page when a PIN is set.
shell-pin-remove = Remove PIN

# When the new PIN typed twice differs.
shell-pin-not-same = The two PINs were not the same. Type the new PIN again.

# Over the PIN pad when choosing a new PIN.
shell-pin-new = New PIN

# Over the PIN pad when typing the new PIN a second time.
shell-pin-again = Type It Again

# Under New PIN, and when a PIN is too short or long.
shell-pin-rules = 4 to 8 digits

# The PIN pad's main key when choosing a new PIN.
shell-pin-next = Next

# When a new PIN is too easy to guess.
shell-pin-too-simple = That PIN is too easy to guess, such as 1234 or 0000. Choose another.

# At the top of the Change Password page.
shell-password-about = Your password is asked for installing, updating and changing users, and works wherever your PIN does.

# Field on the Change Password page.
shell-password-new = New Password

# Field on the Change Password page.
shell-password-again = New Password Again

# Main button on the Change Password and Name pages.
shell-password-save = Save

# When the new password is empty or typed differently twice.
shell-password-not-same = The two passwords were not the same.

# Title of the page for adding a person.
shell-users-add-title = Add a User

# Under the title of setup's user step and of Add a User.
shell-setup-user-words = This makes a normal Linux user, the same as on any computer.

# Field name: the password.
shell-password-title = Password

# When adding a person without a name.
shell-users-need-name = Type a name.

# When the user name has other characters.
shell-users-bad-user-name = A user name uses lowercase letters a to z, digits, - and _, and starts with a letter.

# When the user name is already used.
shell-users-taken = That user name is already used on this device.

# When adding a person without a password.
shell-users-need-password = Type a password.

# Question before removing a person. { $name } is their name.
shell-users-remove-title = Remove { $name }?

# Under the question before removing a person.
shell-users-remove-words = They can no longer sign in. Their books and notes stay in their folder on the device.

# The permission dialog's window title, for screen readers and window lists.
shell-permission-title = Permission

# The list of people in the permission dialog, for screen readers: who gives the password.
shell-permission-who = Whose Password

# In the permission dialog, under the question polkit asks, such as Install Chess?
shell-permission-words = This changes the device. It needs the password of someone who can do that.

# The permission dialog's main button.
shell-permission-allow = Allow

# In the permission dialog when only the system's own administrator account may allow it.
shell-permission-root = Administrator

# In the permission dialog after a wrong password.
shell-permission-wrong = That password did not work. Try again.

# The tour's Settings slide, when Reading mode is on: the same words and one more sentence about the lock.
shell-tour-settings-words-locked = The gear at the end of the tabs opens Settings. In Reading mode it is a lock, opened with your PIN.

# Window title of the greeter, which asks who is using the device.
shell-greeter-window = Sign In

# Big title of the greeter, above the list of people.
shell-greeter-title = Who is reading?

# Under a person's name on the greeter: one tap opens Reading Mode, with no PIN.
shell-greeter-reading = Opens in Reading Mode

# Under a person's name on the greeter: they type a PIN or their password.
shell-greeter-pin = PIN or password

# Under a person's name on the greeter when PINs are not installed: they type their password.
shell-greeter-password = Password

# Button at the bottom of the greeter: the device sleeps now.
shell-greeter-sleep = Sleep

# On the greeter when the device has no people yet.
shell-greeter-nobody = No one can sign in on this device yet. Add a person from another computer, or set the device up again.

# On the greeter when signing in did not work for a reason other than a wrong PIN or password.
shell-greeter-failed = Could not sign in. Try again, or turn the device off and on.

# In the log when signing in failed. { $reason } is the login service's own words.
shell-greeter-failed-log = Signing in failed: { $reason }

# On the greeter's PIN pad when it was not started by the login service, as for pictures.
shell-greeter-no-service = Signing in only works when the device starts.

# Group heading on the Users page: settings for the whole device.
shell-users-this-device = This Device

# Row on the Users page and its page title: what opens when the device is turned on.
shell-start-title = When the Device Starts

# Option on When the Device Starts: the person's own books open, locked in Reading Mode.
shell-start-reading = Open My Books in Reading Mode

# Under Open My Books in Reading Mode.
shell-start-reading-note = Suggested. Your books open at once; everything else needs your PIN.

# Option on When the Device Starts, and its value on the Users page: the device asks who is reading.
shell-start-ask = Ask Who Is Reading

# Under Ask Who Is Reading.
shell-start-ask-note = Everyone taps their name first.

# Option on When the Device Starts: the person's session opens with everything, no PIN.
shell-start-everything = Open Everything

# Under Open Everything: a warning.
shell-start-everything-note = Anyone holding the device can use all of it, with no PIN or password.

# Value of When the Device Starts on the Users page. { $name } is a person's name.
shell-start-value-reading = { $name }, Reading Mode

# Value of When the Device Starts on the Users page. { $name } is a person's name.
shell-start-value-everything = { $name }, Everything

# Under the options when another person's books open at start. { $now } is that setting, such as Noa, Reading Mode.
shell-start-someone-else = Now: { $now }. Choosing here makes it yours.

# Row on the Users page and its page title: sign out, so someone else can sign in.
shell-switch-user = Switch User

# Title of the message before signing out.
shell-switch-user-title = Sign out?

# Words of the message before signing out.
shell-switch-user-words = Your apps close, and the device asks who is reading. Books keep their place.

# Button that signs out, in the message before signing out.
shell-switch-user-sign-out = Sign Out

# When signing out did not work.
shell-switch-user-failed = Could not sign out. Turn the device off and on instead.

# Title of a first start step for someone updating from the earlier version: choosing a PIN.
shell-setup-pin-title = New: a PIN

# Under New: a PIN. Their books, settings and catalogs are kept.
shell-setup-pin-words = Kore Ink was updated. Your books and settings are all here. Two new things, and you can skip both.

# On New: a PIN, once the person has one.
shell-setup-pin-done = Your PIN is set. You can change it in Settings, Users.

# Under the Reading Mode title in first start, for someone updating from the earlier version.
shell-setup-reading-words = Lend the device, or leave it out: only your books open without a PIN. You can change this in Settings, Users.

# Title of the first start step that makes the device's first person.
shell-setup-me-title = Who Is This Device For?

# Under Who Is This Device For?
shell-setup-me-words = Your name and a password keep your books and settings yours. You can add more people later.

# Small print on Who Is This Device For?: what Skip does.
shell-setup-me-skip = Skip makes a user called Reader with no password. Until someone chooses a password, anyone holding the device can choose one and take it over.

# Name of the user made when the first person is skipped at first start.
shell-setup-reader-name = Reader

# Field on Who Is This Device For?: the password typed again.
shell-setup-password-again = Password Again

# Under When the Device Starts, in first start.
shell-setup-start-words = And what opens after it sleeps. You can change both in Settings, Users.

# When the end of first start on a new device did not work.
shell-setup-finish-failed = Could not finish setting up. Turn the device off and on to try again.

# Title of the first start step that offers a PIN, on a new device.
shell-setup-pin-new-title = A PIN

# Under A PIN in first start.
shell-setup-pin-new-words = Type a few digits instead of your password, on this device only. You can skip this.

## Editing book details and changing several books (docs/19, D133)

# Library title row: button that starts choosing books to change at once.
shell-library-choose = Choose Books
# Book details: row that opens Edit details; also the title of that page.
shell-library-edit-details = Edit Details
# Edit details: name of the title field.
shell-edit-field-title = Title
# Edit details: name of the author field; also on Set Author.
shell-edit-field-author = Author
# Edit details: name of the field for how the author sorts, such as "Calloway, Ines".
shell-edit-field-sort = Sort Author As
# Edit details: name of the series field; also on Set Series and Rename Series.
shell-edit-field-series = Series
# Edit details: name of the field for the book's number in its series.
shell-edit-field-number = Book Number
# Edit details: name of the language field, and title of the list it opens.
shell-edit-field-language = Language
# Edit details: name of the year field.
shell-edit-field-year = Year
# Edit details: button under the cover, opens Choose a Picture.
shell-edit-cover = Cover
# Edit details: the note on every edit, shown bold, before the words below.
shell-edit-only-here = Only on this device.
# Edit details: the words after "Only on this device." in the note.
shell-edit-only-here-words = The book file, and the server or catalog it came from, may still show the old details.
# Edit details: button at the bottom that brings back all the book's own details.
shell-edit-use-own = Use the Book's Own
# Main button of Edit details, Set Series, Set Author and Rename Series.
shell-edit-save = Save
# Edit details: line under a changed field; tapping it brings back the book's own value.
shell-edit-own-value = Book's own: { $value }
# The same, when the book itself has nothing for this field.
shell-edit-own-none = Book's own: none
# Edit details: why Save kept nothing, when the title is empty.
shell-edit-no-title = A book needs a title.
# Edit details: why Save kept nothing, when the book number is not a number.
shell-edit-not-a-number = The book number is a number, such as 2 or 1.5.
# Edit details: why Save kept nothing, when the year is not a year.
shell-edit-not-a-year = The year is a number, such as 2019.
# Edit details: why Save kept nothing, when the language is not one from the list.
shell-edit-not-a-language = Choose the language from the list.
# Edit details: why a chosen cover picture was not kept.
shell-edit-not-a-picture = This picture cannot be used. Choose a PNG, JPEG, GIF or WebP picture of up to 8 MB.
# The Language field when the book has no language.
shell-edit-no-language = No language
# Title of the page for choosing a cover.
shell-edit-cover-title = Choose a Picture
# Choose a Picture, when there is nothing to choose.
shell-edit-cover-none = There are no pictures in the Pictures folder or the book folders.
# Choose a Picture: name under the book's own cover.
shell-edit-cover-own = The book's own cover
# Choose a Picture: name under the picture now chosen.
shell-edit-cover-chosen = { $name }, chosen
# Title of the page for choosing books.
shell-choose-title = Choose Books
# Title of the page for adding books to a series. { $series } is its name.
shell-choose-add-to-series = Add to { $series }
# How many books are chosen.
shell-choose-count = { $count ->
    [0] No books chosen
    [one] 1 book chosen
   *[other] { $count } books chosen
}
# Choose Books: main button, goes on to what to do with them.
shell-choose-next = Continue
# Add to a series: main button.
shell-choose-add = Add to Series
# Chosen books: row that gives them one series; also the title of its page.
shell-chosen-set-series = Set Series
# Chosen books: row that gives them one author; also the title of its page.
shell-chosen-set-author = Set Author
# Chosen books: row that puts them in a collection; also the title of its page.
shell-chosen-add-collection = Add to Collection
# Chosen books: row that opens the status panel for all of them.
shell-chosen-status = Change Status
# Set Series: the words at the top.
shell-name-series-words = { $count ->
    [one] The series for 1 book. Leave it empty for no series.
   *[other] The series for { $count } books. Leave it empty for no series.
} Choose a name below to keep one series from becoming two.
# Set Author: the words at the top.
shell-name-author-words = { $count ->
    [one] The author of 1 book.
   *[other] The author of { $count } books.
} Put a comma between two names.
# Rename Series: the words at the top. { $series } is the old name.
shell-name-rename-words = Every book in { $series } moves to the new name, only on this device.
# A series page: button at the bottom that chooses books to add to it.
shell-series-add-books = Add Books
# A series page: button at the bottom that gives the series a new name; also that page's title.
shell-series-rename = Rename Series
## Settings > Gestures (docs/04, D134)

# Settings row and title of the Gestures page.
shell-gestures-title = Gestures
# Value of the Gestures row: how many gestures do something.
shell-gestures-in-use = { $count ->
    [one] 1 in use
   *[other] { $count } in use
}
# Gestures page: a gesture's name, as a row and as the title of its page.
shell-gesture-edge-top = Swipe Down from the Top
# Gestures page: a gesture's name.
shell-gesture-edge-bottom = Swipe Up from the Bottom
# Gestures page: a gesture's name.
shell-gesture-edge-bottom-hold = Swipe Up and Hold
# Gestures page: a gesture's name.
shell-gesture-corner-right = Swipe Up, Bottom Right Corner
# Gestures page: a gesture's name.
shell-gesture-corner-left = Swipe Up, Bottom Left Corner
# Gestures page: a gesture's name.
shell-gesture-two-down = Two-Finger Swipe Down
# Gestures page: a gesture's name.
shell-gesture-two-up = Two-Finger Swipe Up
# Gestures page: a gesture's name.
shell-gesture-two-tap = Two-Finger Tap
# Gestures page: a gesture's name.
shell-gesture-slide-left = Slide Along the Left Edge
# What a gesture does: nothing; the app gets the touches.
shell-gesture-do-none = Nothing
# What a gesture does.
shell-gesture-do-home = Home
# What a gesture does: the Back key.
shell-gesture-do-back = Back
# What a gesture does.
shell-gesture-do-recents = Recent Apps
# What a gesture does.
shell-gesture-do-quick-settings = Quick Settings
# What a gesture does: opens the screen panel.
shell-gesture-do-screen-panel = Screen Modes
# What a gesture does: a full refresh.
shell-gesture-do-clean = Clean Screen
# What a gesture does.
shell-gesture-do-next-refresh = Next Refresh Mode
# What a gesture does: turns the front light on or off.
shell-gesture-do-light = Front Light
# What a gesture does: turns dark mode on or off.
shell-gesture-do-dark = Dark Mode
# What a gesture does: turns the picture a quarter turn.
shell-gesture-do-rotate = Rotate
# What a gesture does.
shell-gesture-do-sleep = Sleep
# What a slide does: sets the front light's level as the finger moves.
shell-gesture-do-light-level = Front Light Level
# What a slide does: sets the warmth as the finger moves.
shell-gesture-do-warmth-level = Warmth
# What a gesture does, when set by hand in the settings file.
shell-gesture-do-reading-mode = Reading Mode
# What a gesture does: opens an app; also the title of the list of apps.
shell-gesture-do-app = Open an App
# Note beside Front Light and Dark Mode.
shell-gesture-on-or-off = On or off
# Note beside the two slide actions.
shell-gesture-follows = Follows the finger
# Note beside Open an App, before an app is chosen.
shell-gesture-choose = Choose
# The list of apps, when there are none.
shell-gesture-no-apps = There are no apps to open yet.
# Gestures page: switch.
shell-gestures-in-apps = Use Gestures Inside Apps
# Gestures page: row, and the title of its page.
shell-gestures-edge = Edge Size
# Edge size choice.
shell-gestures-edge-small = Small
# Edge size choice.
shell-gestures-edge-normal = Normal
# Edge size choice.
shell-gestures-edge-large = Large
# Note under each edge size: how wide the edge is.
shell-gestures-edge-mm = { $mm } mm from the edge
# Edge size page: the note at the bottom.
shell-gestures-edge-note = A larger edge is easier to start from, and takes more of the screen from apps.
# Gestures page: row that puts back the standard gestures.
shell-gestures-standard = Put Back the Standard Gestures
# Gestures page: line shown after the standard gestures are back.
shell-gestures-standard-done = The standard gestures are back.
# Gestures pages: line shown when the change could not be saved.
shell-gestures-not-saved = The change could not be saved.

## Settings > Screen > Top Bar (docs/10, D134)

# Settings row under Screen, and the title of its page.
shell-topbar-title = Top Bar
# Top Bar page: heading over the small bar that shows the choices.
shell-topbar-preview = Preview
# Top Bar page: row for the clock.
shell-topbar-clock = Clock
# Top Bar page: row for Wi-Fi.
shell-topbar-wifi = Wi-Fi
# Top Bar page: row for the front light.
shell-topbar-light = Front Light
# Top Bar page: row for the battery.
shell-topbar-battery = Battery
# Top Bar page: choice, the icon always shows, crossed out or dimmed when off.
shell-topbar-always = Always
# Top Bar page: choice, the icon shows only while it is on.
shell-topbar-when-on = When On
# Top Bar page: choice, never shown.
shell-topbar-hidden = Hidden
# Top Bar page: battery choice, as a number.
shell-topbar-percent = Percent
# Top Bar page: battery choice, as an icon.
shell-topbar-icon = Icon
# Top Bar page: name of one choice for screen readers, such as "Clock: Hidden".
shell-topbar-choice = { $part }: { $choice }
# Top Bar page: the note at the bottom.
shell-topbar-note = The preview shows everything on. Tapping the top bar always opens quick settings, even with everything hidden.

## Editing a keyboard layout (Settings > Keyboard > a language > Edit Layout)

# Keyboard language page: opens the layout editor.
shell-layout-edit = Edit Layout
# Title of the layout editor, such as "Hebrew Layout".
shell-layout-title = { $language } Layout
# Layout editor, when the language's layout can't be found.
shell-layout-none = This layout can't be edited.
# Layout editor, when the saved layout can't be read.
shell-layout-broken = Your saved layout can't be read, so this is the standard one. Saving replaces it.
# Layout editor: the letters view.
shell-layout-letters = Letters
# Layout editor: the capitals view.
shell-layout-capitals = Capitals
# Layout editor: the symbols view.
shell-layout-symbols = Symbols
# Layout editor: name of a key for screen readers, such as "Key: q".
shell-layout-key = Key: { $key }
# Layout editor: moves the chosen key left.
shell-layout-move-left = Move Left
# Layout editor: moves the chosen key right.
shell-layout-move-right = Move Right
# Layout editor: adds a key after the chosen one.
shell-layout-add = Add a Key
# Layout editor: removes the chosen key.
shell-layout-remove = Remove
# Layout editor: what the chosen key types.
shell-layout-types = This Key Types
# Layout editor: the chosen key's width.
shell-layout-width = Width
# Layout editor: name of a width for screen readers, such as "Width: Wide".
shell-layout-width-choice = Width: { $choice }
# Layout editor: a narrow key.
shell-layout-narrow = Narrow
# Layout editor: a normal key.
shell-layout-normal = Normal
# Layout editor: a wide key.
shell-layout-wide = Wide
# Layout editor: removes your layout and uses the standard one.
shell-layout-standard = Put Back Standard
# Layout editor: brings back the layout that was put back.
shell-layout-undo = Undo
# Layout editor, after Put Back Standard.
shell-layout-standard-done = The standard layout is back. Undo brings yours back.
# Layout editor, after Undo.
shell-layout-undone = Your layout is back.
# Layout editor: saves the layout.
shell-layout-save = Save
# Layout editor, after saving.
shell-layout-saved = Saved. The keyboard uses it the next time it opens.
# Layout editor, when saving failed.
shell-layout-not-saved = The layout could not be saved: { $reason }
# Layout editor: why it wasn't saved.
shell-layout-empty-row = Not saved: a row has no keys.
# Layout editor: why it wasn't saved.
shell-layout-empty-key = Not saved: a key types nothing. Type something on it or remove it.
# Layout editor: why it wasn't saved, such as "Not saved: every view needs Enter."
shell-layout-missing = Not saved: every view needs { $key }.
# Layout editor: the note at the bottom.
shell-layout-note = Saved as a file you can copy to another device.
# Name of the Shift key in the layout editor.
shell-key-shift = Shift
# Name of the Delete key in the layout editor.
shell-key-delete = Delete
# Name of the Enter key in the layout editor.
shell-key-enter = Enter
# Name of the space bar in the layout editor.
shell-key-space = Space
# Name of the key that opens symbols, as shown on it.
shell-key-symbols = 123
# Name of the key that goes back to letters, as shown on it.
shell-key-letters = ABC
# Name of the key that changes language.
shell-key-language = Language

## Recovery (docs/23): safe start, going back, a forgotten password and reset.

# Settings > About row and page title.
shell-recovery-title = Recovery

# Recovery row and Safe Start page button: start the shell again with everything.
shell-recovery-start-normally = Start Normally

# Recovery row: start the shell again without the person's plugins and theme.
shell-recovery-start-safely = Start Safely

# Recovery row and button. { $version } is the last version that worked, such as 0.1.0-r15.
shell-recovery-go-back = Go Back to Version { $version }

# Recovery row, page title and button: erase the device and start setup again.
shell-recovery-reset = Reset This Device

# Under the Recovery list, in an ordinary start.
shell-recovery-about = Start Safely starts Kore Ink without your plugins and theme, to find out whether one of them is the trouble. Nothing is removed.

# Under the Recovery list, while in safe start.
shell-recovery-safe-now = Kore Ink is in safe start: your plugins and theme are off. Start Normally turns them on again.

# Safe Start page title, and the Recovery row's value while in safe start.
shell-safe-title = Safe Start

# Safe Start page, after two starts that did not finish.
shell-safe-starts = Kore Ink stopped while starting, so it started without your plugins and theme.

# Safe Start page, after the shell stopped three times soon after starting.
shell-safe-crashed = Kore Ink kept stopping, so it started again without your plugins and theme.

# Safe Start page, when the person chose Start Safely.
shell-safe-chosen = You started Kore Ink without your plugins and theme.

# Safe Start page, under why.
shell-safe-kept = Your books, notes, settings and apps are all kept. If a plugin you added lately is the trouble, remove it in Plugins.

# Safe Start page button: go to Books and stay in safe start until the next start.
shell-safe-keep = Keep Using Safe Start

# On the Plugins page in safe start.
shell-safe-plugins = Safe start: your own plugins are off until Kore Ink starts normally. You can still remove one here.

# On the Theme page in safe start.
shell-safe-theme = Safe start: the Plain theme is used until Kore Ink starts normally.

# Page title after the device went back to an earlier version by itself.
shell-went-back-title = Kore Ink Went Back

# After the device went back by itself. { $from } is the version that did not start, { $to } the one installed again.
shell-went-back = Version { $from } did not start, so Kore Ink went back to version { $to }. Your books and settings are kept.

# Button that closes a message.
shell-recovery-ok = OK

# Going back page title.
shell-recovery-go-back-title = Go Back

# Going back page. { $version } is the last version that worked.
shell-recovery-back-words = Kore Ink goes back to version { $version }, the last one that worked on this device. Your books and settings are kept. It needs the password of someone who can change the device.

# Going back page button.
shell-recovery-go-back-button = Go Back

# While going back.
shell-recovery-going-back = Going back. Keep the device on.

# After going back. { $version } is the version installed again.
shell-recovery-back-done = Version { $version } is installed. Start the device again to use it.

# When there is no earlier version to go back to.
shell-recovery-back-nothing = There is no earlier version on this device to go back to.

# When the kept version did not pass its checks.
shell-recovery-back-damaged = The earlier version kept on this device did not pass its checks, so it was not installed.

# When going back stopped.
shell-recovery-back-failed = Going back did not work. Try again, or install the update again.

# Hold button, before it is pressed.
shell-recovery-hold = Hold to Reset

# Hold button while held. { $seconds } counts down to 0.
shell-recovery-holding = Keep Holding: { $seconds }

# Reset page: what goes.
shell-reset-goes = Everyone on this device is removed, with their notes, reading places, settings, PINs and recovery codes. Saved Wi-Fi networks are forgotten. Then the device starts again with setup.

# Reset pages: what stays.
shell-reset-stays = Apps installed for everyone and the Kore Ink version stay.

# Reset page switch.
shell-reset-keep-books = Keep the Books

# Reset page button, to the step where Reset is held.
shell-reset-button = Reset

# Before holding, when books are kept.
shell-reset-hold-keeping = Hold the button for 5 seconds to reset. The books are kept and go to the first person set up afterwards.

# Before holding, when everything goes.
shell-reset-hold-all = Hold the button for 5 seconds to reset. Everything is erased, books too.

# While asking for the reset.
shell-reset-asking = Asking for the reset…

# After the reset was asked for.
shell-reset-restarting = The device starts again now and resets.

# When the reset could not be asked for.
shell-reset-failed = The reset could not be started. Nothing was erased.

# Settings > Users > own name row, and page title.
shell-code-title = Recovery Code

# Recovery code page.
shell-code-about = A recovery code sets a new password if you forget yours. It is 16 digits, to write down and keep away from the device. It works once.

# Recovery code page, when there is one.
shell-code-have = You have a recovery code.

# Recovery code page, when there is none.
shell-code-none = You have no recovery code.

# Recovery code page button.
shell-code-make = Make a Recovery Code

# Recovery code page button, when there is one already.
shell-code-make-new = Make a New Code

# Recovery code page button.
shell-code-remove = Remove the Code

# Above a new code.
shell-code-write-down = Write this code down now:

# The new code, for screen readers. { $digits } is the digits with spaces between them.
shell-code-digits = Recovery code: { $digits }

# Under a new code.
shell-code-once = It is shown only once. Any earlier code no longer works.

# Button under a new code.
shell-code-written = I Wrote It Down

# Users > another person, for an administrator: set a new password for them.
shell-users-set-password = Set a New Password

# Set a New Password page. { $name } is the person's name.
shell-password-for = A new password for { $name }. Tell it to them; they can change it afterwards.

# Button on the unlock page.
shell-forgot-button = Forgot Your Password?

# Forgot page title.
shell-forgot-title = Forgot Your Password?

# Forgot page heading.
shell-forgot-ask-heading = Ask Someone

# Forgot page. { $names } is the names of those who can change the device.
shell-forgot-ask = { $names } can set a new password for you in Settings > Users.

# Forgot page, when no one else can change the device.
shell-forgot-no-admin = No one else on this device can set a new password for you.

# Forgot page, when the person has a recovery code.
shell-forgot-code = If you wrote down your recovery code, you can set a new password with it.

# Forgot page button.
shell-forgot-use-code = Use the Recovery Code

# Forgot page, when the person has no recovery code.
shell-forgot-no-code = You have no recovery code.

# Forgot page, about resetting without a password.
shell-forgot-reset = If nothing else helps, the device can be reset. Everything is erased, books too.

# Reset without a password: what goes.
shell-reset-forgotten-goes = Everything on this device is erased: everyone on it, their books, notes, settings, PINs and recovery codes, and saved Wi-Fi networks. Then the device starts again with setup.

# Above the number pad for the recovery code.
shell-forgot-type-code = Type the 16 digits of your recovery code.

# Button that goes on from the recovery code.
shell-forgot-next = Next

# When fewer or more than 16 digits were typed.
shell-forgot-code-length = A recovery code has 16 digits.

# Page title for the new password.
shell-forgot-new-password = New Password

# After a wrong code. { $left } is the tries left.
shell-forgot-code-wrong =
    That code did not work. { $left ->
        [one] One more try, then it waits an hour.
       *[other] { $left } more tries, then it waits an hour.
    }

# Too soon after a wrong code.
shell-forgot-code-wait = Try again in { $seconds } seconds.

# After too many wrong codes. { $minutes } is how long.
shell-forgot-code-refused = Too many wrong codes. Try again in { $minutes } minutes.

# When the code was right but the password was not set.
shell-forgot-code-failed = The password could not be set. Try again.

# On the unlock page after a new password was set.
shell-forgot-password-set = Your password is changed. Type it to unlock.

# Settings row and page title: making a backup and bringing one back (docs/24).
shell-backup-title = Backup

# Value of the Backup row: the day the last backup was made, as 2026-12-31.
shell-backup-last = Last made { $date }

# Value of the Backup row when no backup was made yet.
shell-backup-never = Not made yet

# At the top of the Backup page.
shell-backup-words = Keep your books, notes, book details, collections, reading times, settings, catalogs and plugins in one file. Save it on a memory card, a USB drive or a computer, and bring it back here or on another device.

# While the Backup page looks at what a backup would hold.
shell-backup-looking = Looking at your books and settings…

# Heading over the list of what a backup would hold.
shell-backup-holds = A Backup Holds

# Row in A Backup Holds: book files.
shell-backup-part-books = Books

# Row in A Backup Holds: highlights, notes, bookmarks and places in books.
shell-backup-part-notes = Notes and Places

# Row in A Backup Holds: each book's details, collections, status and reading times.
shell-backup-part-library = Library

# Row in A Backup Holds: settings, themes and the sleep picture.
shell-backup-part-settings = Settings and Look

# Row in A Backup Holds: catalogs and plugins.
shell-backup-part-sources = Catalogs and Plugins

# Row in A Backup Holds: dictionaries.
shell-backup-part-dictionaries = Dictionaries

# Value of a row in A Backup Holds: how many files and how big, as "120 files, 2.5 GB". { $size } is already a size with its unit.
shell-backup-part-size = { $files ->
    [one] 1 file, { $size }
   *[other] { $files } files, { $size }
}

# Switch on the Backup page: put the book files in, or only their notes and details.
shell-backup-include-books = Include Book Files

# Row in A Backup Holds: the size of the whole backup. Its value is a size.
shell-backup-size = Size of the Backup

# Heading on the Backup page.
shell-backup-left-out-heading = Not in a Backup

# Under Not in a Backup.
shell-backup-left-out = Passwords and sign-ins, your PIN, Wi-Fi networks, other people's files, installed apps, and books on memory cards. The file is not locked with a password: anyone who has it can read your notes, so keep it somewhere safe.

# Under Not in a Backup, when book folders outside the home folder are left out. { $folders } is a list of folders.
shell-backup-folders-left-out = These book folders stay where they are: { $folders }

# Main button on the Backup page.
shell-backup-make = Make a Backup

# Button on the Backup page and its title in the picker.
shell-backup-bring-back = Bring Back a Backup

# Heading on the Backup page.
shell-backup-moving-heading = Moving to Another Device

# Under Moving to Another Device.
shell-backup-moving = Make a backup on a memory card or USB drive, or copy it to a computer. On the other device, bring it back in Settings, Backup, or when it starts for the first time. Then sign in again where Kore Ink asks.

# Title of the picker when choosing where a backup goes.
shell-backup-where = Where to Save the Backup

# Button in the picker: save the backup in the folder shown.
shell-backup-save-here = Save Here

# Title of the picker when choosing a backup to bring back.
shell-backup-choose = Choose a Backup

# In the picker, when the folder shown has no backup files.
shell-backup-none-here = No backups in this folder.

# While a backup is made. { $percent } is a number.
shell-backup-making = Making the backup… { $percent }%

# Button while a backup is made or checked.
shell-backup-stop = Stop

# When a backup was made. { $file } is its file name, { $folder } the folder it is in.
shell-backup-made = The backup is ready: { $file } in { $folder }.

# Heading over the sign-ins left out of a backup that was just made.
shell-backup-sign-in-later = After Bringing It Back, Sign In Again To

# After a backup was made.
shell-backup-keep-safe = Keep the file somewhere safe. It is not locked with a password.

# Button that goes back to the start of the Backup page.
shell-backup-done = Done

# When there is not enough room. { $needed } and { $free } are sizes with their unit.
shell-backup-no-room = Not enough room: { $needed } is needed and { $free } is free.

# When a backup could not be written where it was to be saved.
shell-backup-unwritable = The backup could not be saved there. Check that the memory card or drive is in and not full, or choose another folder.

# When a file could not be read while making a backup. { $file } is the file.
shell-backup-unreadable = This file could not be read, so no backup was made: { $file }

# When making or bringing back a backup was stopped.
shell-backup-stopped = Stopped. Nothing was saved.

# While a chosen backup is checked, file by file. { $percent } is a number.
shell-backup-checking = Checking every file in the backup… { $percent }%

# When a backup is ready to be brought back. { $person } is the name it was made by, { $date } the day, as 2026-12-31.
shell-backup-whose = { $person }'s backup, made { $date }.

# Row before bringing a backup back: how many of its books are already on this device. Its value is a number.
shell-backup-books-here = Books Already Here

# Row before bringing a backup back: the room it needs. Its value is a size.
shell-backup-needs = Room Needed

# Before bringing back a backup made without book files.
shell-backup-no-book-files = This backup has no book files. Notes and details come back, and find each book once it is here again.

# Before bringing a backup back.
shell-backup-what-happens = Your files that differ are kept aside, not deleted, and no book is removed. Kore Ink starts again afterwards.

# Main button before bringing a backup back.
shell-backup-bring-back-now = Bring Back

# Button to choose another backup file.
shell-backup-choose-other = Choose Another

# While a backup is brought back. { $percent } is a number.
shell-backup-restoring = Bringing the backup back… { $percent }%

# When a backup was brought back. { $person } is who made it, { $books } how many book files were put in place.
shell-backup-restored = { $person }'s backup is back. { $books ->
    [one] 1 book came back.
   *[other] { $books } books came back.
}

# After bringing a backup back, when some files that differed were moved aside.
shell-backup-kept-aside = Files that were here and differed are kept in Kore Ink's backup folder.

# Heading over the sign-ins to give again after bringing a backup back.
shell-backup-sign-in-now = Sign In Again To

# Value of a row under Sign In Again To: a catalog.
shell-backup-sign-in-catalog = Catalog

# Value of a row under Sign In Again To: the sync account.
shell-backup-sign-in-sync = Sync account

# Value of a row under Sign In Again To: a plugin to set up again.
shell-backup-sign-in-plugin = Plugin, set up again

# After bringing a backup back, over Start Again.
shell-backup-start-again-words = Start Kore Ink again so that every page reads what came back.

# When bringing back stopped after some files were put in place.
shell-backup-partly = Some files came back before it stopped. Files they replaced are kept in Kore Ink's backup folder. Bring the backup back again to finish.

# When a backup failed and nothing changed.
shell-backup-nothing-changed = Nothing on the device was changed.

# When a chosen backup cannot be read.
shell-backup-cannot-read = This file could not be read.

# When a chosen file is not a Kore Ink backup.
shell-backup-not-a-backup = This is not a Kore Ink backup.

# When a backup was made by a newer Kore Ink.
shell-backup-newer = This backup was made by a newer Kore Ink. Update Kore Ink first.

# When a backup is damaged or cut short.
shell-backup-damaged = This backup is damaged or incomplete. Copy it again and try once more.

# When files could not be written on the device while bringing a backup back.
shell-backup-cannot-write = Files could not be written on the device.

# Title of the first start step that brings over a backup from another device.
shell-setup-restore-title = Bring Back a Backup?

# Under Bring Back a Backup? in first start.
shell-setup-restore-words = If you used Kore Ink on another device, bring your books, notes and settings over from its backup. Otherwise, skip this step.

# In first start, when no backup is found.
shell-setup-restore-none = No backup was found on a memory card, a USB drive or in your home folder. Put one in and look again, or skip this step.

# Button in first start: look for backups again.
shell-setup-restore-look-again = Look Again
## Wi-Fi with a sign-in page (docs/18)

# Window title of the Wi-Fi sign-in card, for screen readers.
shell-portal-window = Wi-Fi Sign-in
# Wi-Fi sign-in card: its title, such as "Sign in to Harbor Cafe".
shell-portal-title = Sign in to { $network }
# Wi-Fi sign-in card: under the title.
shell-portal-text = This network has its own sign-in page. It opens in your browser. Come back here when it says you are online.
# Wi-Fi sign-in card: closes it without signing in.
shell-portal-not-now = Not Now
# Wi-Fi sign-in card: opens the network's page in the browser.
shell-portal-open = Open Browser
# Wi-Fi sign-in card after signing in, such as "Connected to Harbor Cafe".
shell-portal-online-title = Connected to { $network }
# Wi-Fi sign-in card after signing in: under the title.
shell-portal-online-text = You are online. You can close the sign-in page.
# Wi-Fi sign-in card after signing in: stays in the browser.
shell-portal-stay = Stay Here
# Wi-Fi sign-in card after signing in: brings Kore Ink back in front.
shell-portal-back = Back to Kore Ink
# Wi-Fi sign-in card, when no web browser is installed.
shell-portal-no-browser = This network has its own sign-in page, but no web browser is installed to open it. Install one from Apps, or choose another network.
# Wi-Fi sign-in card: closes the message about the missing browser.
shell-portal-ok = OK
# Settings > Wi-Fi, while the network in use waits for its sign-in page.
shell-portal-needed = { $network } needs you to sign in on its own page before it works.
# Settings > Wi-Fi: opens the sign-in card again.
shell-portal-sign-in = Sign In
# Settings > Wi-Fi: the network in use, waiting for its sign-in page.
shell-portal-row = Needs Sign-in

## Whole-system updates (D111, docs/04 "System updates")

# Update page: the heading of the part about Kore Ink's own updates, under System Updates.
shell-update-koreink-heading = Kore Ink
# Update page: the heading of the part that updates every program on the device.
shell-system-heading = System Updates
# Update page: what System Updates does, before looking.
shell-system-words = Updates every program on this device, Kore Ink included, from the system's own signed packages. Everything is downloaded and checked before anything is replaced.
# Update page: the button that looks for system updates.
shell-system-look = Look for System Updates
# Update page: shown while the package lists are read.
shell-system-looking = Looking for system updates…
# Update page: nothing newer.
shell-system-up-to-date = The system is up to date.
# Update page: the heading of the list of packages an update changes.
shell-system-count = { $count ->
    [one] { $count } update
   *[other] { $count } updates
}
# Update page: the last row of that list, when it is cut short.
shell-system-more = { $count ->
    [one] and { $count } more
   *[other] and { $count } more
}
# Update page: the value of a row for a package the update adds.
shell-system-new-package = New, { $version }
# Update page: what happens when installing, before the Install button.
shell-system-before = The updates are downloaded first. Then the screen says how far installing is, and the device stays awake. If the power goes while installing, the device finishes the update the next time it starts.
# Update page: the button that downloads and installs system updates.
shell-system-install = Download and Install
# Update page: while downloading.
shell-system-downloading = Downloading the updates: { $percent }%.
# The page shown while system files are replaced: its title.
shell-system-installing-title = Updating the System
# The same page: how far installing is.
shell-system-installing-percent = Installing: { $percent }%
# The same page, while an update that stopped is finished.
shell-system-finishing-percent = Finishing the update: { $percent }%
# The same page: what to do meanwhile.
shell-system-keep-plugged-in = Keep it plugged in, and do not turn it off. You can go on using the device: a notification says when the update is done.
# A notification's title, when a system update finished while the person was elsewhere.
shell-system-done-title = System Updated
# A notification's title, when a system update stopped while the person was elsewhere.
shell-system-stopped-title = The System Update Stopped
# Update page: the system update finished.
shell-system-done = { $count ->
    [one] { $count } program is updated. Start the device again to use the new versions.
   *[other] { $count } programs are updated. Start the device again to use the new versions.
}
# Update page: an update stopped before it finished, such as when the power went.
shell-system-stopped = An update stopped before it finished. The downloaded packages are still on the device, so it can be finished without the network.
# Update page: the button that finishes it.
shell-system-finish = Finish the Update
# Update page: the package lists or packages could not be downloaded.
shell-system-offline = The updates could not be downloaded. Check that Wi-Fi is on, then look again. What was downloaded is kept.
# Update page: the person left the page before installing started.
shell-system-cancelled = Installing did not start. What was downloaded is kept for next time.
# Update page: the battery went below what an update needs.
shell-system-low-battery = The battery is below { $needs }%, so the update did not start. Charge it, then try again.

# A gesture, at the start of a tour sentence.
shell-tour-g-edge-top = Swipe down from the top

# A gesture, at the start of a tour sentence.
shell-tour-g-edge-bottom = Swipe up from the bottom

# A gesture, at the start of a tour sentence.
shell-tour-g-edge-bottom-hold = Swipe up from the bottom and hold

# A gesture, at the start of a tour sentence.
shell-tour-g-corner-right = Swipe up from the bottom right corner

# A gesture, at the start of a tour sentence.
shell-tour-g-corner-left = Swipe up from the bottom left corner

# A gesture, at the start of a tour sentence.
shell-tour-g-two-down = Swipe down with two fingers

# A gesture, at the start of a tour sentence.
shell-tour-g-two-up = Swipe up with two fingers

# A gesture, at the start of a tour sentence.
shell-tour-g-two-tap = Tap with two fingers

# A gesture, at the start of a tour sentence.
shell-tour-g-slide-left = Slide along the left edge

# Tour slide 3. { $gesture } is a gesture, such as Swipe down from the top.
shell-tour-quick-gesture = { $gesture }, or tap the top bar. The light, Wi-Fi and dark mode are there.

# Title of tour slide 4: getting back to Home from anywhere.
shell-tour-back-home = Back to Home

# Tour slide 4. { $gesture } is a gesture, such as Swipe up from the bottom.
shell-tour-back-home-gesture = { $gesture } to come back to Home from any app.

# Tour slide 4 when no gesture is set for Home.
shell-tour-back-home-twice = Swipe up from the bottom twice to come back to Home from any app.

# Title of tour slide 5: the screen panel.
shell-tour-screen = Screen Modes

# Tour slide 5. { $gesture } is a gesture, such as Swipe up from the bottom right corner.
shell-tour-screen-gesture = { $gesture } to choose how the screen refreshes, or to clean it.

# Tour slide 5 when no gesture is set for the screen panel.
shell-tour-screen-words = Screen in quick settings chooses how the screen refreshes, or cleans it.

# Title of tour slide 7: holding a word in a book.
shell-tour-words = Words and Highlights

# Tour slide 7.
shell-tour-words-words = Hold a word to look it up or highlight it. Hold and drag to choose more.

# A few lines of a made-up book, shown in the tour's pictures.
shell-tour-sample-text = The clock over the harbor office had been wrong for eleven years, and nobody in the town would hear of mending it. Boats left by it. Children were called home by it.

# In the tour's picture of the reading menu: the book's contents.
shell-tour-contents = Contents

# In the tour's picture of the reading menu: searching the book.
shell-tour-search = Search

# In the tour's picture of the reading menu: the book's bookmarks.
shell-tour-bookmarks = Bookmarks

# In the tour's picture of the reading menu: where in the book.
shell-tour-place = Page 87 of 240

# In the tour's picture of the reading menu: the text's look.
shell-tour-text = Text

# In the tour's picture of the reading menu: the spacing.
shell-tour-spacing = Spacing

# In the tour's picture of the reading menu: the page's margins.
shell-tour-page = Page

# In the tour's picture of holding a word: highlight it.
shell-tour-highlight = Highlight

# In the tour's picture of holding a word: add a note.
shell-tour-note = Note

# In the tour's picture of holding a word: look it up.
shell-tour-dictionary = Dictionary
## Notifications (docs/25)

# Window title of a notification banner, for screen readers.
shell-notify-window = Notification
# Notification banner and list in Reading mode, in place of its text.
shell-notify-locked = Unlock to read
# Banner after reading, such as "3 notifications while you read".
shell-notify-held = { $count ->
    [one] 1 notification while you read
   *[other] { $count } notifications while you read
}
# Banner after reading: under the title.
shell-notify-held-open = Tap to see them.
# Name of a notification for screen readers, such as "Notification: New mail".
shell-notify-named = Notification: { $title }
# Quick settings: heading of the notification list, with how many.
shell-notify-heading = { $count ->
    [one] 1 Notification
   *[other] { $count } Notifications
}
# Quick settings: removes every notification.
shell-notify-clear = Clear All
# Quick settings, under the notification list, such as "and 4 more".
shell-notify-more = and { $count } more

## SD cards (docs/25)

# Notification when an SD card goes in.
shell-card-added = Card Added
# Under it, and on the Storage page: free space, such as "12 GB free".
shell-card-added-free = { $free } free
# Notification when a card was taken out without Eject.
shell-card-pulled = The card was taken out while in use
# Under it.
shell-card-pulled-text = Use Eject next time, so no book is damaged.
# Settings > Storage and Time: heading of the cards.
shell-card-heading = Cards
# A card without a name of its own.
shell-card-name = SD Card
# Settings > Storage and Time, under a card, such as "12 GB free of 32 GB".
shell-card-space = { $free } free of { $size }
# Settings > Storage and Time: makes a card safe to take out.
shell-card-eject = Eject
# Its name for screen readers, such as "Eject TRAVEL".
shell-card-eject-named = Eject { $card }
# After Eject worked.
shell-card-ejected = The card can be taken out now.
# When Eject could not, because a file on it is open.
shell-card-busy = A book from the card is still open. Close it, then tap Eject again.
# When Eject did not work for another reason.
shell-card-eject-failed = The card could not be ejected. Wait a moment and try again.
# Settings > Book Folders, under a card's folder.
shell-settings-folder-card = On a card, while it is in
# Settings > Book Folders: downloaded books go to the card.
shell-settings-downloads-card = Save Downloads to the Card

## Time zone (docs/25)

# Time Zone page: a city with its country, such as "Lisbon, Portugal".
shell-zone-city-country = { $city }, { $country }
# After the time zone changed, such as "The time zone is now Lisbon."
shell-zone-set = The time zone is now { $city }.
# When the time zone could not be changed.
shell-zone-not-set = The time zone could not be changed.
# Time Zone page: change the zone when traveling.
shell-zone-auto = Set Automatically
# Time Zone page, under Set Automatically.
shell-zone-auto-note = When Wi-Fi joins a new network, the names of nearby networks are sent to a location service, BeaconDB, to find the city. You are asked before the zone changes.
# Time Zone page: the search field.
shell-zone-search = Search Cities and Countries
# Time Zone page, when nothing matches the search.
shell-zone-none = No city or country has that name.
# Notification when the device seems to be in another zone, such as "You seem to be in Lisbon".
shell-zone-ask = You seem to be in { $city }
# Under it.
shell-zone-ask-text = Use { $city } time? The clock shows { $now } time now.
# Its button: changes the time zone.
shell-zone-change = Change
# Its button: leaves the time zone as it is.
shell-zone-not-now = Not Now

## Screenshots (docs/25, D112)

# Quick settings button that saves a picture of the screen.
shell-action-screenshot = Screenshot
# Gesture action: saves a picture of the screen.
shell-gesture-do-screenshot = Screenshot
# Settings > Screen: the row and page title for how screenshots are saved.
shell-shot-title = Screenshots
# Screenshots page: save the colors apps drew.
shell-shot-original = Original Colors
# Screenshots page, under Original Colors.
shell-shot-original-note = As the app drew it, for sharing
# Screenshots page: save what the e-ink panel shows.
shell-shot-eink = E-ink Look
# Screenshots page, under E-ink Look.
shell-shot-eink-note = As this screen shows it
# Screenshots page: where they are kept.
shell-shot-where = Screenshots are kept in Pictures, in the Screenshots folder.
# A screenshot's file name, without .png. Keep the date and time as they are.
shell-shot-file = Screenshot { $date } { $time }
# Notification after a screenshot is saved; the file name is under it.
shell-shot-saved = Screenshot Saved
# Button on that notification: opens the picture.
shell-shot-open = Open
# Notification when a screenshot was not taken because of what is on the screen.
shell-shot-off = No Screenshot
# Under it.
shell-shot-off-text = Screenshots are not taken in Reading mode or while a PIN is asked for.
# Notification when saving a screenshot did not work.
shell-shot-failed = The Screenshot Could Not Be Saved

## Settings > USB (docs/25, D113)

# Settings > This Device: the row, and the page's title. Also the name of the window that shows while a computer has the books.
shell-usb-title = USB
# Settings > USB, at the top.
shell-usb-intro = What this device does when a cable to a computer is in. A charger never changes anything.
# Settings > USB: a choice. MTP is the name computers show; keep it.
shell-usb-mtp = MTP
# Under MTP.
shell-usb-mtp-note = The computer sees your books and cards, and you can keep reading
# Settings > USB: a choice.
shell-usb-mass-storage = USB Mass Storage
# Under USB Mass Storage.
shell-usb-mass-storage-note = Faster and more reliable; your books are away while the cable is in
# Settings > USB: a choice.
shell-usb-network = USB Network
# Under USB Network.
shell-usb-network-note = A small network over the cable, and the computer's internet if it shares it
# Settings > USB: a choice, only on a device with a pen.
shell-usb-tablet = Drawing Tablet
# Under Drawing Tablet.
shell-usb-tablet-note = The pen draws in the computer's apps
# Under a choice an installed app or plugin added.
shell-usb-other-note = Added by an installed app
# Settings > USB: a choice.
shell-usb-charge = Charge Only
# Under Charge Only.
shell-usb-charge-note = The computer only charges this device
# Settings > USB, while USB Network is on. $address is like 10.55.0.1.
shell-usb-network-address = This device is { $address } on the cable's network.
# Settings > USB, while a computer is connected.
shell-usb-computer = A computer is connected.
# Settings > USB, while nothing is connected.
shell-usb-no-computer = No computer is connected.
# Settings > USB, at the bottom.
shell-usb-reading = In Reading mode the device only charges, until it is unlocked.
# Settings > USB, when this device cannot do the choice.
shell-usb-cannot-here = This device cannot do that.
# Settings > USB, under MTP greyed out: why it cannot be chosen.
shell-usb-needs-umtprd = Needs the umtprd package, which is not installed.
# Settings > USB, under USB Mass Storage greyed out: why it cannot be chosen.
shell-usb-needs-books = Needs a books partition, and this device names none.
# Settings > USB, when the choice was refused.
shell-usb-not-allowed = That needs an administrator.
# Settings > USB, when setting the port up did not work.
shell-usb-failed = That did not work. Try again, or choose another.
# The page while a computer has the books (USB Mass Storage).
shell-usb-books-title = Your Books Are on the Computer
# Under it.
shell-usb-books-text = When you are done, eject the device on the computer, or tap Done. Your books come back here.
# Button that ends USB Mass Storage or the drawing tablet.
shell-usb-done = Done
# Notification when the books could not be given to the computer.
shell-usb-books-busy = The Books Are in Use
# Under it.
shell-usb-books-busy-text = Close the book you are reading, then plug the cable in again.
# The drawing tablet's page, at the top.
shell-usb-tablet-drawing = The pen draws on the computer. The marked area is its screen.
# The drawing tablet's page: before the screen shapes.
shell-usb-tablet-shape = Screen
# A screen shape, such as 16:9.
shell-usb-tablet-ratio = { $width }:{ $height }
# Drawing Tablet page: a button that blanks the screen until the power button is pressed.
shell-usb-tablet-blank = Blank the Screen
# Drawing Tablet: the name of the blank page, for screen readers.
shell-usb-tablet-blank-name = The screen is blank while the pen draws on the computer. Press the power button to see it again.
# Drawing Tablet page: a button, and the title of its page, for what the device's buttons send the computer.
shell-usb-tablet-buttons = Buttons
# Drawing Tablet > Buttons: under the title.
shell-usb-tablet-buttons-words = What each button sends the computer while this device is a drawing tablet. The power button always brings this page back.
# Drawing Tablet > Buttons: a button of the device.
shell-usb-button-previous = Previous Page Button
# Drawing Tablet > Buttons: a button of the device.
shell-usb-button-next = Next Page Button
# Drawing Tablet > Buttons: a button of the device.
shell-usb-button-volume-up = Volume Up
# Drawing Tablet > Buttons: a button of the device.
shell-usb-button-volume-down = Volume Down
# Drawing Tablet > Buttons: what a button sends. Nothing: it does what it does on the device.
shell-usb-key-nothing = Nothing
# Drawing Tablet > Buttons: what a button sends (Control+Z).
shell-usb-key-undo = Undo
# Drawing Tablet > Buttons: what a button sends (Control+Shift+Z).
shell-usb-key-redo = Redo
# Drawing Tablet > Buttons: what a button sends.
shell-usb-key-zoom-in = Zoom In
# Drawing Tablet > Buttons: what a button sends.
shell-usb-key-zoom-out = Zoom Out
# Drawing Tablet > Buttons: what a button sends ([ in most drawing apps).
shell-usb-key-smaller = Smaller Brush
# Drawing Tablet > Buttons: what a button sends (] in most drawing apps).
shell-usb-key-bigger = Bigger Brush
# Drawing Tablet > Buttons: what a button sends (Space, held).
shell-usb-key-pan = Move the Canvas
# Drawing Tablet > Buttons: what a button sends (the Control key, held).
shell-usb-key-control = Control
# Drawing Tablet > Buttons: what a button sends (the Shift key, held).
shell-usb-key-shift = Shift

## Phones and Computers, over KDE Connect (docs/22, D115)

# Settings > Connections: the row, the page's title and its switch.
shell-connect-title = Phones and Computers
# The row's value while it is off.
shell-connect-off = Off
# The row's value while it is on and nothing is connected.
shell-connect-on = On
# A device's name as shown: always in quotes, as KDE Connect asks. Use your language's quotes.
shell-connect-quoted = “{ $name }”
# Phones and Computers: this device's name on the network.
shell-connect-this-device = This Device
# Under the switch.
shell-connect-about = Works with KDE Connect, GSConnect and Valent. Phones and computers can reach this device while it is awake.
# Heading over paired devices.
shell-connect-paired-heading = Paired
# Heading over devices in reach that are not paired.
shell-connect-available = Available
# When no device is paired or in reach.
shell-connect-none = No phone or computer is in reach. Open KDE Connect on it, on the same Wi-Fi, then tap Refresh.
# A paired device that is connected now.
shell-connect-connected = Connected
# A paired device that is not in reach now.
shell-connect-away = Not in Reach
# Beside a device while it is asked to pair. $code is 8 letters and digits.
shell-connect-waiting-code = Waiting, code { $code }
# Button beside an available device.
shell-connect-pair = Pair
# The same button, for screen readers.
shell-connect-pair-with = Pair with { $name }
# Button: add a device by its address.
shell-connect-add = Add by Address
# Button: look for devices again.
shell-connect-refresh = Refresh
# Add by Address, at the top.
shell-connect-add-about = For networks where devices cannot find each other. On the phone or computer, KDE Connect shows its address. This device remembers it.
# Add by Address: the field.
shell-connect-address = Address or name, such as 192.168.1.20
# Add by Address: the button.
shell-connect-add-button = Add
# Add by Address: what was typed is not an address.
shell-connect-address-bad = That is not an address. Type four numbers with dots between them, or the computer’s name.
# A paired device's page: whether it is connected.
shell-connect-state = Now
# A paired device's page: its battery.
shell-connect-battery = Battery
# Its charge. $percent is a number.
shell-connect-battery-left = { $percent }%
# Its charge while charging.
shell-connect-battery-charging = { $percent }%, charging
# A paired device's page: makes the other device show a notice.
shell-connect-ping-button = Ping
# After Ping.
shell-connect-ping-sent = Ping sent.
# A paired device's page: forget it.
shell-connect-unpair = Unpair
# When a paired device's page opens for a device no longer known.
shell-connect-gone = This device is no longer paired.
# The pairing dialog's title.
shell-connect-pair-title = Pair with { $name }?
# The pairing dialog.
shell-connect-pair-check = Check that the other device shows the same code.
# The pairing dialog.
shell-connect-pair-why = A paired device can send files, type and run commands. Accepting asks for your PIN.
# The pairing dialog, at the bottom.
shell-connect-pair-after = Declined by itself after 30 seconds
# Button: refuse pairing.
shell-connect-decline = Decline
# Button: accept pairing.
shell-connect-accept = Accept
# The code, for screen readers: its characters one by one.
shell-connect-code = Code { $code }
# The PIN pad after Accept.
shell-connect-pin-why = Type your PIN to pair with { $name }.
# Notification: paired.
shell-connect-paired = Paired with “{ $name }”
# Notification: our request was declined or not answered.
shell-connect-not-paired = “{ $name }” Did Not Pair
# Notification: a device asked to pair while Reading mode was locked.
shell-connect-unlock-first = “{ $name }” Asked to Pair
# Under it.
shell-connect-unlock-first-text = Unlock this device, then pair again from the other device.
# Notification: a ping.
shell-connect-ping = Ping from “{ $name }”
# Notification: a paired device's battery is low.
shell-connect-battery-low = “{ $name }” Is Low on Battery

# Settings > Plugins: a plugin's page, the row with its own version, such as 1.2.
shell-plugins-version = Version
# Settings > Plugins: a plugin's page, the button that installs a newer copy from a file or folder.
shell-plugins-update-from-file = Update from a File
# Install a Plugin: the file is a newer or other version of a plugin installed before. { $old } and { $new } are versions such as 1.0 and 1.1.
shell-plugins-updates = It updates version { $old } to { $new }.
# A plugin source's list: the version of that plugin installed on this device, such as 1.0.
shell-plugins-installed-version = Installed: { $version }
# A plugin source's list: the button that downloads a different version of an installed plugin.
shell-plugins-update-button = Update
# Choose a Plugin File: the button that installs the folder shown, when it is a plugin's folder.
shell-plugins-use-folder = Use This Plugin Folder

## Phones and Computers: files, links and text (docs/22, part 2)

# A paired device's page: while a file arrives. $file is its name.
shell-connect-receiving = Receiving { $file }
# While a file is sent.
shell-connect-sending = Sending { $file }
# A paired device's page: a switch.
shell-connect-open-books = Open Books When They Arrive
# A paired device's page, at the bottom.
shell-connect-send-how = To send a book, open its details in the Library.
# Notification: a file arrived. $file is its name.
shell-connect-received = Received { $file }
# Under it, for a book. $name is the device's name.
shell-connect-received-book = From “{ $name }”. It is in your book folder.
# Under it, for any other file.
shell-connect-received-other = From “{ $name }”. It is in Downloads.
# Button on that notification.
shell-connect-open = Open
# Notification: a file was sent.
shell-connect-sent = Sent { $file } to “{ $name }”
# Notification: a file did not arrive.
shell-connect-not-received = { $file } Did Not Arrive
# Notification: a file was not sent.
shell-connect-not-sent = { $file } Was Not Sent
# Why: no room.
shell-connect-why-space = There is not enough room on this device.
# Why: the folder could not be written.
shell-connect-why-folder = The folder could not be written.
# Why: the other device did not take it.
shell-connect-why-no-answer = “{ $name }” did not take it within a minute.
# Why: the connection broke.
shell-connect-why-network = The connection to “{ $name }” broke. Try again when both are on the same Wi-Fi.
# Notification: a link arrived and opened.
shell-connect-link = Link from “{ $name }”
# Notification: text arrived and was copied.
shell-connect-text = Text from “{ $name }”, Copied
# Notification: something was sent while Reading mode was locked.
shell-connect-share-locked = “{ $name }” Sent Something
# Under it.
shell-connect-share-locked-text = Files, links and text are not taken while Reading mode is on. Unlock, then send again.
# Book details: a row for each paired phone or computer in reach. $name is in quotes already.
shell-library-send-to = Send to { $name }
# Notification after that tap. $title is the book's title; $name is in quotes already.
shell-library-sending = Sending { $title } to { $name }

## Phones and Computers: notifications, calls and messages (docs/22, part 3)

# A paired device's page: a switch, on at first.
shell-connect-notes-here = Its Notifications Here
# A switch, off at first: this device's notifications go to the phone or computer.
shell-connect-notes-there = This Device’s Notifications There
# A switch, on at first: calls to the phone show here, even while reading.
shell-connect-calls = Its Calls Here
# A paired phone's page: the button, and the Messages page's title.
shell-connect-messages = Messages
# Messages: under the title. $name is in quotes already.
shell-connect-through = Through { $name }
# Messages: while none have come from the phone yet.
shell-connect-messages-none = Asking the phone for its messages. They show here in a moment.
# A message that is a picture or another file.
shell-connect-picture = Picture
# A conversation's row, for screen readers. $who is who it is with, $last its newest message.
shell-connect-conversation-with = { $who }: { $last }
# A conversation: the field.
shell-connect-message = Message
# A conversation: the button.
shell-connect-send = Send
# A conversation: after Send.
shell-connect-message-sent = Sent through the phone.
# The notification list: which device a notification came from. $name is its name.
shell-connect-note-app = “{ $name }”
# A phone's notification's title: the app, then the notification's own title.
shell-connect-note-title = { $app }: { $title }
# A phone's notification while Reading mode is locked: only that there is one.
shell-connect-note-locked = Notification on “{ $name }”
# A call. $caller is a name or a number.
shell-connect-call-ringing = Call from { $caller }
# A call while Reading mode is locked, or from a hidden number.
shell-connect-call-ringing-unknown = Call on “{ $name }”
# Under a call.
shell-connect-call-on = On “{ $name }”
# The button on a call: silences the phone.
shell-connect-mute = Mute Ringer
# A missed call.
shell-connect-call-missed = Missed Call from { $caller }
# A missed call while Reading mode is locked, or from a hidden number.
shell-connect-call-missed-unknown = Missed Call on “{ $name }”

# Phones and Computers: after a new name for this device is typed and Enter pressed.
shell-connect-name-saved = Name saved. Phones and computers see it now.
# When the name typed is empty or only punctuation.
shell-connect-name-empty = Type a name for this device.

## Phones and Computers: clipboard, commands, lock and finding (docs/22, part 4)

# Phones and Computers: the row that opens which actions phones may run.
shell-connect-commands = Commands for Phones
# Its value when none is on.
shell-connect-commands-none = None
# Its value otherwise. $count is a number.
shell-connect-commands-some = { $count ->
    [one] 1 On
   *[other] { $count } On
}
# Commands for Phones, at the top.
shell-connect-commands-about = A paired phone or computer can run the actions turned on here. In Reading mode only page turns work.
# The actions.
shell-connect-action-next = Next Page
# An action: turn to the previous page.
shell-connect-action-previous = Previous Page
# An action: clean the e-ink screen.
shell-connect-action-clean = Clean the Screen
# An action: lock to Reading mode.
shell-connect-action-lock = Lock to Reading Mode
# An action: sleep.
shell-connect-action-sleep = Sleep
# A paired phone's page: its mobile signal.
shell-connect-signal = Signal
# Its value. $kind is such as 4G, $bars 0 to 4.
shell-connect-signal-value = { $kind }, { $bars } of 4
# A switch, off at first: the device's clipboard is taken by itself.
shell-connect-clipboard-auto = Take Its Clipboard by Itself
# Buttons on a paired device's page.
shell-connect-ring = Find It
# Button: send this device's clipboard.
shell-connect-send-clipboard = Send Clipboard
# Button, for a computer: lock it.
shell-connect-lock-it = Lock It
# Button and page title, for a computer: the commands it offers.
shell-connect-their-commands = Its Commands
# After Find It.
shell-connect-ringing = Asked it to ring.
# After Send Clipboard.
shell-connect-clipboard-sent = Clipboard sent.
# Its Commands, while none have come.
shell-connect-their-commands-none = Asking for its commands. Add commands in KDE Connect on the computer.
# After a tap on one of its commands.
shell-connect-command-sent = Sent. It runs on the computer.
# Notification: a paired device locked this one.
shell-connect-locked-by = “{ $name }” Locked This Device
# Here I am: the window's name.
shell-connect-here-title = Here I Am
# Here I am: the big words.
shell-connect-here-big = Here I Am
# Under them.
shell-connect-here-who = “{ $name }” is looking for this device.
# At the bottom.
shell-connect-here-stop = Touch anywhere to stop
# The clock with 12 hours. $hours is 1 to 12, $minutes two digits, $ampm the next message.
shell-clock-12 = { $hours }:{ $minutes } { $ampm }
# Before noon, with 12 hours.
shell-clock-am = AM
# From noon, with 12 hours.
shell-clock-pm = PM
# Settings > Screen > Top Bar: the row that chooses 24 or 12 hours.
shell-topbar-hours = Hours
# Its choices.
shell-topbar-24 = 24-Hour
# With AM and PM.
shell-topbar-12 = 12-Hour
# Top Bar: the battery drawn with the number inside it, beside Percent and Icon, so both in one.
shell-topbar-icon-percent = Both

## Phones and Computers: touchpad, keyboard and presenter (docs/22, part 5)

# A paired device's page: a switch, on at first, letting the device move the pointer and type here.
shell-connect-input-here = Let It Use the Pointer and Keys Here
# Buttons on a computer's page: use this device as its touchpad, or as its presenter remote.
shell-connect-touchpad = Touchpad
# The presenter remote's button and page title.
shell-connect-presenter = Presenter
# Touchpad page, at the top.
shell-connect-touchpad-about = Move a finger to move the pointer. Tap to click. Two fingers scroll.
# Touchpad page: the box's name for screen readers.
shell-connect-touchpad-area = Touchpad Area
# Touchpad page: buttons under the box.
shell-connect-left-click = Left Click
# Touchpad page: a button under the box.
shell-connect-right-click = Right Click
# Touchpad page: the field to type into; the text goes to the computer.
shell-connect-type-there = Type for the Computer
# Touchpad page: sends what was typed.
shell-connect-type-send = Send
# Touchpad page: key buttons.
shell-connect-key-backspace = Backspace
# Touchpad page: a key button.
shell-connect-key-enter = Enter
# Touchpad page: a key button.
shell-connect-key-escape = Escape
# Presenter page: the large buttons, previous and next slide.
shell-connect-present-back = Back
# Presenter page: the next slide.
shell-connect-present-next = Next
# Presenter page, above the pointer box.
shell-connect-present-about = The page turn buttons work too. Hold the pen just above the screen to move the pointer.
# Touchpad page title. $name is the computer's name, quoted.
shell-connect-touchpad-for = Touchpad for “{ $name }”
# Presenter page title.
shell-connect-presenter-for = Presenter for “{ $name }”
# Touchpad page: shows or hides the field for typing on the computer.
shell-connect-keyboard = Keyboard
# Presenter page: the button that goes back.
shell-connect-present-done = Done
