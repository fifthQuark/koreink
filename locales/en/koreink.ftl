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
      focus [ID]                        Bring an app to the front
      close [ID]                        Ask an app to close
      home                              Show Home
      rotate [0|90|180|270]             Turn the picture clockwise, or a further quarter turn
      shot FILE [--source|--simulated]  Save the screen as a PNG picture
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
    Usage: koreink-adapter-epdd [--fifo PATH] [--socket PATH] [--clean]

    Tells the epdd panel daemon which mode the app in front uses, through its
    FIFO (/run/epd/app unless --fifo is given). With --clean, page turns, app
    changes and waking also ask epdd to clean the screen.

# Shown for an option koreink-adapter-epdd does not know. { $option } is what was typed.
adapter-epdd-unknown-option = Unknown option: { $option }. Run “koreink-adapter-epdd --help” to see the options.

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
      --help           Show this text
      --version        Show the version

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

# Shown when the shell is started before its pages have been built (development only).
shell-not-built = The Kore Ink shell is not built yet.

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
