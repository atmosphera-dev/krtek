use super::*;
use std::collections::{HashMap, HashSet};

/// What is on can't be switched on.
const ON: Krtek = Krtek {
    is_on: true,
    is_settled: true,
    refusal: Some(Refusal::Other),
    can_switch_off: true,
};
const CONNECTING: Krtek = Krtek {
    is_settled: false,
    ..ON
};
const OFF: Krtek = Krtek {
    is_on: false,
    is_settled: true,
    refusal: None,
    can_switch_off: false,
};
const LOGGED_OUT: Krtek = Krtek {
    refusal: Some(Refusal::Login),
    ..OFF
};
/// No order to Krtek.
const NO_ORDER: [bool; 0] = [];
const NOTHING: [Output; 0] = [];
/// One of several tunnels. The service can't switch them one by one yet.
const ON_AND_FIXED: Krtek = Krtek {
    can_switch_off: false,
    ..ON
};

fn signal(id: u64, state: u32, reason: u32) -> Input {
    let id = Id(id);
    Input::Signal { id, state, reason }
}

fn called(id: u64, call: Call) -> Input {
    Input::Called {
        id: Id(id),
        call,
        by_network_manager: true,
    }
}

fn seen(id: u64) -> Input {
    Input::Seen {
        id: Id(id),
        is_certain: true,
    }
}

/// The orders to Krtek among these.
fn orders(outputs: &[Output]) -> Vec<bool> {
    let orders = outputs.iter().filter_map(|output| match output {
        Output::Switch { on, .. } => Some(*on),
        _ => None,
    });
    orders.collect()
}

fn start_number(outputs: &[Output]) -> Option<u32> {
    outputs.iter().find_map(|output| match output {
        Output::Start(number) => Some(*number),
        _ => None,
    })
}

/// The answer to the last order.
fn answer(outputs: &[Output], result: Result<(), Refusal>) -> Input {
    let number = outputs.iter().find_map(|output| match output {
        Output::Switch { number, .. } => Some(*number),
        _ => None,
    });
    Input::Ordered(number.expect("no order"), result)
}

fn steps(entry: &mut Entry, inputs: impl IntoIterator<Item = Input>) -> Vec<Output> {
    let outputs = inputs.into_iter().flat_map(|input| entry.step(input));
    outputs.collect()
}

/// On in Krtek, so this program has started it, and all has gone well.
fn followed(id: u64, krtek: Krtek) -> Entry {
    let mut entry = Entry::default();
    let started = steps(&mut entry, [Input::Krtek(krtek), Input::Saved(true)]);
    let number = start_number(&started).expect("not started");
    let outputs = steps(
        &mut entry,
        [
            Input::StartAnswered(number, Ok(Id(id))),
            Input::StateRead(Id(id), ACTIVATING),
            called(id, Call::Connect),
            signal(id, ACTIVATED, 1),
            Input::Timer(Timer::Pause(number)),
        ],
    );
    assert_eq!(orders(&outputs), NO_ORDER);
    assert!(outputs.contains(&Output::Show(Id(id), Show::On)));
    entry
}

/// Off in Krtek, and somebody has clicked. NetworkManager has called "Connect".
fn clicked(id: u64, krtek: Krtek) -> (Entry, Vec<Output>) {
    let mut entry = Entry::default();
    let outputs = steps(
        &mut entry,
        [
            Input::Krtek(krtek),
            Input::Saved(true),
            seen(id),
            Input::StateRead(Id(id), ACTIVATING),
            called(id, Call::Connect),
        ],
    );
    (entry, outputs)
}

/// The same with a Krtek that did it.
fn clicked_on(id: u64) -> Entry {
    let (mut entry, outputs) = clicked(id, OFF);
    assert_eq!(orders(&outputs), [true]);
    let outputs = steps(
        &mut entry,
        [
            answer(&outputs, Ok(())),
            Input::Krtek(ON),
            signal(id, ACTIVATED, 1),
        ],
    );
    assert_eq!(outputs, [Output::Show(Id(id), Show::On)]);
    entry
}

/// This program ends the entry, because Krtek is off, and then Krtek is on again. So a wrong order
/// would show.
fn end_it(entry: &mut Entry, id: u64) {
    let outputs = steps(entry, [Input::Krtek(OFF), Input::Krtek(ON)]);
    assert_eq!(outputs, [Output::End(Id(id))]);
}

/// Test 1 of the plan.
#[test]
fn of_all_endings_exactly_one_switches_krtek_off() {
    let mut endings = vec![None];
    endings.extend((0..=5).flat_map(|state| (0..=20).map(move |reason| Some((state, reason)))));
    assert_eq!(endings.len(), 127);
    for make in [|| followed(7, ON), || clicked_on(7)] {
        let mut switched_off = vec![];
        for ending in &endings {
            for is_own_end in [false, true] {
                let mut entry = make();
                if is_own_end {
                    end_it(&mut entry, 7);
                }
                let signal = ending.map(|(state, reason)| signal(7, state, reason));
                let inputs = signal.into_iter().chain([called(7, Call::Disconnect)]);
                match orders(&steps(&mut entry, inputs))[..] {
                    [] => {}
                    [false] => switched_off.push((*ending, is_own_end)),
                    _ => panic!("{ending:?} switches Krtek on"),
                }
            }
        }
        assert_eq!(switched_off, [(Some((3, 2)), false)]);
    }
}

#[test]
fn only_the_first_ending_signal_counts() {
    for (signals, expected) in [
        // What the user's click looks like.
        (&[(3, 2), (4, 2)][..], &[false][..]),
        (&[(3, 2), (4, 3)], &[false]),
        // A deleted entry says "the user" in the end, too.
        (&[(3, 11), (4, 2)], &[]),
        (&[(3, 11), (3, 2)], &[]),
        (&[(4, 3), (3, 2)], &[]),
        (&[(4, 2), (3, 2)], &[]),
        (&[(0, 0), (3, 2)], &[]),
        (&[(5, 0), (3, 2)], &[]),
        // These are no ending.
        (&[(1, 1), (2, 1), (3, 2)], &[false]),
    ] {
        let mut entry = followed(7, ON);
        let inputs = signals.iter().map(|(state, why)| signal(7, *state, *why));
        let outputs = steps(&mut entry, inputs.chain([called(7, Call::Disconnect)]));
        assert_eq!(orders(&outputs), expected, "{signals:?}");
    }
}

#[test]
fn the_signal_of_another_activation_says_nothing() {
    let mut entry = followed(7, ON);
    // It was ended by a change of the network, and is there again.
    steps(&mut entry, [signal(7, 4, 3)]);
    let outputs = steps(&mut entry, [called(7, Call::Disconnect)]);
    let number = start_number(&outputs).expect("not started again");
    let outputs = steps(
        &mut entry,
        [
            Input::StartAnswered(number, Ok(Id(8))),
            called(8, Call::Connect),
            signal(7, 3, 2),
            signal(9, 3, 2),
            called(7, Call::Disconnect),
            called(8, Call::Disconnect),
        ],
    );
    assert_eq!(orders(&outputs), NO_ORDER);
}

#[test]
fn only_network_manager_can_say_disconnect() {
    let mut entry = followed(7, ON);
    let outputs = steps(
        &mut entry,
        [
            signal(7, 3, 2),
            Input::Called {
                id: Id(7),
                call: Call::Disconnect,
                by_network_manager: false,
            },
        ],
    );
    assert_eq!(outputs, NOTHING);
    let outputs = entry.step(called(7, Call::Disconnect));
    assert_eq!(orders(&outputs), [false]);
}

#[test]
fn an_end_that_began_before_anybody_listened_is_not_the_users() {
    for state in [0, 3, 4, 5] {
        let mut entry = Entry::default();
        let outputs = steps(
            &mut entry,
            [
                Input::Krtek(ON),
                seen(7),
                Input::StateRead(Id(7), state),
                signal(7, 3, 2),
                called(7, Call::Disconnect),
            ],
        );
        assert_eq!(orders(&outputs), NO_ORDER, "{state}");
        let kept = Output::KeptOn(Some(Ending::Missed));
        assert!(outputs.contains(&kept), "{state}");
    }
}

/// Network, sleep, plugin, NetworkManager itself: Krtek stays on, and so the entry comes back.
#[test]
fn an_entry_that_was_not_ended_by_the_user_comes_back() {
    for signals in [
        &[(4, 3)][..],
        &[(4, 14)],
        &[(3, 11), (4, 2)],
        &[(4, 6)],
        &[],
    ] {
        let mut entry = followed(7, ON);
        let inputs = signals.iter().map(|(state, why)| signal(7, *state, *why));
        let outputs = steps(&mut entry, inputs.chain([called(7, Call::Disconnect)]));
        assert!(start_number(&outputs).is_some(), "{signals:?}");
        let ending = signals.first();
        let ending = ending.map(|&(state, reason)| Ending::Signal { state, reason });
        assert!(outputs.contains(&Output::KeptOn(ending)), "{signals:?}");
    }
    let mut entry = followed(7, ON);
    let outputs = entry.step(Input::NetworkManagerGone);
    assert_eq!(outputs, [Output::Drop(Id(7))]);
    let outputs = entry.step(Input::Saved(true));
    assert!(start_number(&outputs).is_some());
}

/// NetworkManager can lose the call. Then nobody has said that it was the user.
#[test]
fn without_a_call_krtek_stays_on() {
    let mut entry = followed(7, ON);
    let outputs = steps(&mut entry, [signal(7, 3, 2), signal(7, 4, 2)]);
    let ended = Timer::Ended(Id(7));
    assert_eq!(outputs, [Output::Wait(ended, LAST_CALL)]);
    let outputs = entry.step(Input::Timer(ended));
    assert_eq!(orders(&outputs), NO_ORDER);
    assert!(start_number(&outputs).is_some());
    assert_eq!(orders(&entry.step(called(7, Call::Disconnect))), NO_ORDER);
}

#[test]
fn an_order_to_switch_off_ends_with_krteks_answer() {
    let mut entry = followed(7, ON);
    let ordered = steps(
        &mut entry,
        [
            signal(7, 3, 2),
            signal(7, 4, 2),
            called(7, Call::Disconnect),
        ],
    );
    assert_eq!(orders(&ordered), [false]);
    // Until then Krtek's old state doesn't bring the entry back.
    let accepted = answer(&ordered, Ok(()));
    let outputs = steps(&mut entry, [Input::Krtek(ON), accepted, Input::Krtek(ON)]);
    assert_eq!(outputs, NOTHING);
    assert_eq!(entry.step(Input::Krtek(OFF)), NOTHING);
    // Now it counts again.
    assert!(start_number(&entry.step(Input::Krtek(ON))).is_some());
}

#[test]
fn an_order_that_was_not_taken_shows_krteks_state_again() {
    let mut entry = followed(7, ON);
    let ending = [signal(7, 3, 2), called(7, Call::Disconnect)];
    let ordered = steps(&mut entry, ending);
    let outputs = entry.step(answer(&ordered, Err(Refusal::Other)));
    assert!(start_number(&outputs).is_some());

    let (mut entry, ordered) = clicked(7, OFF);
    let outputs = entry.step(answer(&ordered, Err(Refusal::Login)));
    let failed = Output::Show(Id(7), Show::Failed(Refusal::Login));
    assert_eq!(outputs, [failed]);
    let ending = [signal(7, 4, 10), called(7, Call::Disconnect)];
    let outputs = steps(&mut entry, ending);
    assert_eq!((orders(&outputs), start_number(&outputs)), (vec![], None));

    // Krtek has accepted it, and nothing has come of it.
    let (mut entry, ordered) = clicked(7, OFF);
    let number = entry.order.unwrap().number;
    assert_eq!(entry.step(answer(&ordered, Ok(()))), NOTHING);
    let outputs = entry.step(Input::Timer(Timer::Order(number)));
    assert_eq!(outputs, [Output::End(Id(7))]);
}

#[test]
fn only_the_newest_order_counts() {
    let mut entry = followed(7, ON);
    let ending = [signal(7, 3, 2), called(7, Call::Disconnect)];
    let off = steps(&mut entry, ending);
    let on = steps(&mut entry, [seen(8), called(8, Call::Connect)]);
    assert_eq!((orders(&off), orders(&on)), (vec![false], vec![true]));
    assert_eq!(entry.step(answer(&off, Err(Refusal::Other))), NOTHING);
    assert_eq!(entry.step(Input::Krtek(OFF)), NOTHING);
    assert_eq!(entry.step(answer(&on, Ok(()))), NOTHING);
    let outputs = entry.step(Input::Krtek(ON));
    assert_eq!(outputs, [Output::Show(Id(8), Show::On)]);
}

/// The user has clicked twice, and Krtek has not yet done the first.
#[test]
fn a_disconnect_while_krtek_is_being_switched_on_takes_that_back() {
    let (mut entry, _) = clicked(7, OFF);
    let ending = [signal(7, 3, 2), called(7, Call::Disconnect)];
    assert_eq!(orders(&steps(&mut entry, ending)), [false]);
}

/// Otherwise an entry that follows Krtek would switch it on again just after the user has switched
/// it off in the app.
#[test]
fn an_entry_that_this_program_started_never_switches_krtek_on() {
    let mut entry = Entry::default();
    let outputs = steps(&mut entry, [Input::Krtek(ON), Input::Saved(true)]);
    let number = start_number(&outputs).unwrap();
    let inputs = [
        // The activation can be seen before the answer.
        seen(7),
        Input::Krtek(OFF),
        Input::StartAnswered(number, Ok(Id(7))),
        Input::StateRead(Id(7), ACTIVATING),
        called(7, Call::Connect),
    ];
    let outputs = steps(&mut entry, inputs);
    assert_eq!(orders(&outputs), NO_ORDER);
    assert!(outputs.contains(&Output::End(Id(7))));
}

#[test]
fn a_click_while_this_program_starts_the_entry_is_still_a_click() {
    // Its own start came to nothing, or has already ended.
    for own in [Err(()), Ok(Id(7))] {
        let mut entry = Entry::default();
        let outputs = steps(&mut entry, [Input::Krtek(ON), Input::Saved(true)]);
        let number = start_number(&outputs).unwrap();
        let inputs = [
            Input::Krtek(OFF),
            seen(8),
            Input::StartAnswered(number, own),
            called(8, Call::Connect),
        ];
        assert_eq!(orders(&steps(&mut entry, inputs)), [true]);
    }
}

#[test]
fn an_activation_from_before_this_program_gives_no_order() {
    let mut entry = Entry::default();
    let id = Id(7);
    let is_certain = false;
    let inputs = [
        Input::Krtek(OFF),
        Input::Seen { id, is_certain },
        called(7, Call::Connect),
    ];
    let outputs = steps(&mut entry, inputs);
    assert_eq!(orders(&outputs), NO_ORDER);
    assert!(outputs.contains(&Output::End(id)));
}

/// NetworkManager refuses a second one while the first one waits for its name.
#[test]
fn nor_does_it_if_it_is_found_while_this_program_starts_the_entry() {
    let id = Id(7);
    let is_certain = false;
    for own in [Err(()), Ok(Id(6))] {
        let mut entry = Entry::default();
        let outputs = steps(&mut entry, [Input::Krtek(ON), Input::Saved(true)]);
        let number = start_number(&outputs).unwrap();
        let inputs = [
            Input::Krtek(OFF),
            Input::Seen { id, is_certain },
            Input::StartAnswered(number, own),
            called(7, Call::Connect),
        ];
        let outputs = steps(&mut entry, inputs);
        assert_eq!(orders(&outputs), NO_ORDER, "{own:?}");
        assert!(outputs.contains(&Output::End(id)), "{own:?}");
    }
}

#[test]
fn an_old_activation_does_not_come_back() {
    let mut entry = followed(7, ON);
    let ending = [signal(7, 3, 2), called(7, Call::Disconnect)];
    let ordered = steps(&mut entry, ending);
    let inputs = [
        answer(&ordered, Ok(())),
        Input::Krtek(OFF),
        seen(7),
        seen(6),
    ];
    assert_eq!(steps(&mut entry, inputs), NOTHING);
}

#[test]
fn a_click_shows_connecting_until_krtek_is_through() {
    let id = Id(7);
    let (mut entry, outputs) = clicked(7, OFF);
    assert!(outputs.contains(&Output::Show(id, Show::Connecting)));
    let accepted = answer(&outputs, Ok(()));
    let connecting = Input::Krtek(CONNECTING);
    assert_eq!(steps(&mut entry, [accepted, connecting]), NOTHING);
    assert_eq!(entry.step(Input::Krtek(ON)), [Output::Show(id, Show::On)]);
    // And never again after that.
    assert_eq!(entry.step(connecting), NOTHING);

    let (mut entry, outputs) = clicked(7, OFF);
    steps(&mut entry, [answer(&outputs, Ok(())), connecting]);
    let outputs = entry.step(Input::Timer(Timer::Connecting(id)));
    assert_eq!(outputs, [Output::Show(id, Show::On)]);
}

#[test]
fn a_click_that_krtek_would_refuse_fails_without_an_order() {
    let other = Krtek {
        refusal: Some(Refusal::Other),
        ..OFF
    };
    for (krtek, refusal) in [(LOGGED_OUT, Refusal::Login), (other, Refusal::Other)] {
        let (_, outputs) = clicked(7, krtek);
        assert_eq!(orders(&outputs), NO_ORDER);
        let failed = Output::Show(Id(7), Show::Failed(refusal));
        assert!(outputs.contains(&failed));
    }
}

/// Without a login Krtek can be on and block everything. It is on already then.
#[test]
fn a_click_on_what_is_already_on_gives_no_order() {
    let blocked = Krtek {
        refusal: Some(Refusal::Login),
        ..ON
    };
    let mut entry = Entry::default();
    // Not saved yet, so this program doesn't start it.
    let inputs = [Input::Krtek(blocked), seen(7), called(7, Call::Connect)];
    let outputs = steps(&mut entry, inputs);
    assert_eq!(orders(&outputs), NO_ORDER);
    assert!(outputs.contains(&Output::Show(Id(7), Show::On)));
}

#[test]
fn a_tunnel_that_cant_be_switched_alone_comes_back() {
    let mut entry = followed(7, ON_AND_FIXED);
    let ending = [signal(7, 3, 2), called(7, Call::Disconnect)];
    let outputs = steps(&mut entry, ending);
    assert_eq!(orders(&outputs), NO_ORDER);
    assert!(start_number(&outputs).is_some());
}

#[test]
fn an_entry_goes_only_after_its_end() {
    let mut entry = followed(7, ON);
    assert_eq!(entry.step(Input::Retire), [Output::End(Id(7))]);
    let outputs = steps(&mut entry, [signal(7, 3, 2), called(7, Call::Disconnect)]);
    assert_eq!(orders(&outputs), NO_ORDER);
    assert_eq!(outputs.last(), Some(&Output::Delete));

    // A start that is still under way comes first.
    let mut entry = Entry::default();
    let outputs = steps(&mut entry, [Input::Krtek(ON), Input::Saved(true)]);
    let number = start_number(&outputs).unwrap();
    assert_eq!(entry.step(Input::Retire), NOTHING);
    let outputs = entry.step(Input::StartAnswered(number, Ok(Id(7))));
    assert_eq!(outputs, [Output::Adopt(Id(7))]);
    let outputs = entry.step(called(7, Call::Connect));
    let connecting = Output::Show(Id(7), Show::Connecting);
    assert_eq!(outputs, [connecting, Output::End(Id(7))]);
}

/// NetworkManager 1.52 forgets an end that comes before the name of the activation is there.
#[test]
fn an_end_that_network_manager_forgets_is_asked_for_again() {
    for ending in [signal(7, 3, 2), Input::StateRead(Id(7), DEACTIVATING)] {
        let mut entry = Entry::default();
        let outputs = steps(&mut entry, [Input::Krtek(ON), Input::Saved(true)]);
        let number = start_number(&outputs).unwrap();
        let inputs = [Input::StartAnswered(number, Ok(Id(7))), ending];
        assert_eq!(steps(&mut entry, inputs), [Output::Adopt(Id(7))]);
        let outputs = entry.step(called(7, Call::Connect));
        assert_eq!(outputs, [Output::End(Id(7))]);
        // Whose end that was can't be told any more.
        let ending = [signal(7, 3, 2), called(7, Call::Disconnect)];
        assert_eq!(orders(&steps(&mut entry, ending)), NO_ORDER);
    }
}

#[test]
fn an_end_that_was_refused_is_tried_again_and_then_not_its_own() {
    let mut entry = followed(7, ON);
    assert_eq!(entry.step(Input::Krtek(OFF)), [Output::End(Id(7))]);
    let refused = Timer::EndRefused(Id(7));
    let outputs = entry.step(Input::EndRefused(Id(7)));
    assert_eq!(outputs, [Output::Wait(refused, PAUSE_AFTER_REFUSED_END)]);
    let outputs = entry.step(Input::Timer(refused));
    assert_eq!(outputs, [Output::End(Id(7))]);

    steps(&mut entry, [Input::EndRefused(Id(7)), Input::Krtek(ON)]);
    let ending = [signal(7, 3, 2), called(7, Call::Disconnect)];
    assert_eq!(orders(&steps(&mut entry, ending)), [false]);
}

#[test]
fn the_pauses_between_starts_grow_until_there_is_a_network() {
    let mut entry = Entry::default();
    let mut outputs = steps(&mut entry, [Input::Krtek(ON), Input::Saved(true)]);
    let mut pauses = vec![];
    for _ in 0..8 {
        let number = start_number(&outputs).unwrap();
        let pause = outputs.iter().find_map(|output| match output {
            Output::Wait(Timer::Pause(_), pause) => Some(pause.as_secs()),
            _ => None,
        });
        pauses.push(pause.unwrap());
        // There is no network.
        assert_eq!(entry.step(Input::StartAnswered(number, Err(()))), NOTHING);
        assert_eq!(entry.step(Input::Krtek(ON)), NOTHING);
        outputs = entry.step(Input::Timer(Timer::Pause(number)));
    }
    assert_eq!(pauses, [1, 2, 4, 8, 16, 32, 60, 60]);
    let number = start_number(&outputs).unwrap();
    assert_eq!(entry.step(Input::StartAnswered(number, Err(()))), NOTHING);
    let outputs = entry.step(Input::NetworkAppeared);
    let number = start_number(&outputs).unwrap();
    let pause = Output::Wait(Timer::Pause(number), Duration::from_secs(1));
    assert_eq!(outputs, [Output::Start(number), pause]);
}

/// The same numbers each time, so a failure can be repeated.
struct Dice(u64);

impl Dice {
    fn below(&mut self, limit: u64) -> u64 {
        // SplitMix64
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut mixed = self.0;
        mixed = (mixed ^ (mixed >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        mixed = (mixed ^ (mixed >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        (mixed ^ (mixed >> 31)) % limit
    }

    fn one_of<T: Copy>(&mut self, all: &[T]) -> T {
        all[usize::try_from(self.below(all.len() as u64)).unwrap()]
    }
}

/// Knows what has happened, and nothing of how the rules work.
#[derive(Default)]
struct Witness {
    /// Of each activation the first signal that isn't "activating" or "active", or that there was
    /// none to be heard. Nobody listens before an activation is adopted.
    first_endings: HashMap<Id, Option<(u32, u32)>>,
    ends_asked: HashSet<Id>,
    connected: HashSet<Id>,
    starts: HashSet<u32>,
    open_start: Option<u32>,
    own: HashSet<Id>,
    /// An earlier run of the program can have started them.
    uncertain: HashSet<Id>,
    /// Something has come since the last start that allows the next one.
    may_start: bool,
    last_pause: Option<u32>,
    newest: u64,
    current: Option<Id>,
    last_order: u32,
    off: u32,
    on: u32,
}

impl Witness {
    fn hears(&mut self, input: Input) {
        match input {
            Input::Signal { id, state, reason }
                if self.current == Some(id) && !matches!(state, 1 | 2) =>
            {
                let first = self.first_endings.entry(id);
                first.or_insert(Some((state, reason)));
            }
            Input::StateRead(id, state) if self.current == Some(id) && !matches!(state, 1 | 2) => {
                self.first_endings.entry(id).or_insert(None);
            }
            Input::EndRefused(id) => {
                self.ends_asked.remove(&id);
            }
            Input::Seen {
                id,
                is_certain: false,
            } => {
                self.uncertain.insert(id);
            }
            Input::Called {
                id,
                call: Call::Connect,
                by_network_manager: true,
            } => {
                self.connected.insert(id);
            }
            Input::StartAnswered(number, answer) if self.open_start == Some(number) => {
                self.open_start = None;
                self.own.extend(answer.ok());
            }
            Input::NetworkManagerGone => {
                self.open_start = None;
                self.may_start = true;
            }
            Input::NetworkAppeared => self.may_start = true,
            Input::Timer(Timer::Pause(number)) if self.last_pause == Some(number) => {
                self.may_start = true;
            }
            _ => {}
        }
    }

    fn checks(&mut self, input: Input, outputs: &[Output]) {
        for output in outputs {
            match *output {
                Output::Switch { on: false, number } => {
                    let Input::Called {
                        id,
                        call: Call::Disconnect,
                        by_network_manager: true,
                    } = input
                    else {
                        panic!("switched off by {input:?}");
                    };
                    assert_eq!(self.first_endings.get(&id), Some(&Some((3, 2))));
                    assert!(!self.ends_asked.contains(&id));
                    self.off += 1;
                    self.last_order = number;
                }
                Output::Switch { on: true, number } => {
                    let Input::Called {
                        id,
                        call: Call::Connect,
                        by_network_manager: true,
                    } = input
                    else {
                        panic!("switched on by {input:?}");
                    };
                    assert!(!self.own.contains(&id), "its own one switches on");
                    let is_certain = !self.uncertain.contains(&id);
                    assert!(is_certain, "one from before switches on");
                    self.on += 1;
                    self.last_order = number;
                }
                Output::Start(number) => {
                    assert!(self.may_start, "two starts without a pause");
                    assert_eq!(self.open_start, None, "two starts at once");
                    self.may_start = false;
                    self.open_start = Some(number);
                    self.last_pause = Some(number);
                    self.starts.insert(number);
                }
                Output::End(id) => {
                    assert!(self.ends_asked.insert(id), "asked twice for the end");
                    assert!(self.connected.contains(&id), "ended too early");
                }
                Output::Adopt(id) => {
                    assert!(id.0 <= self.newest);
                    self.current = Some(id);
                }
                Output::Drop(id) => {
                    assert_eq!(self.current.take(), Some(id));
                }
                Output::Show(id, _) => assert!(Some(id) == self.current),
                Output::Wait(..) | Output::KeptOn(_) | Output::Delete => {}
            }
        }
    }

    /// Mostly about the activation that there is, or nothing would ever get far.
    fn id(&mut self, dice: &mut Dice) -> Id {
        match self.current {
            Some(id) if dice.below(8) > 0 => id,
            _ => Id(1 + dice.below(self.newest + 1)),
        }
    }

    /// Now and then what NetworkManager does next, otherwise anything.
    fn next_input(&mut self, dice: &mut Dice, last: Option<Input>) -> Input {
        let id = self.id(dice);
        let call = match last {
            Some(Input::Signal { state: 3 | 4, .. }) => Some(Call::Disconnect),
            Some(Input::StateRead(_, 1)) => Some(Call::Connect),
            _ => None,
        };
        if let Some(call) = call.filter(|_| dice.below(2) == 0) {
            let by_network_manager = true;
            return Input::Called {
                id,
                call,
                by_network_manager,
            };
        }
        let krtek = [ON, ON, CONNECTING, OFF, OFF, LOGGED_OUT, ON_AND_FIXED];
        match dice.below(24) {
            0..=3 => Input::Krtek(dice.one_of(&krtek)),
            4 if dice.below(6) == 0 => Input::Retire,
            4 | 5 => Input::Saved(dice.below(5) > 0),
            6 => Input::NetworkAppeared,
            7 if dice.below(4) == 0 => Input::NetworkManagerGone,
            7 | 8 => {
                self.newest += 1;
                Input::Seen {
                    id: Id(self.newest),
                    is_certain: dice.below(5) > 0,
                }
            }
            9 | 10 => {
                let number = self.open_start.unwrap_or_default();
                let is_new = dice.below(3) > 0;
                self.newest += u64::from(is_new);
                let answer = (dice.below(4) > 0).then_some(Id(self.newest));
                // NetworkManager doesn't take an activation of somebody else for its own answer.
                let answer = answer.filter(|_| is_new);
                Input::StartAnswered(number, answer.ok_or(()))
            }
            11 => Input::EndRefused(id),
            12 => Input::StateRead(id, dice.one_of(&[1, 1, 1, 2, 2, 3, 4])),
            13..=15 => Input::Signal {
                id,
                state: dice.one_of(&[1, 2, 2, 3, 3, 3, 3, 4, 4, 0, 5]),
                reason: dice.one_of(&[2, 2, 2, 2, 3, 11, 14, 0]),
            },
            16 | 17 => Input::Called {
                id,
                call: Call::Connect,
                by_network_manager: dice.below(8) > 0,
            },
            18 | 19 => Input::Called {
                id,
                call: Call::Disconnect,
                by_network_manager: dice.below(8) > 0,
            },
            20 if dice.below(4) == 0 => Input::Lost(id),
            20 | 21 => {
                let answer = dice.one_of(&[Ok(()), Ok(()), Err(Refusal::Other)]);
                Input::Ordered(self.last_order, answer)
            }
            _ => Input::Timer(match dice.below(6) {
                0 | 1 => Timer::Pause(self.last_pause.unwrap_or_default()),
                2 => Timer::Order(self.last_order),
                3 => Timer::Connecting(id),
                4 => Timer::Ended(id),
                _ => Timer::EndRefused(id),
            }),
        }
    }
}

/// Test 2 of the plan.
#[test]
fn no_order_of_events_breaks_the_rules() {
    const RUNS: u64 = 100_000;
    let (mut off, mut on, mut starts) = (0, 0, 0);
    for run in 0..RUNS {
        let mut dice = Dice(run);
        let mut entry = Entry::default();
        let mut witness = Witness {
            may_start: true,
            ..Default::default()
        };
        let mut inputs = vec![];
        for _ in 0..100 {
            let input = witness.next_input(&mut dice, inputs.last().copied());
            inputs.push(input);
            witness.hears(input);
            let outputs = entry.step(input);
            let check = std::panic::AssertUnwindSafe(|| witness.checks(input, &outputs));
            if std::panic::catch_unwind(check).is_err() {
                panic!("run {run}: {inputs:#?} -> {outputs:#?}");
            }
        }
        off += witness.off;
        on += witness.on;
        starts += witness.starts.len();
    }
    // It has to get to where it could go wrong.
    let often = usize::try_from(RUNS / 10).unwrap();
    assert!(off as usize > often, "{off}");
    assert!(on as usize > often, "{on}");
    assert!(starts > often, "{starts}");
}
