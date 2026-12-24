// SPDX-License-Identifier: MIT OR Apache-2.0
//! `koreink-opds`: started by the shell, speaks plugin protocol 1 on standard input and output.
#![forbid(unsafe_code)]

fn main() {
    let input = std::io::BufReader::new(std::io::stdin());
    koreink_opds::plugin::run(input, std::io::stdout().lock());
}
