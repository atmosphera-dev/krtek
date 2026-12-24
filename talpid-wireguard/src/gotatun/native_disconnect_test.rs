#[tokio::test]
async fn native_monitor_disconnect_aborts_pending_ephemeral_negotiation_promptly() {
    let mut config = config();
    config.quantum_resistant = true;
    let (ready, pending) = tokio::sync::oneshot::channel();
    let (completed, completion) = tokio::sync::oneshot::channel();
    let monitor = tokio::spawn(async move {
        let bypass: Arc<dyn SocketBypass> = Arc::new(NoopBypass);
        let negotiation = crate::ephemeral::negotiate_ephemeral_peers(&config, 3, None, &bypass);
        tokio::pin!(negotiation);
        std::future::poll_fn(|cx| {
            assert!(std::future::Future::poll(negotiation.as_mut(), cx).is_pending());
            std::task::Poll::Ready(())
        })
        .await;
        ready.send(()).unwrap();
        let _ = negotiation.await;
        let _ = completed.send(());
    });
    tokio::time::timeout(Duration::from_secs(2), pending)
        .await
        .unwrap()
        .unwrap();
    let (close, close_rx) = futures::channel::oneshot::channel();
    let (events, event_rx) = std::sync::mpsc::channel();
    let (cancellation, _receiver) = CancelToken::new();
    let observed_cancellation = cancellation.clone();
    close.send(()).unwrap();
    tokio::time::timeout(
        Duration::from_millis(250),
        crate::close_android_monitor(false, close_rx, cancellation, monitor, events),
    )
    .await
    .expect("Native disconnect waited for negotiation");
    assert!(!observed_cancellation.is_closed());
    assert!(matches!(event_rx.try_recv(), Ok(crate::CloseMsg::Stop)));
    assert!(
        tokio::time::timeout(Duration::from_millis(250), completion)
            .await
            .unwrap()
            .is_err(),
        "negotiation finished instead of being aborted"
    );
}
