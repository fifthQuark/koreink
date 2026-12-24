// SPDX-License-Identifier: MIT OR Apache-2.0
//! Print what the shell sees of Wi-Fi, for checking against a NetworkManager (real or fake).
#![forbid(unsafe_code)]
#![allow(clippy::print_stdout, missing_docs)]

fn main() {
    let Some(w) = koreink_shell::wifi::Wifi::find() else {
        println!("no wifi");
        return;
    };
    println!("enabled={} connected={:?}", w.enabled(), w.connected());
    for n in w.networks() {
        println!("{n:?}");
    }
    let args: Vec<String> = std::env::args().collect();
    if let Some(name) = args.get(1) {
        let n = w.networks().into_iter().find(|n| &n.ssid == name);
        if let Some(n) = n {
            println!("join: {:?}", w.join(&n, args.get(2).map(String::as_str)));
            println!("connected={:?}", w.connected());
        }
    }
}
