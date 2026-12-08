use super::*;
use hickory_net::runtime::iocompat::AsyncIoTokioAsStd;
use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};

#[tokio::test(start_paused = true)]
async fn home_admission_managed_dot_relays_opaque_bytes_and_half_closes_without_a_dns_deadline() {
    let (mut app, client) = tokio::io::duplex(128);
    let (upstream, mut resolver) = tokio::io::duplex(256);
    let flow = FlowLog::new("[fd00::53]:853".parse().unwrap());
    let request = vec![0x16; COPY_BYTES * 3 + 5];
    let answer = vec![0x17; COPY_BYTES * 2 + 1];
    let (relayed, (), ()) = tokio::join!(
        relay(
            AsyncIoTokioAsStd(client),
            AsyncIoTokioAsStd(upstream),
            || true,
            &flow
        ),
        async {
            app.write_all(&request).await.unwrap();
            app.shutdown().await.unwrap();
            let mut received = Vec::new();
            app.read_to_end(&mut received).await.unwrap();
            assert_eq!(received, answer);
        },
        async {
            let mut received = Vec::new();
            resolver.read_to_end(&mut received).await.unwrap();
            assert_eq!(received, request);
            // A slow response is still delivered. Only the Android side owns
            // its handshake timing; there is no proxy DNS-message deadline.
            tokio::time::sleep(std::time::Duration::from_secs(30)).await;
            resolver.write_all(&answer).await.unwrap();
            resolver.shutdown().await.unwrap();
        },
    );
    relayed.unwrap();
    assert_eq!(flow.sent.load(Ordering::Relaxed), request.len() as u64);
    assert_eq!(flow.received.load(Ordering::Relaxed), answer.len() as u64);
}

#[tokio::test]
async fn home_admission_managed_dot_cannot_forward_bytes_after_its_scope_retires() {
    let (mut app, client) = tokio::io::duplex(32);
    let (upstream, mut resolver) = tokio::io::duplex(32);
    let flow = FlowLog::new("192.0.2.53:853".parse().unwrap());
    app.write_all(b"opaque input").await.unwrap();
    let result = relay(
        AsyncIoTokioAsStd(client),
        AsyncIoTokioAsStd(upstream),
        || false,
        &flow,
    )
    .await;
    assert_eq!(result.unwrap_err().kind(), io::ErrorKind::PermissionDenied);
    assert_eq!(resolver.read(&mut [0]).await.unwrap(), 0);
    assert!(!flow.received());
    assert_eq!(flow.sent.load(Ordering::Relaxed), 0);
}
