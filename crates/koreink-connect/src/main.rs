// SPDX-License-Identifier: MIT OR Apache-2.0
//! `koreink-connect`: phones and computers over the KDE Connect protocol (docs/22), one per
//! person, started by the shell while Settings > Phones and Computers is on. It has no window:
//! the shell draws every page and talks to it over `$XDG_RUNTIME_DIR/koreink-connect.sock`, one
//! JSON object per line.
//!
//! ```text
//! koreink-connect --name NAME [--data DIR] [--socket PATH]
//! ```
//!
//! From the shell: `refresh`, `pair`, `accept`, `decline`, `unpair`, `ping` (with `id`),
//! `locked` and `battery` (with their values), `add` (with `address`), `folders` (with `books`
//! and `other`), and `send-file`, `send-url`, `send-text` (with `id` and `path`, `url` or
//! `text`). To the shell: `devices`, `pair-request`, `pair-waiting`, `pair-ended`, `ping`,
//! `battery-low`, `share-url`, `share-text`, `share-refused-locked`, and for files `receiving`,
//! `sending`, `progress`, `received`, `sent` and `failed`.
//!
//! It stops when the shell's connection closes. No timers: it announces itself when it starts and on `refresh`, and otherwise waits for a
//! packet. It never acts for a device that is not paired, apart from pairing.

#![forbid(unsafe_code)]

use std::cell::RefCell;
use std::collections::HashMap;
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use koreink_connect::phone::{self, CallEvent};
use koreink_connect::{Identity, Known, Packet, Pair, Payload, Share, Store, kind};
use rustls::DigitallySignedStruct;
use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
use rustls::crypto::CryptoProvider;
use rustls::pki_types::{CertificateDer, PrivateKeyDer, PrivatePkcs8KeyDer, ServerName, UnixTime};
use rustls::server::danger::{ClientCertVerified, ClientCertVerifier};
use serde_json::{Value, json};
use tokio::io::{AsyncBufRead, AsyncBufReadExt, AsyncRead, AsyncWrite, AsyncWriteExt, BufReader};
use tokio::net::{TcpListener, TcpStream, UdpSocket, UnixListener};
use tokio::sync::mpsc::{UnboundedSender, unbounded_channel};

/// How long a handshake may take.
const HANDSHAKE: Duration = Duration::from_secs(10);

fn now_secs() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX))
}

/// Read one line of at most `MAX_LINE` bytes; `None` at the end or past the limit.
async fn read_line<R: AsyncBufRead + Unpin>(r: &mut R) -> Option<Vec<u8>> {
    let mut buf = Vec::new();
    loop {
        let chunk = r.fill_buf().await.ok()?;
        if chunk.is_empty() {
            return None;
        }
        if let Some(i) = chunk.iter().position(|&b| b == b'\n') {
            buf.extend_from_slice(&chunk[..i]);
            r.consume(i + 1);
            return Some(buf);
        }
        let n = chunk.len();
        buf.extend_from_slice(chunk);
        r.consume(n);
        if buf.len() > koreink_connect::MAX_LINE {
            return None;
        }
    }
}

/// Accepts any certificate: a paired device is known by its certificate, which is compared
/// after the handshake (docs/22 "Keys"). Signatures are still checked, so the other side holds
/// the certificate's key.
#[derive(Debug)]
struct AnyCert(Arc<CryptoProvider>);

impl ServerCertVerifier for AnyCert {
    fn verify_server_cert(
        &self,
        _end: &CertificateDer<'_>,
        _intermediates: &[CertificateDer<'_>],
        _name: &ServerName<'_>,
        _ocsp: &[u8],
        _now: UnixTime,
    ) -> Result<ServerCertVerified, rustls::Error> {
        Ok(ServerCertVerified::assertion())
    }
    fn verify_tls12_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        rustls::crypto::verify_tls12_signature(
            message,
            cert,
            dss,
            &self.0.signature_verification_algorithms,
        )
    }
    fn verify_tls13_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        rustls::crypto::verify_tls13_signature(
            message,
            cert,
            dss,
            &self.0.signature_verification_algorithms,
        )
    }
    fn supported_verify_schemes(&self) -> Vec<rustls::SignatureScheme> {
        self.0.signature_verification_algorithms.supported_schemes()
    }
}

impl ClientCertVerifier for AnyCert {
    fn root_hint_subjects(&self) -> &[rustls::DistinguishedName] {
        &[]
    }
    fn verify_client_cert(
        &self,
        _end: &CertificateDer<'_>,
        _intermediates: &[CertificateDer<'_>],
        _now: UnixTime,
    ) -> Result<ClientCertVerified, rustls::Error> {
        Ok(ClientCertVerified::assertion())
    }
    fn verify_tls12_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        ServerCertVerifier::verify_tls12_signature(self, message, cert, dss)
    }
    fn verify_tls13_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        ServerCertVerifier::verify_tls13_signature(self, message, cert, dss)
    }
    fn supported_verify_schemes(&self) -> Vec<rustls::SignatureScheme> {
        ServerCertVerifier::supported_verify_schemes(self)
    }
}

/// This device: its ID, certificate and key, made the first time.
struct Me {
    id: String,
    name: String,
    /// "tablet", or what `--type` says, for tests.
    device_type: String,
    cert: Vec<u8>,
    key: Vec<u8>,
}

fn load_or_make(dir: &Path, name: &str, device_type: &str) -> Option<Me> {
    use std::os::unix::fs::PermissionsExt as _;
    std::fs::create_dir_all(dir).ok()?;
    let _ = std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700));
    let (id_p, cert_p, key_p) = (dir.join("id"), dir.join("cert.der"), dir.join("key.der"));
    if let (Ok(id), Ok(cert), Ok(key)) = (
        std::fs::read_to_string(&id_p),
        std::fs::read(&cert_p),
        std::fs::read(&key_p),
    ) && koreink_connect::valid_device_id(id.trim())
    {
        return Some(Me {
            id: id.trim().to_owned(),
            name: name.to_owned(),
            device_type: device_type.to_owned(),
            cert,
            key,
        });
    }
    let mut raw = [0u8; 16];
    rustix::rand::getrandom(&mut raw, rustix::rand::GetRandomFlags::empty()).ok()?;
    let id: String = raw.iter().map(|b| format!("{b:02x}")).collect(); // text-check: not for people (hex)
    let key = rcgen::KeyPair::generate_for(&rcgen::PKCS_ECDSA_P384_SHA384).ok()?;
    let mut params = rcgen::CertificateParams::default();
    let mut dn = rcgen::DistinguishedName::new();
    dn.push(rcgen::DnType::CommonName, id.clone());
    dn.push(rcgen::DnType::OrganizationName, "KDE"); // text-check: not for people (as KDE names it)
    dn.push(rcgen::DnType::OrganizationalUnitName, "KDE Connect"); // text-check: not for people (as KDE names it)
    params.distinguished_name = dn;
    let cert = params.self_signed(&key).ok()?;
    let write = |p: &Path, b: &[u8]| -> Option<()> {
        std::fs::write(p, b).ok()?;
        std::fs::set_permissions(p, std::fs::Permissions::from_mode(0o600)).ok()
    };
    write(&key_p, &key.serialize_der())?;
    write(&cert_p, cert.der())?;
    write(&id_p, id.as_bytes())?;
    Some(Me {
        id,
        name: name.to_owned(),
        device_type: device_type.to_owned(),
        cert: cert.der().to_vec(),
        key: key.serialize_der(),
    })
}

/// Where a pairing stands with one device.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Pairing {
    None,
    /// They asked, at this time; the person has not answered.
    TheyAsked(u64),
    /// We asked, at this time.
    WeAsked(u64),
}

/// A device connected now.
struct Link {
    ident: Identity,
    /// Where it is: files are fetched from, and offered only to, this address.
    addr: IpAddr,
    cert: Vec<u8>,
    paired: bool,
    pairing: Pairing,
    battery: Option<(u8, bool)>,
    /// The phone's mobile signal: its kind, such as "4G", and strength 0 to 4.
    signal: Option<(String, u8)>,
    tx: UnboundedSender<Packet>,
}

struct State {
    me: Me,
    store: Store,
    tcp_port: u16,
    links: HashMap<String, Link>,
    shell: Vec<UnboundedSender<String>>,
    /// Shell connections open now.
    clients: usize,
    locked: bool,
    battery: Option<(u8, bool)>,
    /// Addresses and names added by hand, announced to with the broadcast.
    addresses: Vec<String>,
    udp: Option<Rc<UdpSocket>>,
    /// Where received files go, from the shell: books, and everything else.
    folders: Option<(PathBuf, PathBuf)>,
    /// Numbers for transfers, so the shell can tell them apart.
    transfers: u64,
    /// Kore Ink's actions a paired device may run, as the shell lists them: key and name.
    commands: Vec<(String, String)>,
    /// Each phone's contacts, once read, and the change times it last sent.
    books: HashMap<String, phone::Book>,
    contact_times: HashMap<String, std::collections::BTreeMap<String, i64>>,
    server: Arc<rustls::ServerConfig>,
    client: Arc<rustls::ClientConfig>,
}

type Shared = Rc<RefCell<State>>;

fn tell(st: &Shared, v: Value) {
    let line = v.to_string();
    st.borrow_mut()
        .shell
        .retain(|tx| tx.send(line.clone()).is_ok());
}

/// The devices the shell lists: paired ones, whether in reach or not, then others in reach.
fn devices(st: &Shared) {
    let list = {
        let s = st.borrow();
        let mut out = Vec::new();
        for k in s.store.paired() {
            let link = s.links.get(&k.id).filter(|l| l.paired);
            out.push(json!({
                "id": k.id, "name": link.map_or(k.name.clone(), |l| l.ident.name.clone()),
                "type": k.device_type, "paired": true, "connected": link.is_some(),
                "battery": link.and_then(|l| l.battery).map(|(c, ch)| json!({"charge": c, "charging": ch})),
                "signal": link.and_then(|l| l.signal.clone()).map(|(k, n)| json!({"kind": k, "strength": n})),
            }));
        }
        let mut others: Vec<&Link> = s.links.values().filter(|l| !l.paired).collect();
        others.sort_by(|a, b| a.ident.name.cmp(&b.ident.name));
        for l in others {
            out.push(json!({
                "id": l.ident.id, "name": l.ident.name, "type": l.ident.device_type,
                "paired": false, "connected": true, "battery": null,
                "asking": l.pairing != Pairing::None,
            }));
        }
        out
    };
    tell(st, json!({"event": "devices", "devices": list}));
}

fn send(st: &Shared, id: &str, p: Packet) {
    if let Some(l) = st.borrow().links.get(id) {
        let _ = l.tx.send(p);
    }
}

fn paired_link(st: &Shared, id: &str) -> bool {
    st.borrow().links.get(id).is_some_and(|l| l.paired)
}

/// The free bytes under `dir`, or `None` when that cannot be read.
fn free_bytes(dir: &Path) -> Option<u64> {
    let v = rustix::fs::statvfs(dir).ok()?;
    Some(v.f_bavail.saturating_mul(v.f_frsize))
}

/// Room kept free on the device whatever arrives.
const KEEP_FREE: u64 = 64 * 1024 * 1024;
/// A transfer with nothing moving for this long has failed.
const STALLED: Duration = Duration::from_secs(30);

/// One file coming or going: tells the shell how it goes, at most every 2 seconds.
struct Transfer {
    st: Shared,
    n: u64,
    id: String,
    who: String,
    file: String,
    size: u64,
    done: u64,
    told: Instant,
}

impl Transfer {
    fn new(st: &Shared, id: &str, file: &str, size: u64, event: &str) -> Transfer {
        let n = {
            let mut s = st.borrow_mut();
            s.transfers += 1;
            s.transfers
        };
        let who = st
            .borrow()
            .links
            .get(id)
            .map(|l| l.ident.name.clone())
            .unwrap_or_default();
        let t = Transfer {
            st: Rc::clone(st),
            n,
            id: id.to_owned(),
            who,
            file: file.to_owned(),
            size,
            done: 0,
            told: Instant::now(),
        };
        t.tell(event, json!({}));
        t
    }

    fn tell(&self, event: &str, more: Value) {
        let mut v = json!({"event": event, "transfer": self.n, "id": self.id, "name": self.who,
                           "file": self.file, "done": self.done, "total": self.size});
        if let (Some(o), Some(m)) = (v.as_object_mut(), more.as_object()) {
            o.extend(m.clone());
        }
        tell(&self.st, v);
    }

    fn moved(&mut self, n: usize) {
        self.done += n as u64;
        if self.told.elapsed() >= Duration::from_secs(koreink_connect::PROGRESS_SECS) {
            self.told = Instant::now();
            self.tell("progress", json!({}));
        }
    }

    fn failed(&self, why: &str) {
        self.tell("failed", json!({"why": why}));
    }
}

/// The certificate on the other end of a file connection, if it is the paired device's.
fn same_cert(found: Option<&[CertificateDer<'_>]>, want: &[u8]) -> bool {
    found
        .and_then(|c| c.first())
        .is_some_and(|c| c.as_ref() == want)
}

/// Fetch a file a paired device offers: connect to its port, start TLS as the client, check it
/// is the same device, and write the file under a hidden name until all of it is there.
async fn receive(st: Shared, id: String, addr: IpAddr, file: String, payload: Payload) {
    let book = koreink_connect::is_book(&file);
    let mut t = Transfer::new(&st, &id, &file, payload.size, "receiving");
    let (dir, client, cert) = {
        let s = st.borrow();
        let Some(l) = s.links.get(&id) else { return };
        let Some((books, other)) = s.folders.clone() else {
            drop(s);
            t.failed("folder");
            return;
        };
        (
            if book { books } else { other },
            Arc::clone(&s.client),
            l.cert.clone(),
        )
    };
    if std::fs::create_dir_all(&dir).is_err() {
        return t.failed("folder");
    }
    if free_bytes(&dir).is_none_or(|f| f.saturating_sub(KEEP_FREE) < payload.size) {
        return t.failed("space");
    }
    let Ok(Ok(stream)) = tokio::time::timeout(
        HANDSHAKE,
        TcpStream::connect(SocketAddr::new(addr, payload.port)),
    )
    .await
    else {
        return t.failed("network");
    };
    let connector = tokio_rustls::TlsConnector::from(client);
    let Ok(name) = ServerName::try_from("kdeconnect") else {
        return;
    }; // text-check: not for people (a TLS name)
    let Ok(Ok(mut tls)) = tokio::time::timeout(HANDSHAKE, connector.connect(name, stream)).await
    else {
        return t.failed("network");
    };
    if !same_cert(tls.get_ref().1.peer_certificates(), &cert) {
        return t.failed("network");
    }
    let part = dir.join(format!(".{file}.part")); // text-check: not for people (a hidden file name)
    let Ok(mut out) = tokio::fs::File::create(&part).await else {
        return t.failed("folder");
    };
    let mut buf = vec![0u8; 64 * 1024];
    let ok = loop {
        use tokio::io::AsyncReadExt as _;
        let Ok(Ok(n)) = tokio::time::timeout(STALLED, tls.read(&mut buf)).await else {
            break false;
        };
        if n == 0 {
            break t.done == payload.size;
        }
        // More than was offered is refused, so a file never grows past the room checked.
        if t.done + n as u64 > payload.size {
            break false;
        }
        let Some(chunk) = buf.get(..n) else {
            break false;
        };
        if out.write_all(chunk).await.is_err() {
            break false;
        }
        t.moved(n);
        if t.done == payload.size {
            break true;
        }
    };
    let synced = ok && out.sync_all().await.is_ok();
    drop(out);
    if !synced {
        let _ = tokio::fs::remove_file(&part).await;
        return t.failed("network");
    }
    let to = koreink_connect::free_name(&dir, &file);
    if tokio::fs::rename(&part, &to).await.is_err() {
        let _ = tokio::fs::remove_file(&part).await;
        return t.failed("folder");
    }
    t.tell(
        "received",
        json!({"path": to.to_string_lossy(), "book": book}),
    );
}

/// Offer a file to a paired device: listen on a file port, send the request, and give the file
/// to that device alone, over TLS as the server, once it connects.
async fn offer(st: Shared, id: String, path: PathBuf) {
    let Some((addr, cert, server)) = ({
        let s = st.borrow();
        s.links
            .get(&id)
            .filter(|l| l.paired)
            .map(|l| (l.addr, l.cert.clone(), Arc::clone(&s.server)))
    }) else {
        return;
    };
    let Some(file) = path
        .file_name()
        .and_then(|n| koreink_connect::safe_file_name(&n.to_string_lossy()))
    else {
        return;
    };
    let size = std::fs::metadata(&path).map_or(0, |m| m.len());
    let mut t = Transfer::new(&st, &id, &file, size, "sending");
    let Ok(mut input) = tokio::fs::File::open(&path).await else {
        return t.failed("folder");
    };
    let mut listener = None;
    for port in koreink_connect::PAYLOAD_PORTS {
        if let Ok(l) = TcpListener::bind((Ipv4Addr::UNSPECIFIED, port)).await {
            listener = Some((l, port));
            break;
        }
    }
    let Some((listener, port)) = listener else {
        return t.failed("network");
    };
    send(&st, &id, koreink_connect::share_file(&file, size, port));
    let wait = tokio::time::sleep(Duration::from_secs(koreink_connect::PAYLOAD_WAIT_SECS));
    tokio::pin!(wait);
    let stream = loop {
        tokio::select! {
            () = &mut wait => return t.failed("no-answer"),
            got = listener.accept() => match got {
                // Only the device it was offered to.
                Ok((s, from)) if from.ip() == addr => break s,
                _ => {}
            },
        }
    };
    drop(listener);
    let acceptor = tokio_rustls::TlsAcceptor::from(server);
    let Ok(Ok(mut tls)) = tokio::time::timeout(HANDSHAKE, acceptor.accept(stream)).await else {
        return t.failed("network");
    };
    if !same_cert(tls.get_ref().1.peer_certificates(), &cert) {
        return t.failed("network");
    }
    let mut buf = vec![0u8; 64 * 1024];
    let ok = loop {
        use tokio::io::AsyncReadExt as _;
        let Ok(n) = input.read(&mut buf).await else {
            break false;
        };
        if n == 0 {
            break t.done == size;
        }
        let Some(chunk) = buf.get(..n) else {
            break false;
        };
        if !matches!(
            tokio::time::timeout(STALLED, tls.write_all(chunk)).await,
            Ok(Ok(()))
        ) {
            break false;
        }
        t.moved(n);
    };
    let _ = tls.shutdown().await;
    if ok {
        t.tell("sent", json!({}));
    } else {
        t.failed("network");
    }
}

fn code_for(st: &Shared, id: &str, ts: u64) -> Option<String> {
    let s = st.borrow();
    let l = s.links.get(id)?;
    let mine = koreink_connect::public_key_of(&s.me.cert)?;
    let theirs = koreink_connect::public_key_of(&l.cert)?;
    Some(koreink_connect::pair_code(mine, theirs, ts))
}

fn set_pairing(st: &Shared, id: &str, p: Pairing) {
    if let Some(l) = st.borrow_mut().links.get_mut(id) {
        l.pairing = p;
    }
}

/// The request from or to `id` at `ts` ends unanswered after 30 seconds.
fn pair_timeout(st: &Shared, id: String, ts: u64) {
    let st = Rc::clone(st);
    tokio::task::spawn_local(async move {
        tokio::time::sleep(Duration::from_secs(koreink_connect::PAIR_WAIT_SECS)).await;
        let still = st.borrow().links.get(&id).map(|l| l.pairing.clone());
        match still {
            Some(Pairing::TheyAsked(t)) if t == ts => {
                send(&st, &id, Packet::new(kind::PAIR, json!({"pair": false})));
            }
            Some(Pairing::WeAsked(t)) if t == ts => {}
            _ => return,
        }
        set_pairing(&st, &id, Pairing::None);
        tell(
            &st,
            json!({"event": "pair-ended", "id": id, "paired": false}),
        );
        devices(&st);
    });
}

/// Now paired with `id`: keep its certificate, and say hello.
fn paired(st: &Shared, id: &str) {
    let known = {
        let mut s = st.borrow_mut();
        let Some(l) = s.links.get_mut(id) else { return };
        l.paired = true;
        l.pairing = Pairing::None;
        Known {
            id: l.ident.id.clone(),
            name: l.ident.name.clone(),
            device_type: l.ident.device_type.clone(),
            cert: l.cert.clone(),
        }
    };
    let _ = st.borrow().store.trust(&known);
    tell(st, json!({"event": "pair-ended", "id": id, "paired": true}));
    hello(st, id);
    devices(st);
}

/// What a paired device gets on connecting: this device's battery, and a request for its own.
fn hello(st: &Shared, id: &str) {
    let mine = st.borrow().battery;
    if let Some((c, ch)) = mine {
        send(st, id, koreink_connect::battery_packet(c, ch));
    }
    send(
        st,
        id,
        Packet::new(kind::BATTERY_REQUEST, json!({"request": true})),
    );
    // The phone's notifications shown now, and its contacts, to name callers (docs/22, part 3).
    send(st, id, phone::ask_notices());
    send(st, id, phone::ask_contact_times());
    // Kore Ink always takes typing, so the phone offers its keyboard (docs/22, part 5).
    send(st, id, koreink_connect::input::keyboard_state(true));
}

/// A touchpad, keyboard or presenter packet from a paired device, passed to the shell, which
/// moves the pointer and types through the compositor. While locked only keys go, and the shell
/// keeps only page turns (docs/22, Reading mode).
fn input_packet(st: &Shared, id: &str, name: &str, p: &Packet) {
    use koreink_connect::input::{self, Input};
    if let Some(echo) = input::echo(p) {
        send(st, id, echo);
    }
    let locked = st.borrow().locked;
    let ev = if let Some(what) = input::mousepad_from(p) {
        if locked && !matches!(what, Input::Key(..)) {
            return;
        }
        match what {
            Input::Move(dx, dy) => json!({"do": "move", "dx": dx, "dy": dy}),
            Input::Scroll(dy) => json!({"do": "scroll", "dy": dy}),
            Input::Click(b) => json!({"do": "click", "button": b.word()}),
            Input::DoubleClick => json!({"do": "double-click"}),
            Input::Hold(down) => json!({"do": if down { "press" } else { "release" }}),
            Input::Text(text, mods) => json!({"do": "type", "text": text, "mods": mods}),
            Input::Key(code, mods) => json!({"do": "key", "code": code, "mods": mods}),
        }
    } else if let Some(moved) = input::presenter_from(p) {
        if locked {
            return;
        }
        match moved {
            Some((dx, dy)) => json!({"do": "point", "dx": dx, "dy": dy}),
            None => json!({"do": "point-stop"}),
        }
    } else {
        return;
    };
    let mut ev = ev;
    if let Some(o) = ev.as_object_mut() {
        o.insert("event".into(), json!("input"));
        o.insert("id".into(), json!(id));
        o.insert("name".into(), json!(name));
    }
    tell(st, ev);
}

/// A phone's contacts, read from disk the first time.
fn with_book<T>(st: &Shared, id: &str, f: impl FnOnce(&mut phone::Book) -> T) -> T {
    let dir = st.borrow().store.dir.clone();
    let mut s = st.borrow_mut();
    let book = s
        .books
        .entry(id.to_owned())
        .or_insert_with(|| phone::Book::load(&dir, id));
    f(book)
}

/// The contact's name for `number` on phone `id`, else the number.
fn who(st: &Shared, id: &str, number: &str) -> String {
    with_book(st, id, |b| b.name_for(number).map(str::to_owned))
        .unwrap_or_else(|| number.to_owned())
}

/// Kore Ink's actions a device may run, in KDE's form: a JSON text of key to name and command.
fn command_list(st: &Shared) -> Packet {
    let list: serde_json::Map<String, Value> = st
        .borrow()
        .commands
        .iter()
        .map(|(k, n)| (k.clone(), json!({"name": n, "command": k})))
        .collect();
    Packet::new(
        kind::RUNCOMMAND,
        json!({"commandList": Value::Object(list).to_string(), "canAddCommand": false}),
    )
}

fn phone_packet(st: &Shared, id: &str, name: &str, p: &Packet) {
    match p.kind.as_str() {
        kind::NOTIFICATION => {
            let Some(n) = phone::notice_from(p) else {
                return;
            };
            if n.gone {
                tell(
                    st,
                    json!({"event": "phone-note-gone", "id": id, "key": n.key}),
                );
            } else {
                tell(
                    st,
                    json!({"event": "phone-note", "id": id, "name": name, "key": n.key,
                           "app": n.app, "title": n.title, "text": n.text, "actions": n.actions,
                           "reply": n.reply, "silent": n.silent, "clearable": n.clearable}),
                );
            }
        }
        kind::TELEPHONY => {
            let Some(c) = phone::call_from(p) else { return };
            let contact = if c.contact.is_empty() {
                who(st, id, &c.number)
            } else {
                c.contact
            };
            let event = match c.event {
                CallEvent::Ringing => "ringing",
                CallEvent::Talking => "talking",
                CallEvent::Missed => "missed",
                CallEvent::Ended => "ended",
            };
            tell(
                st,
                json!({"event": "call", "id": id, "name": name, "call": event,
                       "contact": contact, "number": c.number}),
            );
        }
        kind::SMS_MESSAGES => {
            let list: Vec<Value> = phone::messages_from(p)
                .into_iter()
                .map(|m| {
                    let names: Vec<String> = m.addresses.iter().map(|a| who(st, id, a)).collect();
                    json!({"thread": m.thread, "id": m.id, "addresses": m.addresses,
                           "names": names, "body": m.body, "date": m.date, "sent": m.sent,
                           "read": m.read, "attachments": m.attachments})
                })
                .collect();
            tell(
                st,
                json!({"event": "messages", "id": id, "name": name, "messages": list}),
            );
        }
        kind::CONTACTS_TIMES => {
            let Some(times) = phone::contact_times(p) else {
                return;
            };
            let wanted = with_book(st, id, |b| b.changed(&times));
            st.borrow_mut().contact_times.insert(id.to_owned(), times);
            for chunk in wanted.chunks(100) {
                send(st, id, phone::ask_cards(chunk));
            }
            let dir = st.borrow().store.dir.clone();
            with_book(st, id, |b| {
                let _ = b.save(&dir, id);
            });
        }
        kind::CONTACTS_CARDS => {
            let times = st
                .borrow()
                .contact_times
                .get(id)
                .cloned()
                .unwrap_or_default();
            let dir = st.borrow().store.dir.clone();
            with_book(st, id, |b| {
                for (uid, mut person) in phone::cards(p) {
                    // Only contacts the phone listed, so a phone cannot fill the disk.
                    let Some(t) = times.get(&uid) else { continue };
                    person.changed = *t;
                    b.people.insert(uid, person);
                }
                let _ = b.save(&dir, id);
            });
        }
        _ => {}
    }
}

fn on_packet(st: &Shared, id: &str, p: Packet) {
    let is_paired = st.borrow().links.get(id).is_some_and(|l| l.paired);
    if let Some(pair) = koreink_connect::pair_from(&p) {
        let pairing = st
            .borrow()
            .links
            .get(id)
            .map_or(Pairing::None, |l| l.pairing.clone());
        match (pair, pairing, is_paired) {
            (Pair::Yes(_), Pairing::WeAsked(_), _) => paired(st, id),
            (Pair::Yes(_), _, true) => {}
            (Pair::Yes(ts), _, false) => {
                let now = now_secs();
                let Some(ts) = ts.filter(|t| koreink_connect::pair_time_ok(*t, now)) else {
                    send(st, id, Packet::new(kind::PAIR, json!({"pair": false})));
                    return;
                };
                if st.borrow().locked {
                    // Pairing needs the person, and the person out of Reading mode.
                    send(st, id, Packet::new(kind::PAIR, json!({"pair": false})));
                    let name = st.borrow().links.get(id).map(|l| l.ident.name.clone());
                    tell(
                        st,
                        json!({"event": "pair-refused-locked", "id": id, "name": name}),
                    );
                    return;
                }
                let Some(code) = code_for(st, id, ts) else {
                    return;
                };
                set_pairing(st, id, Pairing::TheyAsked(ts));
                let (name, t) = st
                    .borrow()
                    .links
                    .get(id)
                    .map(|l| (l.ident.name.clone(), l.ident.device_type.clone()))
                    .unwrap_or_default();
                tell(
                    st,
                    json!({"event": "pair-request", "id": id, "name": name, "type": t, "code": code,
                           "seconds": koreink_connect::PAIR_WAIT_SECS}),
                );
                pair_timeout(st, id.to_owned(), ts);
                devices(st);
            }
            (Pair::No, _, _) => {
                if is_paired {
                    st.borrow().store.forget(id);
                }
                if let Some(l) = st.borrow_mut().links.get_mut(id) {
                    l.paired = false;
                    l.pairing = Pairing::None;
                }
                tell(
                    st,
                    json!({"event": "pair-ended", "id": id, "paired": false}),
                );
                devices(st);
            }
        }
        return;
    }
    if !is_paired {
        return;
    }
    let name = st
        .borrow()
        .links
        .get(id)
        .map(|l| l.ident.name.clone())
        .unwrap_or_default();
    match p.kind.as_str() {
        kind::PING => {
            let message = p.body.get("message").and_then(Value::as_str).map(|m| {
                m.chars()
                    .filter(|c| !c.is_control())
                    .take(200)
                    .collect::<String>()
            });
            tell(
                st,
                json!({"event": "ping", "id": id, "name": name, "message": message}),
            );
        }
        kind::BATTERY => {
            if let Some((c, ch, low)) = koreink_connect::battery_from(&p) {
                if let Some(l) = st.borrow_mut().links.get_mut(id) {
                    l.battery = Some((c, ch));
                }
                if low {
                    tell(
                        st,
                        json!({"event": "battery-low", "id": id, "name": name, "charge": c}),
                    );
                }
                devices(st);
            }
        }
        kind::SHARE if st.borrow().locked => {
            // Reading mode takes no files, links or text (docs/22, as files by cable).
            tell(
                st,
                json!({"event": "share-refused-locked", "id": id, "name": name}),
            );
        }
        kind::SHARE => match koreink_connect::share_from(&p) {
            Some(Share::Url(url)) => tell(
                st,
                json!({"event": "share-url", "id": id, "name": name, "url": url}),
            ),
            Some(Share::Text(text)) => tell(
                st,
                json!({"event": "share-text", "id": id, "name": name, "text": text}),
            ),
            Some(Share::File {
                name: file,
                payload,
            }) => {
                let addr = st.borrow().links.get(id).map(|l| l.addr);
                if let Some(addr) = addr {
                    tokio::task::spawn_local(receive(
                        Rc::clone(st),
                        id.to_owned(),
                        addr,
                        file,
                        payload,
                    ));
                }
            }
            None => {}
        },
        kind::CLIPBOARD | kind::CLIPBOARD_CONNECT => {
            let content = p
                .body
                .get("content")
                .and_then(Value::as_str)
                .unwrap_or_default();
            // Text only, at most 1 MiB, never while Reading mode is locked (docs/22).
            if !content.is_empty() && content.len() <= 1 << 20 && !st.borrow().locked {
                tell(
                    st,
                    json!({"event": "clipboard", "id": id, "name": name, "text": content}),
                );
            }
        }
        kind::RUNCOMMAND_REQUEST => {
            if p.body.get("requestCommandList").and_then(Value::as_bool) == Some(true) {
                send(st, id, command_list(st));
            } else if let Some(key) = p.body.get("key").and_then(Value::as_str)
                && st.borrow().commands.iter().any(|(k, _)| k == key)
            {
                tell(
                    st,
                    json!({"event": "run-command", "id": id, "name": name, "key": key}),
                );
            }
        }
        kind::RUNCOMMAND => {
            let list = koreink_connect::commands_from(&p);
            tell(
                st,
                json!({"event": "their-commands", "id": id, "commands": list}),
            );
        }
        kind::LOCK_REQUEST => {
            // "lock" locks to Reading mode; unlocking is always refused (docs/18, docs/22).
            if p.body.get("setLocked").and_then(Value::as_bool) == Some(true) {
                tell(st, json!({"event": "lock", "id": id, "name": name}));
            }
            let locked = st.borrow().locked;
            send(st, id, Packet::new(kind::LOCK, json!({"isLocked": locked})));
        }
        kind::FIND => tell(st, json!({"event": "find-me", "id": id, "name": name})),
        kind::MOUSEPAD_REQUEST | kind::PRESENTER => input_packet(st, id, &name, &p),
        kind::MOUSEPAD_KEYBOARDSTATE => {
            let on = p.body.get("state").and_then(Value::as_bool) == Some(true);
            tell(st, json!({"event": "their-keyboard", "id": id, "on": on}));
        }
        kind::CONNECTIVITY => {
            if let Some(sig) = koreink_connect::signal_from(&p) {
                if let Some(l) = st.borrow_mut().links.get_mut(id) {
                    l.signal = Some(sig);
                }
                devices(st);
            }
        }
        kind::NOTIFICATION
        | kind::TELEPHONY
        | kind::SMS_MESSAGES
        | kind::CONTACTS_TIMES
        | kind::CONTACTS_CARDS => phone_packet(st, id, &name, &p),
        kind::BATTERY_REQUEST => {
            let mine = st.borrow().battery;
            if let Some((c, ch)) = mine {
                send(st, id, koreink_connect::battery_packet(c, ch));
            }
        }
        _ => {}
    }
}

/// Run one connection, after TLS: identities again, then packets both ways.
async fn run_link<S: AsyncRead + AsyncWrite + Unpin + 'static>(
    st: Shared,
    stream: S,
    cert: Vec<u8>,
    outside: Identity,
    addr: IpAddr,
) {
    let (r, mut w) = tokio::io::split(stream);
    let mut r = BufReader::new(r);
    let mine = {
        let s = st.borrow();
        koreink_connect::identity(&s.me.id, &s.me.name, &s.me.device_type, Some(s.tcp_port))
    };
    if w.write_all(&mine.line(now_ms())).await.is_err() {
        return;
    }
    let inside = match tokio::time::timeout(HANDSHAKE, read_line(&mut r)).await {
        Ok(Some(line)) => Packet::parse(&line).and_then(|p| koreink_connect::identity_from(&p)),
        _ => None,
    };
    let Some(ident) = inside.filter(|i| i.id == outside.id) else {
        return;
    };
    let id = ident.id.clone();
    if st.borrow().links.contains_key(&id) || id == st.borrow().me.id {
        return;
    }
    let known = st.borrow().store.get(&id);
    // A paired device is known by its certificate; a changed one is a new, unpaired device.
    let is_paired = known.is_some_and(|k| k.cert == cert);
    let (tx, mut rx) = unbounded_channel::<Packet>();
    st.borrow_mut().links.insert(
        id.clone(),
        Link {
            ident,
            addr,
            cert,
            paired: is_paired,
            pairing: Pairing::None,
            battery: None,
            signal: None,
            tx,
        },
    );
    let writer = tokio::task::spawn_local(async move {
        while let Some(p) = rx.recv().await {
            if w.write_all(&p.line(now_ms())).await.is_err() {
                break;
            }
        }
        let _ = w.shutdown().await;
    });
    if is_paired {
        hello(&st, &id);
    }
    devices(&st);
    while let Some(line) = read_line(&mut r).await {
        if let Some(p) = Packet::parse(&line) {
            on_packet(&st, &id, p);
        }
    }
    writer.abort();
    st.borrow_mut().links.remove(&id);
    devices(&st);
}

/// They heard us: they connected, sent their identity in the clear, and we start TLS as the
/// client (docs/22).
async fn accepted(st: Shared, stream: TcpStream, addr: SocketAddr) {
    let mut r = BufReader::new(stream);
    let Ok(Some(line)) = tokio::time::timeout(HANDSHAKE, read_line(&mut r)).await else {
        return;
    };
    let Some(ident) = Packet::parse(&line).and_then(|p| koreink_connect::identity_from(&p)) else {
        return;
    };
    if st.borrow().links.contains_key(&ident.id) || ident.id == st.borrow().me.id {
        return;
    }
    let stream = r.into_inner();
    let config = Arc::clone(&st.borrow().client);
    let connector = tokio_rustls::TlsConnector::from(config);
    let Ok(name) = ServerName::try_from("kdeconnect") else {
        return;
    }; // text-check: not for people (a TLS name)
    let Ok(Ok(tls)) = tokio::time::timeout(HANDSHAKE, connector.connect(name, stream)).await else {
        return;
    };
    let Some(cert) = tls
        .get_ref()
        .1
        .peer_certificates()
        .and_then(|c| c.first())
        .map(|c| c.to_vec())
    else {
        return;
    };
    run_link(st, tls, cert, ident, addr.ip()).await;
}

/// We heard them: connect, send our identity in the clear, and start TLS as the server.
async fn connect_to(st: Shared, ident: Identity, addr: SocketAddr) {
    let Ok(Ok(mut stream)) = tokio::time::timeout(HANDSHAKE, TcpStream::connect(addr)).await else {
        return;
    };
    let mine = {
        let s = st.borrow();
        koreink_connect::identity(&s.me.id, &s.me.name, &s.me.device_type, Some(s.tcp_port))
    };
    if stream.write_all(&mine.line(now_ms())).await.is_err() {
        return;
    }
    let config = Arc::clone(&st.borrow().server);
    let acceptor = tokio_rustls::TlsAcceptor::from(config);
    let Ok(Ok(tls)) = tokio::time::timeout(HANDSHAKE, acceptor.accept(stream)).await else {
        return;
    };
    let Some(cert) = tls
        .get_ref()
        .1
        .peer_certificates()
        .and_then(|c| c.first())
        .map(|c| c.to_vec())
    else {
        return;
    };
    run_link(st, tls, cert, ident, addr.ip()).await;
}

/// Tell everyone nearby that this device is here.
async fn announce(st: &Shared) {
    let (udp, line, targets) = {
        let s = st.borrow();
        let Some(udp) = s.udp.clone() else { return };
        let p =
            koreink_connect::identity(&s.me.id, &s.me.name, &s.me.device_type, Some(s.tcp_port));
        (udp, p.line(now_ms()), s.addresses.clone())
    };
    let _ = udp
        .send_to(
            &line,
            SocketAddr::new(IpAddr::V4(Ipv4Addr::BROADCAST), koreink_connect::UDP_PORT),
        )
        .await;
    for name in targets {
        // A name is looked up each time, so a laptop that moves to a new address is still found.
        let Ok(found) = tokio::net::lookup_host((name.as_str(), koreink_connect::UDP_PORT)).await
        else {
            continue;
        };
        for to in found.take(4) {
            let _ = udp.send_to(&line, to).await;
        }
    }
}

async fn udp_loop(st: Shared, udp: Rc<UdpSocket>) {
    let mut buf = vec![0u8; 8192];
    loop {
        let Ok((n, from)) = udp.recv_from(&mut buf).await else {
            continue;
        };
        let Some(ident) = buf
            .get(..n)
            .and_then(|b| Packet::parse(b.strip_suffix(b"\n").unwrap_or(b)))
            .and_then(|p| koreink_connect::identity_from(&p))
        else {
            continue;
        };
        let Some(port) = ident.tcp_port else { continue };
        if ident.id == st.borrow().me.id || st.borrow().links.contains_key(&ident.id) {
            continue;
        }
        let st2 = Rc::clone(&st);
        tokio::task::spawn_local(connect_to(st2, ident, SocketAddr::new(from.ip(), port)));
    }
}

async fn tcp_loop(st: Shared, listener: TcpListener) {
    loop {
        let Ok((stream, addr)) = listener.accept().await else {
            continue;
        };
        tokio::task::spawn_local(accepted(Rc::clone(&st), stream, addr));
    }
}

/// One command from the shell.
async fn command(st: &Shared, v: &Value) {
    let text = |k: &str| {
        v.get(k)
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned()
    };
    let id = text("id");
    match text("cmd").as_str() {
        "refresh" => {
            announce(st).await;
            devices(st);
        }
        "locked" => {
            let locked = v.get("value").and_then(Value::as_bool).unwrap_or(true);
            let was = std::mem::replace(&mut st.borrow_mut().locked, locked);
            // Paired devices are told, so their Lock button shows the state.
            if was != locked {
                let ids: Vec<String> = st
                    .borrow()
                    .links
                    .values()
                    .filter(|l| l.paired)
                    .map(|l| l.ident.id.clone())
                    .collect();
                for i in ids {
                    send(st, &i, Packet::new(kind::LOCK, json!({"isLocked": locked})));
                }
            }
        }
        "commands" => {
            let list: Vec<(String, String)> = v
                .get("list")
                .and_then(Value::as_array)
                .map(|a| {
                    a.iter()
                        .filter_map(|c| {
                            Some((
                                c.get("key")?.as_str()?.to_owned(),
                                c.get("name")?.as_str()?.to_owned(),
                            ))
                        })
                        .take(32)
                        .collect()
                })
                .unwrap_or_default();
            st.borrow_mut().commands = list;
            let ids: Vec<String> = st
                .borrow()
                .links
                .values()
                .filter(|l| l.paired)
                .map(|l| l.ident.id.clone())
                .collect();
            for i in ids {
                send(st, &i, command_list(st));
            }
        }
        "clipboard" if !st.borrow().locked && paired_link(st, &id) => {
            send(
                st,
                &id,
                Packet::new(kind::CLIPBOARD, json!({"content": text("text")})),
            );
        }
        "find" if paired_link(st, &id) => send(st, &id, Packet::new(kind::FIND, json!({}))),
        // This device as a touchpad, keyboard or presenter for a computer (docs/22, part 5).
        "pad" if paired_link(st, &id) => {
            use koreink_connect::input::{Button, Input};
            let num = |k: &str| {
                v.get(k)
                    .and_then(Value::as_f64)
                    .filter(|n| n.is_finite() && n.abs() <= 10_000.0)
                    .unwrap_or(0.0)
            };
            let mods: Vec<&'static str> = ["shift", "ctrl", "alt", "super"]
                .into_iter()
                .filter(|m| {
                    v.get("mods")
                        .and_then(Value::as_array)
                        .is_some_and(|a| a.iter().any(|x| x.as_str() == Some(m)))
                })
                .collect();
            let what = match text("do").as_str() {
                "move" => Input::Move(num("dx"), num("dy")),
                "scroll" => Input::Scroll(num("dy")),
                "click" => Input::Click(match text("button").as_str() {
                    "right" => Button::Right,
                    "middle" => Button::Middle,
                    _ => Button::Left,
                }),
                "double-click" => Input::DoubleClick,
                "press" => Input::Hold(true),
                "release" => Input::Hold(false),
                "type" if !text("text").is_empty() => Input::Text(text("text"), mods),
                "key" => match v
                    .get("code")
                    .and_then(Value::as_u64)
                    .and_then(|c| u32::try_from(c).ok())
                {
                    Some(code) => Input::Key(code, mods),
                    None => return,
                },
                _ => return,
            };
            send(st, &id, koreink_connect::input::mousepad_packet(&what));
        }
        "present" if paired_link(st, &id) => {
            let moved = if v.get("stop").and_then(Value::as_bool) == Some(true) {
                None
            } else {
                let num = |k: &str| v.get(k).and_then(Value::as_f64).filter(|n| n.is_finite());
                match (num("dx"), num("dy")) {
                    (Some(dx), Some(dy)) => Some((dx, dy)),
                    _ => return,
                }
            };
            send(st, &id, koreink_connect::input::presenter_packet(moved));
        }
        "lock-them" if paired_link(st, &id) => {
            send(
                st,
                &id,
                Packet::new(kind::LOCK_REQUEST, json!({"setLocked": true})),
            );
        }
        "run-theirs" if !st.borrow().locked && paired_link(st, &id) => {
            send(
                st,
                &id,
                Packet::new(kind::RUNCOMMAND_REQUEST, json!({"key": text("key")})),
            );
        }
        "ask-theirs" if paired_link(st, &id) => send(
            st,
            &id,
            Packet::new(
                kind::RUNCOMMAND_REQUEST,
                json!({"requestCommandList": true}),
            ),
        ),
        "battery" => {
            let charge = v
                .get("charge")
                .and_then(Value::as_u64)
                .and_then(|c| u8::try_from(c.min(100)).ok());
            let charging = v.get("charging").and_then(Value::as_bool).unwrap_or(false);
            if let Some(c) = charge {
                st.borrow_mut().battery = Some((c, charging));
                let ids: Vec<String> = st
                    .borrow()
                    .links
                    .values()
                    .filter(|l| l.paired)
                    .map(|l| l.ident.id.clone())
                    .collect();
                for i in ids {
                    send(st, &i, koreink_connect::battery_packet(c, charging));
                }
            }
        }
        "add" => {
            let a = text("address").trim().to_owned();
            if koreink_connect::valid_address(&a) {
                let mut s = st.borrow_mut();
                if !s.addresses.contains(&a) && s.addresses.len() < 32 {
                    s.addresses.push(a);
                }
            }
            announce(st).await;
        }
        "pair" => {
            if st.borrow().locked {
                return;
            }
            let ts = now_secs();
            let Some(code) = code_for(st, &id, ts) else {
                return;
            };
            set_pairing(st, &id, Pairing::WeAsked(ts));
            send(
                st,
                &id,
                Packet::new(kind::PAIR, json!({"pair": true, "timestamp": ts})),
            );
            tell(
                st,
                json!({"event": "pair-waiting", "id": id, "code": code, "seconds": koreink_connect::PAIR_WAIT_SECS}),
            );
            pair_timeout(st, id, ts);
            devices(st);
        }
        "accept" => {
            let asked = st
                .borrow()
                .links
                .get(&id)
                .is_some_and(|l| matches!(l.pairing, Pairing::TheyAsked(_)));
            if asked && !st.borrow().locked {
                send(st, &id, Packet::new(kind::PAIR, json!({"pair": true})));
                paired(st, &id);
            }
        }
        "decline" | "unpair" => {
            send(st, &id, Packet::new(kind::PAIR, json!({"pair": false})));
            st.borrow().store.forget(&id);
            let dir = st.borrow().store.dir.clone();
            phone::forget_book(&dir, &id);
            st.borrow_mut().books.remove(&id);
            if let Some(l) = st.borrow_mut().links.get_mut(&id) {
                l.paired = false;
                l.pairing = Pairing::None;
            }
            devices(st);
        }
        "ping" => send(st, &id, Packet::new(kind::PING, json!({}))),
        "note-dismiss" => send(st, &id, phone::dismiss(&text("key"))),
        "note-action" if !st.borrow().locked => {
            send(st, &id, phone::action(&text("key"), &text("action")));
        }
        "note-reply" if !st.borrow().locked => {
            send(st, &id, phone::reply(&text("reply"), &text("text")));
        }
        "send-note" if paired_link(st, &id) => send(
            st,
            &id,
            phone::notice_packet(
                &text("key"),
                &text("app"),
                &text("title"),
                &text("text"),
                now_ms(),
            ),
        ),
        "mute" => send(st, &id, phone::mute()),
        // Tests and pictures only: send any packet, so a copy can stand in for a phone.
        #[cfg(debug_assertions)]
        "raw" if paired_link(st, &id) => {
            let body = v.get("body").cloned().unwrap_or_else(|| json!({}));
            send(st, &id, Packet::new(&text("type"), body));
        }
        "conversations" if !st.borrow().locked => send(st, &id, phone::ask_conversations()),
        "conversation" if !st.borrow().locked => {
            if let Some(thread) = v.get("thread").and_then(Value::as_i64) {
                send(st, &id, phone::ask_conversation(thread, 50));
            }
        }
        "send-sms" if !st.borrow().locked && paired_link(st, &id) => {
            let to: Vec<String> = v
                .get("addresses")
                .and_then(Value::as_array)
                .map(|a| {
                    a.iter()
                        .filter_map(Value::as_str)
                        .map(str::to_owned)
                        .collect()
                })
                .unwrap_or_default();
            let body = text("text");
            if !to.is_empty() && !body.trim().is_empty() {
                send(st, &id, phone::send_message(&to, &body));
            }
        }
        "folders" => {
            let (books, other) = (PathBuf::from(text("books")), PathBuf::from(text("other")));
            if books.is_absolute() && other.is_absolute() {
                st.borrow_mut().folders = Some((books, other));
            }
        }
        "send-file" if !st.borrow().locked => {
            let path = PathBuf::from(text("path"));
            if path.is_absolute() {
                tokio::task::spawn_local(offer(Rc::clone(st), id, path));
            }
        }
        "send-url" | "send-text" if !st.borrow().locked && paired_link(st, &id) => {
            let body = if text("cmd") == "send-url" {
                json!({"url": text("url")})
            } else {
                json!({"text": text("text")})
            };
            send(st, &id, Packet::new(kind::SHARE, body));
        }
        _ => {}
    }
}

async fn shell_loop(st: Shared, listener: UnixListener) {
    loop {
        let Ok((stream, _)) = listener.accept().await else {
            continue;
        };
        let st = Rc::clone(&st);
        tokio::task::spawn_local(async move {
            let (r, mut w) = stream.into_split();
            let (tx, mut rx) = unbounded_channel::<String>();
            st.borrow_mut().shell.push(tx);
            st.borrow_mut().clients += 1;
            tokio::task::spawn_local(async move {
                while let Some(mut line) = rx.recv().await {
                    line.push('\n');
                    if w.write_all(line.as_bytes()).await.is_err() {
                        break;
                    }
                }
            });
            devices(&st);
            let mut r = BufReader::new(r);
            while let Some(line) = read_line(&mut r).await {
                if let Ok(v) = serde_json::from_slice::<Value>(&line) {
                    command(&st, &v).await;
                }
            }
            // The shell went away: nothing is left to show what arrives, so stop, and every
            // connection and port closes with this program (docs/22).
            st.borrow_mut().clients -= 1;
            if st.borrow().clients == 0 {
                std::process::exit(0);
            }
        });
    }
}

fn arg(name: &str) -> Option<String> {
    let args: Vec<String> = std::env::args().collect();
    args.iter()
        .position(|a| a == name)
        .and_then(|i| args.get(i + 1).cloned())
}

fn main() -> std::process::ExitCode {
    let home = std::env::var_os("HOME").map(PathBuf::from);
    let data = arg("--data").map(PathBuf::from).or_else(|| {
        std::env::var_os("XDG_DATA_HOME")
            .map(PathBuf::from)
            .or_else(|| home.as_ref().map(|h| h.join(".local/share")))
            .map(|d| d.join("koreink/connect"))
    });
    let socket = arg("--socket").map(PathBuf::from).or_else(|| {
        std::env::var_os("XDG_RUNTIME_DIR").map(|d| PathBuf::from(d).join("koreink-connect.sock"))
    });
    let name = arg("--name").unwrap_or_else(|| "Kore Ink".into()); // text-check: not for people (a default device name)
    // Only for tests and pictures: another kind of device (a phone, a laptop).
    let device_type = arg("--type").unwrap_or_else(|| "tablet".into()); // text-check: not for people
    let (Some(data), Some(socket)) = (data, socket) else {
        return std::process::ExitCode::from(2);
    };
    let Ok(rt) = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
    else {
        return std::process::ExitCode::from(1);
    };
    let local = tokio::task::LocalSet::new();
    local.block_on(&rt, run(data, socket, name, device_type))
}

async fn run(
    data: PathBuf,
    socket: PathBuf,
    name: String,
    device_type: String,
) -> std::process::ExitCode {
    use std::os::unix::fs::PermissionsExt as _;
    let Some(me) = load_or_make(&data, &name, &device_type) else {
        return std::process::ExitCode::from(8);
    };
    // ring, not aws-lc-rs, so nothing needs a C toolchain beyond ring's own on any
    // distribution. KDE Connect's peers use classical key exchange, so ring's lack of
    // post-quantum key exchange changes nothing here.
    #[allow(deprecated)]
    let provider = Arc::new(rustls::crypto::ring::default_provider());
    let verifier = Arc::new(AnyCert(Arc::clone(&provider)));
    let cert = CertificateDer::from(me.cert.clone());
    let key = || PrivateKeyDer::Pkcs8(PrivatePkcs8KeyDer::from(me.key.clone()));
    let Ok(server) = rustls::ServerConfig::builder_with_provider(Arc::clone(&provider))
        .with_safe_default_protocol_versions()
        .map(|b| b.with_client_cert_verifier(verifier.clone()))
        .and_then(|b| b.with_single_cert(vec![cert.clone()], key()))
    else {
        return std::process::ExitCode::from(8);
    };
    let Ok(client) = rustls::ClientConfig::builder_with_provider(Arc::clone(&provider))
        .with_safe_default_protocol_versions()
        .map(|b| {
            b.dangerous()
                .with_custom_certificate_verifier(verifier.clone())
        })
        .and_then(|b| b.with_client_auth_cert(vec![cert], key()))
    else {
        return std::process::ExitCode::from(8);
    };
    // The packet connection: the first free port from 1716.
    let mut listener = None;
    for port in koreink_connect::TCP_PORTS {
        if let Ok(l) = TcpListener::bind((Ipv4Addr::UNSPECIFIED, port)).await {
            listener = Some((l, port));
            break;
        }
    }
    let Some((listener, tcp_port)) = listener else {
        return std::process::ExitCode::from(9);
    };
    // Discovery. Another KDE Connect may hold 1716; then this device only announces.
    let udp = match UdpSocket::bind((Ipv4Addr::UNSPECIFIED, koreink_connect::UDP_PORT)).await {
        Ok(u) => Some((u, true)),
        Err(_) => UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0))
            .await
            .ok()
            .map(|u| (u, false)),
    };
    let udp = udp.map(|(u, listen)| {
        let _ = u.set_broadcast(true);
        (Rc::new(u), listen)
    });
    let _ = std::fs::remove_file(&socket);
    let Ok(shell) = UnixListener::bind(&socket) else {
        return std::process::ExitCode::from(8);
    };
    let _ = std::fs::set_permissions(&socket, std::fs::Permissions::from_mode(0o600));
    let st: Shared = Rc::new(RefCell::new(State {
        me,
        store: Store::new(&data),
        tcp_port,
        links: HashMap::new(),
        shell: Vec::new(),
        clients: 0,
        locked: true,
        battery: koreink_connect::battery(Path::new("/sys/class/power_supply")), // text-check: not for people (a path)
        addresses: Vec::new(),
        udp: udp.as_ref().map(|(u, _)| Rc::clone(u)),
        folders: None,
        transfers: 0,
        commands: Vec::new(),
        books: HashMap::new(),
        contact_times: HashMap::new(),
        server: Arc::new(server),
        client: Arc::new(client),
    }));
    tokio::task::spawn_local(tcp_loop(Rc::clone(&st), listener));
    if let Some((u, true)) = &udp {
        tokio::task::spawn_local(udp_loop(Rc::clone(&st), Rc::clone(u)));
    }
    announce(&st).await;
    shell_loop(st, shell).await;
    std::process::ExitCode::SUCCESS
}
