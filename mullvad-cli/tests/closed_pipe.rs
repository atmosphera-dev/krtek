//! The real command with a real pipe: in the unit tests no signal can end it.
#![cfg(unix)]

use std::process::{Command, Stdio};

/// The next line comes by itself, also without a service.
#[test]
fn the_connections_end_in_order_when_nobody_reads_them_any_more() {
    for arguments in [&["connections"][..], &["connections", "--listen"]] {
        let mut command = Command::new(env!("CARGO_BIN_EXE_mullvad"))
            .args(["status", "--json"])
            .args(arguments)
            .env("KRTEK_RPC_SOCKET_PATH", "/nonexistent/krtek")
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        drop(command.stdout.take());
        let status = command.wait().unwrap();
        assert_eq!(status.code(), Some(0), "{arguments:?}: {status}");
    }
}
