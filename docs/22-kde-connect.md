# 22 KDE Connect: phones and computers

**Requirement (R55):** Kore Ink works with KDE Connect, and does everything KDE Connect does, as far as the
device's hardware allows. The owner, 2026-12-28: "make sure it is feature complete with kde-connect". Version 2,
step 12 (`docs/20`, D130).

This is the design document that `docs/05` asks for before a later step starts. Show it to the owner, and draw
the pages in `docs/design/` before building them.

## Why

A phone or a computer with KDE Connect (Linux, Windows, macOS, Android, iOS), GSConnect or Valent can then send
a book to the device without a cable, show the phone's notifications while reading, type on the phone into a
search box, and use the pen as a drawing tablet for the computer. Nothing on the other side needs to be made for
Kore Ink.

## The protocol, in facts

Learned from KDE's own sources: `kdeconnect-kde`, `kdeconnect-android` and `kdeconnect-meta` (its
`protocol.md` and JSON schemas), as of December 2026. All are GPL, so **nothing is copied**: only these facts
(`docs/14`).

- **Packets** are JSON objects, one per line: `id` (a time, never read), `type` (`kdeconnect.<plugin>` or
  `kdeconnect.<plugin>.<action>`), `body`, and for files `payloadSize` and `payloadTransferInfo` (a port).
  Handling is idempotent: any packet may come at any time, or never.
- **Identity:** `deviceId` (32 to 38 letters and digits, also the certificate's common name), `deviceName`
  (1 to 32 characters, no punctuation), `deviceType` (`desktop`, `laptop`, `phone`, `tablet`, `tv`), the packet
  types it takes and sends, and `protocolVersion`. **Version 8**; KDE refuses older ones and refuses a known
  device that comes back with a lower version.
- **On the network:** each side sends its identity by UDP broadcast to port 1716, and to addresses the person
  added by hand. Devices also find each other by mDNS (`_kdeconnect._udp`). The one that hears the broadcast
  connects by TCP to the port in it (1716 to 1764), sends its identity in plain text, then TLS starts and both
  send their identity again inside it. Files go on their own TLS connections, on ports 1739 to 1764.
- **Keys:** each device has a self-signed certificate. New ones use EC P-384; RSA still has to be accepted. A
  paired device is known by its certificate, so a changed certificate means a new, unpaired device.
- **Pairing:** `kdeconnect.pair` with `pair: true` and the time asks; `true` back accepts, `false` declines or
  unpairs. A request times out after 30 seconds, and times more than 30 minutes apart are refused. Both sides
  show the same **8-character code**: the first 8 hex digits of SHA-256 over the larger public key, the smaller
  one and the request's time. Nothing but `pair` is accepted before pairing.
- **Bluetooth** is a second link, on by default in KDE's own build: one RFCOMM connection, divided into channels
  by KDE's multiplexing protocol, so files and packets share it.

## How Kore Ink does it

### One program, no window

**`koreink-connect`**, a small Rust program per person, started by the shell. It has no window: every page is
the shell's (D18), and it talks to the shell over its own socket, `$XDG_RUNTIME_DIR/koreink-connect.sock`, in
the same style as the control socket (`docs/01`). Things that change the screen or input go through the
compositor's control socket, never around it.

**Reuse first.** `kdeconnect-proto` (MIT, pure Rust, rustls, Tokio) already reads and writes every packet type
and does discovery, TLS and pairing. Check it before writing our own: protocol version 8, the verification code,
the Bluetooth link, its memory use, and its dependencies under `cargo deny`. If it falls short, write the missing
part from the facts above and offer it back. Record the result in `docs/00`, "New or reused".

Looked at and not used, as programs to run:

| Program | Why not |
|---|---|
| `kdeconnectd` (KDE) | Brings Qt and KDE Frameworks to a device that has neither, shows its own notifications and dialogs, and cannot honour Reading mode. Measure its memory once, to be sure |
| Valent | GTK 4 with libadwaita, which Kore Ink leaves out (A3), and its own windows |
| GSConnect | Runs only inside GNOME Shell |

### When it runs

Nothing runs in the background without a reason in `docs/08`, and this is the reason given there:

- **Only when turned on,** in Settings > Connections > Phones and Computers, off at first. Turning it on
  starts it; turning it off stops it and closes every connection.
- **No timers.** It announces itself when it starts, when the network changes, after the device wakes, and
  while the Phones and Computers page is open (Refresh). Otherwise it sleeps until a packet arrives.
- **Asleep is asleep.** While the device sleeps, nothing arrives: Kore Ink has no standard way to wake on Wi-Fi
  traffic, and no vendor code is allowed (R4). Phones reconnect within seconds of waking. The page says "Phones
  can reach this device while it is awake".
- **Bluetooth** is used only when Bluetooth is already on. It is never turned on for this.
- Airplane mode stops it, as it stops Wi-Fi.
- A firewall, where the distribution has one turned on, needs ports 1714 to 1764 open for UDP and TCP. Say so
  on the page when they are closed; never change the firewall without the administrator's password.

### Several people

Each Linux user has their own identity: certificate, device ID, paired devices and settings, in
`~/.local/share/koreink/connect/` and `~/.config/koreink/connect.toml`. Only the session in front runs it, since
the ports cannot be shared; switching user stops one and starts the other. A phone paired by one person is
unknown to the next. The device's name on the network is the device's name from Settings > About, the same for
everyone.

### Pairing and trust

- **Available devices** are listed on the Phones and Computers page with their type, name (always in quotes,
  as KDE asks) and Pair.
- **A request from a phone** opens a dialog drawn by the shell over everything, as the permission dialog is
  (`docs/18`): the phone's name, the 8-character code in large letters, Accept and Decline. A paired phone can
  send files, type and run commands, so **accepting asks for the person's PIN** when they have one. After 30
  seconds the dialog closes as declined.
- **Add by address:** for networks that block broadcasts, a phone or computer can be added by its IP address
  or name.
- **Each paired device** has a page: battery, signal, what it can do, a switch for each feature below, Ring,
  Send a File, Unpair.
- A device whose certificate changed is shown as new and unpaired, never trusted again silently.

### Reading mode

The compositor holds the lock (`docs/18`), so `koreink-connect` asks the shell whether the session is locked
before acting, and the compositor refuses its input requests while it is. While locked:

| Allowed | Refused |
|---|---|
| Ping, battery, connectivity, find this device | Pairing (the dialog says to unlock first) |
| Notifications, showing only that there is one | Notification text, replies and actions |
| Media and volume control | Clipboard, both ways |
| Next and previous page from a phone's presenter remote | Other typing, the pointer, shared keyboard and mouse |
| Run commands that are Kore Ink actions marked for Reading mode | Other commands, files sent or received, SFTP, SMS, contacts, drawing tablet, second screen |

Files are refused while locked for the same reason as files by cable (`docs/18`).

## Every KDE Connect feature

Each row is one of KDE Connect's plugins (31 in `kdeconnect-kde`, plus what only the Android app adds), with the
packets it uses. **Sends** and **Receives** are what Kore Ink does. **Needs** names what must exist first.

### Connecting

| Feature | Packets | On Kore Ink | Needs |
|---|---|---|---|
| Discovery and connection | `kdeconnect.identity` | Wi-Fi by broadcast and mDNS, addresses added by hand, and the Bluetooth link | NetworkManager, BlueZ (already used) |
| Pairing | `kdeconnect.pair` | As above: dialog, code, PIN | Permission dialog and PIN (step 4) |
| Ping | `kdeconnect.ping` | Receives: a notice "Ping from "Phone"", with its message if any. Sends: Ping on the device page | Notifications (step 11) |

### Files, text and links

| Feature | Packets | On Kore Ink | Needs |
|---|---|---|---|
| Share and receive | `kdeconnect.share.request`, `.update` | **Receives** files, links and text. Books (EPUB, PDF, comics, anything a reader opens) go into the first book folder, and the Library shows them; other files go to Downloads. A notice shows the file and offers Open; with "Open books when they arrive" on, the book opens. Progress is shown at most every 2 seconds. A link opens in the default browser, and an OPDS link is offered to Catalog as a new source. Text goes to the clipboard and a notice shows it. **Sends:** "Send to "Phone"" on Book details, on several selected books, from the file picker, and for a highlight's text or a link in the built-in reader | Book folders (v1). The reader's share action (Kore Ink Reader) |
| Clipboard | `kdeconnect.clipboard`, `.connect`, `.file` | Both ways, text and files up to a size limit (KDE: 50 MB). Automatic sharing is a switch, off at first, since the clipboard can hold passwords; Send Clipboard is a button on the device page either way | A clipboard the compositor can read and set: Smithay's data-control protocol, offered only to Kore Ink's own programs |
| Browse files (SFTP) | `kdeconnect.sftp`, `.request` | **Sends** the request, so the phone's folders appear in Catalog as a source, "Books on "Phone"", to browse and copy from, through rclone's SFTP support (already used for cloud storage, `docs/12`). **Receives** it: a KDE computer can open the device's book folders in its file manager. Kore Ink starts an SFTP server for that one computer, with a new password each time, limited to the book folders, and stops it when the computer disconnects or after 10 idle minutes | rclone (step 7). An SFTP server: look for one first (a small Rust one, or OpenSSH's `sftp-server` behind a minimal SSH server); never the system's own `sshd` |

### Notifications and calls

| Feature | Packets | On Kore Ink | Needs |
|---|---|---|---|
| Phone notifications | `kdeconnect.notification`, `.request`, `.action`, `.reply` | Receives the phone's notifications into Kore Ink's own list, with app, title, text and icon (mapped to the panel's grays). Dismissing one here dismisses it on the phone. Its buttons and Reply work, with the on-screen keyboard. Which apps may come through is set on the phone, as KDE does | Notifications (step 11): where they wait and which redraw while reading |
| This device's notifications | `kdeconnect.notification` (sent) | Off at first, as in KDE. Kore Ink's own messages (low battery, a download or update finished) and other apps' notifications go to the phone | Notifications (step 11) |
| Calls | `kdeconnect.telephony`, `.request_mute` | Incoming and missed calls with name, number and picture. Mute Ringer silences the phone. A ringing call shows even while reading, with a partial refresh | Notifications (step 11) |
| Pause media during calls | `kdeconnect.telephony` (received) | Pauses what plays on Kore Ink while the phone rings, and plays again after | Something that plays sound (audiobooks, v3); MPRIS |
| Calls from this device's modem | `kdeconnect.telephony` (sent) | Only on a device with a modem that ModemManager knows; hidden otherwise | ModemManager, where there is a modem |
| Text messages (SMS, MMS) | `kdeconnect.sms.*` | A Messages page: conversations, a conversation, send a message through the phone, pictures from messages (mapped, opened on tap). Drawn once per new message, never animated | Contacts below; on-screen keyboard |
| Contacts | `kdeconnect.contacts.*` | Fetches the phone's contacts as vCards, kept for each paired phone in the person's home folder, and used only to name people in Messages and calls | Nothing new |

### Controls, input and the pen

| Feature | Packets | On Kore Ink | Needs |
|---|---|---|---|
| Phone as touchpad and keyboard | `kdeconnect.mousepad.request`, `.echo`, `.keyboardstate` (sent) | **Receives:** the phone moves Kore Ink's pointer, clicks, scrolls and types into the app in front. `keyboardstate` tells the phone when a text box has the focus, so the phone can offer its keyboard: typing a search on the phone instead of on the screen | A pointer cursor (mouse support, D96, on v1.5) and a way for the compositor to take pretend input from `koreink-connect` only, as the socket's `key` and `touch` do for tests |
| This device as touchpad and keyboard | `kdeconnect.mousepad.request` (sent), `.echo`, `.keyboardstate` | **Sends:** a Touchpad page for the computer (the finger's moves are sent, so the page itself never redraws), and the on-screen keyboard's keys | Nothing new |
| Share keyboard and mouse | `kdeconnect.shareinputdevices`, `.request` | **Receives:** a computer's mouse moves across its screen's edge onto Kore Ink, and Kore Ink says when it leaves again. **Sends:** a keyboard or mouse connected to Kore Ink can cross onto the computer the same way | Pointer cursor (D96) |
| Presenter remote | `kdeconnect.presenter`, `kdeconnect.mousepad.request` | **Sends:** a Presenter page: the page turn buttons and large Back and Next areas send previous and next, and the pen or a finger moves the computer's pointer. **Receives:** a dot over the screen where the phone points, drawn in Fast mode | Page turn buttons (v1) |
| Drawing tablet | `kdeconnect.digitizer`, `.session` | **Sends:** with a pen, Kore Ink becomes a pressure-sensitive drawing tablet for the computer: a blank page of the screen's size, with position, pressure, pen or eraser, and touching. Strokes are drawn locally in Fast mode as a guide, and the page is cleaned when the session ends. **Receives:** another device's pen draws into Kore Ink's apps as a pen | Pen (step 10, D95). Receiving needs a pretend tablet in the compositor, `tablet-v2` |
| Second screen | `kdeconnect.virtualmonitor`, `.request` | The computer (with `krdpserver`) adds a monitor, and Kore Ink shows it full-screen through an RDP client, mapped by `inkmap` in Fast mode, with Clean in the bar. Kore Ink says it can be a client and gives its resolution and scale | An RDP client run as an app: FreeRDP (Apache-2.0), checked on both distributions |
| Media control | `kdeconnect.mpris`, `.request` | **Sends:** Now Playing on the device page and in quick settings: play, pause, next, previous, volume and the cover in gray, redrawn when the track changes, never every second. **Receives:** the phone controls whatever plays on Kore Ink | MPRIS on the session bus; something that plays sound (v3) |
| Volume | `kdeconnect.systemvolume`, `.request` | **Sends:** the computer's sound outputs and volumes. **Receives:** the phone sets Kore Ink's volume. Hidden where the device has no sound | PipeWire, where there is sound |
| Run commands | `kdeconnect.runcommand`, `.request`, `.output` | **Receives:** the phone lists Kore Ink's commands and runs them: Kore Ink's own actions, the same names gestures and buttons use (next and previous page, clean, sleep, sync, lock to Reading mode), each with a switch, and commands the administrator adds with their password. Output goes back. **Sends:** lists the computer's commands on its page and runs them | Gesture actions (v1); permission dialog (step 4) |
| Lock | `kdeconnect.lock`, `.request` | **Receives:** "lock" locks to Reading mode, or the sign-in screen when the person has no Reading mode, and the state is reported. "Unlock" is always refused: only a PIN or password unlocks (`docs/18`). **Sends:** lock and unlock the computer from its page | Reading mode (step 4) |
| Keep awake | none (kept by the computer) | A switch on each device's page, off at first: no sleep while that device is connected. On by itself during a drawing tablet or second screen session | Sleep settings (v1) |

### Finding and status

| Feature | Packets | On Kore Ink | Needs |
|---|---|---|---|
| Find my phone | `kdeconnect.findmyphone.request` (sent) | Ring on the device page | Nothing new |
| Find this device | `kdeconnect.findmyphone.request` (received) | Plays a sound where there is a speaker. Without one, which is most e-readers, the screen shows "Here I am" in large letters, alternating black and white every second for a minute, and the front light blinks where there is one. A touch stops it | Front light (v1) |
| Battery | `kdeconnect.battery`, `.request` | Sends this device's charge, charging and low battery. Shows the phone's on its page, and a notice when the phone is low | power_supply (v1) |
| Connectivity | `kdeconnect.connectivity_report`, `.request` | Shows the phone's signal and network type on its page. Kore Ink has no modem, so it sends none | Nothing new |

## What does not fit, or waits

- **Arriving while asleep.** Phones reach the device only while it is awake (above). Send a book while
  reading, or wake the device first.
- **This device giving others an extra screen.** KDE offers a monitor to the other side as well; a screen of
  Kore Ink's added to a phone or computer has no use, and an RDP server with a pretend output is a large job.
  Kore Ink says it cannot (`supports_virt_mon: false`). Not planned.
- **Moving things on e-ink.** A second screen, a presenter dot and a drawing tablet's guide strokes ghost and
  flash. They use Fast mode and Clean, as other moving apps do (`docs/03`). Covers and pictures are gray on a
  black-and-white panel.
- **Sound.** Ring, media and volume need a speaker, headphones or Bluetooth sound; without them those rows are
  hidden, and Find This Device uses the screen.
- **Calls from Kore Ink itself** need a modem, which no planned device has. The code path is there, hidden.
- **Pausing during calls, media and volume on Kore Ink** matter once something plays sound here, which is
  audiobooks in version 3. Until then they only control the other device.

## Pages

To draw in `docs/design/` before building:

- Settings > Connections > **Phones and Computers**: on or off, this device's name, paired devices, available
  devices, Add by Address, Refresh, and "Works with KDE Connect, GSConnect and Valent".
- **A device's page**: battery, signal, Now Playing, Ring, Send a File, Send Clipboard, Touchpad, Presenter,
  Drawing Tablet, Second Screen, Messages, Commands, Browse Files, Keep Awake, the switches, Unpair.
- The **pairing dialog**, the **Here I am** screen, **Messages**, **Touchpad**, **Presenter** and **Drawing
  Tablet** pages, and a phone in Catalog.

## Order of work

Each line is useful alone, so step 12 can stop after any of them.

1. The program, discovery, pairing with the code and PIN, Ping, battery, and the Phones and Computers page. **Built: D115.** mDNS and Bluetooth are left for later.
2. Sending and receiving files, links and text. This covers "books by cable" from step 11 without a cable. **Built: D116.** Sending from the file picker and the reader, and OPDS links to Catalog, are left for later.
3. Notifications both ways, calls and Messages with contacts, once step 11 has notifications. **Built: D117.** Reply, pictures in messages and new conversations are left for later.
4. Clipboard, run commands, lock, find this device, find my phone, connectivity. **Built: D118.** Sending the clipboard by itself, and commands an administrator adds, are left for later.
5. Input both ways, shared keyboard and mouse, presenter, once the pointer cursor (D96) is in version 2. **Built: D119.** Shared keyboard and mouse, and knowing when a text box has the focus, are left for later.
6. Drawing tablet, once the pen (D95) is in version 2.
7. SFTP both ways, media and volume, keep awake.
8. Second screen.

## Acceptance checks

- [ ] Pairs with KDE Connect on Android, on a Linux computer (Plasma) and on Windows, and with GSConnect, by
      Wi-Fi; with Android by Bluetooth. Both sides show the same code
- [ ] A phone that was never paired gets no answer but `pair`, and a changed certificate is treated as new
- [ ] An EPUB sent from Android appears in Books within 5 seconds of arriving, and opens with one tap
- [ ] Each feature in the tables works with the current KDE Connect on Android and on Plasma, or is hidden with
      the reason the table gives
- [ ] Every row in the Reading mode table, tried while locked, is allowed or refused as listed
- [ ] With Phones and Computers off, no `koreink-connect` process runs and no port is open
- [ ] Idle for 10 minutes with a paired phone connected: `powertop` shows no wakeups from `koreink-connect`
      without a packet
- [ ] After sleep and wake, a paired phone is connected again within 10 seconds
- [ ] Two users each pair their own phone, and neither phone is known in the other's session
- [ ] Packets that are too long, malformed or of unknown types are ignored and never stop `koreink-connect`
- [ ] Labels on every new control pass the automatic test, in English and Hebrew
