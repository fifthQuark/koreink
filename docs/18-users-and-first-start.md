# 18 Users, permissions and first start

## The idea

**A person on the device is an ordinary Linux user**, with a home folder, a password and groups, exactly as in GNOME or KDE. Kore Ink adds no accounts of its own. Users made in a terminal appear in
Settings, and the other way round.

**Reading mode is a part of the user, never an account of its own.** It is the user's own session, locked to reading, with their books, notes and place. The PIN opens the rest. There is no guest account.

| | Reading mode | Unlocked, standard user | Unlocked, administrator |
|---|---|---|---|
| Opens with | Nothing | PIN or password | PIN or password |
| What enforces the limits | Kore Ink, like a lock screen. Linux still guards the last row | Linux | Linux |
| Books | All or one folder | All | All |
| Notes, place, stats, light, dark mode, dictionaries, page formatting | Yes | Yes | Yes |
| Catalog, new Wi-Fi networks | If the user allows it | Yes | Yes |
| Apps, own settings, files, deleting books | After the PIN | Yes | Yes |
| Install apps, update, change users, device settings | After the PIN, then a password | An administrator's password | Own password |

The first user is an administrator. Others are standard unless chosen otherwise. There must always be one administrator.

## Permissions

- **The compositor and shell run as the person, never as root.** Anything that changes the device goes to a system service, which asks polkit.
- polkit asks through a dialog drawn by the shell. It says what will happen in plain words, who may allow it, and takes the password. It is drawn by the compositor's own shell on top of everything, with the app behind
  it blocked, so an app cannot imitate or press it.
- **Installing, updating, users and PIN always need the password**, even for an administrator. Saved for 5 minutes, for the same kind of action only.
- **Where Android asks for no PIN or password, neither does Kore Ink** (D140): restarting, turning off, the USB port and the time zone, for the person at the device. What still asks, and what waits on the owner's answer, is listed in D140.
- **Pairing a phone or computer over KDE Connect asks for the PIN** when the person has one, since a paired device can send files and type (`docs/22`).
- Use the distribution's own polkit rules unchanged.
- **Going to Reading mode forgets every saved password answer**, so nothing can be installed from there without asking again.
- `sudo` in a terminal works as usual.
- The control socket belongs to one user and refuses others. Adapters keep the narrow rights given in `docs/03`.

Whether an installed app is for one user or everyone is chosen when installing. See `docs/08`.

## Reading mode

**A lock screen you can read on.** The user's normal session is running, but only Books, Library, the built-in reader, Catalog if allowed, and quick settings can be seen. The gear becomes **Unlock**, and the Apps tab is gone.

**Opens without a PIN:** reading, notes, highlights, dictionaries, page formatting, book status, light, dark mode, screen modes, saved Wi-Fi, sleep.

**The user decides,** in Settings > Users > their own name > Reading mode, where it can also be turned off: all books or one folder, Catalog, plugins inside a book, new Wi-Fi networks.

**Always locked:** apps, files, sending or deleting books, adding or changing sources, all other settings, Switch user from inside the session. Choosing one asks for the PIN, then opens that page straight away.

### How it is enforced

**The compositor holds the lock, not the shell.** The shell only draws fewer pages. If the shell crashes, the lock stays.

- While locked, the compositor shows only windows from the shell, the built-in reader and the on-screen keyboard. It knows them because it started them itself, not by their app id.
- Other apps keep running but are hidden and get no input. Nothing is closed and no work is lost. No app can be started, including from a link in a book, a file or a notification.
- Notifications show only that there is one, without its text.
- The control socket accepts only what a locked page needs. `koreinkctl` cannot unlock.
- **Only a correct PIN or password unlocks,** checked through PAM as at the login screen.
- **A session that started without a PIN always starts locked,** also after a crash of the compositor. Programs set to start by themselves start hidden.
- The built-in reader has a locked setting: no links to other apps, no saving or opening files elsewhere, no sharing. Other readers may have file browsers or terminals, so **Reading mode always uses the built-in reader**. If the user chose another default, say
  so on the Reading mode page.
- Plugins inside a book run as usual, in their own sandbox (`docs/12`). Those that open an app are hidden.
- File transfer by cable, if a device offers it, is off while locked. SSH is not affected, since it asks for its own sign-in.
- KDE Connect (`docs/22`) keeps only what the table there allows while locked: no files, clipboard, typing, pairing or notification text.

**Going in:** when the device starts, after sleep, "Lock to Reading mode now", or the action `reading-mode` on a gesture or button.

**What it cannot do. Say this plainly in Settings:** everything runs as the user, so a serious fault in Kore Ink or in a book file could reach the user's files. This is the same as for a phone's lock screen. To lend the device, choose One folder, or add an ordinary user for that person. It does not encrypt the device.

**Encrypted home folder:** nothing can be read before the password is typed once after each start. Reading mode then works after sleep, but not at the start. Say so when encryption is turned on.

**No PIN and no password set:** there is nothing to unlock with, so Reading mode is not offered.

**With Open Without a PIN, for Reading Only off** (D145), every lock asks for the PIN alone: nothing can be read before it, the built-in reader is hidden too, and there is no Back.

**When the Device Wakes or Starts** (D147), on the person's own page, decides what happens after sleep and at the start of a session that opened without a PIN or password, such as an automatic sign-in: As I Left It, Reading mode (only while Open Without a PIN is on) or Ask for the PIN. With As I Left It, the PIN or password is asked only for changes to the device.

## Starting and signing in

| When the device starts | How |
|---|---|
| Open in Reading mode (suggested) | greetd `initial_session` for that user, started locked |
| Ask who is using it | greetd shows the greeter |
| Open everything | greetd `initial_session` for that user, after a warning |

greetd runs the initial session once after each start. After signing out, it always shows the greeter.

- **The greeter** lists every user. A user who turned on Reading mode opens it with one tap and no PIN. Others are asked for a PIN or password.
- To allow that one tap, use a group, `koreink-nopass`, checked with `pam_succeed_if` in greetd's PAM file only. GDM and LightDM do the same with `nopasswdlogin`. Sessions opened this way are always started locked.
- **Switch user** signs out in the first version. Two people signed in at once uses too much memory on small devices.

**After sleep,** chosen by each user:

| Choice | What happens |
|---|---|
| As I left it | Nothing is asked |
| Reading mode (suggested) | Opens at the same page of the book. Apps wait hidden until the PIN |
| Ask | The full lock screen: the PIN pad alone, nothing to read before it (D145). The sleep picture hides the page and title |

With Open Without a PIN, for Reading Only off, Reading mode is not offered, and As I Left It or Ask remain (D147).

## PIN

For typing on a slow screen. Optional, for each user, 4 to 8 digits. The password always works too.

| | PIN | Password |
|---|---|---|
| Sign in on the device, unlock after sleep | Yes | Yes |
| Unlock from Reading mode | Yes | Yes |
| Install, update, change users, change the PIN or password | No | Yes |
| SSH, `sudo`, console, other programs | No | Yes |

- `koreink-pin` is a small separate Rust program, started by `pam_exec` from greetd's and the lock screen's own PAM files only. Ordinary Linux programs never learn that a PIN exists.
- Store a slow salted hash (Argon2id) in a folder only root can read. A 4-digit PIN can still be guessed by someone who copies that file, so it must never unlock encryption.
- **After 5 wrong tries, only the password works** until it is used once. The count survives a restart. Wait longer after each try.
- Refuse the simplest PINs, such as 0000 and 1234. Do not show digits by default. Do not show which user names have a PIN outside the greeter.
- Signing in by PIN does not open a password store that is locked by the password. Catalog sign-ins then ask for the password once. Say why.

## First start

On a full image with no users, setup runs as a temporary account that is removed at the end. **Ten steps, each with Back, Next and Skip, and one more when My Own Server is on.** Choices apply at once, so the rest of setup is already in the right language.

| # | Step | If skipped |
|---|---|---|
| 1 | Language, listed in their own names | English |
| 2 | Keyboards | One for the language |
| 3 | User: name, user name, password, PIN | A user without a password. See below |
| 4 | What opens when the device starts, and after sleep | Reading mode for both. If step 3 was skipped, this step is left out and everything opens |
| 5 | Wi-Fi | Offline |
| 6 | Sync: sign in to the owner's own KOReader Sync or CrossPoint Sync server, as in Settings > Accounts (D85) | No sync |
| 7 | Catalogs: free books, own server, cloud, feeds | None. Books by cable |
| 7a | Add Your Server, only when My Own Server is on in step 7: the same form as Add Source in Catalog (D86) | No own server; add it later in Catalog (D87) |
| 8 | Turning pages: buttons and tap areas, with a test | Standard |
| 9 | Reading comfort: text size, font, light or dark, light and warmth | Standard |
| 10 | Tour | Goes to Home |

- Date, time and region follow the language and network. Do not ask.
- Steps for missing hardware are left out and the count changes: no button test without buttons, a pen calibration step if there is a built-in pen, no light sliders without a light.
- Holding Skip offers **Skip everything**.
- Setup remembers its place through a restart or an empty battery.
- **Skipping the user:** an ordinary user called Reader is made, with no password and no administrator rights. Everything works except what needs an administrator. The first time that is needed, it asks to choose a password, and Reader becomes the administrator,
  keeping its books and notes. Until then, anyone holding the device can do that, and the step says so.
- **Accessibility:** a text size button on every step, and the largest size must fit.
- No account with us, no data sent, and no advertising. Wi-Fi is used only for the time, the chosen catalogs and the owner's own sync server.

**Installed on a computer or tablet that already has users:** skip steps 3 and 4. Each user gets steps 1, 2 and 5 to 10 the first time they start Kore Ink, filled in from their system settings. Reading mode after sleep
is offered in Settings, and is off. Never replace the login manager on such a system.

**Without a login service** (such as a Kindle chroot): one user and no greeter. Reading mode works, since the compositor enforces it, but on such a device other programs may still get around it. Say so.

## Wi-Fi with a sign-in page

Networks in cafes and hotels often need a web page before they work. NetworkManager notices this. Kore Ink then shows "Sign in to Harbor Cafe" with Open browser and Not now, and opens the page in the default browser.

- Open a plain `http` address, so that the network can show its page. When NetworkManager reports a full connection, say "Connected" and offer to go back.
- With no browser installed, say so and name the network. Our images include one.
- **In Reading mode the browser is locked**, so it asks for the PIN first.
- In setup, offer it after choosing the network, and return to the same step.

## Tour

Seven slides. Each shows the real page at a smaller size, one thing marked, and one or two sentences. No animation.

1. Home: Books for what you read now, Library for all your books, Catalog and Apps
2. Settings: the gear
3. Quick settings: swipe down from the top
4. Back to Home: swipe up from the bottom
5. Screen modes: swipe up from the corner
6. The reading menu: tap the middle, navigation at the top, look at the bottom
7. Words and highlights: hold a word, hold and drag

- Made from the shell's own pages with sample books, so it always matches the language, theme and direction. **Text comes from the current gesture settings**, so it stays true if someone changed them.
- Slide 2 also says that in Reading mode the gear is a lock, opened with the PIN.
- Skip is always there. It can be seen again in Settings > About and updates.

## Acceptance checks

- [ ] A user made in Settings can sign in at a console, and one made with `useradd` appears in Settings, on Debian and Alpine
- [ ] From a standard user's terminal, another user's home folder, the system settings and package installs are all refused by Linux itself
- [ ] No Kore Ink program started by a person runs as root
- [ ] An app cannot draw over, press or read the permission dialog
- [ ] 5 wrong PINs, a restart, then a right PIN is still refused until the password is used
- [ ] With Open Without a PIN, for Reading Only off, waking and a session started by an automatic sign-in show only the PIN pad, and no book opens before it
- [ ] The PIN is refused by SSH, `sudo` and the console
- [ ] Unlocking from Reading mode keeps the same book open at the same page, and shows hidden apps as they were
- [ ] In Reading mode, no gesture, button, link in a book, notification, keyboard shortcut or `koreinkctl` command shows an app, a file or another setting
- [ ] Killing the shell, the reader or the compositor while locked never ends in an unlocked session
- [ ] An app that gives itself the shell's or the reader's app id stays hidden while locked
- [ ] After locking, installing an app asks for the password again
- [ ] The last administrator cannot be removed or made standard
- [ ] Setup can be finished with only Skip, with only the on-screen keyboard, in `ar-XB`, and after pulling the power at every step
- [ ] A person who has never seen Kore Ink finishes setup in under 5 minutes and can then find Settings and quick settings
