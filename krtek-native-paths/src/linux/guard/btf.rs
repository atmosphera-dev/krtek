//! The kernel's own type information (BTF): where a function is, which of its arguments is the
//! interface, and where a field is inside a structure. All of it differs between kernels.

use std::{fs, io, path::Path};

/// Numbers of `linux/btf.h`.
const MAGIC: u16 = 0xeb9f;
const HEADER: usize = 24;
const POINTER: u32 = 2;
const STRUCTURE: u32 = 4;
const UNION: u32 = 5;
const TYPEDEF: u32 = 8;
const VOLATILE: u32 = 9;
const CONSTANT: u32 = 10;
const RESTRICT: u32 = 11;
const FUNCTION: u32 = 12;
const FUNCTION_TYPE: u32 = 13;
const TYPE_TAG: u32 = 18;

/// The types of the kernel, or of a module on top of those.
pub struct Types {
    bytes: Vec<u8>,
    strings: usize,
    /// Where each type starts. The first one has the number `first`.
    starts: Vec<usize>,
    first: u32,
    /// The strings of the types below come before those of a module.
    first_string: usize,
}

#[derive(Clone, Copy)]
struct Type<'a> {
    name: usize,
    kind: u32,
    count: usize,
    is_bitfield_layout: bool,
    /// The type it refers to, or its size.
    target: u32,
    rest: &'a [u8],
}

/// The kernel with one of its modules.
pub struct Kernel<'a> {
    base: &'a Types,
    module: Option<&'a Types>,
}

/// A function, and the place of an argument.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Function {
    pub number: u32,
    pub is_in_module: bool,
    pub argument: u32,
}

impl Types {
    pub fn read(path: impl AsRef<Path>) -> io::Result<Self> {
        Self::parse(fs::read(path)?, 1, 0).ok_or_else(broken)
    }

    pub fn read_module(path: impl AsRef<Path>, base: &Types) -> io::Result<Self> {
        let first = base.first + base.starts.len() as u32;
        let first_string = base.bytes.len() - base.strings;
        Self::parse(fs::read(path)?, first, first_string).ok_or_else(broken)
    }

    fn parse(bytes: Vec<u8>, first: u32, first_string: usize) -> Option<Self> {
        if u16::from_ne_bytes(bytes.get(..2)?.try_into().ok()?) != MAGIC {
            return None;
        }
        let header = number(&bytes, 4)? as usize;
        let [types, types_length, strings, strings_length] =
            [8, 12, 16, 20].map(|at| number(&bytes, at).map(|number| number as usize));
        if header < HEADER {
            return None;
        }
        let end = header.checked_add(types?)?.checked_add(types_length?)?;
        let strings = header.checked_add(strings?)?;
        let mut bytes = bytes;
        bytes.truncate(strings.checked_add(strings_length?)?);
        let mut starts = vec![];
        let mut at = header + types?;
        while at < end {
            starts.push(at);
            at += length(&bytes, at)?;
        }
        (at == end && strings <= bytes.len()).then_some(Types {
            bytes,
            strings,
            starts,
            first,
            first_string,
        })
    }

    fn get(&self, id: u32) -> Option<Type<'_>> {
        let at = *self.starts.get(id.checked_sub(self.first)? as usize)?;
        let info = number(&self.bytes, at + 4)?;
        Some(Type {
            name: number(&self.bytes, at)? as usize,
            kind: kind(info),
            count: count(info),
            is_bitfield_layout: info >> 31 != 0,
            target: number(&self.bytes, at + 8)?,
            rest: &self.bytes[at + 12..at + length(&self.bytes, at)?],
        })
    }

    fn string(&self, at: usize) -> Option<&[u8]> {
        let at = self.strings + at.checked_sub(self.first_string)?;
        self.bytes.get(at..)?.split(|byte| *byte == 0).next()
    }
}

impl<'a> Kernel<'a> {
    pub fn new(base: &'a Types, module: Option<&'a Types>) -> Self {
        Kernel { base, module }
    }

    /// The function `name`, with the place of its first argument that is a pointer to a
    /// `structure`.
    pub fn function(&self, name: &str, structure: &str) -> Option<Function> {
        self.function_with(name, |_, kind| self.is_pointer_to(kind, structure))
    }

    /// The function `name`, with the place of the argument that the kernel's source calls
    /// `argument`.
    pub fn function_with_argument(&self, name: &str, argument: &str) -> Option<Function> {
        let is_wanted = |found| self.string(found) == Some(argument.as_bytes());
        self.function_with(name, |found, _| is_wanted(found))
    }

    fn function_with(
        &self,
        name: &str,
        is_wanted: impl Fn(usize, u32) -> bool,
    ) -> Option<Function> {
        let (id, function) = self.find(name, FUNCTION)?;
        let arguments = self.get(function.target)?;
        if arguments.kind != FUNCTION_TYPE {
            return None;
        }
        let argument = (0..arguments.count).find(|place| {
            let part = |at| number(arguments.rest, place * 8 + at);
            let argument = part(0).zip(part(4));
            argument.is_some_and(|(name, kind)| is_wanted(name as usize, kind))
        })?;
        Some(Function {
            number: id,
            is_in_module: id >= self.base.first + self.base.starts.len() as u32,
            argument: argument as u32,
        })
    }

    /// Where the field is, in bytes from the start of the structure. The name of a field inside
    /// another one is written with a dot.
    pub fn field(&self, structure: &str, field: &str) -> Option<u32> {
        let (mut id, _) = self.find(structure, STRUCTURE)?;
        let mut offset = 0;
        for name in field.split('.') {
            let (bits, inner) = self.member(id, name)?;
            offset += bits;
            id = self.resolve(inner)?;
        }
        (offset % 8 == 0).then_some(offset / 8)
    }

    /// The place in bits, and the type.
    fn member(&self, id: u32, name: &str) -> Option<(u32, u32)> {
        let structure = self.get(id)?;
        if !matches!(structure.kind, STRUCTURE | UNION) {
            return None;
        }
        (0..structure.count).find_map(|place| {
            let part = |at| number(structure.rest, place * 12 + at);
            let (found, inner, offset) = (part(0)? as usize, part(4)?, part(8)?);
            let offset = match structure.is_bitfield_layout {
                // The upper byte is the size of a bit field.
                true if offset >> 24 != 0 => return None,
                true => offset & 0xff_ffff,
                false => offset,
            };
            if found == 0 {
                // Its fields belong to the outer one.
                let (inner_offset, inner) = self.member(self.resolve(inner)?, name)?;
                return Some((offset + inner_offset, inner));
            }
            (self.string(found)? == name.as_bytes()).then_some((offset, inner))
        })
    }

    fn is_pointer_to(&self, id: u32, structure: &str) -> bool {
        let is_wanted = || {
            let pointer = self.get(self.resolve(id)?)?;
            if pointer.kind != POINTER {
                return None;
            }
            let target = self.get(self.resolve(pointer.target)?)?;
            let is_same = self.string(target.name)? == structure.as_bytes();
            Some(target.kind == STRUCTURE && is_same)
        };
        is_wanted().unwrap_or(false)
    }

    /// Without `const`, `typedef` and the like.
    fn resolve(&self, mut id: u32) -> Option<u32> {
        // Broken information could go round in circles.
        for _ in 0..32 {
            let found = self.get(id)?;
            if !matches!(
                found.kind,
                TYPEDEF | VOLATILE | CONSTANT | RESTRICT | TYPE_TAG
            ) {
                return Some(id);
            }
            id = found.target;
        }
        None
    }

    fn find(&self, name: &str, kind: u32) -> Option<(u32, Type<'_>)> {
        self.parts().find_map(|types| {
            (0..types.starts.len() as u32).find_map(|place| {
                let id = types.first + place;
                let found = types.get(id)?;
                let is_wanted = found.kind == kind && self.string(found.name)? == name.as_bytes();
                is_wanted.then_some((id, found))
            })
        })
    }

    fn get(&self, id: u32) -> Option<Type<'_>> {
        self.parts().find_map(|types| types.get(id))
    }

    fn string(&self, at: usize) -> Option<&[u8]> {
        // Every string of the module comes after all of the kernel.
        let module = self.module.and_then(|module| module.string(at));
        module.or_else(|| self.base.string(at))
    }

    fn parts(&self) -> impl Iterator<Item = &'a Types> {
        self.module.into_iter().chain([self.base])
    }
}

/// How long the type at this place is, with everything that belongs to it.
fn length(bytes: &[u8], at: usize) -> Option<usize> {
    let info = number(bytes, at + 4)?;
    let count = count(info);
    let rest = match kind(info) {
        // Pointer, forward declaration, the qualifiers, function, float, type tag
        2 | 7..=12 | 16 | 18 => 0,
        // Integer, variable, declaration tag
        1 | 14 | 17 => 4,
        // Array
        3 => 12,
        // Structure, union, the variables of a section, large enumeration
        4 | 5 | 15 | 19 => count * 12,
        // Enumeration, type of a function
        6 | 13 => count * 8,
        _ => return None,
    };
    let length = 12 + rest;
    (at + length <= bytes.len()).then_some(length)
}

fn kind(info: u32) -> u32 {
    (info >> 24) & 0x1f
}

fn count(info: u32) -> usize {
    (info & 0xffff) as usize
}

fn number(bytes: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_ne_bytes(bytes.get(at..at + 4)?.try_into().ok()?))
}

fn broken() -> io::Error {
    io::Error::new(
        io::ErrorKind::InvalidData,
        "the kernel's type information can't be read",
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Type information as the kernel has it. Types are numbered from `first` on.
    #[derive(Default)]
    struct Builder {
        types: Vec<u8>,
        strings: Vec<u8>,
        first_string: u32,
    }

    impl Builder {
        fn new(first_string: usize) -> Self {
            let mut builder = Builder {
                first_string: first_string as u32,
                ..Default::default()
            };
            // The kernel's own strings start with an empty one.
            if first_string == 0 {
                builder.strings.push(0);
            }
            builder
        }

        fn name(&mut self, name: &str) -> u32 {
            let at = self.first_string + self.strings.len() as u32;
            self.strings.extend(name.as_bytes());
            self.strings.push(0);
            at
        }

        fn add(&mut self, name: &str, kind: u32, count: u32, target: u32, rest: &[u32]) {
            let name = match name {
                "" => 0,
                name => self.name(name),
            };
            let head = [name, kind << 24 | count, target];
            let words = head.iter().chain(rest);
            self.types.extend(words.flat_map(|word| word.to_ne_bytes()));
        }

        fn bytes(&self) -> Vec<u8> {
            let (types, strings) = (self.types.len() as u32, self.strings.len() as u32);
            let mut bytes = MAGIC.to_ne_bytes().to_vec();
            bytes.extend([1, 0]);
            for word in [HEADER as u32, 0, types, types, strings] {
                bytes.extend(word.to_ne_bytes());
            }
            bytes.extend(&self.types);
            bytes.extend(&self.strings);
            bytes
        }
    }

    /// 1: a number, 2: `struct net`, 3: a pointer to it, 4: a union without a name, 5:
    /// `struct net_device`, 6: `const` of that, 7: a pointer to it, 8 and 9: a function.
    fn kernel() -> Types {
        let mut types = Builder::new(0);
        types.add("int", 1, 0, 4, &[32]);
        let cookie = types.name("cookie");
        types.add("net", STRUCTURE, 1, 8, &[cookie, 1, 32]);
        types.add("", POINTER, 0, 2, &[]);
        let inner = types.name("inner");
        types.add("", UNION, 1, 8, &[inner, 3, 0]);
        let number = types.name("ifindex");
        let rest = [number, 1, 64, 0, 4, 128];
        types.add("net_device", STRUCTURE, 2, 24, &rest);
        types.add("", CONSTANT, 0, 5, &[]);
        types.add("", POINTER, 0, 6, &[]);
        let (first, second) = (types.name("reason"), types.name("dev"));
        types.add("", FUNCTION_TYPE, 2, 0, &[first, 1, second, 7]);
        types.add("carrier_off", FUNCTION, 1, 8, &[]);
        Types::parse(types.bytes(), 1, 0).unwrap()
    }

    fn module(base: &Types) -> Types {
        let first_string = base.bytes.len() - base.strings;
        let mut types = Builder::new(first_string);
        // 10: its type, 11: the function. Its argument has a type of the kernel.
        let argument = types.name("dev");
        types.add("", FUNCTION_TYPE, 1, 0, &[argument, 7]);
        types.add("connect", FUNCTION, 1, 10, &[]);
        Types::parse(types.bytes(), 10, first_string).unwrap()
    }

    #[test]
    fn functions_and_their_arguments_are_found() {
        let base = kernel();
        let types = module(&base);
        let kernel = Kernel::new(&base, Some(&types));
        let expected = Function {
            number: 9,
            is_in_module: false,
            argument: 1,
        };
        assert_eq!(kernel.function("carrier_off", "net_device"), Some(expected));
        let reason = kernel.function_with_argument("carrier_off", "reason");
        assert_eq!(reason.unwrap().argument, 0);
        let expected = Function {
            number: 11,
            is_in_module: true,
            argument: 0,
        };
        assert_eq!(kernel.function("connect", "net_device"), Some(expected));

        assert_eq!(kernel.function("connect", "net"), None);
        assert_eq!(kernel.function("connected", "net_device"), None);
        // The name of a structure is no function.
        assert_eq!(kernel.function("net_device", "net_device"), None);
        assert_eq!(
            Kernel::new(&base, None).function("connect", "net_device"),
            None
        );
    }

    #[test]
    fn fields_are_found_also_inside_others() {
        let base = kernel();
        let kernel = Kernel::new(&base, None);
        assert_eq!(kernel.field("net_device", "ifindex"), Some(8));
        // Of the union without a name.
        assert_eq!(kernel.field("net_device", "inner"), Some(16));
        assert_eq!(kernel.field("net", "cookie"), Some(4));
        assert_eq!(kernel.field("net", "ifindex"), None);
        assert_eq!(kernel.field("int", "cookie"), None);
        // A pointer leads to another structure.
        assert_eq!(kernel.field("net_device", "inner.cookie"), None);
    }

    #[test]
    fn broken_information_is_refused() {
        let whole = {
            let mut types = Builder::new(0);
            types.add("int", 1, 0, 4, &[32]);
            types.bytes()
        };
        assert!(Types::parse(whole.clone(), 1, 0).is_some());
        for length in 0..HEADER + 16 {
            assert!(
                Types::parse(whole[..length].to_vec(), 1, 0).is_none(),
                "{length}"
            );
        }
        let mut other_kind = whole.clone();
        other_kind[HEADER + 7] = 31;
        assert!(Types::parse(other_kind, 1, 0).is_none());
        assert!(Types::parse(vec![0; 64], 1, 0).is_none());
    }
}
