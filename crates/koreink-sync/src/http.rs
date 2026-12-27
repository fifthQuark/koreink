// SPDX-License-Identifier: MIT OR Apache-2.0
//! Minimal JSON HTTP client over the system's libcurl (D53) for KOSync and CrossPoint Sync.

use std::io::Read;
use std::time::Duration;

use curl::easy::{Easy, List};

/// Connection timeout.
const CONNECT_TIMEOUT: Duration = Duration::from_secs(15);
/// Total request timeout.
const TIMEOUT: Duration = Duration::from_secs(20);
/// Maximum response body size read into memory (4 MiB).
const MAX_BODY: usize = 4 * 1024 * 1024;
const USER_AGENT: &str = concat!("KoreInk-Sync/", env!("CARGO_PKG_VERSION"));

/// What went wrong with a sync request or operation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SyncError {
    /// Network unreachable, DNS failure, timeout, or server disconnected.
    Offline,
    /// TLS certificate could not be verified.
    Certificate,
    /// Invalid server URL.
    BadAddress,
    /// Invalid user name or password credentials (HTTP 401 / 403 auth).
    Unauthorized,
    /// User name is already registered (HTTP 402 / 409 on registration).
    Taken,
    /// Registration disabled or invalid request body (HTTP 403).
    Forbidden,
    /// Server returned another non-success HTTP status code.
    Server(u32),
    /// Response could not be parsed as expected JSON.
    InvalidResponse,
    /// Local filesystem / library error.
    Local(String),
}

/// Perform one HTTP request against `base_url + path` with KOSync auth headers.
pub(crate) fn request(
    base_url: &str,
    user: &str,
    key: &str,
    method: &str,
    path: &str,
    body: Option<&str>,
) -> Result<(u32, String), SyncError> {
    let base = base_url.trim_end_matches('/');
    if base.is_empty() || (!base.starts_with("https://") && !base.starts_with("http://")) {
        return Err(SyncError::BadAddress);
    }
    let url = format!("{base}{path}");
    let (code, answer) = request_url(&url, user, key, method, body)?;
    Ok((code, String::from_utf8_lossy(&answer).into_owned()))
}

/// `GET` a picture or other file at a full `url`, with no account headers, so they never reach
/// another site (a cover from a catalog the server names).
pub(crate) fn get_bytes(url: &str) -> Result<(u32, Vec<u8>), SyncError> {
    if !url.starts_with("https://") && !url.starts_with("http://") {
        return Err(SyncError::BadAddress);
    }
    request_url(url, "", "", "GET", None)
}

/// `request` with a full address, giving the answer as bytes.
pub(crate) fn request_url(
    url: &str,
    user: &str,
    key: &str,
    method: &str,
    body: Option<&str>,
) -> Result<(u32, Vec<u8>), SyncError> {
    let mut easy = Easy::new();
    let setup = |easy: &mut Easy| -> Result<(), curl::Error> {
        easy.url(url)?;
        easy.connect_timeout(CONNECT_TIMEOUT)?;
        easy.timeout(TIMEOUT)?;
        easy.useragent(USER_AGENT)?;
        easy.signal(false)?;
        easy.follow_location(false)?;
        let mut headers = List::new();
        // text-check: not for people (HTTP headers)
        headers.append("Accept: application/vnd.koreader.v1+json")?;
        // text-check: not for people (HTTP headers)
        headers.append("Content-Type: application/json")?;
        if !user.is_empty() {
            // text-check: not for people (HTTP header)
            headers.append(&format!("x-auth-user: {user}"))?;
        }
        if !key.is_empty() {
            // text-check: not for people (HTTP header)
            headers.append(&format!("x-auth-key: {key}"))?;
        }
        easy.http_headers(headers)?;
        match method {
            "GET" => easy.get(true)?,
            "POST" => easy.post(true)?,
            _ => easy.custom_request(method)?,
        }
        if let Some(b) = body {
            let len = b.len() as u64;
            easy.post_field_size(len)?;
            if method != "POST" {
                easy.upload(true)?;
                easy.in_filesize(len)?;
            }
        }
        Ok(())
    };
    setup(&mut easy).map_err(|_| SyncError::BadAddress)?;

    let send = body.unwrap_or("").as_bytes();
    let mut answer = Vec::new();
    let mut too_big = false;
    let result = {
        let mut out = send;
        let mut transfer = easy.transfer();
        let set = transfer.read_function(|buf| Ok(out.read(buf).unwrap_or(0)));
        let set = set.and_then(|()| {
            transfer.write_function(|data| {
                if answer.len().saturating_add(data.len()) > MAX_BODY {
                    too_big = true;
                    return Ok(0);
                }
                answer.extend_from_slice(data);
                Ok(data.len())
            })
        });
        set.and_then(|()| transfer.perform())
    };
    if let Err(e) = result {
        if too_big {
            return Err(SyncError::InvalidResponse);
        }
        return Err(
            if e.is_peer_failed_verification() || e.is_ssl_cacert() || e.is_ssl_certproblem() {
                SyncError::Certificate
            } else {
                SyncError::Offline
            },
        );
    }
    let code = easy.response_code().map_err(|_| SyncError::Offline)?;
    Ok((code, answer))
}
