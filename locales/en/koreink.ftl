# SPDX-License-Identifier: MIT OR Apache-2.0
#
# Kore Ink's English messages. Every other language falls back to these.
# Each message has a comment saying where it appears (docs/15).

## koreinkctl, the command-line control program

# Shown by "koreinkctl --help".
ctl-help =
    koreinkctl controls the running Kore Ink compositor.

    Usage: koreinkctl <command>

    Commands for the compositor arrive with it, in a later version.
    Options:
      --help     Show this text
      --version  Show the version

# Shown by "koreinkctl --version". { $version } is a number such as 0.1.0.
ctl-version = koreinkctl { $version }

# Shown when koreinkctl is started without a command.
ctl-no-command = No command given. Run “koreinkctl --help” to see what it can do.

# Shown when koreinkctl gets a command it does not know. { $command } is what was typed.
ctl-unknown-command = Unknown command: { $command }. Run “koreinkctl --help” to see what it can do.

## koreink, the compositor

# Shown by "koreink --version". { $version } is a number such as 0.1.0.
compositor-version = Kore Ink { $version }

# Shown when the compositor is started before it has been built (development only).
compositor-not-built = The Kore Ink compositor is not built yet.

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
cli-no-panel = No panel profile called “{ $name }” was found.

# Shown when a file cannot be read. { $path } is the file.
cli-cannot-read = Cannot read { $path }.

# Shown when the output picture cannot be written. { $path } is the file.
cli-cannot-write = Cannot write { $path }.

# Shown when the input is not a PNG that can be read. { $path } is the file.
cli-bad-png = { $path } is not a PNG picture that can be read.

# Shown when a panel profile has a problem not tied to one line. { $problem } is one of the profile- messages.
cli-profile-problem = The panel profile { $path } has a problem: { $problem }

# Shown when a panel profile has a problem on one line. { $line } is the line number.
cli-profile-problem-line = The panel profile { $path } has a problem on line { $line }: { $problem }

## Problems in a panel profile, used inside cli-profile-problem and cli-profile-problem-line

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
