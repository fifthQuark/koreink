// SPDX-License-Identifier: MIT OR Apache-2.0
//! What the USB port can do with a computer, and the pieces of setting it up that need no root
//! (docs/25 "USB", D113): the choices, the device's data file, the USB gadget's folders in
//! configfs, umtprd's settings and the drawing tablet's HID report.

#![forbid(unsafe_code)]

use std::fmt::Write as _;
use std::path::{Path, PathBuf};

/// configfs's USB gadget folder.
pub const GADGETS: &str = "/sys/kernel/config/usb_gadget"; // text-check: not for people (a path)
/// Kore Ink's gadget in it.
pub const GADGET_NAME: &str = "koreink"; // text-check: not for people (a folder name)
/// USB device controllers.
pub const UDC_CLASS: &str = "/sys/class/udc"; // text-check: not for people (a path)
/// Device data files, matched on the device tree's `compatible`.
pub const DEVICE_DIR: &str = "/usr/share/koreink/devices"; // text-check: not for people (a path)
/// What packages add to Settings > USB > Other. Only root-owned files count.
pub const OTHER_DIR: &str = "/usr/share/koreink/usb"; // text-check: not for people (a path)
/// Where the helper keeps what it must undo: mounts it took away, programs it started.
pub const RUN_DIR: &str = "/run/koreink-usb"; // text-check: not for people (a path)
/// The device's address on USB Network.
pub const NETWORK_ADDRESS: &str = "10.55.0.1"; // text-check: not for people (an address)
/// The NetworkManager connection for USB Network.
pub const NETWORK_CONNECTION: &str = "koreink-usb"; // text-check: not for people (a name)

/// What the port does when a computer is at the other end.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Function {
    /// The computer browses the books folders and cards; the device stays in use.
    Mtp,
    /// The computer gets the books partition as a drive.
    MassStorage,
    /// A small network over the cable (NCM).
    Network,
    /// The pen draws on the computer (HID).
    Tablet,
    /// A choice a package added, by its file's name.
    Other(String),
    /// Nothing but power.
    Charge,
}

impl Function {
    /// Read a name from the command line or `shell.toml`.
    pub fn parse(text: &str) -> Option<Function> {
        Some(match text {
            "mtp" => Function::Mtp,
            "mass-storage" => Function::MassStorage,
            "network" => Function::Network,
            "tablet" => Function::Tablet,
            "charge" => Function::Charge,
            _ => {
                let name = text.strip_prefix("other:")?;
                if !valid_name(name) {
                    return None;
                }
                Function::Other(name.to_owned())
            }
        })
    }

    /// The name in the settings file and on the command line.
    pub fn name(&self) -> String {
        match self {
            Function::Mtp => "mtp".into(),
            Function::MassStorage => "mass-storage".into(),
            Function::Network => "network".into(),
            Function::Tablet => "tablet".into(),
            Function::Charge => "charge".into(),
            Function::Other(n) => format!("other:{n}"), // text-check: not for people (a key)
        }
    }
}

/// A name made of lowercase letters, digits and `-`, as Other's file names are.
pub fn valid_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 64
        && name
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
        && !name.starts_with('-')
}

/// What this device's data file says about its port.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Port {
    /// From `mtp`, `mass-storage` and `network`. Empty: no USB section.
    pub can: Vec<String>,
    /// The books partition or file that USB Mass Storage shares.
    pub books: Option<PathBuf>,
}

/// Read a device data file's `[usb]` table, if `compatible` matches one of the machine's.
pub fn parse_port(text: &str, machine: &[String]) -> Option<Port> {
    let doc: toml_edit::Document<String> = text.parse().ok()?;
    let compatible = doc.get("compatible")?.as_str()?;
    if !machine.iter().any(|m| m == compatible) {
        return None;
    }
    let usb = doc.get("usb")?.as_table()?;
    let can = usb
        .get("can")
        .and_then(toml_edit::Item::as_array)
        .map(|a| {
            a.iter()
                .filter_map(|v| v.as_str())
                .filter(|v| ["mtp", "mass-storage", "network"].contains(v))
                .map(str::to_owned)
                .collect()
        })
        .unwrap_or_default();
    let books = usb
        .get("books")
        .and_then(toml_edit::Item::as_str)
        .map(PathBuf::from)
        .filter(|p| p.is_absolute());
    Some(Port { can, books })
}

/// The device tree's `compatible` strings, most specific first.
pub fn machine() -> Vec<String> {
    std::fs::read("/proc/device-tree/compatible") // text-check: not for people (a path)
        .map(|b| {
            b.split(|&c| c == 0)
                .filter(|s| !s.is_empty())
                .map(|s| String::from_utf8_lossy(s).into_owned())
                .collect()
        })
        .unwrap_or_default()
}

/// This device's port, from [`DEVICE_DIR`].
pub fn port() -> Port {
    let machine = machine();
    let Ok(entries) = std::fs::read_dir(DEVICE_DIR) else {
        return Port::default();
    };
    let mut paths: Vec<PathBuf> = entries.flatten().map(|e| e.path()).collect();
    paths.sort();
    paths
        .iter()
        .filter(|p| p.extension().is_some_and(|e| e == "toml"))
        .filter_map(|p| std::fs::read_to_string(p).ok())
        .find_map(|t| parse_port(&t, &machine))
        .unwrap_or_else(|| {
            from_kernel(
                controller().is_some(),
                ["/usr/sbin/umtprd", "/usr/bin/umtprd"] // text-check: not for people (paths)
                    .iter()
                    .any(|p| Path::new(p).exists()),
            )
        })
}

/// A port no data file describes: what its controller can do with what is installed. MTP needs
/// umtprd; USB Network needs only the kernel. USB Mass Storage needs a books partition, which only
/// a data file names.
pub fn from_kernel(controller: bool, umtprd: bool) -> Port {
    if !controller {
        return Port::default();
    }
    let mut can = Vec::new();
    if umtprd {
        can.push("mtp".to_owned()); // text-check: not for people (a name)
    }
    can.push("network".to_owned()); // text-check: not for people (a name)
    Port { can, books: None }
}

/// The first USB device controller, which the gadget is bound to.
pub fn controller() -> Option<String> {
    let mut names: Vec<String> = std::fs::read_dir(UDC_CLASS)
        .ok()?
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names.into_iter().next()
}

/// The controller's state: `configured` once a computer has set the gadget up.
pub fn controller_state() -> Option<String> {
    let udc = controller()?;
    std::fs::read_to_string(Path::new(UDC_CLASS).join(udc).join("state"))
        .ok()
        .map(|s| s.trim().to_owned())
}

/// What the port does now, read from the gadget the helper made under [`GADGETS`]: Settings shows
/// this, not only what was last chosen, so a choice that did not take is never shown as on.
pub fn in_effect() -> Function {
    in_effect_at(&Path::new(GADGETS).join(GADGET_NAME), &others())
}

/// [`in_effect`] for the gadget folder `gadget`. No gadget, or one bound to no controller, is
/// Charge Only.
pub fn in_effect_at(gadget: &Path, others: &[Other]) -> Function {
    let bound = std::fs::read_to_string(gadget.join("UDC"))
        .is_ok_and(|udc| !udc.trim().is_empty());
    if !bound {
        return Function::Charge;
    }
    let Ok(entries) = std::fs::read_dir(gadget.join("configs/c.1")) else {
        return Function::Charge;
    };
    // The helper links one function into the configuration; its folder name says which.
    let linked: Vec<String> = entries
        .flatten()
        .filter(|e| e.file_type().is_ok_and(|t| t.is_symlink()))
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    let found = linked.iter().find_map(|name| {
        Some(match name.as_str() {
            "hid.koreink" => Function::Tablet, // text-check: not for people (kernel names)
            "ffs.koreink" => Function::Mtp,    // text-check: not for people (kernel names)
            "mass_storage.usb0" => Function::MassStorage, // text-check: not for people (kernel names)
            "ncm.usb0" => Function::Network, // text-check: not for people (kernel names)
            other => {
                let kind = other.strip_suffix(".koreink")?;
                let o = others.iter().find(|o| o.function == kind)?;
                Function::Other(o.id.clone())
            }
        })
    });
    found.unwrap_or(Function::Charge)
}

/// A choice in Settings > USB > Other, from a root-owned file in [`OTHER_DIR`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Other {
    /// The file's name without `.toml`.
    pub id: String,
    /// Names by language tag; `en` is the fallback.
    pub names: Vec<(String, String)>,
    /// The kernel gadget function, such as `acm` or `ffs`.
    pub function: String,
    /// The program run as root once the function is made, with the gadget's folder.
    pub program: PathBuf,
}

/// Gadget functions an Other file may ask for.
pub const OTHER_FUNCTIONS: [&str; 6] = ["acm", "ecm", "ncm", "rndis", "ffs", "hid"]; // text-check: not for people (kernel names)

/// Read an Other file.
pub fn parse_other(id: &str, text: &str) -> Option<Other> {
    if !valid_name(id) {
        return None;
    }
    let doc: toml_edit::Document<String> = text.parse().ok()?;
    let function = doc.get("function")?.as_str()?.to_owned();
    if !OTHER_FUNCTIONS.contains(&function.as_str()) {
        return None;
    }
    let program = PathBuf::from(doc.get("program")?.as_str()?);
    if !program.is_absolute() {
        return None;
    }
    let names: Vec<(String, String)> = doc
        .get("name")?
        .as_table()?
        .iter()
        .filter_map(|(k, v)| Some((k.to_owned(), v.as_str()?.to_owned())))
        .filter(|(_, v)| !v.is_empty() && v.len() <= 80 && !v.chars().any(char::is_control))
        .collect();
    names.iter().any(|(k, _)| k == "en").then_some(Other {
        id: id.to_owned(),
        names,
        function,
        program,
    })
}

/// The Other files a package installed. Only files and programs owned by root and writable by
/// nobody else count, so a person or a plugin cannot give the helper something to run.
pub fn others() -> Vec<Other> {
    let Ok(entries) = std::fs::read_dir(OTHER_DIR) else {
        return Vec::new();
    };
    let mut found: Vec<Other> = entries
        .flatten()
        .filter_map(|e| {
            let path = e.path();
            let id = path
                .file_name()?
                .to_str()?
                .strip_suffix(".toml")?
                .to_owned();
            if !root_only(&path) {
                return None;
            }
            let other = parse_other(&id, &std::fs::read_to_string(&path).ok()?)?;
            root_only(&other.program).then_some(other)
        })
        .collect();
    found.sort_by(|a, b| a.id.cmp(&b.id));
    found
}

/// Owned by root, not a link, and writable by nobody else, and so are its folders.
fn root_only(path: &Path) -> bool {
    use std::os::unix::fs::MetadataExt as _;
    let mut at = Some(path);
    let mut first = true;
    while let Some(p) = at {
        let Ok(m) = std::fs::symlink_metadata(p) else {
            return false;
        };
        if m.uid() != 0 || m.mode() & 0o022 != 0 || (first && m.file_type().is_symlink()) {
            return false;
        }
        first = false;
        at = p.parent().filter(|p| !p.as_os_str().is_empty());
    }
    true
}

/// One step in making the gadget.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Step {
    /// Make a folder (configfs makes its files).
    Dir(PathBuf),
    /// Write a file.
    Write(PathBuf, Vec<u8>),
    /// Link a function into the configuration.
    Link { function: PathBuf, at: PathBuf },
}

/// The gadget's serial number: the first 16 hex digits of the machine id, or zeros.
pub fn serial(machine_id: &str) -> String {
    let hex: String = machine_id
        .chars()
        .filter(char::is_ascii_hexdigit)
        .take(16)
        .collect();
    if hex.len() == 16 {
        hex
    } else {
        "0000000000000000".into() // text-check: not for people (a serial number)
    }
}

/// The steps that make Kore Ink's gadget with `function` (the kernel's name and instance, such
/// as `ncm.usb0`), under `gadget`. `extra` are the function's own files, relative to its folder.
pub fn gadget_steps(
    gadget: &Path,
    product: &str,
    serial: &str,
    function: &str,
    extra: &[(&str, Vec<u8>)],
) -> Vec<Step> {
    let strings = gadget.join("strings/0x409");
    let config = gadget.join("configs/c.1");
    let func = gadget.join("functions").join(function);
    let mut steps = vec![
        Step::Dir(gadget.to_owned()),
        // The Linux Foundation's composite gadget ids, as most Linux gadgets use.
        Step::Write(gadget.join("idVendor"), b"0x1d6b".to_vec()),
        Step::Write(gadget.join("idProduct"), b"0x0104".to_vec()),
        Step::Write(gadget.join("bcdUSB"), b"0x0200".to_vec()),
        Step::Dir(strings.clone()),
        Step::Write(strings.join("manufacturer"), b"Kore Ink".to_vec()),
        Step::Write(strings.join("product"), product.as_bytes().to_vec()),
        Step::Write(strings.join("serialnumber"), serial.as_bytes().to_vec()),
        Step::Dir(config.clone()),
        Step::Dir(config.join("strings/0x409")),
        Step::Write(
            config.join("strings/0x409/configuration"),
            function.as_bytes().to_vec(),
        ),
        Step::Write(config.join("MaxPower"), b"500".to_vec()),
        Step::Dir(func.clone()),
    ];
    for (name, bytes) in extra {
        let path = func.join(name);
        if let Some(parent) = path.parent()
            && parent != func
        {
            steps.push(Step::Dir(parent.to_owned()));
        }
        steps.push(Step::Write(path, bytes.clone()));
    }
    steps.push(Step::Link {
        function: func,
        at: config.join(function),
    });
    steps
}

/// Carry out `steps`. Folders that are there already are fine.
pub fn apply(steps: &[Step]) -> std::io::Result<()> {
    for step in steps {
        match step {
            Step::Dir(p) => match std::fs::create_dir(p) {
                Err(e) if e.kind() != std::io::ErrorKind::AlreadyExists => return Err(e),
                _ => {}
            },
            Step::Write(p, bytes) => std::fs::write(p, bytes)?,
            Step::Link { function, at } => match std::os::unix::fs::symlink(function, at) {
                Err(e) if e.kind() != std::io::ErrorKind::AlreadyExists => return Err(e),
                _ => {}
            },
        }
    }
    Ok(())
}

/// Take the gadget apart, the reverse of [`gadget_steps`]: unbind it, unlink and remove the
/// functions, then the folders. Missing pieces are fine.
pub fn remove_gadget(gadget: &Path) {
    if !gadget.exists() {
        return;
    }
    let _ = std::fs::write(gadget.join("UDC"), b"\n");
    let config = gadget.join("configs/c.1");
    if let Ok(entries) = std::fs::read_dir(&config) {
        for e in entries.flatten() {
            if e.file_type().is_ok_and(|t| t.is_symlink()) {
                let _ = std::fs::remove_file(e.path());
            }
        }
    }
    let _ = std::fs::remove_dir(config.join("strings/0x409"));
    let _ = std::fs::remove_dir(&config);
    if let Ok(entries) = std::fs::read_dir(gadget.join("functions")) {
        for e in entries.flatten() {
            let _ = std::fs::remove_dir(e.path());
        }
    }
    let _ = std::fs::remove_dir(gadget.join("strings/0x409"));
    let _ = std::fs::remove_dir(gadget);
}

/// umtprd's settings: each folder as a storage, read and written as the person, and the
/// device's names (docs/25 "MTP"). Names are quoted; a `"` in one becomes `'`.
pub fn umtprd_conf(
    folders: &[(PathBuf, String)],
    uid: u32,
    gid: u32,
    product: &str,
    serial: &str,
    ffs: &Path,
) -> String {
    let q = |s: &str| s.replace(['"', '\n', '\r'], "'");
    let mut c = String::new();
    let _ = writeln!(c, "loop_on_disconnect 1"); // text-check: not for people (umtprd settings)
    let _ = writeln!(c, "default_uid {uid}"); // text-check: not for people (umtprd settings)
    let _ = writeln!(c, "default_gid {gid}"); // text-check: not for people (umtprd settings)
    let _ = writeln!(c, "umask 022"); // text-check: not for people (umtprd settings)
    for (path, name) in folders.iter().take(16) {
        let _ = writeln!(
            c,
            // text-check: not for people (umtprd settings)
            "storage \"{}\" \"{}\" \"rw,uid={uid},gid={gid}\"",
            q(&path.to_string_lossy()),
            q(name)
        );
    }
    let _ = writeln!(c, "manufacturer \"Kore Ink\""); // text-check: not for people (umtprd settings)
    let _ = writeln!(c, "product \"{}\"", q(product)); // text-check: not for people (umtprd settings)
    let _ = writeln!(c, "serial \"{}\"", q(serial)); // text-check: not for people (umtprd settings)
    let _ = writeln!(c, "firmware_version \"{}\"", env!("CARGO_PKG_VERSION")); // text-check: not for people (umtprd settings)
    let _ = writeln!(c, "interface \"MTP\""); // text-check: not for people (umtprd settings)
    let _ = writeln!(c, "mtp_extensions \"\""); // text-check: not for people (umtprd settings)
    let _ = writeln!(c, "perceived_device_type 0x5"); // text-check: not for people (umtprd settings)
    let _ = writeln!(c, "usb_vendor_id 0x1D6B"); // text-check: not for people (umtprd settings)
    let _ = writeln!(c, "usb_product_id 0x0104"); // text-check: not for people (umtprd settings)
    let _ = writeln!(c, "usb_class 0x6"); // text-check: not for people (umtprd settings)
    let _ = writeln!(c, "usb_subclass 0x1"); // text-check: not for people (umtprd settings)
    let _ = writeln!(c, "usb_protocol 0x1"); // text-check: not for people (umtprd settings)
    let _ = writeln!(c, "usb_functionfs_mode 0x1"); // text-check: not for people (umtprd settings)
    let ffs = ffs.to_string_lossy();
    for (key, ep) in [
        ("usb_dev_path", "ep0"),
        ("usb_epin_path", "ep1"),
        ("usb_epout_path", "ep2"),
        ("usb_epint_path", "ep3"),
    ] {
        let _ = writeln!(c, "{key} \"{ffs}/{ep}\"");
    }
    let _ = writeln!(c, "usb_max_packet_size 0x200"); // text-check: not for people (umtprd settings)
    let _ = writeln!(c, "sync_when_close 0x1"); // text-check: not for people (umtprd settings)
    c
}

/// The drawing tablet's pen reports: their largest position and pressure.
pub const TABLET_MAX: u16 = 32767;
/// The largest pressure in a report.
pub const PRESSURE_MAX: u16 = 4095;
/// Bytes in one report.
pub const REPORT_LENGTH: usize = 8;

/// A HID report descriptor for one pen: tip, barrel button and in range, then x, y and tip
/// pressure. Written for Kore Ink from the HID usage tables (Digitizer page 0x0D), which Linux,
/// macOS and Windows read without drivers.
pub const PEN_DESCRIPTOR: [u8; 60] = [
    0x05, 0x0D, // Usage Page (Digitizers)
    0x09, 0x02, // Usage (Pen)
    0xA1, 0x01, // Collection (Application)
    0x85, 0x01, //   Report ID (1)
    0x09, 0x20, //   Usage (Stylus)
    0xA1, 0x00, //   Collection (Physical)
    0x09, 0x42, //     Usage (Tip Switch)
    0x09, 0x44, //     Usage (Barrel Switch)
    0x09, 0x32, //     Usage (In Range)
    0x15, 0x00, //     Logical Minimum (0)
    0x25, 0x01, //     Logical Maximum (1)
    0x75, 0x01, //     Report Size (1)
    0x95, 0x03, //     Report Count (3)
    0x81, 0x02, //     Input (Data, Variable, Absolute)
    0x95, 0x05, //     Report Count (5)
    0x81, 0x03, //     Input (Constant): padding
    0x05, 0x01, //     Usage Page (Generic Desktop)
    0x26, 0xFF, 0x7F, // Logical Maximum (32767)
    0x75, 0x10, //     Report Size (16)
    0x95, 0x01, //     Report Count (1)
    0x09, 0x30, //     Usage (X)
    0x81, 0x02, //     Input (Data, Variable, Absolute)
    0x09, 0x31, //     Usage (Y)
    0x81, 0x02, //     Input (Data, Variable, Absolute)
    0x05, 0x0D, //     Usage Page (Digitizers)
    0x26, 0xFF, 0x0F, // Logical Maximum (4095)
    0x09, 0x30, //     Usage (Tip Pressure)
    0x81, 0x02, //     Input (Data, Variable, Absolute)
    0xC0, //   End Collection
    0xC0, // End Collection
];

/// One pen report. `x` and `y` are 0 to 1 across the computer's screen; `pressure` 0 to 1.
pub fn pen_report(
    x: f64,
    y: f64,
    pressure: f64,
    tip: bool,
    barrel: bool,
    in_range: bool,
) -> [u8; REPORT_LENGTH] {
    let scale = |v: f64, max: u16| -> u16 {
        let v = if v.is_finite() {
            v.clamp(0.0, 1.0)
        } else {
            0.0
        };
        // In range by the clamp, so the cast keeps the value.
        (v * f64::from(max)).round() as u16
    };
    let [xl, xh] = scale(x, TABLET_MAX).to_le_bytes();
    let [yl, yh] = scale(y, TABLET_MAX).to_le_bytes();
    let [pl, ph] = scale(if tip { pressure } else { 0.0 }, PRESSURE_MAX).to_le_bytes();
    let bits = u8::from(tip) | (u8::from(barrel) << 1) | (u8::from(in_range) << 2);
    [1, bits, xl, xh, yl, yh, pl, ph]
}

/// Map a point on the device's page, 0 to 1 each way, to the computer's screen, which is
/// `ratio` wide for each unit of height and drawn as large as fits, centered. `None` outside.
pub fn tablet_point(x: f64, y: f64, page_ratio: f64, ratio: f64) -> Option<(f64, f64)> {
    if !(page_ratio > 0.0 && ratio > 0.0) {
        return None;
    }
    let (w, h) = if ratio > page_ratio {
        (1.0, page_ratio / ratio)
    } else {
        (ratio / page_ratio, 1.0)
    };
    let (left, top) = ((1.0 - w) / 2.0, (1.0 - h) / 2.0);
    let (u, v) = ((x - left) / w, (y - top) / h);
    ((0.0..=1.0).contains(&u) && (0.0..=1.0).contains(&v)).then_some((u, v))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_port_with_no_data_file_offers_what_it_can() {
        assert_eq!(from_kernel(false, true), Port::default(), "no controller: no USB");
        assert_eq!(from_kernel(true, true).can, ["mtp", "network"]);
        assert_eq!(from_kernel(true, false).can, ["network"], "MTP needs umtprd");
        assert_eq!(from_kernel(true, true).books, None);
    }

    #[test]
    fn what_is_on_comes_from_the_gadget() {
        let dir = std::env::temp_dir().join(format!("koreink-usb-on-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let config = dir.join("configs/c.1");
        std::fs::create_dir_all(&config).unwrap();
        let other = Other {
            id: "serial".into(),
            names: Vec::new(),
            function: "acm".into(),
            program: PathBuf::from("/bin/true"),
        };
        // No controller bound: only charging, whatever is linked.
        assert_eq!(in_effect_at(&dir, &[]), Function::Charge);
        std::fs::write(dir.join("UDC"), "\n").unwrap();
        assert_eq!(in_effect_at(&dir, &[]), Function::Charge);
        std::fs::write(dir.join("UDC"), "fe800000.usb\n").unwrap();
        assert_eq!(in_effect_at(&dir, &[]), Function::Charge, "nothing linked");
        for (name, f) in [
            ("hid.koreink", Function::Tablet),
            ("ffs.koreink", Function::Mtp),
            ("mass_storage.usb0", Function::MassStorage),
            ("ncm.usb0", Function::Network),
            ("acm.koreink", Function::Other("serial".into())),
        ] {
            let link = config.join(name);
            std::os::unix::fs::symlink(&dir, &link).unwrap();
            assert_eq!(in_effect_at(&dir, std::slice::from_ref(&other)), f, "{name}");
            std::fs::remove_file(&link).unwrap();
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn functions_read_back() {
        for f in [
            Function::Mtp,
            Function::MassStorage,
            Function::Network,
            Function::Tablet,
            Function::Charge,
            Function::Other("serial-console".into()),
        ] {
            assert_eq!(Function::parse(&f.name()), Some(f));
        }
        assert_eq!(Function::parse("other:../x"), None);
        assert_eq!(Function::parse("other:"), None);
        assert_eq!(Function::parse("adb"), None);
    }

    #[test]
    fn port_matches_the_machine() {
        let file = "compatible = \"onyx,gocolor7-gen2\"\n[usb]\ncan = [\"mtp\", \"network\", \"telnet\"]\nbooks = \"/dev/disk/by-partlabel/books\"\n";
        let me = vec![
            "onyx,gocolor7-gen2".to_owned(),
            "rockchip,rk3566".to_owned(),
        ];
        let port = parse_port(file, &me).unwrap();
        assert_eq!(port.can, vec!["mtp", "network"]);
        assert_eq!(
            port.books.as_deref(),
            Some(Path::new("/dev/disk/by-partlabel/books"))
        );
        assert_eq!(parse_port(file, &["pine64,pinenote".into()]), None);
        let relative = "compatible = \"a\"\n[usb]\ncan = []\nbooks = \"books.img\"\n";
        assert_eq!(parse_port(relative, &["a".into()]).unwrap().books, None);
    }

    #[test]
    fn others_need_a_known_function_and_english() {
        let ok = "function = \"acm\"\nprogram = \"/usr/lib/x/start\"\n[name]\nen = \"Serial Console\"\nhe = \"מסוף טורי\"\n";
        let o = parse_other("serial-console", ok).unwrap();
        assert_eq!(o.function, "acm");
        assert_eq!(o.names.len(), 2);
        assert_eq!(parse_other("Bad Name", ok), None);
        assert_eq!(parse_other("x", &ok.replace("acm", "mass_storage")), None);
        assert_eq!(
            parse_other("x", &ok.replace("/usr/lib/x/start", "start")),
            None
        );
        assert_eq!(parse_other("x", &ok.replace("en = ", "fr = ")), None);
    }

    #[test]
    fn gadget_is_made_and_taken_apart() {
        let dir = std::env::temp_dir().join(format!("koreink-usb-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let gadget = dir.join("koreink");
        let steps = gadget_steps(
            &gadget,
            "Go Color 7",
            &serial("0123456789abcdef0123"),
            "ncm.usb0",
            &[("os_desc/x", b"1".to_vec())],
        );
        // configfs makes a gadget's and a configuration's own folders; a plain folder needs them.
        for step in &steps {
            apply(std::slice::from_ref(step)).unwrap();
            if let Step::Dir(d) = step {
                let auto: &[&str] = if *d == gadget {
                    &["strings", "configs", "functions"]
                } else if d.ends_with("c.1") {
                    &["strings"]
                } else {
                    &[]
                };
                for a in auto {
                    std::fs::create_dir_all(d.join(a)).unwrap();
                }
            }
        }
        assert_eq!(
            std::fs::read_to_string(gadget.join("strings/0x409/serialnumber")).unwrap(),
            "0123456789abcdef"
        );
        assert!(gadget.join("configs/c.1/ncm.usb0").is_symlink());
        assert!(gadget.join("functions/ncm.usb0/os_desc/x").exists());
        // configfs removes its own files; a plain folder needs them gone first.
        for f in [
            "idVendor",
            "idProduct",
            "bcdUSB",
            "UDC",
            "strings/0x409/manufacturer",
            "strings/0x409/product",
            "strings/0x409/serialnumber",
            "configs/c.1/MaxPower",
            "configs/c.1/strings/0x409/configuration",
        ] {
            let _ = std::fs::remove_file(gadget.join(f));
        }
        std::fs::remove_dir_all(gadget.join("functions/ncm.usb0")).unwrap();
        std::fs::create_dir(gadget.join("functions/ncm.usb0")).unwrap();
        remove_gadget(&gadget);
        assert!(!gadget.join("configs/c.1/ncm.usb0").exists());
        assert!(!gadget.join("configs/c.1/strings/0x409").exists());
        assert!(!gadget.join("functions/ncm.usb0").exists());
        assert!(!gadget.join("strings/0x409").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn serial_falls_back() {
        assert_eq!(serial("short"), "0000000000000000");
    }

    #[test]
    fn umtprd_serves_only_the_folders_given() {
        let c = umtprd_conf(
            &[
                (PathBuf::from("/home/dana/Books"), "Books".into()),
                (PathBuf::from("/run/media/dana/CARD"), "Card \"A\"".into()),
            ],
            1000,
            1000,
            "Go Color 7",
            "0123",
            Path::new("/dev/ffs-koreink"),
        );
        assert_eq!(c.matches("storage ").count(), 2);
        assert!(
            c.contains("storage \"/run/media/dana/CARD\" \"Card 'A'\" \"rw,uid=1000,gid=1000\"")
        );
        assert!(c.contains("usb_dev_path \"/dev/ffs-koreink/ep0\""));
        assert!(!c.contains("external_symlinks"));
    }

    #[test]
    fn pen_reports_and_mapping() {
        let r = pen_report(1.0, 0.0, 0.5, true, false, true);
        assert_eq!(r, [1, 0b101, 0xFF, 0x7F, 0, 0, 0x00, 0x08]);
        assert_eq!(pen_report(f64::NAN, 2.0, 1.0, false, true, true)[1], 0b110);
        assert_eq!(pen_report(0.0, 0.0, 1.0, false, false, false)[6..], [0, 0]);
        // A 3:4 page and a 16:9 screen: the screen's shape is a band across the middle.
        let page = 3.0 / 4.0;
        let screen = 16.0 / 9.0;
        assert_eq!(tablet_point(0.5, 0.1, page, screen), None);
        let (u, v) = tablet_point(0.0, 0.5, page, screen).unwrap();
        assert!(u.abs() < 1e-9 && (v - 0.5).abs() < 1e-9);
        assert_eq!(tablet_point(0.5, 0.5, 0.0, screen), None);
    }

    #[test]
    fn descriptor_collections_close() {
        let opens = PEN_DESCRIPTOR.windows(2).filter(|w| w[0] == 0xA1).count();
        let closes = PEN_DESCRIPTOR.iter().filter(|&&b| b == 0xC0).count();
        assert_eq!((opens, closes), (2, 2));
    }
}
