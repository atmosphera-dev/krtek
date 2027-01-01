//! The programs that run inside the kernel, as its own instructions. They are short enough to be
//! written that way, and so nobody needs a compiler for them, neither to build Krtek nor to use it.
//!
//! The kernel lets only programs under a license that fits its own one read its structures. This
//! file may therefore also be used under the terms of the GNU General Public License, version 2.

use super::bpf::{Instruction, Plain};
use std::ffi::CStr;

pub const LICENSE: &CStr = c"GPL";

/// A register. `R1` to `R5` are the arguments of a call, `R0` is its result, and `R6` to `R9` stay
/// as they are. `STACK` is the end of 512 bytes.
#[derive(Clone, Copy)]
struct Register(u8);

const R0: Register = Register(0);
const R1: Register = Register(1);
const R2: Register = Register(2);
const R3: Register = Register(3);
const R4: Register = Register(4);
const R5: Register = Register(5);
const R6: Register = Register(6);
const R7: Register = Register(7);
const R8: Register = Register(8);
const STACK: Register = Register(10);

#[derive(Clone, Copy)]
enum Size {
    Byte,
    Four,
    Eight,
}

/// Functions of the kernel that a program may call.
#[derive(Clone, Copy)]
enum Call {
    Find = 1,
    Set = 2,
    /// Copies from a packet, counted from its first byte.
    ReadFrame = 26,
    /// Copies from a packet, counted from its network header. Works with every link layer.
    ReadPacket = 68,
    ReadKernel = 113,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Label {
    IpV4,
    Look,
    Drop,
    Pass,
    End,
}

#[derive(Default)]
struct Assembler {
    instructions: Vec<Instruction>,
    jumps: Vec<(usize, Label)>,
    labels: Vec<(Label, usize)>,
}

impl Assembler {
    fn add(&mut self, code: u8, to: Register, from: Register, offset: i16, value: i32) {
        self.instructions.push(Instruction {
            code,
            registers: to.0 | from.0 << 4,
            offset,
            value,
        });
    }

    /// `to = value`
    fn set(&mut self, to: Register, value: i32) {
        self.add(0xb7, to, R0, 0, value);
    }

    /// `to = from`
    fn copy(&mut self, to: Register, from: Register) {
        self.add(0xbf, to, from, 0, 0);
    }

    /// `to = STACK + offset`
    fn address_of(&mut self, to: Register, offset: i32) {
        self.copy(to, STACK);
        self.add(0x07, to, R0, 0, offset);
    }

    /// `to &= bits`
    fn keep_bits(&mut self, to: Register, bits: i32) {
        self.add(0x57, to, R0, 0, bits);
    }

    fn set_long(&mut self, to: Register, value: u64) {
        self.wide(to, Register(0), value);
    }

    /// `to = map`
    fn set_map(&mut self, to: Register, descriptor: i32) {
        const IS_MAP: Register = Register(1);
        self.wide(to, IS_MAP, descriptor as u32 as u64);
    }

    fn wide(&mut self, to: Register, kind: Register, value: u64) {
        self.add(0x18, to, kind, 0, value as u32 as i32);
        self.add(0, R0, R0, 0, (value >> 32) as u32 as i32);
    }

    /// `to = *(from + offset)`
    fn load(&mut self, size: Size, to: Register, from: Register, offset: i16) {
        let code = match size {
            Size::Byte => 0x71,
            Size::Four => 0x61,
            Size::Eight => 0x79,
        };
        self.add(code, to, from, offset, 0);
    }

    /// `*(STACK + offset) = from`
    fn store(&mut self, size: Size, offset: i16, from: Register) {
        let code = match size {
            Size::Byte => 0x73,
            Size::Four => 0x63,
            Size::Eight => 0x7b,
        };
        self.add(code, STACK, from, offset, 0);
    }

    /// `*(STACK + offset) = value`
    fn store_value(&mut self, size: Size, offset: i16, value: i32) {
        let code = match size {
            Size::Byte => 0x72,
            Size::Four => 0x62,
            Size::Eight => 0x7a,
        };
        self.add(code, STACK, R0, offset, value);
    }

    /// `*at += 1`, at once and seen by every processor before anything that follows.
    fn count(&mut self, at: Register) {
        const ADD_AND_FETCH: i32 = 1;
        self.set(R1, 1);
        self.add(0xdb, at, R1, 0, ADD_AND_FETCH);
    }

    fn call(&mut self, function: Call) {
        self.add(0x85, R0, R0, 0, function as i32);
    }

    fn if_value(&mut self, one: Register, value: i32, to: Label) {
        self.jump(0x15, one, R0, value, to);
    }

    fn unless_value(&mut self, one: Register, value: i32, to: Label) {
        self.jump(0x55, one, R0, value, to);
    }

    fn if_equal(&mut self, one: Register, other: Register, to: Label) {
        self.jump(0x1d, one, other, 0, to);
    }

    fn unless_equal(&mut self, one: Register, other: Register, to: Label) {
        self.jump(0x5d, one, other, 0, to);
    }

    fn go(&mut self, to: Label) {
        self.jump(0x05, R0, R0, 0, to);
    }

    fn jump(&mut self, code: u8, one: Register, other: Register, value: i32, to: Label) {
        self.jumps.push((self.instructions.len(), to));
        self.add(code, one, other, 0, value);
    }

    fn label(&mut self, label: Label) {
        self.labels.push((label, self.instructions.len()));
    }

    fn end(&mut self, result: i32) {
        self.set(R0, result);
        self.add(0x95, R0, R0, 0, 0);
    }

    /// `R0 = find(map, STACK + key)`, or go to `missing`.
    fn find(&mut self, map: i32, key: i32, missing: Label) {
        self.set_map(R1, map);
        self.address_of(R2, key);
        self.call(Call::Find);
        self.if_value(R0, 0, missing);
    }

    fn finish(mut self) -> Vec<Instruction> {
        for (place, label) in self.jumps {
            let target = self.labels.iter().find(|(found, _)| *found == label);
            let target = target.expect("every label is there").1;
            // Counted from the instruction after the jump.
            self.instructions[place].offset = (target - place - 1) as i16;
        }
        self.instructions
    }
}

/// What the kernel's type information says.
#[derive(Debug, Clone, Copy)]
pub struct Offsets {
    pub interface_number: i16,
    pub interface_namespace: i16,
    pub namespace_cookie: i16,
    /// Of the interface that a neighbour is on.
    pub neighbour_interface: i16,
}

/// The network namespace of this process, which nothing else has the number of.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Namespace(pub u64);

impl Assembler {
    /// Store the number of the interface that `interface` points to, or go to the end if it is one
    /// of another namespace. Containers have the same numbers.
    fn number_of(&mut self, interface: Register, offsets: Offsets, own: Namespace, to: i16) {
        self.load(Size::Eight, R2, interface, offsets.interface_namespace);
        self.load(Size::Eight, R2, R2, offsets.namespace_cookie);
        self.set_long(R3, own.0);
        self.unless_equal(R2, R3, Label::End);
        self.load(Size::Four, R1, interface, offsets.interface_number);
        self.store(Size::Four, to, R1);
    }
}

impl Assembler {
    /// `R0 = &counts[links[STACK + interface]]`, or go to `missing`. Uses the four bytes at
    /// `scratch`.
    fn find_count(&mut self, tables: Counts, interface: i32, scratch: i16, missing: Label) {
        self.find(tables.links, interface, missing);
        self.load(Size::Four, R1, R0, 0);
        self.store(Size::Four, scratch, R1);
        self.find(tables.counts, scratch.into(), missing);
    }
}

/// How often each link has lost its network.
#[derive(Clone, Copy)]
pub struct Counts {
    /// The link whose count stands for an interface. Mostly the interface itself.
    pub links: i32,
    pub counts: i32,
}

/// The key that is there while programs count.
pub const IS_ON: u32 = 1;

/// Runs at the start of a function that gets an interface as its argument `argument`, and counts.
/// Interfaces that nobody asks about are not in `counts`. With `is_on`, only while [`IS_ON`] is in there.
pub fn counter(
    argument: u32,
    offsets: Offsets,
    own: Namespace,
    counts: i32,
    is_on: Option<i32>,
) -> Vec<Instruction> {
    let mut program = Assembler::default();
    program.load(Size::Eight, R6, R1, 8 * argument as i16);
    if let Some(is_on) = is_on {
        program.store_value(Size::Four, -8, IS_ON as i32);
        program.find(is_on, -8, Label::End);
    }
    program.number_of(R6, offsets, own, -4);
    program.find(counts, -4, Label::End);
    program.count(R0);
    program.label(Label::End);
    program.end(0);
    program.finish()
}

/// The hardware address of a device, on one interface.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
#[repr(C)]
pub struct DeviceKey {
    pub interface: u32,
    pub address: [u8; 6],
    pub unused: [u8; 2],
}

// SAFETY: Numbers and bytes, without gaps.
unsafe impl Plain for DeviceKey {}

/// Which argument of a function of the kernel says over which interface something has arrived.
#[derive(Clone, Copy)]
pub enum Interface {
    OfNeighbour(u32),
    OfDevice(u32),
}

/// Runs when a device has told its hardware address, before anything is sent there. Remembers it
/// with the count of that moment, so that it is worth nothing for the next connection.
pub fn learner(
    interface: Interface,
    address: u32,
    offsets: Offsets,
    own: Namespace,
    tables: Counts,
    devices: i32,
) -> Vec<Instruction> {
    const VALUE: i16 = -32;
    const LINK: i16 = -20;
    // `DeviceKey` on the stack.
    const KEY: i16 = -16;
    const ADDRESS: i32 = KEY as i32 + 4;
    const ADDRESS_LENGTH: i32 = 6;

    let mut program = Assembler::default();
    let argument = match interface {
        Interface::OfNeighbour(argument) | Interface::OfDevice(argument) => argument,
    };
    program.load(Size::Eight, R6, R1, 8 * argument as i16);
    program.load(Size::Eight, R7, R1, 8 * address as i16);
    // It has not told one.
    program.if_value(R7, 0, Label::End);
    match interface {
        Interface::OfNeighbour(_) => {
            program.load(Size::Eight, R8, R6, offsets.neighbour_interface);
        }
        Interface::OfDevice(_) => program.copy(R8, R6),
    }
    program.store_value(Size::Eight, KEY, 0);
    program.store_value(Size::Eight, KEY + 8, 0);
    program.number_of(R8, offsets, own, KEY);
    program.address_of(R1, ADDRESS);
    program.set(R2, ADDRESS_LENGTH);
    program.copy(R3, R7);
    program.call(Call::ReadKernel);
    program.unless_value(R0, 0, Label::End);
    // The number of the interface comes first.
    program.find_count(tables, KEY.into(), LINK, Label::End);
    program.load(Size::Eight, R1, R0, 0);
    program.store(Size::Eight, VALUE, R1);
    program.set_map(R1, devices);
    program.address_of(R2, KEY.into());
    program.address_of(R3, VALUE.into());
    program.set(R4, 0);
    program.call(Call::Set);
    program.label(Label::End);
    program.end(0);
    program.finish()
}

/// The tables that [`gate`] looks into.
#[derive(Clone, Copy)]
pub struct Tables {
    pub counts: Counts,
    pub approved: i32,
    pub ranges: i32,
    pub devices: i32,
    pub dropped: i32,
}

/// The key of a range, as the kernel compares it: first the interface and the family, then the
/// address. IPv4 addresses are followed by zeros.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
#[repr(C)]
pub struct RangeKey {
    /// In bits, of what follows.
    pub length: u32,
    pub interface: u32,
    pub family: u32,
    pub address: [u8; 16],
}

impl RangeKey {
    pub const IPV4: u32 = 4;
    pub const IPV6: u32 = 6;
    /// Of the interface and the family, in bits.
    pub const BEFORE_ADDRESS: u32 = 64;
}

// SAFETY: Numbers and bytes, without gaps.
unsafe impl Plain for RangeKey {}

/// For every packet that leaves over an interface. To one of its `ranges` it only gets while the
/// count is the approved one, and only to a device that is known since that count. Packets with
/// one of the `free_marks` have other permissions.
pub fn gate(tables: Tables, free_marks: [u32; 3]) -> Vec<Instruction> {
    // Of the kernel's `struct __sk_buff`.
    const MARK: i16 = 8;
    const PROTOCOL: i16 = 16;
    const INTERFACE: i16 = 40;
    const IPV4: i32 = 0x0800_u16.to_be() as i32;
    const IPV6: i32 = 0x86dd_u16.to_be() as i32;
    const FROM_NETWORK_HEADER: i32 = 1;
    /// Drop it. Or let the next program there decide.
    const DROP: i32 = 2;
    const NEXT: i32 = -1;
    // `RangeKey` on the stack.
    const KEY: i16 = -28;
    const KEY_INTERFACE: i16 = KEY + 4;
    const KEY_FAMILY: i16 = KEY + 8;
    const ADDRESS: i16 = KEY + 12;
    // `DeviceKey` below it.
    const DEVICE: i16 = KEY - 20;
    const LINK: i16 = DEVICE - 4;

    let mut program = Assembler::default();
    program.copy(R6, R1);
    program.load(Size::Four, R1, R6, MARK);
    for mark in free_marks {
        program.if_value(R1, mark as i32, Label::Pass);
    }
    program.store_value(Size::Four, KEY, RangeKey::BEFORE_ADDRESS as i32 + 128);
    program.load(Size::Four, R1, R6, INTERFACE);
    program.store(Size::Four, KEY_INTERFACE, R1);

    let read = |program: &mut Assembler, from: i32, to: i16, length: i32| {
        program.copy(R1, R6);
        program.set(R2, from);
        program.address_of(R3, to.into());
        program.set(R4, length);
        program.set(R5, FROM_NETWORK_HEADER);
        program.call(Call::ReadPacket);
    };
    program.store_value(Size::Eight, ADDRESS, 0);
    program.store_value(Size::Eight, ADDRESS + 8, 0);
    program.load(Size::Four, R1, R6, PROTOCOL);
    program.if_value(R1, IPV4, Label::IpV4);
    program.unless_value(R1, IPV6, Label::Pass);
    program.store_value(Size::Four, KEY_FAMILY, RangeKey::IPV6 as i32);
    read(&mut program, 24, ADDRESS, 16);
    program.go(Label::Look);
    program.label(Label::IpV4);
    program.store_value(Size::Four, KEY_FAMILY, RangeKey::IPV4 as i32);
    read(&mut program, 16, ADDRESS, 4);

    program.label(Label::Look);
    // Too short to have an address.
    program.unless_value(R0, 0, Label::Drop);
    program.find(tables.ranges, KEY.into(), Label::Pass);
    program.find_count(tables.counts, KEY_INTERFACE.into(), LINK, Label::Drop);
    program.load(Size::Eight, R7, R0, 0);
    program.find(tables.approved, KEY_INTERFACE.into(), Label::Drop);
    program.load(Size::Eight, R1, R0, 0);
    program.unless_equal(R1, R7, Label::Drop);

    program.store_value(Size::Eight, DEVICE, 0);
    program.store_value(Size::Eight, DEVICE + 8, 0);
    program.copy(R1, R6);
    program.set(R2, 0);
    program.address_of(R3, i32::from(DEVICE) + 4);
    program.set(R4, 6);
    program.call(Call::ReadFrame);
    program.unless_value(R0, 0, Label::Drop);
    // For a group of devices, such as the question for a hardware address. No device tells such an
    // address, and it means whoever is there while the count is right.
    program.load(Size::Byte, R1, STACK, DEVICE + 4);
    program.keep_bits(R1, 1);
    program.unless_value(R1, 0, Label::Pass);
    program.load(Size::Four, R1, R6, INTERFACE);
    program.store(Size::Four, DEVICE, R1);
    program.find(tables.devices, DEVICE.into(), Label::Drop);
    program.load(Size::Eight, R1, R0, 0);
    program.if_equal(R1, R7, Label::Pass);

    program.label(Label::Drop);
    program.find(tables.dropped, KEY_INTERFACE.into(), Label::End);
    program.count(R0);
    program.label(Label::End);
    program.end(DROP);
    program.label(Label::Pass);
    program.end(NEXT);
    program.finish()
}

#[cfg(test)]
mod tests {
    use super::*;

    const OFFSETS: Offsets = Offsets {
        interface_number: 224,
        interface_namespace: 280,
        namespace_cookie: 4288,
        neighbour_interface: 336,
    };
    const COUNTS: Counts = Counts {
        links: 8,
        counts: 3,
    };
    const TABLES: Tables = Tables {
        counts: COUNTS,
        approved: 4,
        ranges: 5,
        devices: 6,
        dropped: 7,
    };

    fn programs() -> [Vec<Instruction>; 5] {
        let own = Namespace(7 << 40);
        [
            counter(1, OFFSETS, own, 3, None),
            counter(1, OFFSETS, own, 3, Some(8)),
            learner(Interface::OfNeighbour(0), 1, OFFSETS, own, COUNTS, 6),
            learner(Interface::OfDevice(3), 1, OFFSETS, own, COUNTS, 6),
            gate(TABLES, [0x306a, 0x3069, 0x306b]),
        ]
    }

    #[test]
    fn every_jump_goes_forward_and_stays_inside() {
        for program in programs() {
            for (place, one) in program.iter().enumerate() {
                let is_jump = one.code & 7 == 5 && one.code != 0x85 && one.code != 0x95;
                if is_jump {
                    let target = place as i64 + 1 + i64::from(one.offset);
                    assert!(one.offset >= 0 && target < program.len() as i64);
                }
            }
            assert_eq!(program.last().unwrap().code, 0x95);
        }
    }

    #[test]
    fn a_long_number_is_two_instructions() {
        let mut program = Assembler::default();
        program.set_long(R3, 0x1122_3344_5566_7788);
        let [low, high] = program.finish()[..] else {
            panic!("two instructions");
        };
        assert_eq!((low.code, low.registers), (0x18, 3));
        assert_eq!((low.value, high.value), (0x5566_7788, 0x1122_3344));
    }

    #[test]
    fn keys_have_no_gaps() {
        assert_eq!(size_of::<RangeKey>(), 28);
        assert_eq!(size_of::<DeviceKey>(), 12);
    }
}
