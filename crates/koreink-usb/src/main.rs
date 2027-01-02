// SPDX-License-Identifier: MIT OR Apache-2.0
//! `koreink-usb`: sets what the USB port does with a computer (docs/25 "USB", D113), run by the
//! shell through pkexec for the person at the device.
//!
//! ```text
//! koreink-usb use mtp FOLDER...    # share these folders of the caller's (Books, cards)
//! koreink-usb use mass-storage     # a drive with no disc in it yet, until share-books
//! koreink-usb share-books          # a computer is there: unmount the books and share them
//! koreink-usb unshare-books        # take them back from the computer and mount them again
//! koreink-usb use network          # a network over the cable; the device is 10.55.0.1
//! koreink-usb use tablet           # a pen tablet; prints the HID device the caller may write
//! koreink-usb use other:NAME       # a choice a package added in /usr/share/koreink/usb
//! koreink-usb charge               # power only, and undo whatever was on
//! ```
//!
//! It takes only names from its list, never a command. Folders for MTP must be the caller's
//! own, in their home or where their cards are mounted. Each `use` first undoes the last one.
//!
//! Exit status: 0 done, 2 misuse, 7 not allowed, 8 cannot set it up, 9 not on this device,
//! 10 the books are in use and cannot be shared.

#![forbid(unsafe_code)]

use std::os::unix::fs::MetadataExt as _;
use std::os::unix::process::CommandExt as _;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode, Stdio};
use std::time::{Duration, Instant};

use koreink_usb::{
    Function, GADGET_NAME, GADGETS, NETWORK_ADDRESS, NETWORK_CONNECTION, PEN_DESCRIPTOR,
    REPORT_LENGTH, RUN_DIR,
};

/// Where umtprd's FunctionFS is mounted.
const FFS: &str = "/dev/ffs-koreink"; // text-check: not for people (a path)
/// The FunctionFS instance, `ffs.` and this.
const FFS_NAME: &str = "koreink"; // text-check: not for people (a name)

const MOUNT: [&str; 2] = ["/bin/mount", "/usr/bin/mount"]; // text-check: not for people (paths)
const UMOUNT: [&str; 2] = ["/bin/umount", "/usr/bin/umount"]; // text-check: not for people (paths)
const FSCK: [&str; 2] = ["/sbin/fsck", "/usr/sbin/fsck"]; // text-check: not for people (paths)
const UMTPRD: [&str; 2] = ["/usr/sbin/umtprd", "/usr/bin/umtprd"]; // text-check: not for people (paths)
const NMCLI: [&str; 1] = ["/usr/bin/nmcli"]; // text-check: not for people (paths)
const IP: [&str; 3] = ["/sbin/ip", "/usr/sbin/ip", "/bin/ip"]; // text-check: not for people (paths)

fn code(n: u8) -> ExitCode {
    ExitCode::from(n)
}

fn first_existing(paths: &[&'static str]) -> Option<&'static str> {
    paths.iter().copied().find(|p| Path::new(p).exists())
}

/// Run a program from a fixed path, quietly; true when it worked.
fn run(paths: &[&'static str], args: &[&str]) -> bool {
    first_existing(paths).is_some_and(|p| {
        Command::new(p)
            .args(args)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .is_ok_and(|s| s.success())
    })
}

/// The person who ran pkexec: uid, gid, name and home, from `/etc/passwd`.
#[derive(Debug)]
struct Caller {
    uid: u32,
    gid: u32,
    name: String,
    home: PathBuf,
}

fn caller() -> Option<Caller> {
    if !rustix::process::geteuid().is_root() {
        return None;
    }
    let uid = std::env::var("PKEXEC_UID").ok()?.parse::<u32>().ok()?;
    if !(1000..60000).contains(&uid) {
        return None;
    }
    let passwd = std::fs::read_to_string("/etc/passwd").ok()?; // text-check: not for people (a path)
    passwd.lines().find_map(|line| {
        let f: Vec<&str> = line.split(':').collect();
        if f.len() < 7 || f.get(2)?.parse::<u32>().ok()? != uid {
            return None;
        }
        Some(Caller {
            uid,
            gid: f.get(3)?.parse().ok()?,
            name: (*f.first()?).to_owned(),
            home: PathBuf::from(f.get(5)?),
        })
    })
}

fn gadget() -> PathBuf {
    Path::new(GADGETS).join(GADGET_NAME)
}

fn state(name: &str) -> PathBuf {
    Path::new(RUN_DIR).join(name)
}

/// The device's name for the computer: the device tree's model, or a plain name.
fn product() -> String {
    std::fs::read_to_string("/proc/device-tree/model") // text-check: not for people (a path)
        .ok()
        .map(|m| m.trim_end_matches('\0').trim().to_owned())
        .filter(|m| !m.is_empty() && m.len() <= 64)
        .unwrap_or_else(|| "Kore Ink".into()) // text-check: not for people (a USB product name)
}

fn serial() -> String {
    koreink_usb::serial(&std::fs::read_to_string("/etc/machine-id").unwrap_or_default()) // text-check: not for people (a path)
}

/// Bind the gadget to the device controller, so a computer can see it.
fn bind() -> bool {
    let Some(udc) = koreink_usb::controller() else {
        return false;
    };
    // The person chose what the port does: another gadget holding it lets go, as the
    // distribution's own USB network one does on postmarketOS.
    for other in koreink_usb::others_holding(Path::new(GADGETS), &udc) {
        let _ = std::fs::write(other.join("UDC"), b"\n");
    }
    std::fs::write(gadget().join("UDC"), udc.as_bytes()).is_ok()
}

/// Make the gadget with one function and its own files.
fn make(function: &str, extra: &[(&str, Vec<u8>)]) -> bool {
    let _ = run(&["/sbin/modprobe", "/usr/sbin/modprobe"], &["libcomposite"]); // text-check: not for people (paths and a module)
    // configfs is not mounted on every system at start.
    if !Path::new(GADGETS).exists() {
        let _ = run(&MOUNT, &["-t", "configfs", "none", "/sys/kernel/config"]); // text-check: not for people (a mount)
    }
    let steps = koreink_usb::gadget_steps(&gadget(), &product(), &serial(), function, extra);
    koreink_usb::apply(&steps).is_ok()
}

/// Wait up to `limit` for `path` to be there.
fn wait_for(path: &Path, limit: Duration) -> bool {
    let start = Instant::now();
    while !path.exists() {
        if start.elapsed() > limit {
            return false;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    true
}

/// Start a program in its own process group, and keep its pid to stop it later.
fn spawn(program: &Path, args: &[&str], pid_file: &str) -> bool {
    let Ok(child) = Command::new(program)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .process_group(0)
        .spawn()
    else {
        return false;
    };
    std::fs::write(state(pid_file), child.id().to_string()).is_ok()
}

/// Stop a program [`spawn`] started.
fn stop(pid_file: &str) {
    let path = state(pid_file);
    if let Some(pid) = std::fs::read_to_string(&path)
        .ok()
        .and_then(|p| p.trim().parse::<i32>().ok())
        .and_then(rustix::process::Pid::from_raw)
    {
        let _ = rustix::process::kill_process_group(pid, rustix::process::Signal::TERM);
    }
    let _ = std::fs::remove_file(path);
}

/// Undo whatever was on: the gadget, its programs, the network, and the books' mounts.
fn charge() -> ExitCode {
    unshare_books();
    koreink_usb::remove_gadget(&gadget());
    stop("umtprd.pid");
    stop("other.pid");
    if Path::new(FFS).exists() {
        let _ = run(&UMOUNT, &[FFS]);
        let _ = std::fs::remove_dir(FFS);
    }
    if state("network").exists() {
        let _ = run(&NMCLI, &["connection", "delete", NETWORK_CONNECTION]);
        let _ = std::fs::remove_file(state("network"));
    }
    ExitCode::SUCCESS
}

/// Put the books partition back where it was, after checking its file system.
fn remount_books() {
    let Ok(saved) = std::fs::read_to_string(state("mounts")) else {
        return;
    };
    let mut checked = Vec::new();
    for line in saved.lines() {
        let Some((device, at)) = line.split_once('\t') else {
            continue;
        };
        if !checked.contains(&device) {
            let _ = run(&FSCK, &["-a", device]);
            checked.push(device);
        }
        let _ = run(&MOUNT, &[device, at]);
    }
    let _ = std::fs::remove_file(state("mounts"));
}

/// Where `device` is mounted, from `/proc/self/mountinfo`: its device numbers match.
fn mounts_of(device: &Path) -> Vec<String> {
    let Ok(meta) = std::fs::metadata(device) else {
        return Vec::new();
    };
    let rdev = meta.rdev();
    let want = format!("{}:{}", rustix::fs::major(rdev), rustix::fs::minor(rdev));
    std::fs::read_to_string("/proc/self/mountinfo") // text-check: not for people (a path)
        .unwrap_or_default()
        .lines()
        .filter_map(|l| {
            let f: Vec<&str> = l.split(' ').collect();
            if f.get(2) == Some(&want.as_str()) {
                unescape(f.get(4)?)
            } else {
                None
            }
        })
        .collect()
}

/// mountinfo writes a space as `\040` and the like.
fn unescape(s: &str) -> Option<String> {
    let mut out = Vec::new();
    let b = s.as_bytes();
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'\\' && i + 3 < b.len() {
            let oct = std::str::from_utf8(b.get(i + 1..i + 4)?).ok()?;
            out.push(u8::from_str_radix(oct, 8).ok()?);
            i += 4;
        } else {
            out.push(b[i]);
            i += 1;
        }
    }
    String::from_utf8(out).ok()
}

fn mass_storage() -> ExitCode {
    if koreink_usb::port().books.is_none() {
        return code(9);
    }
    if !make(
        "mass_storage.usb0",
        &[
            ("lun.0/removable", b"1".to_vec()),
            ("lun.0/ro", b"0".to_vec()),
        ],
    ) || !bind()
    {
        charge();
        return code(8);
    }
    ExitCode::SUCCESS
}

fn lun() -> PathBuf {
    gadget().join("functions/mass_storage.usb0/lun.0")
}

/// A computer is there: unmount the books partition, so only the computer writes to it, and
/// put it in the drive.
fn share_books() -> ExitCode {
    let Some(books) = koreink_usb::port().books else {
        return code(9);
    };
    if !lun().exists() {
        return code(2);
    }
    let Ok(device) = books.canonicalize() else {
        return code(8);
    };
    let mut points = mounts_of(&device);
    // Deepest first, so a mount inside another comes off first.
    points.sort_by_key(|p| std::cmp::Reverse(p.len()));
    let mut taken = String::new();
    for at in &points {
        if !run(&UMOUNT, &[at]) {
            let _ = std::fs::write(state("mounts"), &taken);
            remount_books();
            return code(10);
        }
        taken.push_str(&format!("{}\t{at}\n", device.display())); // text-check: not for people (a state file line)
    }
    if std::fs::write(state("mounts"), &taken).is_err()
        || std::fs::write(lun().join("file"), device.to_string_lossy().as_bytes()).is_err()
    {
        remount_books();
        return code(8);
    }
    ExitCode::SUCCESS
}

/// Take the books back from the computer, even if it still holds them, and mount them again.
fn unshare_books() -> ExitCode {
    if lun().exists() {
        let _ = std::fs::write(lun().join("forced_eject"), b"1");
        let _ = std::fs::write(lun().join("file"), b"\n");
    }
    remount_books();
    ExitCode::SUCCESS
}

/// A folder the caller may share: their own, in their home or where their cards are mounted.
fn shareable(who: &Caller, folder: &str) -> Option<(PathBuf, String)> {
    let path = Path::new(folder).canonicalize().ok()?;
    let meta = std::fs::metadata(&path).ok()?;
    let home = who.home.canonicalize().ok()?;
    let inside = path.starts_with(&home)
        || path.starts_with(Path::new("/run/media").join(&who.name))
        || path.starts_with(Path::new("/media").join(&who.name));
    (meta.is_dir() && meta.uid() == who.uid && inside).then(|| {
        let name = path
            .file_name()
            .map_or_else(|| who.name.clone(), |n| n.to_string_lossy().into_owned());
        (path, name)
    })
}

fn mtp(who: &Caller, folders: &[String]) -> ExitCode {
    let Some(umtprd) = first_existing(&UMTPRD) else {
        return code(9);
    };
    let shared: Vec<(PathBuf, String)> = folders.iter().filter_map(|f| shareable(who, f)).collect();
    if shared.is_empty() || shared.len() != folders.len() {
        return code(7);
    }
    let conf = koreink_usb::umtprd_conf(
        &shared,
        who.uid,
        who.gid,
        &product(),
        &serial(),
        Path::new(FFS),
    );
    let conf_path = state("umtprd.conf");
    let ffs_function = format!("ffs.{FFS_NAME}"); // text-check: not for people (a kernel name)
    if std::fs::write(&conf_path, conf).is_err()
        || !make(&ffs_function, &[])
        || std::fs::create_dir_all(FFS).is_err()
        || !run(&MOUNT, &["-t", "functionfs", FFS_NAME, FFS])
        || !spawn(
            Path::new(umtprd),
            &["-conf", &conf_path.to_string_lossy()],
            "umtprd.pid",
        )
        // umtprd writes its descriptors, then the endpoints appear and the gadget can bind.
        || !wait_for(&Path::new(FFS).join("ep1"), Duration::from_secs(5))
        || !bind()
    {
        charge();
        return code(8);
    }
    ExitCode::SUCCESS
}

fn network() -> ExitCode {
    let func = gadget().join("functions/ncm.usb0");
    if !make("ncm.usb0", &[]) || !bind() {
        charge();
        return code(8);
    }
    let ifname = std::fs::read_to_string(func.join("ifname"))
        .map(|s| s.trim().to_owned())
        .unwrap_or_default();
    if ifname.is_empty() || ifname.len() > 15 || !ifname.bytes().all(|b| b.is_ascii_alphanumeric())
    {
        charge();
        return code(8);
    }
    let _ = std::fs::write(state("network"), &ifname);
    let address = format!("{NETWORK_ADDRESS}/24"); // text-check: not for people (an address)
    let shared = first_existing(&NMCLI).is_some() && {
        let _ = run(&NMCLI, &["connection", "delete", NETWORK_CONNECTION]);
        run(
            &NMCLI,
            &[
                "connection",
                "add",
                "type",
                "ethernet",
                "ifname",
                &ifname,
                "con-name",
                NETWORK_CONNECTION,
                "connection.autoconnect",
                "no",
                "ipv4.method",
                "shared",
                "ipv4.addresses",
                &address,
                "ipv6.method",
                "ignore",
            ],
        ) && run(&NMCLI, &["connection", "up", NETWORK_CONNECTION])
    };
    // Without NetworkManager the address is set by hand, and the computer sets its own.
    let by_hand = || {
        run(&IP, &["addr", "add", &address, "dev", &ifname])
            && run(&IP, &["link", "set", &ifname, "up"])
    };
    if !(shared || by_hand()) {
        charge();
        return code(8);
    }
    ExitCode::SUCCESS
}

fn tablet(who: &Caller) -> ExitCode {
    let func = gadget().join("functions/hid.koreink");
    if !make(
        "hid.koreink",
        &[
            ("protocol", b"0".to_vec()),
            ("subclass", b"0".to_vec()),
            ("report_length", REPORT_LENGTH.to_string().into_bytes()),
            ("report_desc", PEN_DESCRIPTOR.to_vec()),
        ],
    ) || !bind()
    {
        charge();
        return code(8);
    }
    // The function's device numbers say which /dev/hidgN it is.
    let want = std::fs::read_to_string(func.join("dev"))
        .map(|s| s.trim().to_owned())
        .unwrap_or_default();
    let found = std::fs::read_dir("/dev").ok().and_then(|entries| {
        entries.flatten().map(|e| e.path()).find(|p| {
            p.file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.starts_with("hidg"))
                && std::fs::metadata(p).is_ok_and(|m| {
                    format!(
                        "{}:{}",
                        rustix::fs::major(m.rdev()),
                        rustix::fs::minor(m.rdev())
                    ) == want
                })
        })
    });
    let Some(dev) = found else {
        charge();
        return code(8);
    };
    let owned = rustix::fs::chown(
        &dev,
        Some(rustix::process::Uid::from_raw(who.uid)),
        Some(rustix::process::Gid::from_raw(who.gid)),
    )
    .is_ok()
        && rustix::fs::chmod(&dev, rustix::fs::Mode::from_raw_mode(0o600)).is_ok();
    if !owned {
        charge();
        return code(8);
    }
    println!("{}", dev.display());
    ExitCode::SUCCESS
}

fn other(name: &str) -> ExitCode {
    let Some(o) = koreink_usb::others().into_iter().find(|o| o.id == name) else {
        return code(9);
    };
    let function = format!("{}.koreink", o.function); // text-check: not for people (a kernel name)
    if !make(&function, &[]) {
        charge();
        return code(8);
    }
    let folder = gadget().to_string_lossy().into_owned();
    if !spawn(&o.program, &[&folder], "other.pid") {
        charge();
        return code(8);
    }
    ExitCode::SUCCESS
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let Some(who) = caller() else {
        return code(7);
    };
    if std::fs::create_dir_all(RUN_DIR).is_err() {
        return code(8);
    }
    let port = koreink_usb::port();
    match args
        .iter()
        .map(String::as_str)
        .collect::<Vec<_>>()
        .as_slice()
    {
        ["charge"] => charge(),
        ["share-books"] => share_books(),
        ["unshare-books"] => unshare_books(),
        ["use", what, rest @ ..] => {
            let Some(f) = Function::parse(what) else {
                return code(2);
            };
            let allowed = match &f {
                Function::Mtp => port.can.iter().any(|c| c == "mtp"),
                Function::MassStorage => port.can.iter().any(|c| c == "mass-storage"),
                Function::Network => port.can.iter().any(|c| c == "network"),
                Function::Tablet | Function::Other(_) | Function::Charge => {
                    koreink_usb::controller().is_some()
                }
            };
            if !allowed {
                return code(9);
            }
            if !rest.is_empty() && f != Function::Mtp {
                return code(2);
            }
            charge();
            match f {
                Function::Mtp => {
                    let folders: Vec<String> = rest.iter().map(|s| (*s).to_owned()).collect();
                    mtp(&who, &folders)
                }
                Function::MassStorage => mass_storage(),
                Function::Network => network(),
                Function::Tablet => tablet(&who),
                Function::Other(n) => other(&n),
                Function::Charge => ExitCode::SUCCESS,
            }
        }
        _ => code(2),
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn mountinfo_spaces() {
        assert_eq!(
            super::unescape("/run/media/dana/MY\\040CARD").as_deref(),
            Some("/run/media/dana/MY CARD")
        );
        assert_eq!(super::unescape("/plain").as_deref(), Some("/plain"));
    }
}
