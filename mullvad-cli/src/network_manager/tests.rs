use super::{bus::tests::Stage, rules::Krtek, *};

const ACTIVE: &str = "/org/freedesktop/NetworkManager/ActiveConnection/";

/// The program without its loop, so that each event comes when the test wants it. The stand-in for
/// NetworkManager answers nothing.
struct Scene {
    stage: Stage,
    program: Program,
    /// Places among the messages of its connection, one after the other.
    said: [Sequence; 4],
}

impl Scene {
    async fn new() -> Self {
        let stage = Stage::new().await;
        let connection = stage.connect().await;
        let mut said = [Sequence::default(); 4];
        for said in &mut said {
            let bus = "org.freedesktop.DBus";
            let answer = connection.call_method(Some(bus), "/", Some(bus), "GetId", &());
            *said = answer.await.unwrap().recv_position();
        }
        let (events, _) = unbounded_channel();
        let program = Program::new(events, stage.bus.clone(), connection);
        Scene {
            stage,
            program,
            said,
        }
    }

    fn take(&mut self, event: Event) {
        self.program.take(event).unwrap();
    }

    fn owner(&mut self, owner: &str, said: usize) {
        let owner = Some(owner.to_owned());
        self.take(Event::News(News::Owner(owner), self.said[said]));
    }

    fn krtek_has(&mut self, keys: &[&Key]) {
        let entries = keys.iter().map(|key| Wanted {
            key: (*key).clone(),
            name: "Krtek".to_owned(),
            krtek: Krtek {
                is_on: false,
                is_settled: true,
                refusal: None,
                can_switch_off: false,
            },
        });
        let entries = entries.collect();
        self.take(Event::Krtek(Some(entries)));
    }
}

fn paths(numbers: &[u32]) -> Vec<OwnedObjectPath> {
    let paths = numbers.iter().map(|number| format!("{ACTIVE}{number}"));
    paths.map(|path| path.try_into().unwrap()).collect()
}

fn ids(numbers: &[u32]) -> HashSet<Id> {
    let paths = paths(numbers);
    paths.iter().map(|path| bus::id(1, path).unwrap()).collect()
}

#[test]
fn only_what_was_said_last_counts() {
    let mut newest = Newest(None);
    let counts = [2, 1, 2, 3].map(|said| newest.is_it(said));
    assert_eq!(counts, [true, false, false, true]);
}

#[test]
fn a_service_for_a_group_is_not_for_all() {
    let socket = tempfile::NamedTempFile::new().unwrap();
    for (mode, expected) in [(0o766, true), (0o760, false)] {
        let permissions = fs::Permissions::from_mode(mode);
        fs::set_permissions(socket.path(), permissions).unwrap();
        assert_eq!(may_everybody_write(socket.path()).unwrap(), expected);
    }
    let gone = socket.path().to_owned();
    drop(socket);
    // While the service restarts nobody knows.
    assert!(may_everybody_write(&gone).is_err());
}

/// The answer at the start can come after the signal that there is another one.
#[tokio::test]
#[ignore = "needs dbus-daemon"]
async fn an_old_answer_does_not_bring_back_an_old_network_manager() {
    let mut scene = Scene::new().await;
    scene.owner(":1.102", 1);
    scene.owner(":1.101", 0);
    let owner = |scene: &Scene| scene.program.network_manager.clone().unwrap().owner;
    assert_eq!(owner(&scene), ":1.102");
    scene.owner(":1.103", 2);
    assert_eq!(owner(&scene), ":1.103");
}

/// Krtek can have said that it is off before NetworkManager says what there is.
#[tokio::test]
#[ignore = "needs dbus-daemon"]
async fn what_is_active_at_the_start_is_not_taken_for_a_click() {
    let mut scene = Scene::new().await;
    let owner = scene.stage.owner();
    scene.owner(&owner, 0);
    scene.krtek_has(&[]);
    let signal = |scene: &Scene, numbers: &[u32], said: usize| {
        let news = News::Active(owner.clone(), paths(numbers));
        Event::News(news, scene.said[said])
    };
    // NetworkManager has changed something after its answer, and the answer comes late.
    scene.take(signal(&scene, &[7, 8], 2));
    scene.take(Event::ActiveRead(1, paths(&[7]), scene.said[1]));
    let active = |scene: &Scene| scene.program.active.keys().copied().collect::<HashSet<_>>();
    assert_eq!(active(&scene), ids(&[7, 8]));
    assert_eq!(scene.program.before, ids(&[7, 8]));
    // This one is a click.
    scene.take(signal(&scene, &[7, 8, 9], 3));
    assert_eq!(active(&scene), ids(&[7, 8, 9]));
    assert_eq!(scene.program.before, ids(&[7, 8]));
}

/// A tunnel is deleted and comes back. Both entries count from 1.
#[tokio::test]
#[ignore = "needs dbus-daemon"]
async fn what_was_on_its_way_to_an_entry_that_is_gone_is_not_for_the_next_one() {
    let mut scene = Scene::new().await;
    let owner = scene.stage.owner();
    scene.owner(&owner, 0);
    let key = Key::Tunnel("1".to_owned());
    scene.krtek_has(&[&key]);
    let first = scene.program.slots[&key].number;
    scene.krtek_has(&[]);
    assert!(scene.program.slots.is_empty());
    scene.krtek_has(&[&key]);
    let second = scene.program.slots[&key].number;

    let (id, is_certain) = (Id(7), true);
    for (number, expected) in [(first, 0), (second, 1)] {
        scene.take(Event::Entry(
            key.clone(),
            number,
            Input::Seen { id, is_certain },
        ));
        assert_eq!(scene.program.slots[&key].activations.len(), expected);
    }
}

#[tokio::test]
#[ignore = "needs dbus-daemon"]
async fn an_entry_that_goes_takes_its_order_back() {
    let mut scene = Scene::new().await;
    let keys = ["1", "2"].map(|id| Key::Tunnel(id.to_owned()));
    scene.krtek_has(&[&keys[0], &keys[1]]);
    let orders = keys.each_ref().map(|key| {
        let (sender, orders) = watch::channel(Some(Order::new(1, 1, false)));
        scene.program.orders.insert(key.clone(), sender);
        orders
    });
    scene.krtek_has(&[&keys[1]]);
    assert_eq!(orders.map(|order| order.borrow().is_some()), [false, true]);
}

/// Entries are still being written when this program has to end.
#[tokio::test]
#[ignore = "needs dbus-daemon"]
async fn no_entry_is_written_after_the_last_look() {
    let mut scene = Scene::new().await;
    let mut saved = scene.stage.keep_saved();
    scene.owner(&scene.stage.owner(), 0);
    let keys = ["1", "2"].map(|id| Key::Tunnel(id.to_owned()));
    scene.krtek_has(&[&keys[0], &keys[1]]);
    scene.take(Event::Saved(1, vec![]));
    assert!(scene.program.is_repairing);
    scene.take(Event::Stop);
    assert!(scene.program.is_done());
    scene.program.delete_all().await;
    let (_, left) = *saved.wait_for(|(added, _)| *added == 2).await.unwrap();
    assert_eq!(left, 0);
}

/// The change adds something, so nothing of what was written is missing.
#[tokio::test]
#[ignore = "needs dbus-daemon"]
async fn a_change_at_once_after_a_repair_is_repaired_as_well() {
    let stage = Stage::new().await;
    let _saved = stage.keep_saved();
    let network_manager = stage.network_manager().await;
    let writing = Writers::default().finish().await;
    let keys = ["1", "2"].map(|id| Key::Tunnel(id.to_owned()));
    let name = |key: &Key| (key.clone(), ("Krtek".to_owned(), Stay::Wanted));
    let names = HashMap::from(keys.each_ref().map(name));
    let mut written = HashMap::new();
    // The first entry is changed when it is added, and again when it is repaired.
    for (expected, edits) in [
        (["Add 1", "Add 2"].as_slice(), 1),
        (&["Update 1"], 1),
        (&["Update 1"], 0),
        (&[], 0),
    ] {
        let saved = network_manager.saved().await.unwrap();
        let needed = repairs(&saved, &names, &written);
        let describe = |repair: &Repair| match repair {
            Repair::Add(Key::Tunnel(id)) => format!("Add {id}"),
            Repair::Update(Key::Tunnel(id), _) => format!("Update {id}"),
            other => panic!("{other:?}"),
        };
        assert_eq!(needed.iter().map(describe).collect::<Vec<_>>(), expected);
        stage.edit_next(edits);
        written.extend(repair_all(&network_manager, &writing, needed, &names).await);
    }
}
