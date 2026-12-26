//! What happens to the ranges when Android takes the interface away.
use super::*;
use mullvad_types::settings::local_network_access::status::UnprotectedReason;
use tokio::time::Instant;

const OFF: (TargetState, TunnelPhase) = (TargetState::Unsecured, TunnelPhase::Disconnected);
const PAUSE: Duration = Duration::from_secs(4);

async fn hold(policy: &LocalNetworkAccess) -> (Arc<Control>, LocalNetworkRuntime<FakeFactory>) {
    let control = Arc::new(Control::default());
    let mut runtime = make_runtime(None, control.clone());
    runtime.update(policy, OFF.0, OFF.1).await;
    assert_eq!(control.starts.load(SeqCst), 1);
    (control, runtime)
}

fn take_away(control: &Control) {
    control
        .state
        .lock()
        .unwrap()
        .as_ref()
        .unwrap()
        .send_replace(OwnerState::Failed);
}

/// The daemon's event loop, without its other events.
async fn run(
    runtime: &mut LocalNetworkRuntime<FakeFactory>,
    policy: &LocalNetworkAccess,
    duration: Duration,
) {
    run_with(runtime, policy, OFF, duration).await;
}

async fn run_with(
    runtime: &mut LocalNetworkRuntime<FakeFactory>,
    policy: &LocalNetworkAccess,
    mullvad: (TargetState, TunnelPhase),
    duration: Duration,
) {
    let end = Instant::now() + duration;
    loop {
        let owner = {
            let (feed, owner, other) = runtime.notifications();
            tokio::select! {
                biased;
                _ = owner => true,
                _ = feed => false,
                _ = other => false,
                _ = tokio::time::sleep_until(end) => return,
            }
        };
        if owner {
            runtime.owner_changed(policy, mullvad.0, mullvad.1);
        }
        runtime.internal_update(policy, mullvad.0, mullvad.1).await;
    }
}

#[tokio::test(start_paused = true)]
async fn a_loss_with_mullvad_off_leads_to_exactly_one_new_set_up() {
    for policy in [
        policy(),
        wireguard_only_policy(true),
        wireguard_only_policy(false),
    ] {
        let (control, mut runtime) = hold(&policy).await;
        take_away(&control);
        // Revocation and the network callback are two reports of one loss.
        run(&mut runtime, &policy, PAUSE / 2).await;
        take_away(&control);
        run(&mut runtime, &policy, PAUSE / 4).await;
        assert_eq!(control.starts.load(SeqCst), 1);
        assert_eq!(runtime.status().forwarding, ForwardingAvailability::Failed);
        assert_eq!(
            runtime.status().unprotected,
            Some(UnprotectedReason::Interrupted)
        );
        run(&mut runtime, &policy, PAUSE).await;
        assert_eq!(control.starts.load(SeqCst), 2);
        assert_ne!(runtime.status().forwarding, ForwardingAvailability::Failed);
        assert_eq!(runtime.status().unprotected, None);
        run(&mut runtime, &policy, Duration::from_secs(600)).await;
        assert_eq!(control.starts.load(SeqCst), 2);
        runtime.shutdown().await.unwrap();
    }
}

#[tokio::test(start_paused = true)]
async fn failing_attempts_are_repeated_with_growing_pauses() {
    let policy = policy();
    let (control, mut runtime) = hold(&policy).await;
    control.fail_start.store(true, SeqCst);
    take_away(&control);
    let begin = Instant::now();
    let mut attempts = vec![];
    while attempts.len() < 7 {
        let starts = control.starts.load(SeqCst);
        run(&mut runtime, &policy, Duration::from_secs(1)).await;
        if control.starts.load(SeqCst) != starts {
            assert_eq!(control.starts.load(SeqCst), starts + 1);
            attempts.push(begin.elapsed().as_secs());
        }
    }
    let pauses: Vec<_> = std::iter::once(attempts[0])
        .chain(attempts.windows(2).map(|pair| pair[1] - pair[0]))
        .collect();
    assert_eq!(pauses, [4, 8, 16, 32, 60, 60, 60]);
    control.fail_start.store(false, SeqCst);
    run(&mut runtime, &policy, Duration::from_secs(61)).await;
    assert_eq!(runtime.status().forwarding, ForwardingAvailability::Active);
    runtime.shutdown().await.unwrap();
}

/// Android confirms the interface too late, as on a very slow phone. The owner
/// then only reports that it did not become ready.
#[tokio::test(start_paused = true)]
async fn a_set_up_that_times_out_is_reported_and_repeated() {
    for policy in [policy(), wireguard_only_policy(true)] {
        let control = Arc::new(Control::default());
        let mut runtime = make_runtime(None, control.clone());
        control.fail_ready.store(true, SeqCst);
        runtime.update(&policy, OFF.0, OFF.1).await;
        run(&mut runtime, &policy, Duration::from_millis(1)).await;
        let status = runtime.status();
        assert_eq!(status.forwarding, ForwardingAvailability::Failed);
        assert_eq!(status.unprotected, Some(UnprotectedReason::Interrupted));
        run(&mut runtime, &policy, PAUSE * 2).await;
        assert_eq!(control.starts.load(SeqCst), 2);
        control.fail_ready.store(false, SeqCst);
        run(&mut runtime, &policy, PAUSE * 2).await;
        assert_eq!(control.starts.load(SeqCst), 3);
        assert_eq!(runtime.status().unprotected, None);
        runtime.shutdown().await.unwrap();
    }
}

/// The owner says that it is not ready before its state changes.
#[tokio::test(start_paused = true)]
async fn a_set_up_that_failed_late_can_be_repeated_at_once() {
    let policy = policy();
    let control = Arc::new(Control::default());
    let mut runtime = make_runtime(None, control.clone());
    control.hold_ready.store(true, SeqCst);
    runtime.update(&policy, OFF.0, OFF.1).await;
    control.fail_ready.store(true, SeqCst);
    control.hold_ready.store(false, SeqCst);
    run(&mut runtime, &policy, Duration::from_millis(1)).await;
    assert_eq!(control.starts.load(SeqCst), 1);
    control.fail_ready.store(false, SeqCst);
    runtime.update(&policy, OFF.0, OFF.1).await;
    assert_eq!(control.starts.load(SeqCst), 2);
    run(&mut runtime, &policy, Duration::from_millis(1)).await;
    assert_eq!(runtime.status().unprotected, None);
    runtime.shutdown().await.unwrap();
}

#[tokio::test(start_paused = true)]
async fn a_set_up_without_any_answer_is_reported_until_it_comes() {
    let policy = wireguard_only_policy(true);
    let (control, mut runtime) = hold(&policy).await;
    control.hold_ready.store(true, SeqCst);
    take_away(&control);
    run(&mut runtime, &policy, Duration::from_secs(600)).await;
    // Android is still busy with the one attempt.
    assert_eq!(control.starts.load(SeqCst), 2);
    assert_eq!(
        runtime.status().unprotected,
        Some(UnprotectedReason::Interrupted)
    );
    control.hold_ready.store(false, SeqCst);
    run(&mut runtime, &policy, Duration::from_millis(1)).await;
    assert_eq!(runtime.status().unprotected, None);
    runtime.shutdown().await.unwrap();

    // The very first one: nothing was lost, and nothing failed.
    let control = Arc::new(Control::default());
    let mut runtime = make_runtime(None, control.clone());
    control.hold_ready.store(true, SeqCst);
    runtime.update(&policy, OFF.0, OFF.1).await;
    run(&mut runtime, &policy, Duration::from_secs(1)).await;
    assert_eq!(runtime.status().unprotected, None);
    run(&mut runtime, &policy, Duration::from_secs(600)).await;
    assert_eq!(
        runtime.status().unprotected,
        Some(UnprotectedReason::Interrupted)
    );
    control.hold_ready.store(false, SeqCst);
    runtime.shutdown().await.unwrap();
}

#[tokio::test(start_paused = true)]
async fn a_missing_interface_is_reported_while_mullvad_is_not_off_too() {
    let policy = policy();
    for phase in [TunnelPhase::Connecting, TunnelPhase::Error] {
        let mullvad = (TargetState::Secured, phase);
        let (control, mut runtime) = hold(&policy).await;
        runtime
            .update(&policy, mullvad.0, TunnelPhase::Connecting)
            .await;
        run_with(&mut runtime, &policy, mullvad, Duration::from_secs(600)).await;
        assert_eq!(runtime.status().unprotected, None, "it is still there");
        let starts = control.starts.load(SeqCst);
        take_away(&control);
        run_with(&mut runtime, &policy, mullvad, Duration::from_secs(1)).await;
        assert_eq!(runtime.status().unprotected, None, "Mullvad replaces it");
        run_with(&mut runtime, &policy, mullvad, Duration::from_secs(600)).await;
        assert_eq!(
            runtime.status().unprotected,
            Some(UnprotectedReason::Interrupted)
        );
        // Setting it up stays Mullvad's business, and so does the service.
        assert_eq!(control.starts.load(SeqCst), starts);
        assert!(control.ranges_waiting.lock().unwrap().is_empty());
        runtime.update(&policy, OFF.0, OFF.1).await;
        run(&mut runtime, &policy, Duration::from_millis(1)).await;
        assert_eq!(control.starts.load(SeqCst), starts + 1);
        assert_eq!(runtime.status().unprotected, None);
        runtime.shutdown().await.unwrap();
    }
}

#[tokio::test(start_paused = true)]
async fn android_settings_that_explain_the_loss_end_the_pause() {
    let policy = policy();
    let (control, mut runtime) = hold(&policy).await;
    take_away(&control);
    run(&mut runtime, &policy, PAUSE / 4).await;
    control.set_up_changes.send_modify(|c| c.possible += 1);
    run(&mut runtime, &policy, PAUSE / 4).await;
    assert_eq!(control.starts.load(SeqCst), 1);
    control.set_up_changes.send_modify(|c| c.explained += 1);
    run(&mut runtime, &policy, Duration::from_millis(1)).await;
    assert_eq!(control.starts.load(SeqCst), 2);
    runtime.shutdown().await.unwrap();
}

/// Held, but after so many losses that the next pause is the longest.
async fn hold_after_many_losses(
    policy: &LocalNetworkAccess,
) -> (Arc<Control>, LocalNetworkRuntime<FakeFactory>) {
    let (control, mut runtime) = hold(policy).await;
    for loss in 0..5 {
        take_away(&control);
        run(&mut runtime, policy, Duration::from_secs(61)).await;
        assert_eq!(control.starts.load(SeqCst), loss + 2);
    }
    (control, runtime)
}

#[tokio::test(start_paused = true)]
async fn android_settings_can_explain_the_loss_before_it_is_noticed() {
    let policy = policy();
    for age in [1, 10] {
        let (control, mut runtime) = hold_after_many_losses(&policy).await;
        control.set_up_changes.send_modify(|c| c.explained += 1);
        run(&mut runtime, &policy, Duration::from_secs(age)).await;
        take_away(&control);
        run(&mut runtime, &policy, Duration::from_secs(1)).await;
        let starts = if age == 1 { 7 } else { 6 };
        assert_eq!(control.starts.load(SeqCst), starts, "after {age} s");

        // One hint, one attempt: the next loss waits.
        run(&mut runtime, &policy, Duration::from_secs(61)).await;
        take_away(&control);
        run(&mut runtime, &policy, PAUSE).await;
        assert_eq!(control.starts.load(SeqCst), 7);
        runtime.shutdown().await.unwrap();
    }
}

#[tokio::test(start_paused = true)]
async fn android_settings_changed_during_a_set_up_that_fails_grant_another() {
    let policy = policy();
    let (control, mut runtime) = hold_after_many_losses(&policy).await;
    take_away(&control);
    control.hold_ready.store(true, SeqCst);
    run(&mut runtime, &policy, Duration::from_secs(61)).await;
    assert_eq!(control.starts.load(SeqCst), 7);
    control.set_up_changes.send_modify(|c| c.explained += 1);
    run(&mut runtime, &policy, Duration::from_secs(10)).await;
    assert_eq!(control.starts.load(SeqCst), 7, "one attempt at a time");
    control.fail_ready.store(true, SeqCst);
    control.hold_ready.store(false, SeqCst);
    run(&mut runtime, &policy, Duration::from_secs(30)).await;
    assert_eq!(control.starts.load(SeqCst), 8, "at once, but only once");
    runtime.shutdown().await.unwrap();
}

#[tokio::test(start_paused = true)]
async fn a_hint_from_the_time_with_mullvad_does_not_look_new_later() {
    let policy = policy();
    let mullvad = (TargetState::Secured, TunnelPhase::Connecting);
    let (control, mut runtime) = hold_after_many_losses(&policy).await;
    runtime.update(&policy, mullvad.0, mullvad.1).await;
    control.set_up_changes.send_modify(|c| c.explained += 1);
    run_with(&mut runtime, &policy, mullvad, Duration::from_secs(20)).await;
    runtime.update(&policy, OFF.0, OFF.1).await;
    let starts = control.starts.load(SeqCst);
    take_away(&control);
    run(&mut runtime, &policy, PAUSE / 2).await;
    assert_eq!(control.starts.load(SeqCst), starts);
    runtime.shutdown().await.unwrap();
}

#[tokio::test(start_paused = true)]
async fn nothing_is_set_up_after_switching_off_or_shutting_down_while_waiting() {
    for shut_down in [false, true] {
        let mut policy = policy();
        let (control, mut runtime) = hold(&policy).await;
        take_away(&control);
        run(&mut runtime, &policy, PAUSE / 2).await;
        if shut_down {
            runtime.begin_shutdown();
        } else {
            policy.enabled = false;
            runtime.update(&policy, OFF.0, OFF.1).await;
        }
        run(&mut runtime, &policy, Duration::from_secs(600)).await;
        assert_eq!(control.starts.load(SeqCst), 1);
        // Shutting down publishes nothing, and the ranges are still not held.
        assert_eq!(runtime.status().unprotected.is_some(), shut_down);
        runtime.shutdown().await.unwrap();
    }
}

#[tokio::test(start_paused = true)]
async fn mullvad_taking_the_interface_ends_the_wait() {
    let policy = policy();
    let (control, mut runtime) = hold(&policy).await;
    take_away(&control);
    run(&mut runtime, &policy, PAUSE / 2).await;
    runtime
        .update(&policy, TargetState::Secured, TunnelPhase::Connecting)
        .await;
    let starts = control.starts.load(SeqCst);
    // Only Krtek's own interface is set up again by itself.
    take_away(&control);
    let mullvad = (TargetState::Secured, TunnelPhase::Connecting);
    run_with(&mut runtime, &policy, mullvad, Duration::from_secs(600)).await;
    assert_eq!(control.starts.load(SeqCst), starts);
    runtime.shutdown().await.unwrap();
}

fn set_block(control: &Control, block: Option<SetUpBlock>, explained: bool) {
    *control.set_up_block.lock().unwrap() = block;
    control.set_up_changes.send_modify(|changes| {
        if explained {
            changes.explained += 1;
        } else {
            changes.possible += 1;
        }
    });
}

#[tokio::test(start_paused = true)]
async fn another_vpn_keeps_the_interface_until_it_is_gone() {
    let mut policy = policy();
    let (control, mut runtime) = hold(&policy).await;
    take_away(&control);
    run(&mut runtime, &policy, Duration::from_millis(300)).await;
    set_block(&control, Some(SetUpBlock::OtherVpn), false);
    run(&mut runtime, &policy, Duration::from_secs(600)).await;
    // An ordinary settings change is no reason to take it.
    policy.rules[0].cidrs.push("172.16.0.0/16".parse().unwrap());
    runtime.update(&policy, OFF.0, OFF.1).await;
    run(&mut runtime, &policy, Duration::from_secs(600)).await;
    assert_eq!(control.starts.load(SeqCst), 1);
    set_block(&control, None, false);
    run(&mut runtime, &policy, PAUSE + Duration::from_secs(1)).await;
    assert_eq!(control.starts.load(SeqCst), 2);
    assert_eq!(runtime.status().forwarding, ForwardingAvailability::Active);
    runtime.shutdown().await.unwrap();
}

#[tokio::test(start_paused = true)]
async fn another_vpn_at_app_start_is_only_ended_by_switching_something_on() {
    let mut policy = wireguard_only_policy(false);
    let control = Arc::new(Control::default());
    set_block(&control, Some(SetUpBlock::OtherVpn), false);
    let mut runtime = make_runtime(None, control.clone());
    runtime.update(&policy, OFF.0, OFF.1).await;
    run(&mut runtime, &policy, Duration::from_secs(600)).await;
    assert_eq!(control.starts.load(SeqCst), 0);
    assert_eq!(
        runtime.status().unprotected,
        Some(UnprotectedReason::OtherVpn)
    );
    policy.home_tunnels[0].enabled = true;
    runtime.update(&policy, OFF.0, OFF.1).await;
    assert_eq!(control.starts.load(SeqCst), 1);
    assert_eq!(runtime.status().unprotected, None);
    runtime.shutdown().await.unwrap();
}

#[tokio::test(start_paused = true)]
async fn a_missing_permission_leaves_the_earlier_interface_up_until_it_is_granted() {
    let mut policy = policy();
    let (control, mut runtime) = hold(&policy).await;
    set_block(&control, Some(SetUpBlock::NoPermission), false);
    policy.rules[0].cidrs.push("172.16.0.0/16".parse().unwrap());
    runtime.update(&policy, OFF.0, OFF.1).await;
    run(&mut runtime, &policy, Duration::from_secs(600)).await;
    assert_eq!(*control.history.lock().unwrap(), ["start"]);
    assert_eq!(
        runtime.status().unprotected,
        Some(UnprotectedReason::VpnPermissionMissing)
    );
    set_block(&control, None, true);
    run(&mut runtime, &policy, Duration::from_millis(1)).await;
    assert_eq!(*control.history.lock().unwrap(), ["start", "handover"]);

    set_block(&control, Some(SetUpBlock::NoPermission), false);
    take_away(&control);
    run(&mut runtime, &policy, Duration::from_secs(600)).await;
    assert_eq!(control.starts.load(SeqCst), 1);
    set_block(&control, None, true);
    run(&mut runtime, &policy, Duration::from_millis(1)).await;
    assert_eq!(control.starts.load(SeqCst), 2);
    runtime.shutdown().await.unwrap();
}

#[tokio::test(start_paused = true)]
async fn android_is_told_once_when_ranges_start_and_stop_waiting() {
    let mut policy = policy();
    let (control, mut runtime) = hold(&policy).await;
    assert!(control.ranges_waiting.lock().unwrap().is_empty());
    take_away(&control);
    run(&mut runtime, &policy, PAUSE / 2).await;
    assert_eq!(*control.ranges_waiting.lock().unwrap(), [true]);
    run(&mut runtime, &policy, PAUSE).await;
    assert_eq!(*control.ranges_waiting.lock().unwrap(), [true, false]);

    set_block(&control, Some(SetUpBlock::OtherVpn), false);
    take_away(&control);
    run(&mut runtime, &policy, Duration::from_secs(600)).await;
    policy.enabled = false;
    runtime.update(&policy, OFF.0, OFF.1).await;
    assert_eq!(
        *control.ranges_waiting.lock().unwrap(),
        [true, false, true, false],
        "nothing waits once it is switched off"
    );
    runtime.shutdown().await.unwrap();
}
