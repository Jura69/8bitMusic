// SPDX-License-Identifier: GPL-3.0-or-later
#![cfg(windows)]
//! Windows ASIO audio output backend via custom COM IASIO vtable FFI.

#[cfg(test)]
mod tests {
    #[test]
    fn crate_builds() {}
}
