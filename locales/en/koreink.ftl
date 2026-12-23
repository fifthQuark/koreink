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
