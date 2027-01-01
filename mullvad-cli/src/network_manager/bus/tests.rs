use super::{
    super::rules::{Entry, Krtek, Output},
    *,
};
use std::{
    process::Stdio,
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
};
use tokio::{
    io::{AsyncBufReadExt, BufReader},
    process::{Child, Command},
    sync::watch,
};

const RUN: u32 = 3;

/// A real bus, with a stand-in for NetworkManager.
pub(in super::super) struct Stage {
    _daemon: Child,
    pub(in super::super) bus: Bus,
    network_manager: Connection,
    edits: Arc<AtomicUsize>,
}

impl Stage {
    pub(in super::super) async fn new() -> Self {
        let mut daemon = Command::new("dbus-daemon")
            .args(["--session", "--nofork", "--print-address"])
            .stdout(Stdio::piped())
            .kill_on_drop(true)
            .spawn()
            .expect("dbus-daemon is needed for this test");
        let mut lines = BufReader::new(daemon.stdout.take().unwrap()).lines();
        let address = lines.next_line().await.unwrap().unwrap();
        let bus = Bus(Some(address));
        let network_manager = bus.connect().await.unwrap();
        request_name(&network_manager, NETWORK_MANAGER).await;
        Stage {
            _daemon: daemon,
            bus,
            network_manager,
            edits: Arc::default(),
        }
    }

    pub(in super::super) async fn connect(&self) -> Connection {
        self.bus.connect().await.unwrap()
    }

    /// Like the one of the program, for the part that changes what is saved.
    pub(in super::super) async fn network_manager(&self) -> NetworkManager {
        let connection = self.connect().await;
        add_match(&connection, &updated_rule()).await;
        NetworkManager {
            connection,
            owner: self.owner(),
            run: RUN,
        }
    }

    /// Somebody changes this many entries, each as soon as it is written.
    pub(in super::super) fn edit_next(&self, entries: usize) {
        self.edits.store(entries, Ordering::SeqCst);
    }

    pub(in super::super) fn owner(&self) -> String {
        self.network_manager.unique_name().unwrap().to_string()
    }

    /// The stand-in keeps saved connections. It tells how many were added, and how many there are.
    pub(in super::super) fn keep_saved(&self) -> watch::Receiver<(usize, usize)> {
        let connection = self.network_manager.clone();
        let edits = self.edits.clone();
        let mut messages = MessageStream::from(&connection);
        let (numbers, received) = watch::channel((0, 0));
        tokio::spawn(async move {
            let (mut added, mut saved) = (0, HashMap::<String, Settings>::new());
            while let Some(Ok(message)) = messages.next().await {
                let header = message.header();
                let path = header.path().map(|path| path.to_string());
                let mut path = path.unwrap_or_default();
                let mut is_written = false;
                let updated = async |path: &str| {
                    let signal =
                        connection.emit_signal(None::<&str>, path, SAVED_ONE, "Updated", &());
                    signal.await.unwrap();
                };
                let nothing = HashMap::<&str, Value<'_>>::new();
                let answered = match header.member().map(|member| member.as_str()) {
                    Some("AddConnection2") => {
                        let body = message.body();
                        let (settings, ..): (Settings, u32, HashMap<String, OwnedValue>) =
                            body.deserialize().unwrap();
                        added += 1;
                        path = format!("{SAVED}/{added}");
                        saved.insert(path.clone(), settings);
                        is_written = true;
                        let path = ObjectPath::try_from(path.as_str()).unwrap();
                        connection.reply(&header, &(path, nothing)).await
                    }
                    Some("Update2") => {
                        let body = message.body();
                        let (settings, ..): (Settings, u32, HashMap<String, OwnedValue>) =
                            body.deserialize().unwrap();
                        saved.insert(path.clone(), settings);
                        is_written = true;
                        // Before the answer, as the real one does it.
                        updated(&path).await;
                        connection.reply(&header, &nothing).await
                    }
                    Some("ListConnections") => {
                        let paths = saved.keys().map(|path| ObjectPath::try_from(path.as_str()));
                        let paths: Vec<_> = paths.map(Result::unwrap).collect();
                        connection.reply(&header, &paths).await
                    }
                    Some("GetSettings") => connection.reply(&header, &saved[&path]).await,
                    Some("Get") => connection.reply(&header, &Value::from("")).await,
                    Some("Delete") => {
                        saved.remove(&path);
                        connection.reply(&header, &()).await
                    }
                    _ => continue,
                };
                answered.unwrap();
                let one_less = |edits: usize| edits.checked_sub(1);
                let (order, edits) = (Ordering::SeqCst, &edits);
                if is_written && edits.fetch_update(order, order, one_less).is_ok() {
                    let settings = saved.get_mut(&path).unwrap();
                    let section = settings.get_mut("ipv4").unwrap();
                    section.insert("dns-search".to_owned(), true.into());
                    updated(&path).await;
                }
                numbers.send_replace((added, saved.len()));
            }
        });
        received
    }

    /// The side of the program for the activation with this number, and what comes of it. The
    /// stand-in answers its one question, and waits for its name.
    async fn activation(&self, number: u32) -> (Activation, UnboundedReceiver<Input>) {
        let owner = self.owner();
        let mut messages = MessageStream::from(&self.network_manager);
        let name = format!("{SERVICE}.Connection_{number}");
        let rule = format!("type='signal',member='NameOwnerChanged',arg0='{name}'");
        add_match(&self.network_manager, &rule).await;

        let id = id(RUN, &format!("{ACTIVE_PATH}{number}")).unwrap();
        let (events, received) = unbounded_channel();
        let activation = Activation::new(self.bus.clone(), id, owner, move |input| {
            let _ = events.send(input);
        });
        let mut is_state_read = false;
        loop {
            let message = messages.next().await.unwrap().unwrap();
            let header = message.header();
            match header.member().map(|member| member.as_str()) {
                Some("Get") => {
                    assert_eq!(header.path().unwrap().as_str(), active_path(id));
                    let state = Value::from(1_u32);
                    self.network_manager.reply(&header, &state).await.unwrap();
                    is_state_read = true;
                }
                Some("NameOwnerChanged") => break,
                _ => {}
            }
        }
        // Whatever NetworkManager does once the name is there, somebody listens.
        assert!(is_state_read);
        (activation, received)
    }
}

async fn request_name(connection: &Connection, name: &str) {
    let body = (name, 0_u32);
    let answer = connection.call_method(Some(BUS), BUS_PATH, Some(BUS), "RequestName", &body);
    let answer: u32 = answer.await.unwrap().body().deserialize().unwrap();
    assert_eq!(answer, 1, "{name}");
}

async fn add_match(connection: &Connection, rule: &str) {
    let answer = connection.call_method(Some(BUS), BUS_PATH, Some(BUS), "AddMatch", &rule);
    answer.await.unwrap();
}

fn state_changed(number: u32, state: u32, reason: u32) -> Message {
    let path = format!("{ACTIVE_PATH}{number}");
    let signal = Message::signal(path, ACTIVE, "StateChanged").unwrap();
    signal.build(&(state, reason)).unwrap()
}

fn disconnect(number: u32) -> Message {
    let call = Message::method_call(PLUGIN_PATH, "Disconnect").unwrap();
    let call = call.destination(format!("{SERVICE}.Connection_{number}"));
    let call = call.unwrap().interface(PLUGIN).unwrap();
    call.with_flags(Flags::NoReplyExpected)
        .unwrap()
        .build(&())
        .unwrap()
}

/// Whether the rules switch Krtek off for this ending.
fn switches_off(ending: [Input; 2]) -> bool {
    let krtek = Krtek {
        is_on: true,
        is_settled: true,
        refusal: None,
        can_switch_off: true,
    };
    let Input::Signal { id, .. } = ending[0] else {
        panic!("the call came first: {ending:?}");
    };
    let is_certain = true;
    let mut entry = Entry::default();
    let inputs = [Input::Krtek(krtek), Input::Seen { id, is_certain }];
    let outputs = inputs.into_iter().chain(ending);
    let outputs: Vec<_> = outputs.flat_map(|input| entry.step(input)).collect();
    let is_order = |output: &Output| matches!(output, Output::Switch { on: false, .. });
    outputs.iter().any(is_order)
}

/// Test 4 of the plan.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs dbus-daemon"]
async fn the_reason_always_comes_before_the_call() {
    const TIMES: usize = 10_000;
    const OTHERS: usize = 1_000;
    let stage = Stage::new().await;
    let (_activation, mut received) = stage.activation(7).await;
    let id = id(RUN, &active_path(Id(7))).unwrap();
    assert_eq!(received.recv().await, Some(Input::StateRead(id, 1)));

    let network_manager = stage.network_manager.clone();
    tokio::spawn(async move {
        let mut messages = vec![];
        for _ in 0..OTHERS {
            messages.push(state_changed(7, 2, 1));
        }
        for _ in 0..TIMES {
            messages.push(state_changed(7, 3, 2));
            messages.push(disconnect(7));
            // The network has changed.
            messages.push(state_changed(7, 4, 3));
            messages.push(disconnect(7));
        }
        for message in messages {
            network_manager.send(&message).await.unwrap();
        }
    });
    for _ in 0..OTHERS {
        let other = received.recv().await.unwrap();
        assert!(matches!(other, Input::Signal { state: 2, .. }));
    }
    let (mut by_user, mut by_network) = (0, 0);
    for _ in 0..TIMES {
        let mut next = async || {
            [
                received.recv().await.unwrap(),
                received.recv().await.unwrap(),
            ]
        };
        by_user += usize::from(switches_off(next().await));
        by_network += usize::from(switches_off(next().await));
    }
    assert_eq!((by_user, by_network), (TIMES, 0));
}

#[tokio::test]
#[ignore = "needs dbus-daemon"]
async fn somebody_else_is_not_network_manager() {
    let stage = Stage::new().await;
    let (_activation, mut received) = stage.activation(8).await;
    let other = stage.bus.connect().await.unwrap();
    other.send(&state_changed(8, 3, 2)).await.unwrap();
    let name = format!("{SERVICE}.Connection_8");
    let call = other.call_method(Some(name), PLUGIN_PATH, Some(PLUGIN), "Disconnect", &());
    let error = call.await.unwrap_err().to_string();
    assert!(error.contains("AccessDenied"), "{error}");
    let read = received.recv().await;
    assert!(matches!(read, Some(Input::StateRead(_, 1))), "{read:?}");
    // The signal is not even mentioned.
    let called = received.recv().await;
    let expected = Input::Called {
        id: id(RUN, &active_path(Id(8))).unwrap(),
        call: Call::Disconnect,
        by_network_manager: false,
    };
    assert_eq!(called, Some(expected));
}

/// Another one has other activations with the same numbers.
#[tokio::test]
#[ignore = "needs dbus-daemon"]
async fn the_activation_of_an_earlier_network_manager_is_lost() {
    let stage = Stage::new().await;
    let (events, mut received) = unbounded_channel();
    let id = Id(9);
    let earlier = ":1.999".to_owned();
    let _activation = Activation::new(stage.bus.clone(), id, earlier, move |input| {
        let _ = events.send(input);
    });
    assert_eq!(received.recv().await, Some(Input::Lost(id)));
}

/// The next one can start the same number again, and end it.
#[tokio::test]
#[ignore = "needs dbus-daemon"]
async fn the_next_network_manager_ends_nothing_of_the_one_before() {
    let stage = Stage::new().await;
    let (_activation, mut received) = stage.activation(11).await;
    let next = stage.connect().await;
    let before = &stage.network_manager;
    let released = before.call_method(
        Some(BUS),
        BUS_PATH,
        Some(BUS),
        "ReleaseName",
        &NETWORK_MANAGER,
    );
    released.await.unwrap();
    request_name(&next, NETWORK_MANAGER).await;
    next.send(&state_changed(11, 3, 2)).await.unwrap();
    next.send(&disconnect(11)).await.unwrap();

    let id = id(RUN, &active_path(Id(11))).unwrap();
    assert_eq!(received.recv().await, Some(Input::StateRead(id, 1)));
    assert_eq!(received.recv().await, Some(Input::Lost(id)));
    assert_eq!(received.recv().await, None);
    // The activation is still there, but its name is free for the next one.
    let name = format!("{SERVICE}.Connection_11");
    let is_taken = async || {
        let body = name.as_str();
        let answer = next.call_method(Some(BUS), BUS_PATH, Some(BUS), "NameHasOwner", &body);
        let answer = answer.await.unwrap();
        answer.body().deserialize::<bool>().unwrap()
    };
    while is_taken().await {
        tokio::time::sleep(std::time::Duration::from_millis(10)).await;
    }
}

#[tokio::test]
#[ignore = "needs dbus-daemon"]
async fn what_the_menu_shows_comes_in_order() {
    let stage = Stage::new().await;
    let mut messages = MessageStream::from(&stage.network_manager);
    let rule = format!("type='signal',interface='{PLUGIN}'");
    add_match(&stage.network_manager, &rule).await;
    let (activation, _received) = stage.activation(10).await;
    for show in [Show::Connecting, Show::On, Show::Failed(Refusal::Login)] {
        activation.show(show);
    }
    drop(activation);
    let mut seen = vec![];
    while seen.len() < 5 {
        let message = messages.next().await.unwrap().unwrap();
        let header = message.header();
        if header.interface().map(|interface| interface.as_str()) != Some(PLUGIN) {
            continue;
        }
        let number = message.body().deserialize::<u32>().ok();
        seen.push((header.member().unwrap().to_string(), number));
    }
    let expected = [
        ("StateChanged", Some(STARTING)),
        ("Config", None),
        ("StateChanged", Some(STARTED)),
        ("Failure", Some(LOGIN_FAILED)),
        ("StateChanged", Some(STOPPED)),
    ];
    assert_eq!(
        seen,
        expected.map(|(name, number)| (name.to_owned(), number))
    );
}

#[tokio::test]
#[ignore = "needs dbus-daemon"]
async fn a_second_one_ends_at_once() {
    let stage = Stage::new().await;
    let (events, _received) = unbounded_channel();
    let _first = follow(&stage.bus, events.clone()).await.unwrap();
    let error = follow(&stage.bus, events).await.unwrap_err().to_string();
    assert!(error.contains("runs already"), "{error}");
}

#[test]
fn later_activations_have_higher_numbers() {
    let id = |run, number: &str| id(run, &format!("{ACTIVE_PATH}{number}"));
    assert!(id(1, "10") > id(1, "9"));
    // NetworkManager counts from the beginning again.
    assert!(id(2, "1") > id(1, "4000000000"));
    assert_eq!(id(1, "x"), None);
    assert_eq!(
        active_path(id(2, "12").unwrap()),
        format!("{ACTIVE_PATH}12")
    );
}
