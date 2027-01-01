//! The real command with a real pipe: in the unit tests no signal can end it.
#![cfg(unix)]

use std::{io::pipe, process::Command};

/// The next line comes by itself, also without a service.
#[test]
fn the_connections_end_in_order_when_nobody_reads_them_any_more() {
    for arguments in [&["connections"][..], &["connections", "--listen"]] {
        // Before the command starts, or its only line could still find a reader.
        let (reader, writer) = pipe().unwrap();
        drop(reader);
        let status = Command::new(env!("CARGO_BIN_EXE_mullvad"))
            .args(["status", "--json"])
            .args(arguments)
            .env("KRTEK_RPC_SOCKET_PATH", "/nonexistent/krtek")
            .stdout(writer)
            .status()
            .unwrap();
        assert_eq!(status.code(), Some(0), "{arguments:?}: {status}");
    }
}
