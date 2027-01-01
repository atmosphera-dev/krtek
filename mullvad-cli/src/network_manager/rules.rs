//! What an entry of NetworkManager means for Krtek, and what Krtek's state means for the entry.
//!
//! All decisions are here, and nothing else: no bus, no clock, no service. One [`Entry`] for each
//! saved connection gets everything that happens, in the order in which it has happened.
//!
//! When it can't tell who has ended an entry, Krtek stays on.

use std::time::Duration;

/// States of `org.freedesktop.NetworkManager.Connection.Active`.
const ACTIVATING: u32 = 1;
const ACTIVATED: u32 = 2;
const DEACTIVATING: u32 = 3;
/// The reason that only a call of `DeactivateConnection` gives, by a menu, `nmcli` or a script.
const USER_DISCONNECTED: u32 = 2;

/// Whoever tries an order gives up before.
const ORDER_FORGOTTEN: Duration = Duration::from_secs(12);
/// Then a tunnel that still connects is shown as on, too.
const LONGEST_CONNECTING: Duration = Duration::from_secs(15);
const LONGEST_PAUSE: Duration = Duration::from_secs(60);
const PAUSE_AFTER_REFUSED_END: Duration = Duration::from_secs(1);
/// "Disconnect" comes right after the last signal, if it comes.
const LAST_CALL: Duration = Duration::from_secs(2);

/// One activation of the entry in NetworkManager. A later one has a higher number, also after a
/// restart of NetworkManager, which begins again to count.
#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub(super) struct Id(pub u64);

/// What Krtek says about the connection of this entry.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) struct Krtek {
    /// Switched on. That doesn't mean that traffic flows.
    pub is_on: bool,
    /// Nothing more comes by itself: connected, paused, waiting, blocked or failed.
    pub is_settled: bool,
    /// Why it can't be switched on now. What is on can't either.
    pub refusal: Option<Refusal>,
    pub can_switch_off: bool,
}

/// All that a menu can be told about an error is one number.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Refusal {
    Login,
    Other,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Input {
    Krtek(Krtek),
    /// Krtek doesn't have this connection any more, or nobody knows, or this program ends.
    Retire,
    /// Whether NetworkManager has the saved connection as it should be.
    Saved(bool),
    /// There is a network, and there was none or another one.
    NetworkAppeared,
    NetworkManagerGone,
    /// NetworkManager has an activation of this entry. Not certain are those that were there before
    /// this program: an earlier run of it can have started them.
    Seen {
        id: Id,
        is_certain: bool,
    },
    /// The answer to [`Output::Start`] with this number.
    StartAnswered(u32, Result<Id, ()>),
    /// The answer to [`Output::End`].
    EndRefused(Id),
    /// The state that an activation had when its signals were subscribed to.
    StateRead(Id, u32),
    /// The signal `StateChanged` of the activation, from NetworkManager.
    Signal {
        id: Id,
        state: u32,
        reason: u32,
    },
    /// A call on the bus connection that belongs to this activation alone.
    Called {
        id: Id,
        call: Call,
        /// The caller owns the name of NetworkManager now.
        by_network_manager: bool,
    },
    /// The bus connection of this activation is lost.
    Lost(Id),
    /// The answer to [`Output::Switch`] with this number.
    Ordered(u32, Result<(), Refusal>),
    Timer(Timer),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Call {
    Connect,
    Disconnect,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Timer {
    /// The next start is allowed.
    Pause(u32),
    /// The order with this number was not carried out.
    Order(u32),
    /// The menu has shown "connecting" for long enough.
    Connecting(Id),
    /// No "Disconnect" has come.
    Ended(Id),
    /// The end can be tried again.
    EndRefused(Id),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Output {
    /// Listen to this activation, and only then take the name that NetworkManager waits for.
    Adopt(Id),
    /// Nothing more comes for this activation.
    Drop(Id),
    Show(Id, Show),
    /// Start the entry in NetworkManager.
    Start(u32),
    /// End the entry in NetworkManager.
    End(Id),
    /// An order from the menu to Krtek. Only the newest one counts.
    Switch {
        number: u32,
        on: bool,
    },
    Wait(Timer, Duration),
    /// The entry has ended, and it wasn't the user. For the log.
    KeptOn(Option<Ending>),
    /// This entry is not needed any more.
    Delete,
}

/// What NetworkManager is told about an activation.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Show {
    Connecting,
    On,
    Failed(Refusal),
    Stopped,
}

/// How NetworkManager began to end an activation. What it says after that is not true: a deleted
/// entry ends with "the user", too.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Ending {
    Signal {
        state: u32,
        reason: u32,
    },
    /// It had begun before anybody listened.
    Missed,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Origin {
    /// This program. It never switches Krtek on: the user can have switched it off just now.
    Own,
    /// A menu, a command, or NetworkManager together with a Wi-Fi.
    Other,
    /// It was there before this program. It doesn't switch Krtek on either.
    Unknown,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Phase {
    /// NetworkManager has not called yet.
    Waiting,
    Connecting,
    On,
    Failed,
}

#[derive(Clone, Debug)]
struct Activation {
    id: Id,
    origin: Origin,
    phase: Phase,
    /// NetworkManager has said that it is active.
    is_up: bool,
    first_ending: Option<Ending>,
    /// This program has asked for the end.
    is_end_asked: bool,
    is_end_paused: bool,
    has_waited: bool,
}

impl Activation {
    fn new(id: Id, origin: Origin) -> Self {
        Activation {
            id,
            origin,
            phase: Phase::Waiting,
            is_up: false,
            first_ending: None,
            is_end_asked: false,
            is_end_paused: false,
            has_waited: false,
        }
    }
}

#[derive(Clone, Copy, Debug)]
struct Order {
    number: u32,
    on: bool,
    /// The service has accepted it. Its state follows a little later.
    is_taken: bool,
}

/// The only rule by which an entry switches Krtek off, once NetworkManager has called "Disconnect".
fn is_ended_by_user(first_ending: Option<Ending>, is_end_asked: bool) -> bool {
    let by_user = Ending::Signal {
        state: DEACTIVATING,
        reason: USER_DISCONNECTED,
    };
    first_ending == Some(by_user) && !is_end_asked
}

/// 1, 2, 4 ... 60 seconds.
pub(super) fn pause_after(tries: u32) -> Duration {
    Duration::from_secs(1 << tries.min(6)).min(LONGEST_PAUSE)
}

#[derive(Debug, Default)]
pub(super) struct Entry {
    krtek: Option<Krtek>,
    is_retired: bool,
    is_saved: bool,
    activation: Option<Activation>,
    /// The last activation that was dealt with. Older ones don't come back.
    newest: Option<Id>,
    /// The start that NetworkManager has not answered.
    start: Option<u32>,
    /// An activation that came meanwhile, and what it is if the answer doesn't say that it is this
    /// program's own.
    seen: Option<(Id, Origin)>,
    order: Option<Order>,
    pause: Option<u32>,
    tries: u32,
    numbers: u32,
}

impl Entry {
    pub(super) fn step(&mut self, input: Input) -> Vec<Output> {
        let mut outputs = vec![];
        match input {
            Input::Krtek(krtek) => {
                self.krtek = Some(krtek);
                self.is_retired = false;
                self.forget_done_order();
            }
            Input::Retire => {
                self.is_retired = true;
                self.order = None;
            }
            Input::Saved(is_saved) => self.is_saved = is_saved,
            Input::NetworkAppeared => self.allow_start(),
            Input::NetworkManagerGone => self.network_manager_gone(&mut outputs),
            Input::Seen { id, is_certain } => self.seen(id, is_certain, &mut outputs),
            Input::StartAnswered(number, answer) => {
                self.start_answered(number, answer, &mut outputs);
            }
            Input::EndRefused(id) => {
                if let Some(activation) = self.current(id) {
                    activation.is_end_asked = false;
                    activation.is_end_paused = true;
                    let timer = Timer::EndRefused(id);
                    outputs.push(Output::Wait(timer, PAUSE_AFTER_REFUSED_END));
                }
            }
            Input::StateRead(id, state) => self.state_read(id, state, &mut outputs),
            Input::Signal { id, state, reason } => self.signal(id, state, reason, &mut outputs),
            Input::Called {
                id,
                call,
                by_network_manager: true,
            } => match call {
                Call::Connect => self.connect_called(id, &mut outputs),
                Call::Disconnect => self.disconnect_called(id, &mut outputs),
            },
            Input::Called { .. } => {}
            Input::Lost(id) => {
                if self.current(id).is_some() {
                    self.drop_activation(&mut outputs);
                }
            }
            Input::Ordered(number, answer) => self.ordered(number, answer, &mut outputs),
            Input::Timer(timer) => self.time_is_up(timer, &mut outputs),
        }
        self.settle(&mut outputs);
        outputs
    }

    fn current(&mut self, id: Id) -> Option<&mut Activation> {
        self.activation
            .as_mut()
            .filter(|activation| activation.id == id)
    }

    fn next_number(&mut self) -> u32 {
        self.numbers += 1;
        self.numbers
    }

    fn allow_start(&mut self) {
        self.pause = None;
        self.tries = 0;
    }

    fn drop_activation(&mut self, outputs: &mut Vec<Output>) {
        if let Some(activation) = self.activation.take() {
            outputs.push(Output::Drop(activation.id));
        }
    }

    /// Without a call there is nobody who wanted that.
    fn network_manager_gone(&mut self, outputs: &mut Vec<Output>) {
        self.drop_activation(outputs);
        self.is_saved = false;
        self.start = None;
        self.seen = None;
        self.allow_start();
    }

    fn seen(&mut self, id: Id, is_certain: bool, outputs: &mut Vec<Output>) {
        if self.newest.is_some_and(|newest| id <= newest) {
            return;
        }
        let origin = match is_certain {
            true => Origin::Other,
            false => Origin::Unknown,
        };
        if self.start.is_some() {
            if self.seen.is_none_or(|(seen, _)| id > seen) {
                self.seen = Some((id, origin));
            }
            return;
        }
        self.adopt(id, origin, outputs);
    }

    fn start_answered(&mut self, number: u32, answer: Result<Id, ()>, outputs: &mut Vec<Output>) {
        if self.start != Some(number) {
            return;
        }
        self.start = None;
        let seen = self.seen.take();
        match (answer.ok(), seen) {
            // Its own one has already ended, and another one has come after it.
            (own, Some((seen, origin))) if own.is_none_or(|own| seen > own) => {
                self.adopt(seen, origin, outputs);
            }
            (Some(own), _) => self.adopt(own, Origin::Own, outputs),
            (None, _) => {}
        }
    }

    fn adopt(&mut self, id: Id, origin: Origin, outputs: &mut Vec<Output>) {
        if self.newest.is_some_and(|newest| id <= newest) {
            return;
        }
        self.drop_activation(outputs);
        self.newest = Some(id);
        self.activation = Some(Activation::new(id, origin));
        outputs.push(Output::Adopt(id));
    }

    fn state_read(&mut self, id: Id, state: u32, outputs: &mut Vec<Output>) {
        let Some(activation) = self.current(id) else {
            return;
        };
        match state {
            ACTIVATING => {}
            ACTIVATED => activation.is_up = true,
            _ => {
                activation.first_ending.get_or_insert(Ending::Missed);
                if state != DEACTIVATING {
                    outputs.push(Output::Wait(Timer::Ended(id), LAST_CALL));
                }
            }
        }
    }

    fn signal(&mut self, id: Id, state: u32, reason: u32, outputs: &mut Vec<Output>) {
        let Some(activation) = self.current(id) else {
            return;
        };
        match state {
            ACTIVATING => {}
            ACTIVATED => activation.is_up = true,
            _ => {
                let ending = Ending::Signal { state, reason };
                activation.first_ending.get_or_insert(ending);
                // Scripts of the user can run in between, for as long as they like.
                if state != DEACTIVATING {
                    outputs.push(Output::Wait(Timer::Ended(id), LAST_CALL));
                }
            }
        }
    }

    fn connect_called(&mut self, id: Id, outputs: &mut Vec<Output>) {
        let is_on = self.is_wanted_on();
        let krtek = self.krtek;
        let Some(activation) = self.current(id) else {
            return;
        };
        if activation.phase != Phase::Waiting {
            return;
        }
        activation.phase = Phase::Connecting;
        if activation.first_ending.is_some() {
            // It was ended while it waited for its name, and NetworkManager has forgotten that.
            activation.is_end_asked = true;
            outputs.push(Output::End(id));
            return;
        }
        outputs.push(Output::Show(id, Show::Connecting));
        if activation.origin != Origin::Other || self.is_retired {
            return;
        }
        if !is_on {
            let refusal = match krtek {
                // The order to switch it off is still on its way. Nothing can be said before that is done.
                Some(krtek) if krtek.is_on => None,
                Some(krtek) => krtek.refusal,
                None => Some(Refusal::Other),
            };
            if let Some(refusal) = refusal {
                self.fail(refusal, outputs);
                return;
            }
            self.give_order(true, outputs);
        }
        let timer = Timer::Connecting(id);
        outputs.push(Output::Wait(timer, LONGEST_CONNECTING));
    }

    /// The only place that can switch Krtek off.
    fn disconnect_called(&mut self, id: Id, outputs: &mut Vec<Output>) {
        let Some(activation) = self.current(id) else {
            return;
        };
        let (first_ending, is_end_asked) = (activation.first_ending, activation.is_end_asked);
        outputs.push(Output::Show(id, Show::Stopped));
        self.drop_activation(outputs);
        if !self.is_wanted_on() || self.is_retired {
            return;
        }
        if !is_ended_by_user(first_ending, is_end_asked) {
            if !is_end_asked {
                outputs.push(Output::KeptOn(first_ending));
            }
            return;
        }
        // An order that is still on its way has to be taken back, too.
        let can_switch_off = self.krtek.is_some_and(|krtek| krtek.can_switch_off);
        if self.order.is_some() || can_switch_off {
            self.give_order(false, outputs);
        }
    }

    fn give_order(&mut self, on: bool, outputs: &mut Vec<Output>) {
        let number = self.next_number();
        self.order = Some(Order {
            number,
            on,
            is_taken: false,
        });
        outputs.push(Output::Switch { number, on });
        outputs.push(Output::Wait(Timer::Order(number), ORDER_FORGOTTEN));
    }

    fn ordered(&mut self, number: u32, answer: Result<(), Refusal>, outputs: &mut Vec<Output>) {
        let Some(order) = self.order.as_mut().filter(|order| order.number == number) else {
            return;
        };
        match answer {
            Ok(()) => {
                order.is_taken = true;
                self.forget_done_order();
            }
            Err(refusal) => {
                let was_on = order.on;
                self.order = None;
                if was_on && !self.is_wanted_on() {
                    self.fail(refusal, outputs);
                }
            }
        }
    }

    /// From then on Krtek's state counts again, whatever it is.
    fn forget_done_order(&mut self) {
        let is_on = self.krtek.map(|krtek| krtek.is_on);
        if (self.order).is_some_and(|order| order.is_taken && Some(order.on) == is_on) {
            self.order = None;
        }
    }

    /// Only what is still connecting can fail for NetworkManager.
    fn fail(&mut self, refusal: Refusal, outputs: &mut Vec<Output>) {
        if let Some(activation) = &mut self.activation
            && activation.phase == Phase::Connecting
            && activation.first_ending.is_none()
        {
            activation.phase = Phase::Failed;
            outputs.push(Output::Show(activation.id, Show::Failed(refusal)));
        }
    }

    fn time_is_up(&mut self, timer: Timer, outputs: &mut Vec<Output>) {
        match timer {
            Timer::Pause(number) => {
                if self.pause == Some(number) {
                    self.pause = None;
                    if (self.activation.as_ref()).is_some_and(|activation| activation.is_up) {
                        self.tries = 0;
                    }
                }
            }
            Timer::Order(number) => {
                if self.order.is_some_and(|order| order.number == number) {
                    self.order = None;
                }
            }
            Timer::Connecting(id) => {
                if let Some(activation) = self.current(id) {
                    activation.has_waited = true;
                }
            }
            Timer::Ended(id) => {
                if let Some(activation) = self.current(id) {
                    let ending = activation.first_ending;
                    let is_end_asked = activation.is_end_asked;
                    self.drop_activation(outputs);
                    if !is_end_asked && self.is_wanted_on() {
                        outputs.push(Output::KeptOn(ending));
                    }
                }
            }
            Timer::EndRefused(id) => {
                if let Some(activation) = self.current(id) {
                    activation.is_end_paused = false;
                }
            }
        }
    }

    /// What the user has asked for in the menu, and otherwise what Krtek says.
    fn is_wanted_on(&self) -> bool {
        match self.order {
            Some(order) => order.on,
            None => self.krtek.is_some_and(|krtek| krtek.is_on),
        }
    }

    /// Compares what the entry shows with what it should show. It never gives an order to Krtek.
    fn settle(&mut self, outputs: &mut Vec<Output>) {
        let should_be_on = self.is_wanted_on() && !self.is_retired;
        let has_order = self.order.is_some();
        let is_settled = self.krtek.is_some_and(|krtek| krtek.is_settled);
        let is_retired = self.is_retired;
        if let Some(activation) = &mut self.activation {
            // One that waits for its name can't be ended: NetworkManager 1.52 goes on with it when
            // the name is there. It calls "Connect" very soon.
            if activation.first_ending.is_some()
                || matches!(activation.phase, Phase::Waiting | Phase::Failed)
            {
                return;
            }
            if !should_be_on {
                if !activation.is_end_asked && !activation.is_end_paused {
                    activation.is_end_asked = true;
                    outputs.push(Output::End(activation.id));
                }
                return;
            }
            let is_through = match activation.origin {
                Origin::Own | Origin::Unknown => true,
                Origin::Other => !has_order && (is_settled || activation.has_waited),
            };
            if activation.phase == Phase::Connecting && is_through && !activation.is_end_asked {
                activation.phase = Phase::On;
                outputs.push(Output::Show(activation.id, Show::On));
            }
        } else if self.start.is_some() {
            // Whatever comes of it is dealt with when it is there.
        } else if is_retired {
            outputs.push(Output::Delete);
        } else if should_be_on && self.is_saved && self.pause.is_none() {
            let number = self.next_number();
            self.start = Some(number);
            self.pause = Some(number);
            outputs.push(Output::Start(number));
            outputs.push(Output::Wait(Timer::Pause(number), pause_after(self.tries)));
            self.tries += 1;
        }
    }
}

#[cfg(test)]
mod tests;
