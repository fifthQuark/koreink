// SPDX-License-Identifier: MIT OR Apache-2.0
//! The only module of `koreink-auth` where `unsafe` is allowed: the few calls into Linux-PAM's
//! `libpam` (`pam_start`, `pam_authenticate`, `pam_acct_mgmt`, `pam_end`) and its conversation
//! callback. Every `unsafe` block has a `// SAFETY:` comment.
#![allow(unsafe_code)]

use std::ffi::{CString, c_char, c_int, c_void};

/// What PAM said.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Answer {
    /// The secret is right and the account may be used.
    Right,
    /// Wrong, or the account may not be used now.
    Wrong,
    /// PAM could not be started for this service and user.
    CannotStart,
}

#[repr(C)]
struct PamMessage {
    msg_style: c_int,
    msg: *const c_char,
}

#[repr(C)]
struct PamResponse {
    resp: *mut c_char,
    resp_retcode: c_int,
}

type Conv = extern "C" fn(
    num_msg: c_int,
    msg: *mut *const PamMessage,
    resp: *mut *mut PamResponse,
    appdata: *mut c_void,
) -> c_int;

#[repr(C)]
struct PamConv {
    conv: Conv,
    appdata_ptr: *mut c_void,
}

#[repr(C)]
struct PamHandle {
    _private: [u8; 0],
}

const PAM_SUCCESS: c_int = 0;
const PAM_BUF_ERR: c_int = 5;
const PAM_CONV_ERR: c_int = 19;
const PAM_PROMPT_ECHO_OFF: c_int = 1;
const PAM_PROMPT_ECHO_ON: c_int = 2;
/// The longest conversation accepted; PAM's own limit is 32.
const MAX_MESSAGES: c_int = 32;

#[link(name = "pam")]
unsafe extern "C" {
    fn pam_start(
        service: *const c_char,
        user: *const c_char,
        conv: *const PamConv,
        pamh: *mut *mut PamHandle,
    ) -> c_int;
    fn pam_authenticate(pamh: *mut PamHandle, flags: c_int) -> c_int;
    fn pam_acct_mgmt(pamh: *mut PamHandle, flags: c_int) -> c_int;
    fn pam_end(pamh: *mut PamHandle, status: c_int) -> c_int;
}

/// Answers every hidden prompt with the secret; any prompt that shows what is typed gets
/// nothing, since the user name is already known. Messages are ignored.
extern "C" fn converse(
    num_msg: c_int,
    msg: *mut *const PamMessage,
    resp: *mut *mut PamResponse,
    appdata: *mut c_void,
) -> c_int {
    if num_msg <= 0
        || num_msg > MAX_MESSAGES
        || msg.is_null()
        || resp.is_null()
        || appdata.is_null()
    {
        return PAM_CONV_ERR;
    }
    let count = num_msg as usize;
    // SAFETY: PAM frees the answers with free(), so they come from calloc; the size is checked
    // above and the memory is zeroed, so every pointer in it starts as null.
    let answers =
        unsafe { libc::calloc(count, std::mem::size_of::<PamResponse>()).cast::<PamResponse>() };
    if answers.is_null() {
        return PAM_BUF_ERR;
    }
    // SAFETY: appdata is the CString that `authenticate` passed to pam_start, and it lives
    // until pam_end returns.
    let secret = unsafe { &*appdata.cast::<CString>() };
    for i in 0..count {
        // SAFETY: Linux-PAM passes an array of `num_msg` pointers to messages; i < num_msg.
        let message = unsafe { *msg.add(i) };
        if message.is_null() {
            continue;
        }
        // SAFETY: a non-null message pointer from PAM points at a valid message.
        let style = unsafe { (*message).msg_style };
        if style == PAM_PROMPT_ECHO_OFF {
            // SAFETY: strdup copies the NUL-terminated secret into memory PAM will free.
            let copy = unsafe { libc::strdup(secret.as_ptr()) };
            if copy.is_null() {
                free_answers(answers, count);
                return PAM_BUF_ERR;
            }
            // SAFETY: i < count, inside the calloc'd array.
            unsafe { (*answers.add(i)).resp = copy };
        } else if style == PAM_PROMPT_ECHO_ON {
            free_answers(answers, count);
            return PAM_CONV_ERR;
        }
    }
    // SAFETY: resp is a valid place to put the answers, checked non-null above.
    unsafe { *resp = answers };
    PAM_SUCCESS
}

fn free_answers(answers: *mut PamResponse, count: usize) {
    for i in 0..count {
        // SAFETY: i < count, inside the calloc'd array; each resp is null or from strdup.
        unsafe { libc::free((*answers.add(i)).resp.cast()) };
    }
    // SAFETY: answers came from calloc and is freed once.
    unsafe { libc::free(answers.cast()) };
}

/// Ask PAM's `service` whether `secret` opens `user`'s account.
pub fn authenticate(service: &str, user: &str, secret: &[u8]) -> Answer {
    let (Ok(service), Ok(user), Ok(secret)) = (
        CString::new(service),
        CString::new(user),
        CString::new(secret.to_vec()),
    ) else {
        return Answer::Wrong;
    };
    let mut secret = Box::new(secret);
    let conv = PamConv {
        conv: converse,
        appdata_ptr: std::ptr::from_mut::<CString>(&mut secret).cast(),
    };
    let mut handle: *mut PamHandle = std::ptr::null_mut();
    // SAFETY: the strings are NUL-terminated and outlive the handle; conv and the secret it
    // points to live until pam_end below; handle is written by pam_start.
    let started = unsafe {
        pam_start(
            service.as_ptr(),
            user.as_ptr(),
            &raw const conv,
            &raw mut handle,
        )
    };
    if started != PAM_SUCCESS || handle.is_null() {
        return Answer::CannotStart;
    }
    // SAFETY: handle came from a successful pam_start.
    let mut status = unsafe { pam_authenticate(handle, 0) };
    if status == PAM_SUCCESS {
        // SAFETY: as above.
        status = unsafe { pam_acct_mgmt(handle, 0) };
    }
    // SAFETY: as above; the handle is not used after this.
    unsafe { pam_end(handle, status) };
    // Clear the secret before it is freed.
    let mut bytes = std::mem::take(&mut *secret).into_bytes();
    bytes.iter_mut().for_each(|b| *b = 0);
    if status == PAM_SUCCESS {
        Answer::Right
    } else {
        Answer::Wrong
    }
}
