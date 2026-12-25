// SPDX-License-Identifier: MIT OR Apache-2.0
//! Getting feeds, covers and books over HTTP, through the system's libcurl (D53).
//!
//! Redirects are followed here, not by libcurl, so each hop is checked: only `http` and `https`,
//! at most [`MAX_REDIRECTS`], and the catalog's sign-in goes only to the catalog's own scheme, host
//! and port. A password is never sent without encryption unless the person allowed it for a
//! local-network catalog (docs/12). Every transfer has a size limit, counted after decompression,
//! and can be cancelled.

use std::io::Write;
use std::time::{Duration, Instant};

use curl::easy::{Auth, Easy, List};

use crate::url::Url;

/// Redirects followed for one request.
pub const MAX_REDIRECTS: usize = 8;
/// Largest feed or search page read.
pub const MAX_FEED: u64 = 16 * 1024 * 1024;
/// Largest cover picture.
pub const MAX_COVER: u64 = 10 * 1024 * 1024;
/// Largest book file.
pub const MAX_BOOK: u64 = 1024 * 1024 * 1024;

const USER_AGENT: &str = concat!("KoreInk-OPDS/", env!("CARGO_PKG_VERSION"));

/// What to ask for.
pub const ACCEPT_FEED: &str = "application/opds+json, application/atom+xml;profile=opds-catalog, \
                               application/atom+xml;q=0.9, application/xml;q=0.5, */*;q=0.1";

/// A catalog's sign-in, and where it may be sent.
#[derive(Clone)]
pub struct SignIn {
    /// Only addresses with this scheme, host and port get it.
    pub origin: (String, String, u16),
    /// User name.
    pub user: String,
    /// Password.
    pub password: String,
    /// The person accepted sending it without encryption to this local-network catalog.
    pub plain_ok: bool,
}

impl std::fmt::Debug for SignIn {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // Never the password, so it cannot reach a log.
        f.debug_struct("SignIn")
            .field("origin", &self.origin)
            .field("user", &self.user)
            .finish()
    }
}

/// Why a transfer failed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HttpError {
    /// No network, the server could not be reached, or it stopped answering.
    Offline,
    /// The server wants a sign-in, or refused the one given.
    SignIn,
    /// 404.
    NotFound,
    /// 410.
    Gone,
    /// Another status that is not success.
    Status(u32),
    /// Over the size limit.
    TooBig,
    /// Cancelled by the host.
    Cancelled,
    /// Too many redirects, or one to something that is not `http` or `https`.
    Redirects,
    /// The certificate was not accepted.
    Certificate,
    /// Writing the file failed.
    Write,
    /// Anything else.
    Other,
}

/// Where the body goes.
pub enum Sink<'a> {
    /// Kept in memory.
    Memory(Vec<u8>),
    /// Written to a file.
    File(&'a mut std::fs::File),
}

impl std::fmt::Debug for Sink<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Sink::Memory(b) => write!(f, "Memory({} bytes)", b.len()), // text-check: not for people (debug output)
            Sink::File(_) => f.write_str("File"),
        }
    }
}

/// A successful answer.
#[derive(Debug)]
pub struct Response<'a> {
    /// The address finally read, after redirects. Links in the body are relative to it.
    pub url: Url,
    /// Its media type without parameters, lower case.
    pub media_type: Option<String>,
    /// Bytes received.
    pub size: u64,
    /// The body.
    pub sink: Sink<'a>,
}

/// How a transfer reports and stops.
pub trait Watch {
    /// Called now and then with bytes so far and the total if known. Return false to stop.
    fn tick(&mut self, done: u64, total: Option<u64>) -> bool;
}

/// A watch that never stops anything.
#[derive(Debug)]
pub struct NoWatch;

impl Watch for NoWatch {
    fn tick(&mut self, _: u64, _: Option<u64>) -> bool {
        true
    }
}

/// GET `url`, following redirects, into `sink`.
pub fn get<'a>(
    url: &Url,
    accept: &str,
    sign_in: Option<&SignIn>,
    max: u64,
    mut sink: Sink<'a>,
    watch: &mut dyn Watch,
) -> Result<Response<'a>, HttpError> {
    let mut url = url.clone();
    for _ in 0..=MAX_REDIRECTS {
        let auth = sign_in.filter(|s| {
            url.origin() == s.origin && (url.is_secure() || (s.plain_ok && url.is_local()))
        });
        let hop = one(&url, accept, auth, max, &mut sink, watch)?;
        match hop {
            Hop::Done { media_type, size } => {
                return Ok(Response {
                    url,
                    media_type,
                    size,
                    sink,
                });
            }
            Hop::Redirect(next) => {
                url = next;
                // Whatever the redirecting answer carried is dropped.
                match &mut sink {
                    Sink::Memory(b) => b.clear(),
                    Sink::File(f) => {
                        f.set_len(0).map_err(|_| HttpError::Write)?;
                        std::io::Seek::rewind(f).map_err(|_| HttpError::Write)?;
                    }
                }
            }
        }
    }
    Err(HttpError::Redirects)
}

enum Hop {
    Done {
        media_type: Option<String>,
        size: u64,
    },
    Redirect(Url),
}

fn one(
    url: &Url,
    accept: &str,
    auth: Option<&SignIn>,
    max: u64,
    sink: &mut Sink<'_>,
    watch: &mut dyn Watch,
) -> Result<Hop, HttpError> {
    let mut easy = Easy::new();
    let setup = |easy: &mut Easy| -> Result<(), curl::Error> {
        easy.url(&url.to_string())?;
        easy.get(true)?;
        easy.follow_location(false)?;
        easy.useragent(USER_AGENT)?;
        easy.accept_encoding("")?;
        easy.signal(false)?;
        easy.connect_timeout(Duration::from_secs(20))?;
        // Stopped if under 1 byte a second for a minute.
        easy.low_speed_limit(1)?;
        easy.low_speed_time(Duration::from_secs(60))?;
        easy.progress(true)?;
        let mut headers = List::new();
        headers.append(&format!("Accept: {accept}"))?; // text-check: not for people (a header)
        easy.http_headers(headers)?;
        if let Some(s) = auth {
            easy.username(&s.user)?;
            easy.password(&s.password)?;
            let mut a = Auth::new();
            a.basic(true);
            easy.http_auth(&a)?;
        }
        Ok(())
    };
    setup(&mut easy).map_err(|_| HttpError::Other)?;

    let mut size: u64 = 0;
    let mut over = false;
    let mut write_failed = false;
    let mut stopped = false;
    let mut last_tick = Instant::now();
    let result = {
        let mut transfer = easy.transfer();
        let set = transfer.write_function(|data| {
            let n = data.len() as u64;
            if size.saturating_add(n) > max {
                over = true;
                return Ok(0);
            }
            size += n;
            match sink {
                Sink::Memory(b) => b.extend_from_slice(data),
                Sink::File(f) => {
                    if f.write_all(data).is_err() {
                        write_failed = true;
                        return Ok(0);
                    }
                }
            }
            Ok(data.len())
        });
        let set = set.and_then(|()| {
            transfer.progress_function(|total, done, _, _| {
                if last_tick.elapsed() < Duration::from_millis(500) {
                    return true;
                }
                last_tick = Instant::now();
                let total = (total > 0.0).then_some(total as u64);
                if !watch.tick(done as u64, total) {
                    stopped = true;
                    return false;
                }
                true
            })
        });
        set.and_then(|()| transfer.perform())
    };
    if let Err(e) = result {
        if !stopped && !over && !write_failed {
            // The shell keeps this line in its log, so a failure can be told apart there.
            eprintln!("{}: {e}", url.host); // text-check: not for people (log)
        }
        return Err(if stopped {
            HttpError::Cancelled
        } else if over {
            HttpError::TooBig
        } else if write_failed {
            HttpError::Write
        } else if e.is_filesize_exceeded() {
            HttpError::TooBig
        } else if e.is_peer_failed_verification() || e.is_ssl_cacert() || e.is_ssl_certproblem() {
            HttpError::Certificate
        } else if e.is_couldnt_resolve_host()
            || e.is_couldnt_resolve_proxy()
            || e.is_couldnt_connect()
            || e.is_operation_timedout()
            || e.is_send_error()
            || e.is_recv_error()
            || e.is_got_nothing()
            || e.is_ssl_connect_error()
            || e.is_partial_file()
        {
            HttpError::Offline
        } else {
            HttpError::Other
        });
    }
    let code = easy.response_code().map_err(|_| HttpError::Other)?;
    match code {
        200..=299 => {}
        301 | 302 | 303 | 307 | 308 => {
            let next = easy
                .redirect_url()
                .ok()
                .flatten()
                .and_then(|r| url.join(r))
                .ok_or(HttpError::Redirects)?;
            return Ok(Hop::Redirect(next));
        }
        401 | 403 => return Err(HttpError::SignIn),
        404 => return Err(HttpError::NotFound),
        410 => return Err(HttpError::Gone),
        408 | 502 | 503 | 504 => return Err(HttpError::Offline),
        c => return Err(HttpError::Status(c)),
    }
    let media_type = easy
        .content_type()
        .ok()
        .flatten()
        .map(crate::feed::bare_type)
        .filter(|t| !t.is_empty());
    Ok(Hop::Done { media_type, size })
}
