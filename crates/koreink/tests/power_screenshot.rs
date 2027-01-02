// SPDX-License-Identifier: MIT OR Apache-2.0
//! Power and Page Down together take a screenshot, as on Android (docs/25); Power alone still
//! sleeps or wakes, and Page Down alone still turns the page.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use common::compositor;
use koreink::buttons::{Buttons, Chosen};
use koreink::gesture::Action;

/// A keyboard's own Page Down key.
const PAGE_DOWN: u32 = 109;
const KEYBOARD: &str = "Some Keyboard";

fn asks(c: &mut koreink::run::Compositor) -> Vec<Action> {
    std::mem::take(&mut c.state.shell_asks)
}

#[test]
fn power_alone_sleeps_when_let_go() {
    let mut c = compositor("generic-mono16", 64, 48);
    c.state.power_key(true);
    assert_eq!(asks(&mut c), vec![], "nothing yet, Page Down may follow");
    c.state.power_key(false);
    assert_eq!(asks(&mut c), vec![Action::Sleep]);
}

#[test]
fn power_then_page_down_takes_a_screenshot_and_turns_no_page() {
    let mut c = compositor("generic-mono16", 64, 48);
    c.state.power_key(true);
    assert!(
        c.state.page_key(KEYBOARD, PAGE_DOWN, true),
        "the press is taken"
    );
    assert!(
        c.state.page_key(KEYBOARD, PAGE_DOWN, false),
        "and its release"
    );
    c.state.power_key(false);
    assert_eq!(asks(&mut c), vec![Action::Screenshot], "and no sleep");
}

#[test]
fn page_down_then_power_takes_a_screenshot() {
    let mut c = compositor("generic-mono16", 64, 48);
    // This keyboard sends Page Down itself, so its press and release reach the app as they are.
    assert!(!c.state.page_key(KEYBOARD, PAGE_DOWN, true));
    c.state.power_key(true);
    c.state.power_key(false);
    assert!(!c.state.page_key(KEYBOARD, PAGE_DOWN, false));
    assert_eq!(asks(&mut c), vec![Action::Screenshot]);
}

#[test]
fn page_down_alone_still_turns_the_page() {
    let mut c = compositor("generic-mono16", 64, 48);
    assert!(!c.state.page_key(KEYBOARD, PAGE_DOWN, true));
    assert!(!c.state.page_key(KEYBOARD, PAGE_DOWN, false));
    assert_eq!(asks(&mut c), vec![]);
}

#[test]
fn with_the_switch_off_power_sleeps_at_once() {
    let mut c = compositor("generic-mono16", 64, 48);
    c.state.buttons = Buttons::new(
        &[],
        &[],
        Chosen {
            power_screenshot_off: true,
            ..Chosen::standard()
        },
    );
    c.state.power_key(true);
    assert_eq!(asks(&mut c), vec![Action::Sleep]);
    assert!(
        !c.state.page_key(KEYBOARD, PAGE_DOWN, true),
        "Page Down turns the page"
    );
    c.state.power_key(false);
    assert_eq!(asks(&mut c), vec![]);
}

#[test]
fn a_release_whose_press_was_lost_still_wakes() {
    let mut c = compositor("generic-mono16", 64, 48);
    c.state.power_key(false);
    assert_eq!(asks(&mut c), vec![Action::Sleep]);
}

#[test]
fn the_switch_reads_back_from_the_buttons_file() {
    assert!(!Chosen::parse("").power_screenshot_off, "on at first");
    assert!(Chosen::parse("power_screenshot = false\n").power_screenshot_off);
}
