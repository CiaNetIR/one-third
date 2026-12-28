//! Multiplayer on a local network over plain UDP.
//!
//! One player hosts. The host answers search probes, announces its room with
//! broadcasts and passes the state of every aircraft on to the other players.
//! Nothing blocks: the frame loop calls [`Link::update`], which reads and writes
//! what is due. The standard library is enough, so that every system behaves
//! the same.
//!
//! iOS sends no broadcasts without a special permission from Apple. The search
//! therefore also asks each address of the own network directly, which finds
//! rooms in both directions.

use std::collections::VecDeque;
use std::io::ErrorKind;
use std::net::{IpAddr, Ipv4Addr, SocketAddr, UdpSocket};

use flight_model::{ControlInputs, FlightState};
use glam::{DQuat, DVec3};
use simulation::Craft;

use crate::mission::Mission;

/// Port of a hosted game.
pub(crate) const GAME_PORT: u16 = 47_890;
/// Port on which players hear announcements.
pub(crate) const BEACON_PORT: u16 = 47_891;
/// Most players in a room, the host included.
pub(crate) const MOST_PLAYERS: usize = 8;

const MAGIC: [u8; 2] = *b"AD";
/// Raise this when a packet changes; other versions ignore each other.
const VERSION: u8 = 1;
/// Longest name in bytes.
const NAME: usize = 40;
/// Time between two states of an aircraft, in seconds.
const STATE_PACE: f64 = 1.0 / 30.0;
/// Friends are shown this much in the past, so that there is a newer state to
/// move towards, in seconds.
const DELAY: f64 = 0.12;
/// Longest time to go on without news from an aircraft, in seconds.
const GUESS: f64 = 0.5;
/// A room disappears from the list after this time, in seconds.
const ROOM_LIFE: f64 = 7.0;
/// The host forgets a silent player after this time, in seconds.
const PLAYER_LIFE: f64 = 10.0;
/// Time until a host counts as gone, before and after joining, in seconds.
const PATIENCE: (f64, f64) = (6.0, 20.0);
/// Most packets read in one update.
const MOST_PACKETS: usize = 512;

/// System of a player.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Platform {
    Windows,
    Linux,
    Ios,
    Android,
    Mac,
}

impl Platform {
    const ALL: [Self; 5] = [
        Self::Windows,
        Self::Linux,
        Self::Ios,
        Self::Android,
        Self::Mac,
    ];

    pub(crate) fn current() -> Self {
        if cfg!(target_os = "windows") {
            Self::Windows
        } else if cfg!(target_os = "ios") {
            Self::Ios
        } else if cfg!(target_os = "android") {
            Self::Android
        } else if cfg!(target_os = "macos") {
            Self::Mac
        } else {
            Self::Linux
        }
    }

    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::Windows => "ویندوز",
            Self::Linux => "لینوکس",
            Self::Ios => "آیفون",
            Self::Android => "اندروید",
            Self::Mac => "مک",
        }
    }
}

/// What the others see of one aircraft.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct State {
    pub(crate) craft: Craft,
    pub(crate) flight: FlightState,
    pub(crate) controls: ControlInputs,
    pub(crate) alive: bool,
    pub(crate) gun: bool,
    pub(crate) paused: bool,
    /// Missiles and countermeasures since the start of the flight. A lost
    /// packet delays a launch but never hides it.
    pub(crate) missiles: u8,
    pub(crate) flares: u8,
}

/// Player in a room.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Member {
    pub(crate) id: u8,
    pub(crate) platform: Platform,
    pub(crate) name: String,
}

#[derive(Debug, Clone, PartialEq)]
enum Packet {
    /// Asks every host that hears it for a [`Packet::Beacon`].
    Probe,
    Beacon {
        port: u16,
        mission: Mission,
        platform: Platform,
        players: u8,
        started: bool,
        name: String,
    },
    /// Asks for a place, and keeps it when repeated.
    Join {
        nonce: u32,
        platform: Platform,
        name: String,
    },
    /// Everybody in the room; the first member is the host.
    Roster {
        you: u8,
        mission: Mission,
        started: bool,
        members: Vec<Member>,
    },
    Full,
    Leave,
    State {
        id: u8,
        number: u32,
        /// Clock of the sender in milliseconds.
        time: u32,
        state: State,
    },
}

fn put_name(out: &mut Vec<u8>, name: &str) {
    let mut end = name.len().min(NAME);
    while !name.is_char_boundary(end) {
        end -= 1;
    }
    out.push(end as u8);
    out.extend(&name.as_bytes()[..end]);
}

/// Reads a packet from the front; every step fails at the end of the data.
struct Reader<'a>(&'a [u8]);

impl Reader<'_> {
    fn take<const N: usize>(&mut self) -> Option<[u8; N]> {
        let (head, tail) = self.0.split_first_chunk::<N>()?;
        self.0 = tail;
        Some(*head)
    }

    fn byte(&mut self) -> Option<u8> {
        self.take::<1>().map(|[b]| b)
    }

    fn platform(&mut self) -> Option<Platform> {
        Platform::ALL.get(usize::from(self.byte()?)).copied()
    }

    fn name(&mut self) -> Option<String> {
        let length = usize::from(self.byte()?);
        if length > NAME || length > self.0.len() {
            return None;
        }
        let (name, rest) = self.0.split_at(length);
        self.0 = rest;
        let name = std::str::from_utf8(name).ok()?;
        Some(name.chars().filter(|c| !c.is_control()).collect())
    }
}

impl Packet {
    fn encode(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(64);
        out.extend(MAGIC);
        out.push(VERSION);
        match self {
            Self::Probe => out.push(1),
            Self::Beacon {
                port,
                mission,
                platform,
                players,
                started,
                name,
            } => {
                out.push(2);
                out.extend(port.to_le_bytes());
                out.extend(mission.to_bytes());
                out.extend([*platform as u8, *players, u8::from(*started)]);
                put_name(&mut out, name);
            }
            Self::Join {
                nonce,
                platform,
                name,
            } => {
                out.push(3);
                out.extend(nonce.to_le_bytes());
                out.push(*platform as u8);
                put_name(&mut out, name);
            }
            Self::Roster {
                you,
                mission,
                started,
                members,
            } => {
                out.extend([4, *you]);
                out.extend(mission.to_bytes());
                out.extend([u8::from(*started), members.len() as u8]);
                for member in members {
                    out.extend([member.id, member.platform as u8]);
                    put_name(&mut out, &member.name);
                }
            }
            Self::Full => out.push(5),
            Self::Leave => out.push(6),
            Self::State {
                id,
                number,
                time,
                state,
            } => {
                out.extend([7, *id]);
                put_state(&mut out, state);
                out.extend(number.to_le_bytes());
                out.extend(time.to_le_bytes());
            }
        }
        out
    }

    /// Reads a packet; anything that is not one of ours gives `None`.
    fn decode(data: &[u8]) -> Option<Self> {
        let mut data = Reader(data);
        if data.take()? != MAGIC || data.byte()? != VERSION {
            return None;
        }
        Some(match data.byte()? {
            1 => Self::Probe,
            2 => Self::Beacon {
                port: u16::from_le_bytes(data.take()?),
                mission: Mission::from_bytes(data.take()?)?,
                platform: data.platform()?,
                players: data.byte()?,
                started: data.byte()? != 0,
                name: data.name()?,
            },
            3 => Self::Join {
                nonce: u32::from_le_bytes(data.take()?),
                platform: data.platform()?,
                name: data.name()?,
            },
            4 => {
                let you = data.byte()?;
                let mission = Mission::from_bytes(data.take()?)?;
                let started = data.byte()? != 0;
                let count = usize::from(data.byte()?);
                if count > MOST_PLAYERS {
                    return None;
                }
                let members = (0..count).map(|_| {
                    Some(Member {
                        id: data.byte()?,
                        platform: data.platform()?,
                        name: data.name()?,
                    })
                });
                Self::Roster {
                    you,
                    mission,
                    started,
                    members: members.collect::<Option<_>>()?,
                }
            }
            5 => Self::Full,
            6 => Self::Leave,
            7 => Self::State {
                id: data.byte()?,
                state: take_state(&mut data)?,
                number: u32::from_le_bytes(data.take()?),
                time: u32::from_le_bytes(data.take()?),
            },
            _ => return None,
        })
    }
}

/// Aircraft type, flags, counters, position in centimetres, attitude, velocity
/// and controls.
fn put_state(out: &mut Vec<u8>, state: &State) {
    let craft = Craft::ALL
        .iter()
        .position(|craft| *craft == state.craft)
        .unwrap_or(0) as u8;
    let c = &state.controls;
    let flags = [
        state.alive,
        state.gun,
        state.paused,
        c.gear > 0.5,
        c.flaps > 0.5,
        c.airbrake > 0.5,
    ];
    let flags = flags
        .iter()
        .enumerate()
        .fold(craft, |bits, (i, on)| bits | u8::from(*on) << (i + 2));
    out.extend([flags, state.missiles, state.flares]);
    for v in state.flight.position.to_array() {
        out.extend(((v * 100.0).round() as i32).to_le_bytes());
    }
    for v in state.flight.attitude.to_array() {
        out.extend(((v * 32_767.0).round() as i16).to_le_bytes());
    }
    for v in state.flight.velocity.to_array() {
        out.extend((v as f32).to_le_bytes());
    }
    out.push((c.throttle * 255.0).round() as u8);
    for v in [c.pitch, c.roll, c.yaw] {
        out.extend(((v * 127.0).round() as i8).to_le_bytes());
    }
}

fn take_state(data: &mut Reader<'_>) -> Option<State> {
    let [flags, missiles, flares] = data.take()?;
    let craft = *Craft::ALL.get(usize::from(flags & 3))?;
    let on = |bit: u8| flags >> (bit + 2) & 1 == 1;
    let share = |bit| f64::from(u8::from(on(bit)));
    let mut position = [0.0; 3];
    for v in &mut position {
        *v = f64::from(i32::from_le_bytes(data.take()?)) / 100.0;
    }
    let mut attitude = [0.0; 4];
    for v in &mut attitude {
        *v = f64::from(i16::from_le_bytes(data.take()?)) / 32_767.0;
    }
    let attitude = DQuat::from_array(attitude);
    if attitude.length_squared() < 0.5 {
        return None;
    }
    let mut velocity = [0.0; 3];
    for v in &mut velocity {
        *v = f64::from(f32::from_le_bytes(data.take()?));
    }
    let velocity = DVec3::from_array(velocity);
    // Nothing in the game is faster; this also rejects numbers like NaN.
    if !velocity.is_finite() || velocity.length() >= 20_000.0 {
        return None;
    }
    let throttle = f64::from(data.byte()?) / 255.0;
    let mut axis = || Some(f64::from(i8::from_le_bytes(data.take()?)) / 127.0);
    Some(State {
        craft,
        flight: FlightState {
            position: DVec3::from_array(position),
            velocity,
            attitude: attitude.normalize(),
            ..FlightState::default()
        },
        controls: ControlInputs {
            pitch: axis()?,
            roll: axis()?,
            yaw: axis()?,
            throttle,
            gear: share(3),
            flaps: share(4),
            airbrake: share(5),
            ..ControlInputs::default()
        },
        alive: on(0),
        gun: on(1),
        paused: on(2),
        missiles,
        flares,
    })
}

/// Recent states of one aircraft, for smooth movement between them.
#[derive(Debug, Clone, Default)]
struct Track {
    /// States with the time on the clock of their sender.
    states: VecDeque<(f64, State)>,
    number: u32,
    /// Smallest difference between the own clock and that of the sender.
    offset: f64,
}

impl Track {
    fn add(&mut self, number: u32, time: u32, state: State, now: f64) {
        let sent = f64::from(time) / 1e3;
        if self.states.is_empty() {
            self.offset = now - sent;
        } else if number.wrapping_sub(self.number) as i32 <= 0 {
            // Late or repeated.
            return;
        }
        self.number = number;
        if now - sent > self.offset + 1.0 {
            // The clock of a sleeping phone stands still.
            self.states.clear();
            self.offset = now - sent;
        }
        // The fastest packet shows the difference best. The small addition
        // follows clocks that drift apart.
        self.offset = (self.offset + 2e-5).min(now - sent);
        self.states.push_back((sent, state));
        while self.states.len() > 24 {
            self.states.pop_front();
        }
    }

    /// State that is due now.
    fn at(&self, now: f64) -> Option<State> {
        let time = now - self.offset - DELAY;
        let next = self.states.iter().position(|(sent, _)| *sent > time);
        let (before, after) = match next {
            Some(0) => return self.states.front().map(|(_, state)| *state),
            Some(next) => (self.states.get(next - 1)?, self.states.get(next)?),
            None => {
                let (sent, state) = self.states.back()?;
                let mut state = *state;
                let ahead = (time - sent).clamp(0.0, GUESS);
                state.flight.position += state.flight.velocity * ahead;
                return Some(state);
            }
        };
        let (from, to) = (&before.1.flight, &after.1.flight);
        let span = after.0 - before.0;
        let t = (time - before.0) / span.max(1e-6);
        let expected = (from.velocity + to.velocity) * 0.5 * span;
        if (to.position - from.position - expected).length() > 60.0 + 0.2 * expected.length() {
            // A new start somewhere else, not a movement.
            return Some(after.1);
        }
        // Cubic Hermite curve through both positions and velocities.
        let (t2, t3) = (t * t, t * t * t);
        let position = from.position * (2.0 * t3 - 3.0 * t2 + 1.0)
            + from.velocity * span * (t3 - 2.0 * t2 + t)
            + to.position * (3.0 * t2 - 2.0 * t3)
            + to.velocity * span * (t3 - t2);
        let mut state = before.1;
        state.flight.position = position;
        state.flight.velocity = from.velocity.lerp(to.velocity, t);
        state.flight.attitude = from.attitude.slerp(to.attitude, t).normalize();
        Some(state)
    }
}

/// Another player in the same room.
#[derive(Debug, Clone)]
pub(crate) struct Friend {
    pub(crate) member: Member,
    track: Track,
}

impl Friend {
    /// Aircraft at this time, once a state has arrived.
    pub(crate) fn state(&self, now: f64) -> Option<State> {
        self.track.at(now)
    }
}

/// Room that the search has found.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Room {
    pub(crate) address: SocketAddr,
    pub(crate) name: String,
    pub(crate) platform: Platform,
    pub(crate) mission: Mission,
    pub(crate) players: usize,
    pub(crate) started: bool,
    pub(crate) seen: f64,
}

/// Why a room was closed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum End {
    /// Nobody answered at the address.
    NoAnswer,
    /// The room is full.
    Full,
    /// The host closed the room.
    Closed,
    /// The host fell silent.
    Lost,
}

/// Ports and addresses in use; tests stay on the loopback device.
#[derive(Debug, Clone)]
pub(crate) struct Net {
    /// Address to bind to.
    bind: Ipv4Addr,
    game: u16,
    beacon: u16,
    /// Where announcements go.
    announce: Vec<SocketAddr>,
    /// Addresses that the search asks.
    ask: Vec<SocketAddr>,
}

impl Net {
    /// The networks that this device is connected to.
    pub(crate) fn local() -> Self {
        let own = local_addresses();
        let beacon = |ip| SocketAddr::from((ip, BEACON_PORT));
        let mut announce = vec![beacon(Ipv4Addr::BROADCAST)];
        let mut ask = vec![
            SocketAddr::from((Ipv4Addr::LOCALHOST, GAME_PORT)),
            SocketAddr::from((Ipv4Addr::BROADCAST, GAME_PORT)),
        ];
        for ip in &own {
            let [a, b, c, _] = ip.octets();
            announce.push(beacon(Ipv4Addr::new(a, b, c, 255)));
            ask.extend((1..=254).map(|d| SocketAddr::from(([a, b, c, d], GAME_PORT))));
        }
        Self {
            bind: Ipv4Addr::UNSPECIFIED,
            game: GAME_PORT,
            beacon: BEACON_PORT,
            announce,
            ask,
        }
    }

    fn open(&self, port: u16) -> std::io::Result<UdpSocket> {
        let socket = UdpSocket::bind((self.bind, port))?;
        socket.set_nonblocking(true)?;
        // Some systems forbid broadcasts; the search works without them.
        let _ = socket.set_broadcast(true);
        Ok(socket)
    }
}

/// Addresses of this device in private networks, without sending anything.
pub(crate) fn local_addresses() -> Vec<Ipv4Addr> {
    // The system picks the own address by the route to each destination. A
    // tunnel can hide the way to the internet, so usual routers are tried too.
    const PLACES: [[u8; 4]; 13] = [
        [192, 168, 1, 1],
        [192, 168, 0, 1],
        [192, 168, 8, 1],
        [192, 168, 2, 1],
        [192, 168, 43, 1],
        [192, 168, 100, 1],
        [192, 168, 137, 1],
        [192, 168, 88, 1],
        [172, 20, 10, 1],
        [172, 16, 0, 1],
        [10, 0, 0, 1],
        [10, 42, 0, 1],
        [8, 8, 8, 8],
    ];
    let mut found = Vec::new();
    for place in PLACES {
        let own = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0)).and_then(|socket| {
            socket.connect((Ipv4Addr::from(place), 9))?;
            socket.local_addr()
        });
        if let Ok(IpAddr::V4(ip)) = own.map(|own| own.ip()) {
            let near = ip.is_private() || ip.is_link_local();
            if near && !found.contains(&ip) && found.len() < 4 {
                found.push(ip);
            }
        }
    }
    found
}

/// Socket that survives the errors of an unreliable network.
#[derive(Debug)]
struct Wire {
    socket: UdpSocket,
    net: Net,
    /// Updates in a row with an error that does not pass by itself.
    broken: u32,
    renewed: f64,
}

impl Wire {
    fn open(net: &Net, port: u16) -> std::io::Result<Self> {
        Ok(Self {
            socket: net.open(port)?,
            net: net.clone(),
            broken: 0,
            renewed: 0.0,
        })
    }

    fn port(&self) -> u16 {
        self.socket.local_addr().map_or(0, |address| address.port())
    }

    fn send(&self, packet: &Packet, to: SocketAddr) {
        // UDP may lose any packet, so one that cannot leave is no different.
        let _ = self.socket.send_to(&packet.encode(), to);
    }

    /// Next packet that waits; damaged and foreign ones are skipped.
    fn receive(&mut self, now: f64) -> Vec<(Packet, SocketAddr)> {
        let mut out = Vec::new();
        let mut buffer = [0; 1_500];
        let mut failed = false;
        for _ in 0..MOST_PACKETS {
            match self.socket.recv_from(&mut buffer) {
                Ok((length, from)) => {
                    out.extend(Packet::decode(&buffer[..length]).map(|packet| (packet, from)));
                }
                Err(error) if error.kind() == ErrorKind::WouldBlock => break,
                // Windows reports here that an earlier packet found no reader,
                // or that a packet of somebody else was too long.
                Err(_) => failed = true,
            }
        }
        self.broken = if failed && out.is_empty() {
            self.broken + 1
        } else {
            0
        };
        // iOS closes the sockets of an app that sleeps.
        if self.broken > 5 && now - self.renewed > 1.0 {
            self.renewed = now;
            self.renew();
        }
        out
    }

    fn renew(&mut self) {
        let port = self.port();
        // The old socket must be closed before its port is free again.
        if let Ok(spare) = self.net.open(0) {
            self.socket = spare;
        }
        if let Ok(socket) = self.net.open(port) {
            self.socket = socket;
        }
        self.broken = 0;
    }
}

/// Looks for rooms.
#[derive(Debug)]
pub(crate) struct Search {
    wire: Wire,
    /// Hears announcements, unless another program uses the port.
    ear: Option<Wire>,
    /// Next address to ask, and when the next round begins.
    next: usize,
    round: f64,
    pub(crate) rooms: Vec<Room>,
}

impl Search {
    fn open(net: &Net) -> std::io::Result<Self> {
        Ok(Self {
            wire: Wire::open(net, 0)?,
            ear: Wire::open(net, net.beacon).ok(),
            next: 0,
            round: f64::MIN,
            rooms: Vec::new(),
        })
    }

    fn update(&mut self, now: f64) {
        if self.next == 0 && now >= self.round {
            self.round = now + 2.5;
            self.next = self.wire.net.ask.len();
        }
        // A few at a time, because each new address costs the network a query.
        for _ in 0..self.next.min(24) {
            self.next -= 1;
            let count = self.wire.net.ask.len();
            self.wire
                .send(&Packet::Probe, self.wire.net.ask[count - 1 - self.next]);
        }
        let mut heard = self.wire.receive(now);
        heard.extend(self.ear.iter_mut().flat_map(|ear| ear.receive(now)));
        for (packet, from) in heard {
            let Packet::Beacon {
                port,
                mission,
                platform,
                players,
                started,
                name,
            } = packet
            else {
                continue;
            };
            let room = Room {
                address: SocketAddr::new(from.ip(), port),
                name,
                platform,
                mission,
                players: usize::from(players),
                started,
                seen: now,
            };
            let space = self.rooms.len() < 64;
            match self.rooms.iter_mut().find(|r| r.address == room.address) {
                Some(old) => *old = room,
                None if space => self.rooms.push(room),
                None => {}
            }
        }
        self.rooms.retain(|room| now - room.seen < ROOM_LIFE);
    }
}

#[derive(Debug)]
struct Player {
    address: SocketAddr,
    nonce: u32,
    seen: f64,
}

/// What a host and a guest have in common.
#[derive(Debug)]
pub(crate) struct Table {
    wire: Wire,
    /// Own number in the room.
    pub(crate) id: u8,
    /// Everybody in the room, the host first.
    pub(crate) members: Vec<Member>,
    pub(crate) friends: Vec<Friend>,
    pub(crate) mission: Mission,
    /// Whether the host has started the flight.
    pub(crate) started: bool,
    number: u32,
    sent: f64,
    pulse: f64,
}

impl Table {
    fn new(wire: Wire, mission: Mission) -> Self {
        Self {
            wire,
            id: 0,
            members: Vec::new(),
            friends: Vec::new(),
            mission,
            started: false,
            number: 0,
            sent: f64::MIN,
            pulse: f64::MIN,
        }
    }

    /// Keeps one friend for every other member.
    fn meet(&mut self) {
        let (own, members) = (self.id, &self.members);
        self.friends
            .retain(|friend| members.iter().any(|m| m.id == friend.member.id));
        for member in members.iter().filter(|m| m.id != own) {
            match self.friends.iter_mut().find(|f| f.member.id == member.id) {
                Some(friend) if friend.member == *member => {}
                Some(friend) => friend.member = member.clone(),
                None => self.friends.push(Friend {
                    member: member.clone(),
                    track: Track::default(),
                }),
            }
        }
    }

    fn follow(&mut self, id: u8, number: u32, time: u32, state: State, now: f64) {
        if let Some(friend) = self.friends.iter_mut().find(|f| f.member.id == id) {
            friend.track.add(number, time, state, now);
        }
    }

    /// The own state, if it is time to send it.
    fn report(&mut self, state: &State, now: f64) -> Option<Packet> {
        // Half a frame early is better than a whole one late.
        if now - self.sent < STATE_PACE - 0.004 {
            return None;
        }
        self.sent = now;
        self.number = self.number.wrapping_add(1);
        Some(Packet::State {
            id: self.id,
            number: self.number,
            time: (now.max(0.0) * 1e3) as u32,
            state: *state,
        })
    }
}

/// Runs a room.
#[derive(Debug)]
pub(crate) struct Host {
    pub(crate) table: Table,
    platform: Platform,
    /// Guests in the order of `table.members[1..]`.
    players: Vec<Player>,
    next_id: u8,
}

impl Host {
    fn open(net: &Net, name: &str, mission: Mission) -> std::io::Result<Self> {
        let platform = Platform::current();
        let mut table = Table::new(Wire::open(net, net.game)?, mission);
        table.members.push(Member {
            id: 0,
            platform,
            name: name.to_owned(),
        });
        Ok(Self {
            table,
            platform,
            players: Vec::new(),
            next_id: 1,
        })
    }

    fn beacon(&self) -> Packet {
        Packet::Beacon {
            port: self.table.wire.port(),
            mission: self.table.mission,
            platform: self.platform,
            players: self.table.members.len() as u8,
            started: self.table.started,
            name: self.table.members[0].name.clone(),
        }
    }

    fn roster(&self, you: u8) -> Packet {
        Packet::Roster {
            you,
            mission: self.table.mission,
            started: self.table.started,
            members: self.table.members.clone(),
        }
    }

    fn admit(&mut self, from: SocketAddr, nonce: u32, platform: Platform, name: &str, now: f64) {
        if let Some(index) = self.players.iter().position(|p| p.address == from) {
            if self.players[index].nonce == nonce {
                self.players[index].seen = now;
                let id = self.table.members[index + 1].id;
                return self.table.wire.send(&self.roster(id), from);
            }
            // The game there was started again.
            self.remove(index);
        }
        if self.table.members.len() >= MOST_PLAYERS {
            return self.table.wire.send(&Packet::Full, from);
        }
        let taken = |table: &Table, id: u8| table.members.iter().any(|m| m.id == id);
        while self.next_id == 0 || taken(&self.table, self.next_id) {
            self.next_id = self.next_id.wrapping_add(1);
        }
        let id = self.next_id;
        self.next_id = self.next_id.wrapping_add(1);
        // Two players with one name get a number.
        let mut wanted = name.to_owned();
        for number in 2..=MOST_PLAYERS {
            if self.table.members.iter().all(|m| m.name != wanted) {
                break;
            }
            wanted = format!("{name} {number}");
        }
        self.table.members.push(Member {
            id,
            platform,
            name: wanted,
        });
        self.players.push(Player {
            address: from,
            nonce,
            seen: now,
        });
        self.table.meet();
        self.tell_everybody();
    }

    fn remove(&mut self, index: usize) {
        self.players.remove(index);
        self.table.members.remove(index + 1);
        self.table.meet();
        self.tell_everybody();
    }

    fn tell_everybody(&mut self) {
        for (player, member) in self.players.iter().zip(&self.table.members[1..]) {
            self.table
                .wire
                .send(&self.roster(member.id), player.address);
        }
    }

    fn update(&mut self, now: f64) {
        for (packet, from) in self.table.wire.receive(now) {
            let known = self.players.iter().position(|p| p.address == from);
            match (packet, known) {
                (Packet::Probe, _) => self.table.wire.send(&self.beacon(), from),
                (
                    Packet::Join {
                        nonce,
                        platform,
                        name,
                    },
                    _,
                ) => self.admit(from, nonce, platform, &name, now),
                (Packet::Leave, Some(index)) => self.remove(index),
                (
                    Packet::State {
                        number,
                        time,
                        state,
                        ..
                    },
                    Some(index),
                ) => {
                    self.players[index].seen = now;
                    // The address decides who it is, not the packet.
                    let id = self.table.members[index + 1].id;
                    self.table.follow(id, number, time, state, now);
                    let packet = Packet::State {
                        id,
                        number,
                        time,
                        state,
                    };
                    for (other, player) in self.players.iter().enumerate() {
                        if other != index {
                            self.table.wire.send(&packet, player.address);
                        }
                    }
                }
                _ => {}
            }
        }
        while let Some(index) = self
            .players
            .iter()
            .position(|player| now - player.seen > PLAYER_LIFE)
        {
            self.remove(index);
        }
        if now - self.table.pulse >= 1.0 {
            self.table.pulse = now;
            let beacon = self.beacon();
            for to in &self.table.wire.net.announce {
                self.table.wire.send(&beacon, *to);
            }
            self.tell_everybody();
        }
    }

    /// Follows the choices of the host.
    pub(crate) fn set_mission(&mut self, mission: Mission) {
        if self.table.mission != mission {
            self.table.mission = mission;
            self.tell_everybody();
        }
    }

    /// Lets everybody take off.
    pub(crate) fn start(&mut self) {
        self.table.started = true;
        self.tell_everybody();
    }
}

/// Plays in the room of somebody else.
#[derive(Debug)]
pub(crate) struct Guest {
    pub(crate) table: Table,
    pub(crate) host: SocketAddr,
    join: Packet,
    /// Whether the host has let this player in.
    pub(crate) joined: bool,
    heard: Option<f64>,
}

impl Guest {
    fn open(net: &Net, name: &str, host: SocketAddr, nonce: u32) -> std::io::Result<Self> {
        let table = Table::new(Wire::open(net, 0)?, Mission::default());
        Ok(Self {
            table,
            host,
            join: Packet::Join {
                nonce,
                platform: Platform::current(),
                name: name.to_owned(),
            },
            joined: false,
            heard: None,
        })
    }

    fn update(&mut self, now: f64) -> Option<End> {
        let since = *self.heard.get_or_insert(now);
        for (packet, from) in self.table.wire.receive(now) {
            if from != self.host {
                continue;
            }
            self.heard = Some(now);
            match packet {
                Packet::Roster {
                    you,
                    mission,
                    started,
                    members,
                } => {
                    self.joined = true;
                    self.table.id = you;
                    self.table.mission = mission;
                    self.table.started = started;
                    self.table.members = members;
                    self.table.meet();
                }
                Packet::State {
                    id,
                    number,
                    time,
                    state,
                } => self.table.follow(id, number, time, state, now),
                Packet::Full => return Some(End::Full),
                Packet::Leave => return Some(End::Closed),
                _ => {}
            }
        }
        if self.heard == Some(since) {
            let silence = now - since;
            if !self.joined && silence > PATIENCE.0 {
                return Some(End::NoAnswer);
            }
            if silence > PATIENCE.1 {
                return Some(End::Lost);
            }
        }
        // Asks again until the answer arrives, then keeps the place.
        let pace = if self.joined { 1.0 } else { 0.35 };
        if now - self.table.pulse >= pace {
            self.table.pulse = now;
            self.table.wire.send(&self.join, self.host);
        }
        None
    }
}

/// Connection to the local network, in one of its three roles.
#[derive(Debug)]
pub(crate) enum Link {
    Search(Search),
    Host(Host),
    Guest(Box<Guest>),
}

impl Link {
    pub(crate) fn search(net: &Net) -> std::io::Result<Self> {
        Search::open(net).map(Self::Search)
    }

    /// A search that has found made-up rooms, for screenshots.
    #[cfg(any(test, not(target_os = "ios")))]
    pub(crate) fn sample() -> Self {
        use crate::mission::Mode;
        let net = Net {
            bind: Ipv4Addr::LOCALHOST,
            game: 0,
            beacon: 0,
            announce: Vec::new(),
            ask: Vec::new(),
        };
        let mut search = Search::open(&net).expect("the loopback device exists");
        search.rooms = [
            ("سیمرغ", Platform::Ios, Mode::Open, 10, 2, 41),
            ("شاهین", Platform::Windows, Mode::Airliner, 7, 3, 12),
            ("دماوند", Platform::Linux, Mode::Space, 0, 1, 35),
        ]
        .map(|(name, platform, mode, airport, players, last)| Room {
            address: SocketAddr::from(([192, 168, 1, last], GAME_PORT)),
            name: name.to_owned(),
            platform,
            mission: Mission {
                mode,
                airport,
                ..Mission::default()
            },
            players,
            started: false,
            seen: 0.0,
        })
        .to_vec();
        Self::Search(search)
    }

    /// A host and a guest on the loopback device.
    #[cfg(test)]
    pub(crate) fn pair(host: &str, guest: &str, mission: Mission) -> [Self; 2] {
        let net = Net {
            bind: Ipv4Addr::LOCALHOST,
            game: 0,
            beacon: 0,
            announce: Vec::new(),
            ask: Vec::new(),
        };
        let host = Self::host(&net, host, mission).expect("a host");
        let port = host.table().map_or(0, |table| table.wire.port());
        let to = SocketAddr::from((Ipv4Addr::LOCALHOST, port));
        let guest = Self::join(&net, guest, to, 1).expect("a guest");
        [host, guest]
    }

    pub(crate) fn host(net: &Net, name: &str, mission: Mission) -> std::io::Result<Self> {
        Host::open(net, name, mission).map(Self::Host)
    }

    /// Joins a room; `nonce` is a random number that tells this visit from others.
    pub(crate) fn join(
        net: &Net,
        name: &str,
        host: SocketAddr,
        nonce: u32,
    ) -> std::io::Result<Self> {
        Guest::open(net, name, host, nonce).map(|guest| Self::Guest(Box::new(guest)))
    }

    /// Reads what has arrived and sends what is due. `now` is a steady clock in
    /// seconds.
    pub(crate) fn update(&mut self, now: f64) -> Option<End> {
        match self {
            Self::Search(search) => search.update(now),
            Self::Host(host) => host.update(now),
            Self::Guest(guest) => return guest.update(now),
        }
        None
    }

    /// The room, unless this is only a search.
    pub(crate) fn table(&self) -> Option<&Table> {
        match self {
            Self::Search(_) => None,
            Self::Host(host) => Some(&host.table),
            Self::Guest(guest) => Some(&guest.table),
        }
    }

    /// Tells the others about the own aircraft, about 30 times a second.
    pub(crate) fn share(&mut self, state: &State, now: f64) {
        match self {
            Self::Search(_) => {}
            Self::Host(host) => {
                if let Some(packet) = host.table.report(state, now) {
                    for player in &host.players {
                        host.table.wire.send(&packet, player.address);
                    }
                }
            }
            Self::Guest(guest) => {
                if guest.joined {
                    if let Some(packet) = guest.table.report(state, now) {
                        guest.table.wire.send(&packet, guest.host);
                    }
                }
            }
        }
    }
}

impl Drop for Link {
    /// Says goodbye, so that nobody has to wait for the silence to be noticed.
    fn drop(&mut self) {
        match self {
            Self::Search(_) => {}
            Self::Host(host) => {
                for player in &host.players {
                    host.table.wire.send(&Packet::Leave, player.address);
                }
            }
            Self::Guest(guest) => guest.table.wire.send(&Packet::Leave, guest.host),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mission::Mode;

    /// Free ports on the loopback device, chosen by the system.
    fn loopback() -> Net {
        Net {
            bind: Ipv4Addr::LOCALHOST,
            game: 0,
            beacon: 0,
            announce: Vec::new(),
            ask: Vec::new(),
        }
    }

    fn state(north: f64) -> State {
        State {
            craft: Craft::Airliner,
            flight: FlightState {
                position: DVec3::new(north, -29_350.25, -2_345.5),
                velocity: DVec3::new(200.0, 0.0, -3.0),
                attitude: DQuat::from_rotation_z(0.7) * DQuat::from_rotation_x(0.3),
                ..FlightState::default()
            },
            controls: ControlInputs {
                throttle: 1.0,
                roll: -0.5,
                gear: 1.0,
                ..ControlInputs::default()
            },
            alive: true,
            gun: true,
            paused: false,
            missiles: 3,
            flares: 250,
        }
    }

    fn mission() -> Mission {
        Mission {
            mode: Mode::Open,
            craft: Craft::Spacecraft,
            airport: 10,
            airborne: true,
            fleet: None,
        }
    }

    /// Runs links on a common clock until something holds. The clock is made
    /// up, and the real time only bounds the wait, so a slow machine is fine.
    fn run(now: &mut f64, links: &mut [&mut Link], mut done: impl FnMut(&[&mut Link]) -> bool) {
        let begun = std::time::Instant::now();
        while !done(links) {
            assert!(begun.elapsed().as_secs() < 20, "nothing happened");
            *now += 0.01;
            for link in links.iter_mut() {
                assert_eq!(link.update(*now), None);
            }
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
    }

    fn address(link: &Link) -> SocketAddr {
        let table = link.table().expect("a room");
        SocketAddr::from((Ipv4Addr::LOCALHOST, table.wire.port()))
    }

    fn players(link: &Link) -> usize {
        link.table().map_or(0, |table| table.members.len())
    }

    #[test]
    fn packets_survive_the_way_through_bytes() {
        let member = |id| Member {
            id,
            platform: Platform::Ios,
            name: "سیمرغ ۲".to_owned(),
        };
        let packets = [
            Packet::Probe,
            Packet::Beacon {
                port: 47_890,
                mission: mission(),
                platform: Platform::Windows,
                players: 3,
                started: true,
                name: "عقاب".to_owned(),
            },
            Packet::Join {
                nonce: 0xDEAD_BEEF,
                platform: Platform::Android,
                name: "شاهین".to_owned(),
            },
            Packet::Roster {
                you: 2,
                mission: mission(),
                started: false,
                members: (0..8).map(member).collect(),
            },
            Packet::Full,
            Packet::Leave,
        ];
        for packet in packets {
            let bytes = packet.encode();
            assert!(bytes.len() < 1_200, "fits into one datagram");
            assert_eq!(Packet::decode(&bytes), Some(packet));
            for length in 0..bytes.len() {
                assert_eq!(Packet::decode(&bytes[..length]), None, "cut off");
            }
        }
    }

    #[test]
    fn a_state_is_small_and_exact_enough() {
        let sent = state(170_450.123);
        let packet = Packet::State {
            id: 4,
            number: 9,
            time: 77,
            state: sent,
        };
        let bytes = packet.encode();
        assert!((48..=64).contains(&bytes.len()), "{} bytes", bytes.len());
        let Some(Packet::State { state: got, .. }) = Packet::decode(&bytes) else {
            panic!("a state");
        };
        assert!(got.flight.position.distance(sent.flight.position) < 0.02);
        assert!(got.flight.velocity.distance(sent.flight.velocity) < 0.001);
        assert!(got.flight.attitude.angle_between(sent.flight.attitude) < 0.001);
        assert!((got.controls.roll - sent.controls.roll).abs() < 0.01);
        assert_eq!(
            (got.craft, got.alive, got.gun, got.paused),
            (Craft::Airliner, true, true, false)
        );
        assert_eq!((got.missiles, got.flares), (3, 250));
        assert_eq!((got.controls.gear, got.controls.flaps), (1.0, 0.0));
    }

    #[test]
    fn foreign_and_broken_packets_are_ignored() {
        assert_eq!(Packet::decode(b""), None);
        assert_eq!(Packet::decode(b"M-SEARCH * HTTP/1.1"), None);
        let mut other = Packet::Probe.encode();
        other[2] = VERSION + 1;
        assert_eq!(Packet::decode(&other), None);
        let mut bad = state(0.0);
        bad.flight.velocity.x = f64::NAN;
        let bytes = Packet::State {
            id: 1,
            number: 1,
            time: 1,
            state: bad,
        }
        .encode();
        assert_eq!(Packet::decode(&bytes), None);
        // Any bytes at all must be safe to read.
        let mut noise = 1_u32;
        for length in 0..2_000_usize {
            let mut bytes = vec![b'A', b'D', VERSION, (length % 9) as u8];
            for _ in 0..length % 90 {
                noise = noise.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                bytes.push((noise >> 24) as u8);
            }
            let _ = Packet::decode(&bytes);
        }
    }

    #[test]
    fn a_guest_finds_a_host_joins_and_both_see_each_other_fly() {
        let mut now = 0.0;
        let mut net = loopback();
        // One search hears announcements, the other asks.
        let mut deaf = Search::open(&net).expect("a search");
        let ear = deaf.ear.as_ref().expect("a free port").port();
        net.announce = vec![SocketAddr::from((Ipv4Addr::LOCALHOST, ear))];
        let mut host = Link::host(&net, "عقاب", mission()).expect("a host");
        deaf.wire.net.ask.clear();
        let mut hears = Link::Search(deaf);
        net.ask = vec![address(&host)];
        net.announce.clear();
        let mut asks = Link::search(&net).expect("a search");
        let rooms = |link: &Link| match link {
            Link::Search(search) => search.rooms.clone(),
            _ => Vec::new(),
        };
        run(&mut now, &mut [&mut host, &mut hears, &mut asks], |links| {
            rooms(links[1]).len() == 1 && rooms(links[2]).len() == 1
        });
        let room = rooms(&asks).remove(0);
        assert_eq!(room.address, address(&host));
        assert_eq!((room.name.as_str(), room.players), ("عقاب", 1));
        assert_eq!((room.mission, room.started), (mission(), false));

        let mut guest = Link::join(&net, "شاهین", room.address, 5).expect("a guest");
        run(&mut now, &mut [&mut host, &mut guest], |links| {
            players(links[0]) == 2 && players(links[1]) == 2
        });
        let Link::Host(room) = &mut host else {
            panic!("a host");
        };
        room.start();
        run(&mut now, &mut [&mut host, &mut guest], |links| {
            links[1].table().is_some_and(|table| table.started)
        });
        assert_eq!(guest.table().map(|t| t.mission), Some(mission()));

        // Both fly north at 200 m/s, 500 m apart, and watch each other.
        let begun = now;
        let north = |now: f64| 200.0 * (now - begun);
        let mut seen = 0;
        let mut last = [f64::MIN; 2];
        while now < begun + 4.0 {
            now += 1.0 / 60.0;
            host.share(&state(north(now)), now);
            guest.share(&state(500.0 + north(now)), now);
            // The loopback device delivers at once.
            assert_eq!(host.update(now), None);
            assert_eq!(guest.update(now), None);
            for (index, link) in [&host, &guest].into_iter().enumerate() {
                let friend = &link.table().expect("a room").friends[0];
                let Some(got) = friend.state(now) else {
                    continue;
                };
                let place = got.flight.position.x - if index == 0 { 500.0 } else { 0.0 };
                assert!(place >= last[index] - 0.02, "it never flies backwards");
                last[index] = place;
                if now > begun + 1.0 {
                    let late = (north(now) - place) / 200.0;
                    assert!((0.05..0.25).contains(&late), "{late} s behind");
                    assert_eq!((got.craft, got.missiles), (Craft::Airliner, 3));
                    seen += 1;
                }
            }
        }
        assert!(seen > 300, "both were seen in {seen} frames");

        drop(guest);
        run(&mut now, &mut [&mut host], |links| players(links[0]) == 1);
        assert!(host.table().is_some_and(|table| table.friends.is_empty()));
    }

    #[test]
    fn the_host_passes_states_between_guests() {
        let (net, mut now) = (loopback(), 0.0);
        let mut host = Link::host(&net, "عقاب", mission()).expect("a host");
        let to = address(&host);
        let mut a = Link::join(&net, "عقاب", to, 1).expect("a guest");
        let mut b = Link::join(&net, "عقاب", to, 2).expect("a guest");
        run(&mut now, &mut [&mut host, &mut a, &mut b], |links| {
            links.iter().all(|link| players(link) == 3)
        });
        let names = |link: &Link| -> Vec<String> {
            let members = &link.table().expect("a room").members;
            members.iter().map(|m| m.name.clone()).collect()
        };
        assert_eq!(names(&b), ["عقاب", "عقاب 2", "عقاب 3"]);
        let id = a.table().expect("a room").id;
        let seen = |link: &Link, now| {
            let friends = &link.table().expect("a room").friends;
            let friend = friends.iter().find(|f| f.member.id == id);
            friend.and_then(|f| f.state(now)).is_some()
        };
        a.share(&state(10.0), now);
        let at = now;
        run(&mut now, &mut [&mut host, &mut b], |links| {
            seen(links[1], at)
        });
    }

    #[test]
    fn a_full_room_and_a_missing_host_are_reported() {
        let (net, mut now) = (loopback(), 0.0);
        let mut host = Link::host(&net, "عقاب", mission()).expect("a host");
        let to = address(&host);
        let mut guests: Vec<Link> = (1..MOST_PLAYERS as u32)
            .map(|nonce| Link::join(&net, "مهمان", to, nonce).expect("a guest"))
            .collect();
        let mut all: Vec<&mut Link> = guests.iter_mut().collect();
        all.push(&mut host);
        run(&mut now, &mut all, |links| {
            links.iter().all(|link| players(link) == MOST_PLAYERS)
        });
        let mut late = Link::join(&net, "دیر", to, 99).expect("a guest");
        let mut end = None;
        let begun = std::time::Instant::now();
        while end.is_none() && begun.elapsed().as_secs() < 20 {
            now += 0.01;
            end = late.update(now);
            assert_eq!(host.update(now), None);
        }
        assert_eq!(end, Some(End::Full));

        // Everybody hears that the host closes the room.
        drop(host);
        assert_eq!(guests[0].update(now), Some(End::Closed));
        let nobody = net.open(0).and_then(|s| s.local_addr()).expect("a port");
        let mut lost = Link::join(&net, "تنها", nobody, 1).expect("a guest");
        assert_eq!(lost.update(now), None);
        assert_eq!(lost.update(now + PATIENCE.0 + 0.1), Some(End::NoAnswer));
    }

    #[test]
    fn a_silent_guest_loses_the_place_and_can_return() {
        let (net, mut now) = (loopback(), 0.0);
        let mut host = Link::host(&net, "عقاب", mission()).expect("a host");
        let mut guest = Link::join(&net, "شاهین", address(&host), 7).expect("a guest");
        run(&mut now, &mut [&mut host, &mut guest], |links| {
            players(links[1]) == 2
        });
        now += PLAYER_LIFE + 0.5;
        assert_eq!(host.update(now), None);
        // The guest asks again, which its first request in the queue may not.
        run(&mut now, &mut [&mut host, &mut guest], |links| {
            players(links[0]) == 2
        });
    }

    #[test]
    fn a_track_skips_old_packets_and_jumps_over_a_new_start() {
        let mut track = Track::default();
        assert!(track.at(0.0).is_none());
        track.add(1, 0, state(0.0), 10.0);
        track.add(3, 66, state(13.2), 10.066);
        track.add(2, 33, state(900.0), 10.07);
        let at = |track: &Track, now: f64| {
            let state = track.at(now + DELAY).expect("a state");
            state.flight.position.x
        };
        assert!((at(&track, 10.033) - 6.6).abs() < 0.1);
        assert!((at(&track, 10.166) - 33.2).abs() < 0.2, "it flies on");
        assert!((at(&track, 99.0) - 113.2).abs() < 0.2, "but not for ever");
        track.add(4, 100, state(-50_000.0), 10.1);
        assert_eq!(at(&track, 10.07), -50_000.0);
        // The phone of the friend slept for a minute, and its clock too.
        track.add(5, 200, state(0.0), 70.2);
        track.add(6, 300, state(20.0), 70.3);
        assert!((at(&track, 70.25) - 10.0).abs() < 0.1);
    }
}
