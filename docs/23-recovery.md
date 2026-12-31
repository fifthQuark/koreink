# 23 Recovery: safe start, going back, a forgotten password, and reset

**Version 2, step 1** (`docs/20`, `docs/05` "Later steps", D101). Version 2's finish line asks that a person who has
never used Linux "gets it working again after a failed update, all by touch". This is the design document `docs/05`
asks for before a later step starts, with the choices made so far. The owner can change any of them.

## What can go wrong, and what answers it

| What went wrong | What the person sees | What answers it |
|---|---|---|
| A plugin or a theme stops the shell from starting | Kore Ink keeps starting again, or never reaches Home | **Safe start**, by itself after two starts that did not finish |
| An update broke something | Kore Ink does not start, or something no longer works | **Going back** to the last version that worked: by itself after three starts that did not finish, or from Settings |
| A PIN is forgotten | The PIN is refused | The password, as before (`docs/18`) |
| A password is forgotten | Cannot leave Reading mode, sign in or change settings | **Another administrator** sets a new one; or the person's own **recovery code**; or, for an only administrator with no code, **reset** |
| The device should start over, or be given away | | **Reset this device**, with the administrator's password |

All of it works by touch. Nothing needs a keyboard, a computer or a cable. Typing a new password uses the on-screen
keyboard, as everywhere else.

## Safe start

**A start of the shell with only what came with Kore Ink:** no plugins from the person's folder (those installed
with Kore Ink, such as OPDS, stay), the Plain theme in place of the chosen one, light or dark as chosen. Books,
notes, settings and apps are untouched. Nothing is removed, so the next ordinary start is exactly as before.

**When.**

- **By itself, after two starts that did not finish.** A start finishes when the shell has shown Home for a minute.
  `koreink-session` counts starts in `~/.local/state/koreink/starting`, and the shell clears the count. The third
  start is safe.
- **By itself, when the shell stops three times in a row,** each time less than a minute after starting. The
  compositor starts it again safe.
- **By choice:** Settings > About > Recovery > Start Safely. The shell starts again at once.

**The Safe Start page** opens first, over Home, and says why in plain words: "Kore Ink stopped while starting, so it
started without your plugins and themes." Its buttons:

- **Start Normally**: the shell starts again with everything.
- **Go Back to Version X**, only when an update was installed since the last version that worked.
- **Plugins**: Settings > Plugins, to remove one.
- **Keep Using Safe Start**: to Home. Settings > About > Recovery says "Safe Start" until the next start, and
  Plugins and Theme in Settings say why they are off.

## Going back to the last working version

**The last working version** is the last version of Kore Ink whose shell reached Home and ran for two minutes, not in
safe start.

- **The update helper keeps what it installed.** After a successful update, `koreink-update` moves the checked update
  (its signed list and packages) to `/var/lib/koreink/versions/VERSION/`, owned by root. It keeps two: the new one
  and the last working one. Older ones are removed. An update of Kore Ink Reader alone is not kept: the reader can
  be installed again on its own.
- **Marking a version working.** After two minutes on Home, the shell runs `pkexec koreink-recovery working`. polkit
  allows this to the person at the device without a password (`org.koreink.recovery.working`), because the helper
  only notes which version is installed now. Nothing else can be changed through it.
- **Going back by itself.** A small program runs once at each start of the device, before the login service:
  `koreink-recovery boot`. It first finishes an update that the power stopped halfway, through
  `koreink-update system resume` when the update's journal is there (System updates, docs/20 step 2). When the version installed by the last update has started three times without being marked
  working, it installs the last working version again from its folder, and notes it. The next time Home opens, a
  message says: "Version Y did not start, so Kore Ink went back to version X. Your books and settings are kept."
- **Going back by choice:** Settings > About > Recovery > Go Back to Version X, and on the Safe Start page. It needs
  an administrator's password (`org.koreink.recovery.go-back`), like an update. The same battery rule as updates
  applies (`docs/04`).
- **What is checked.** The kept list is checked against the update keys again, and each package against the list,
  exactly as an update is (`koreink_update::check`). Going back may install an older version, which an update never
  may, but only one that this device itself installed and kept, so an old update file from elsewhere cannot undo a
  fix.
- **The version that came with the device** was not installed by an update, so it has no folder. Until the first
  update, there is nothing to go back to and the row is not shown. Ready-made images (step 4) will put the first
  version's folder in place.
- **Not covered:** a version that breaks the device before Linux itself starts, such as a broken kernel. Kore Ink's
  updates do not replace the kernel. The distribution's own tools are the way back there.

## A forgotten password

**PIN forgotten:** the password works, as before.

**Password forgotten, three ways, offered in this order** on the page "Forgot your password?", reached from the
PIN pad and password field of the unlock page and of the greeter ("Who is reading?"):

1. **Another administrator** sets a new one: Settings > Users > the person > Set a New Password. The page lists the
   administrators by name, so the person knows whom to ask.
2. **The person's own recovery code.** Made in Settings > Users > their name > Recovery Code: 16 digits in four
   groups, shown once, to write down and keep away from the device. Typed on the number pad, then a new password
   twice. The code is used up, and a new one can be made. Making one needs the person's own password
   (`org.koreink.recovery.code`). It is kept as an Argon2id hash in `/var/lib/koreink/recovery`, readable only by
   root, with the same wrong-try rules as the PIN: waits after each wrong try, and after 5 wrong tries the code
   is refused until an hour has passed. Setup step 3 will offer to make one for the first administrator.
3. **Reset this device**, below, when no one else can help. It erases everything, books included, because the person
   cannot prove the books are theirs.

**Why not a question, an email or an account:** Kore Ink has no account and no server (`docs/20` "Not planned"), and
security questions are easy to guess.

## Reset this device

**Back to the first start,** as if new: every user and their files, PINs, recovery codes, saved Wi-Fi networks,
Kore Ink's settings and kept versions are removed. Installed system packages and apps installed for everyone stay;
the page says so.

- **With the administrator's password:** Settings > About > Recovery > Reset This Device
  (`org.koreink.recovery.reset`). A choice, on by default: **Keep my books**. Book files from every user's book
  folders are kept, and given to the first user made afterwards. Notes and reading places are removed with the
  users.
- **Without a password,** from "Forgot your password?": everything is erased, books included
  (`org.koreink.recovery.reset-forgotten`, allowed only to the person at the device). Anyone holding the device can
  do this, as on a phone; it gives them nothing of the owner's.
- **Confirming.** A page saying what goes and what stays, then Reset, then a second page where Reset must be held
  for 5 seconds. The hold shows its time as a number, with no animation.
- **When it happens.** The helper writes what to do in `/var/lib/koreink/reset`, and the device starts again. The erasing is
  done by `koreink-recovery boot` before the login service starts, so no one is signed in and no file is open. If the power
  goes halfway, it starts over at the next start.
- **Afterwards** the login service finds no users and setup starts (`docs/18` "First start"). On a computer or tablet that
  had users before Kore Ink, reset should not be offered, since removing users there is for the system's own tools; how
  to tell such a system apart is still open.

## Programs and files

| Part | What |
|---|---|
| `koreink-recovery` (library) | The state of versions, the boot decision, the reset plan and the recovery code. Every function takes the root folder it works in, so it is tested in a temporary folder. |
| `koreink-recovery` (program, `/usr/libexec/koreink`) | Run as root, only through polkit or at start: `working`, `go-back`, `code-make`, `code-clear`, `code-use USER`, `reset`, `reset-forgotten`, `boot` |
| Start-time service | `koreink-recovery` (OpenRC) and `koreink-recovery.service` (systemd), one run at each start, before the login service. A reason for it is written in `docs/08`. |
| `/var/lib/koreink/versions/` | `state.toml` (the working version, the version an update installed and how many starts it had, the last automatic going back) and a folder for each kept version |
| `/var/lib/koreink/recovery/` | `USER.code` and `USER.tries`, root only |
| `/var/lib/koreink/reset` | What a reset that is waiting will do |
| `~/.local/state/koreink/starting` | Starts that did not finish yet, counted by `koreink-session` |

**Erasing is guarded.** The reset code works on a `Target`. The only way to make one for the real system checks that the
program runs as root at `/`; tests make one in a temporary folder, which must hold the file `.koreink-recovery-sandbox`.
Users are removed through a `Users` trait, so tests never call `userdel`.

## Acceptance checks

- [ ] A plugin that makes the shell crash at start leads to the Safe Start page on the third start, with nothing removed
- [ ] Start Safely and Start Normally switch at once, without restarting the device
- [ ] An update whose shell never reaches Home goes back to the last working version by itself after three starts, and says so
- [ ] Going back by choice needs an administrator's password and the battery rule
- [ ] A kept version whose list or package was changed is refused
- [ ] An administrator sets a new password for another person
- [ ] A recovery code sets a new password once, and is refused after it was used and after 5 wrong tries
- [ ] Reset with the password keeps books and removes everything else; reset without a password removes books too
- [ ] A reset cut off by power is finished at the next start
- [ ] No test can erase anything outside a folder marked as a sandbox
- [ ] Every page in English and Hebrew, with labels on every control
