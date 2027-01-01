# 24 Backup and moving to another device

Version 2, step 3 (`docs/20`). Decision D110 in `docs/00`. The later-step row in `docs/05` asked for "books, notes,
details, collections, settings and sources in one file or folder", and to say what is left out, such as passwords.
There is no design picture for these pages; they are built from the List and Message templates (`docs/10`).

## What a backup is

**One file, for one person,** made by that person in their own session: `Name 2026-12-31.koreink-backup`. It is a
plain tar archive, so it can be opened on any computer, and it can be saved on a memory card, a USB drive, a computer
over KDE Connect later, or in the home folder to copy off by cable.

| Part | What | Where it comes from |
|---|---|---|
| Books | Every file in the main book folder and in the added book folders inside the home folder | `~/Books` and others |
| Notes | KOReader's `.sdr` folders beside the books; the built-in reader's notes, bookmarks and places | Book folders, `~/.local/share/koreink-reader` |
| Library | Each book's details and edits, collections, status, and reading times | `library.db`, `reading.db` |
| Settings | Every Kore Ink settings file, own themes, the sleep picture | `~/.config/koreink`, `~/.local/share/koreink` |
| Sources | Catalogs (with addresses and user names) and the plugins the person installed | the OPDS plugin's list, `~/.local/share/koreink/plugins` |
| Dictionaries | Installed dictionaries | `~/.local/share/stardict/dic` |

"Include Book Files" can be turned off: the backup then holds everything but the book files, so it is small, and the
books come back from their catalogs or another copy. Notes, details and status still find their book, since a book is
known by the fingerprint of its content (`docs/19`).

## What is left out

| Left out | Why |
|---|---|
| Passwords and sign-ins: catalog passwords, the sync account's key, and whatever other plugins keep in their own folders | A file on a card is easy to lose. Each is given again after bringing the backup back, and the Done page names each one |
| The PIN and the account's password | They belong to the device's users, are kept by root, and never leave the device (`docs/18`) |
| Wi-Fi networks | They belong to the whole device, and hold passwords |
| Other people's files | A person can read only their own home folder. Each person makes their own backup |
| Apps installed on the system | They are packages, not files of the person. Version 2's Get apps lists them again |
| Books in folders outside the home folder, such as on a memory card | They are on the card already. The page says which folders were left out |
| Removed books waiting to be deleted, caches, downloads, the built-in reader's own old copies of book files | They are not needed and can be large |
| The sync account's device id and last sync | The new device is a new device for the sync server |

**Not encrypted.** Since no password is in it, the file is not locked with one: anyone who has it can read the notes
and see what was read. The Backup page says so, and the file is readable by its owner only where the file system keeps
owners. A catalog address can hold a key, as Kavita's do; it comes along, because the catalog cannot be found again
without it. Encrypting the file with a password the person chooses would need a new crate (for example `age`), so it
waits for the owner (open question in D110).

## Several people, PINs and Reading mode

- Each person backs up and brings back only their own files. Nothing runs as root, no user is made, and no PIN is set.
- Settings > Backup is not reachable in Reading mode, since the gear is Unlock there (`docs/18`).
- To move a device shared by three people, each makes a backup; on the new device each is added (or added in its first
  start), signs in, and brings back their own. The backup names the person it was made by, and the page shows it, so
  nobody brings back someone else's by mistake. Bringing back another person's backup is allowed, as a person may give
  their notes to someone; it changes only the files of the one signed in.

## Making a backup

Settings > Device > Backup. The page lists the parts with how many files and how big, the Include Book Files switch,
what is left out, and the two buttons: **Make a Backup** and **Bring Back a Backup**.

1. Make a Backup opens the folder picker (home folder and cards). **Save Here** in a folder starts.
2. The page shows how far it is, at most every two seconds, and **Stop**. The device does not sleep while it works
   (`docs/08`: a backup is the person's own long task, like an update).
3. It is written under a hidden name first and renamed when complete, so a stopped or failed backup leaves nothing that
   looks like one. A full card is found before starting: "Not enough room: 2.1 GB is needed and 800 MB is free".
4. Done names the file and folder, and the sign-ins that will have to be given again. The row shows when the last
   backup was made.

Databases are copied with SQLite's `VACUUM INTO`, so a backup made while the shell is using them is whole.

## Bringing a backup back

1. Bring Back a Backup opens the picker, which lists `.koreink-backup` files.
2. **Checking**: every file in it is read once and its SHA-256 compared with the list at the end of the backup. A
   damaged or cut-short backup, one made by a newer Kore Ink, or one that is not a backup is refused with that reason,
   and nothing changes. A name out of place (`..`, an absolute path, a link, a device) counts as damaged.
3. **Ready** shows whose backup it is and when it was made, the parts, how many books are already here, how much room it
   needs, and what happens: "Files here that differ are kept aside, not deleted. Kore Ink starts again afterwards."
4. **Bring Back** unpacks into `~/.local/share/koreink/backup/restoring-<time>` and checks every sum again. Only then are
   files put in place:
   - A file that is already there and the same is left alone. One that differs is moved to
     `~/.local/share/koreink/backup/before-<time>/`, under its name in the backup.
   - Books are added; none is ever removed.
   - Catalogs are added to those set up here. A catalog already here, by its address, keeps its own sign-in.
   - Book folders in `shell.toml`, and the built-in reader's notes, which it keeps by each book's whole path, are changed
     from the old home folder and book folders to this device's.
   - A database's journal files are moved aside with the database they belong to.
5. **Done** names the sign-ins to give again (catalogs, the sync account, plugins to set up again), and Kore Ink starts
   again, so every page reads the new files.

A plugin in a backup is a program, as one installed from a file is (D84): Ready lists the plugins it would add, and they
run in the same sandbox.

## Moving to another device

The same file. On the Backup page, under **Moving to Another Device**:

1. Make a backup here, onto a memory card or USB drive, or copy it to a computer.
2. On the other device, bring it back in Settings > Backup, or in its first start, which offers it once the person's
   account exists (step "Bring Back a Backup?", after Who Is This Device For?).
3. Sign in again where the Done page says.

What a device keeps for itself stays with it: page turn buttons and the pen are remembered by device name, so the new
device's own settings apply until changed there.

**Factory reset (Recovery, D132)** erases the people on the device. Its page says before the hold that a backup can be
made first, and the first start after a reset offers to bring one back. A backup on a memory card is not touched by a
reset. (To be joined when Recovery and Backup are both in `v2-testing`.)

## Command line

`koreink-backup make FOLDER [--no-books] [--name NAME]`, `koreink-backup check FILE`, `koreink-backup restore FILE`:
the same as the pages, as the signed-in person, for scripts and testers. Output is `key = value` lines.

## Checks

- [x] A backup of one home folder brought back into another: books, notes (both readers), details, settings, catalogs
      and plugins arrive, paths follow the new home folder, nothing secret is in the file (`tests/backup.rs`)
- [x] Without book files, only their notes and details go in
- [x] A damaged, cut-short or foreign file changes nothing; names out of place, links and devices are refused
- [x] Stopping leaves no file
- [x] Bringing the same backup back twice changes nothing the second time
- [ ] On a real device: a backup of a full library to a memory card, and brought back on another device, with every
      highlight in KOReader and the built-in reader where it was
- [ ] Two people on one device, each with their own backup, moved to a new device
- [ ] After a factory reset, the first start brings a backup back
