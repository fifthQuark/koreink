// SPDX-License-Identifier: MIT OR Apache-2.0
//! The only module where `unsafe` is allowed: buffer mapping, passing file descriptors, and
//! reading the seat keymap. Every `unsafe` block needs a `// SAFETY:` comment.
#![allow(unsafe_code)]

use std::fs::File;
use std::io::{IoSlice, IoSliceMut};
use std::mem::MaybeUninit;
use std::os::fd::{AsFd, BorrowedFd, OwnedFd};
use std::os::unix::net::UnixStream;

use rustix::fs::{MemfdFlags, SealFlags, fcntl_add_seals, ftruncate, memfd_create};
use rustix::net::{
    RecvAncillaryBuffer, RecvAncillaryMessage, RecvFlags, SendAncillaryBuffer,
    SendAncillaryMessage, SendFlags, recvmsg, sendmsg,
};

/// A memory file of `size` bytes that can never shrink or grow, for sharing frames with a
/// presenter bridge (docs/03).
pub fn sealed_memfd(name: &str, size: u64) -> std::io::Result<File> {
    let fd = memfd_create(name, MemfdFlags::CLOEXEC | MemfdFlags::ALLOW_SEALING)?;
    ftruncate(&fd, size)?;
    fcntl_add_seals(&fd, SealFlags::SHRINK | SealFlags::GROW | SealFlags::SEAL)?;
    Ok(File::from(fd))
}

/// Send `data` and, in the same message, the file descriptor `fd`.
pub fn send_with_fd(stream: &UnixStream, data: &[u8], fd: BorrowedFd<'_>) -> std::io::Result<()> {
    let mut space = [MaybeUninit::uninit(); rustix::cmsg_space!(ScmRights(1))];
    let mut control = SendAncillaryBuffer::new(&mut space);
    let fds = [fd];
    if !control.push(SendAncillaryMessage::ScmRights(&fds)) {
        return Err(std::io::Error::other("control buffer too small"));
    }
    let sent = sendmsg(
        stream.as_fd(),
        &[IoSlice::new(data)],
        &mut control,
        SendFlags::NOSIGNAL,
    )?;
    if sent != data.len() {
        // The descriptor went with the first part; send the rest plainly.
        std::io::Write::write_all(&mut &*stream, data.get(sent..).unwrap_or_default())?;
    }
    Ok(())
}

/// Receive into `buf`, adding any file descriptors that arrive to `fds`. Returns the bytes read.
pub fn recv_with_fds(
    stream: &UnixStream,
    buf: &mut [u8],
    fds: &mut Vec<OwnedFd>,
) -> std::io::Result<usize> {
    let mut space = [MaybeUninit::uninit(); rustix::cmsg_space!(ScmRights(4))];
    let mut control = RecvAncillaryBuffer::new(&mut space);
    let msg = recvmsg(
        stream.as_fd(),
        &mut [IoSliceMut::new(buf)],
        &mut control,
        RecvFlags::CMSG_CLOEXEC,
    )?;
    for m in control.drain() {
        if let RecvAncillaryMessage::ScmRights(received) = m {
            fds.extend(received);
        }
    }
    Ok(msg.bytes)
}

/// Run `f` with the seat keyboard's xkb keymap, to look keys up in it (see `typing`).
///
/// Smithay hands the keymap out only through an `unsafe` getter, whose rule is that no
/// reference count of it may outlive the `Xkb`. `f` only gets a borrow, for the length of the call.
/// It must not clone the keymap: `xkb::Keymap::clone` takes a new reference count.
pub fn with_keymap<T>(
    xkb: &smithay::input::keyboard::Xkb,
    f: impl FnOnce(&smithay::input::keyboard::xkb::Keymap) -> T,
) -> T {
    // SAFETY: the keymap is borrowed for this call only and the borrow cannot escape `f`, so no
    // reference count is taken and none outlives `xkb`. `f` is documented not to clone it.
    let keymap = unsafe { xkb.keymap() };
    f(keymap)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Read;
    use std::os::unix::fs::FileExt;

    #[test]
    fn a_sealed_memfd_crosses_a_socket() {
        let file = sealed_memfd("koreink-test", 64).unwrap();
        file.write_all_at(b"panel", 0).unwrap();
        assert!(file.set_len(128).is_err(), "sealed against growing");
        let (a, b) = UnixStream::pair().unwrap();
        send_with_fd(&a, b"{\"buffer\":0}\n", file.as_fd()).unwrap();
        let mut fds = Vec::new();
        let mut buf = [0u8; 64];
        let n = recv_with_fds(&b, &mut buf, &mut fds).unwrap();
        assert_eq!(&buf[..n], b"{\"buffer\":0}\n");
        let mut got = String::new();
        File::from(fds.remove(0))
            .take(5)
            .read_to_string(&mut got)
            .unwrap();
        assert_eq!(got, "panel");
    }
}
