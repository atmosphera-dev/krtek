//! The few calls of `bpf(2)` that the guard needs. Numbers and layouts are those of
//! `linux/bpf.h`, which the kernel never changes.
//!
//! None of the loaders for Rust can do it: `aya` does not attach to functions of modules, and
//! `libbpf` would need a C compiler for BPF wherever Krtek is built.

use std::{
    ffi::CStr,
    io,
    os::fd::{AsRawFd, BorrowedFd, FromRawFd, OwnedFd, RawFd},
};

const MAP_CREATE: libc::c_long = 0;
const MAP_LOOKUP: libc::c_long = 1;
const MAP_UPDATE: libc::c_long = 2;
const MAP_DELETE: libc::c_long = 3;
const MAP_NEXT_KEY: libc::c_long = 4;
const PROGRAM_LOAD: libc::c_long = 5;
const PIN: libc::c_long = 6;
const TYPES_NEXT_ID: libc::c_long = 23;
const INFO_BY_FD: libc::c_long = 15;
const RAW_TRACEPOINT_OPEN: libc::c_long = 17;
const TYPES_FD_BY_ID: libc::c_long = 19;
const LINK_CREATE: libc::c_long = 28;

const MAP_NAME: usize = 16;

/// A request of the kernel's `union bpf_attr`.
///
/// # Safety
///
/// `repr(C)`, without padding that is not written, and laid out as the kernel expects it. Every
/// address in it is valid for as long as the call lasts.
unsafe trait Request {}

fn call<T: Request>(command: libc::c_long, request: &mut T) -> io::Result<RawFd> {
    // SAFETY: See `Request`. The kernel reads and writes at most the size that is given.
    let result = unsafe {
        libc::syscall(
            libc::SYS_bpf,
            command,
            std::ptr::from_mut(request),
            size_of::<T>(),
        )
    };
    match result {
        -1 => Err(io::Error::last_os_error()),
        result => Ok(result as RawFd),
    }
}

fn open<T: Request>(command: libc::c_long, request: &mut T) -> io::Result<OwnedFd> {
    let descriptor = call(command, request)?;
    // SAFETY: These commands return a new descriptor. The kernel sets close-on-exec.
    Ok(unsafe { OwnedFd::from_raw_fd(descriptor) })
}

#[derive(Clone, Copy)]
#[repr(u32)]
pub enum MapKind {
    Hash = 1,
    /// Forgets what was not used for the longest time when it is full.
    Recent = 9,
    /// Finds the longest prefix.
    Prefixes = 11,
}

/// A table that the program and this process share. `K` and `V` are plain numbers.
pub struct Map<K, V> {
    descriptor: OwnedFd,
    content: std::marker::PhantomData<(K, V)>,
}

/// Can be given to the kernel as bytes: no padding, and every value is valid.
///
/// # Safety
///
/// Only for types like that.
pub unsafe trait Plain: Copy + Default {}

// SAFETY: Numbers.
unsafe impl Plain for u32 {}
// SAFETY: Numbers.
unsafe impl Plain for u64 {}

#[repr(C)]
struct MapCreate {
    kind: u32,
    key_size: u32,
    value_size: u32,
    entries: u32,
    flags: u32,
    inner_map: u32,
    numa_node: u32,
    name: [u8; MAP_NAME],
}
// SAFETY: As described there.
unsafe impl Request for MapCreate {}

#[repr(C)]
struct MapElement {
    map: u32,
    unused: u32,
    key: u64,
    value: u64,
    flags: u64,
}
// SAFETY: As described there.
unsafe impl Request for MapElement {}

impl<K: Plain, V: Plain> Map<K, V> {
    pub fn new(kind: MapKind, entries: u32, name: &str) -> io::Result<Self> {
        const NO_PREALLOCATION: u32 = 1;
        let flags = match kind {
            // Its entries exist from the start.
            MapKind::Recent => 0,
            // Needed for `Prefixes`, and saves memory for the other.
            MapKind::Hash | MapKind::Prefixes => NO_PREALLOCATION,
        };
        let descriptor = open(
            MAP_CREATE,
            &mut MapCreate {
                kind: kind as u32,
                key_size: size_of::<K>() as u32,
                value_size: size_of::<V>() as u32,
                entries,
                flags,
                inner_map: 0,
                numa_node: 0,
                name: short_name(name),
            },
        )?;
        Ok(Map {
            descriptor,
            content: std::marker::PhantomData,
        })
    }

    #[cfg(test)]
    pub fn of(descriptor: OwnedFd) -> Self {
        Map {
            descriptor,
            content: std::marker::PhantomData,
        }
    }

    /// For [`super::program`]. Valid as long as this is.
    pub fn descriptor(&self) -> RawFd {
        self.descriptor.as_raw_fd()
    }

    pub fn get(&self, key: K) -> io::Result<Option<V>> {
        let mut value = V::default();
        match self.element(MAP_LOOKUP, &key, Some(&mut value), 0) {
            Ok(()) => Ok(Some(value)),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(error) => Err(error),
        }
    }

    pub fn set(&self, key: K, mut value: V) -> io::Result<()> {
        self.element(MAP_UPDATE, &key, Some(&mut value), 0)
    }

    /// Leaves a value that is there already alone.
    pub fn set_new(&self, key: K, mut value: V) -> io::Result<()> {
        const NO_EXIST: u64 = 1;
        match self.element(MAP_UPDATE, &key, Some(&mut value), NO_EXIST) {
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => Ok(()),
            result => result,
        }
    }

    pub fn remove(&self, key: K) -> io::Result<()> {
        match self.element(MAP_DELETE, &key, None, 0) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
            result => result,
        }
    }

    pub fn keys(&self) -> io::Result<Vec<K>> {
        let mut keys: Vec<K> = vec![];
        loop {
            let mut next = K::default();
            // The kernel writes the next key where a value would be.
            let mut request = MapElement {
                map: self.descriptor() as u32,
                unused: 0,
                key: keys
                    .last()
                    .map_or(0, |last| std::ptr::from_ref(last) as u64),
                value: std::ptr::from_mut(&mut next) as u64,
                flags: 0,
            };
            match call(MAP_NEXT_KEY, &mut request) {
                Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(keys),
                result => result?,
            };
            keys.push(next);
        }
    }

    fn element(
        &self,
        command: libc::c_long,
        key: &K,
        value: Option<&mut V>,
        flags: u64,
    ) -> io::Result<()> {
        let value = value.map_or(0, |value| std::ptr::from_mut(value) as u64);
        call(
            command,
            &mut MapElement {
                map: self.descriptor() as u32,
                unused: 0,
                key: std::ptr::from_ref(key) as u64,
                value,
                flags,
            },
        )
        .map(drop)
    }
}

/// One instruction, as the kernel reads it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(C)]
pub struct Instruction {
    pub code: u8,
    /// The lower half is the destination, the upper half the source.
    pub registers: u8,
    pub offset: i16,
    pub value: i32,
}

/// Where a program belongs.
pub enum Place<'a> {
    /// On an interface, for packets that leave.
    Leaving,
    /// At the start of a function of the kernel. `module` has the types of the module that the
    /// function is in, if it is in one.
    Function {
        number: u32,
        module: Option<BorrowedFd<'a>>,
    },
}

#[repr(C)]
struct ProgramLoad {
    kind: u32,
    count: u32,
    instructions: u64,
    license: u64,
    log_level: u32,
    log_size: u32,
    log: u64,
    kernel_version: u32,
    flags: u32,
    name: [u8; MAP_NAME],
    interface: u32,
    attach_type: u32,
    types: u32,
    function_record: u32,
    functions: u64,
    function_count: u32,
    line_record: u32,
    lines: u64,
    line_count: u32,
    attach_to: u32,
    attach_types: u32,
    unused: u32,
}
// SAFETY: As described there.
unsafe impl Request for ProgramLoad {}

const TRACE_FUNCTION_START: u32 = 24;
const LEAVING: u32 = 47;

/// The kernel checks the program before it accepts it.
pub fn load(
    place: Place<'_>,
    instructions: &[Instruction],
    name: &str,
    license: &CStr,
) -> io::Result<OwnedFd> {
    const FOR_PACKETS: u32 = 3;
    const FOR_TRACING: u32 = 26;
    let (kind, attach_type, attach_to, module) = match place {
        Place::Leaving => (FOR_PACKETS, LEAVING, 0, None),
        Place::Function { number, module } => (FOR_TRACING, TRACE_FUNCTION_START, number, module),
    };
    let mut request = ProgramLoad {
        kind,
        count: instructions.len() as u32,
        instructions: instructions.as_ptr() as u64,
        license: license.as_ptr() as u64,
        log_level: 0,
        log_size: 0,
        log: 0,
        kernel_version: 0,
        flags: 0,
        name: short_name(name),
        interface: 0,
        attach_type,
        types: 0,
        function_record: 0,
        functions: 0,
        function_count: 0,
        line_record: 0,
        lines: 0,
        line_count: 0,
        attach_to,
        attach_types: module.map_or(0, |module| module.as_raw_fd() as u32),
        unused: 0,
    };
    let error = match open(PROGRAM_LOAD, &mut request) {
        Err(error) => error,
        loaded => return loaded,
    };
    // Again, to learn why.
    let mut log = vec![0u8; 64 * 1024];
    request.log_level = 1;
    request.log = log.as_mut_ptr() as u64;
    request.log_size = log.len() as u32;
    open(PROGRAM_LOAD, &mut request).map_err(|_| {
        let log = CStr::from_bytes_until_nul(&log).unwrap_or_default();
        io::Error::new(
            error.kind(),
            format!("{error}: {}", refusal(&log.to_string_lossy())),
        )
    })
}

/// The reason is the last line before the statistics.
fn refusal(log: &str) -> &str {
    let mut lines = log.lines().filter(|line| !line.starts_with("processed "));
    lines.next_back().unwrap_or("no reason given")
}

#[repr(C)]
struct RawTracepointOpen {
    name: u64,
    program: u32,
    unused: u32,
}
// SAFETY: As described there.
unsafe impl Request for RawTracepointOpen {}

/// The program runs from now on until the last reference to the link is gone. Linux up to 6.9 waits here
/// as [`Links`] says.
fn attach_to_function(program: &OwnedFd) -> io::Result<OwnedFd> {
    // The function was given when the program was loaded.
    open(
        RAW_TRACEPOINT_OPEN,
        &mut RawTracepointOpen {
            name: 0,
            program: program.as_raw_fd() as u32,
            unused: 0,
        },
    )
}

#[repr(C)]
struct Pin {
    path: u64,
    link: u32,
    flags: u32,
    folder: RawFd,
    unused: u32,
}
// SAFETY: As described there.
unsafe impl Request for Pin {}

/// Programs at functions of the kernel. They run until this is dropped, or until this process has ended
/// in whatever way.
///
/// To take one off, the kernel waits until every thread of the whole machine has paused or left the
/// kernel (`synchronize_rcu_tasks` in `ftrace_shutdown`). One that has much to do there can take
/// minutes. Whoever closes the last descriptor of a link waits for that, and can't even be killed.
/// So no descriptor is the last reference, but a file in a file system that only this process has. When
/// that goes, the kernel leaves the rest to a thread of its own (`bpf_link_put`).
pub struct Links {
    /// It is mounted nowhere, so it lasts as long as this descriptor.
    pub(super) files: OwnedFd,
}

impl Links {
    /// Linux 6.5 and later can use it.
    pub fn new() -> io::Result<Self> {
        const CLOSE_ON_EXEC: libc::c_uint = 1;
        const CREATE: libc::c_uint = 6;
        const NO_PROGRAMS_OR_DEVICES: libc::c_uint = 2 | 4 | 8;
        // SAFETY: The name ends with a zero, and the kernel only reads it.
        let configured = unsafe { libc::syscall(libc::SYS_fsopen, c"bpf".as_ptr(), CLOSE_ON_EXEC) };
        let configured = new_descriptor(configured)?;
        let nothing = std::ptr::null::<libc::c_char>();
        // SAFETY: This command takes no key and no value.
        let created = unsafe {
            libc::syscall(
                libc::SYS_fsconfig,
                configured.as_raw_fd(),
                CREATE,
                nothing,
                nothing,
                0,
            )
        };
        if created == -1 {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: Only numbers.
        let files = unsafe {
            libc::syscall(
                libc::SYS_fsmount,
                configured.as_raw_fd(),
                CLOSE_ON_EXEC,
                NO_PROGRAMS_OR_DEVICES,
            )
        };
        let files = new_descriptor(files)?;
        Ok(Links { files })
    }

    /// The function was given when `program` was loaded. `name` has to be another one each time.
    pub fn attach(&self, program: &OwnedFd, name: &CStr) -> io::Result<()> {
        const FOLDER_IS_GIVEN: u32 = 1 << 14;
        let link = attach_to_function(program)?;
        let mut pin = Pin {
            path: name.as_ptr() as u64,
            link: link.as_raw_fd() as u32,
            flags: FOLDER_IS_GIVEN,
            folder: self.files.as_raw_fd(),
            unused: 0,
        };
        call(PIN, &mut pin).map(drop)
    }
}

fn new_descriptor(result: libc::c_long) -> io::Result<OwnedFd> {
    match result {
        -1 => Err(io::Error::last_os_error()),
        // SAFETY: The caller has just got it from the kernel, and nobody else has it.
        descriptor => Ok(unsafe { OwnedFd::from_raw_fd(descriptor as RawFd) }),
    }
}

#[repr(C)]
struct LinkCreate {
    program: u32,
    interface: u32,
    attach_type: u32,
    flags: u32,
    relative_to: u32,
    unused: u32,
    revision: u64,
}
// SAFETY: As described there.
unsafe impl Request for LinkCreate {}

/// Before every other program there. Linux 6.6 and later.
pub fn attach_to_interface(program: &OwnedFd, interface: u32) -> io::Result<OwnedFd> {
    const BEFORE: u32 = 1 << 3;
    open(
        LINK_CREATE,
        &mut LinkCreate {
            program: program.as_raw_fd() as u32,
            interface,
            attach_type: LEAVING,
            flags: BEFORE,
            relative_to: 0,
            unused: 0,
            revision: 0,
        },
    )
}

#[repr(C)]
struct NextId {
    after: u32,
    next: u32,
    flags: u32,
}
// SAFETY: As described there.
unsafe impl Request for NextId {}

#[repr(C)]
struct InfoByFd {
    descriptor: u32,
    size: u32,
    info: u64,
}
// SAFETY: As described there.
unsafe impl Request for InfoByFd {}

#[derive(Default)]
#[repr(C)]
struct TypesInfo {
    types: u64,
    types_size: u32,
    id: u32,
    name: u64,
    name_size: u32,
    is_of_kernel: u32,
}

/// The type information of a loaded module, which a program needs to be attached to its functions.
pub struct ModuleTypes {
    /// Another one when the module is loaded again.
    pub id: u32,
    pub descriptor: OwnedFd,
}

/// `None` if there is no such module, or it came without type information.
pub fn types_of_module(name: &str) -> io::Result<Option<ModuleTypes>> {
    let mut id = 0;
    loop {
        let mut next = NextId {
            after: id,
            next: 0,
            flags: 0,
        };
        match call(TYPES_NEXT_ID, &mut next) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
            result => result?,
        };
        id = next.next;
        let mut by_id = NextId {
            after: id,
            next: 0,
            flags: 0,
        };
        let types = match open(TYPES_FD_BY_ID, &mut by_id) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => continue,
            types => types?,
        };
        let mut found = [0u8; 64];
        let mut info = TypesInfo {
            name: found.as_mut_ptr() as u64,
            name_size: found.len() as u32,
            ..Default::default()
        };
        let mut request = InfoByFd {
            descriptor: types.as_raw_fd() as u32,
            size: size_of::<TypesInfo>() as u32,
            info: std::ptr::from_mut(&mut info) as u64,
        };
        // A name that is longer than the buffer is an error, and not the wanted one.
        let is_known = call(INFO_BY_FD, &mut request).is_ok();
        let found = CStr::from_bytes_until_nul(&found).unwrap_or_default();
        if is_known && info.is_of_kernel != 0 && found.to_bytes() == name.as_bytes() {
            return Ok(Some(ModuleTypes {
                id,
                descriptor: types,
            }));
        }
    }
}

/// For people who list programs and tables. At most 15 letters, digits and underscores.
fn short_name(name: &str) -> [u8; MAP_NAME] {
    let mut short = [0; MAP_NAME];
    for (to, from) in short[..MAP_NAME - 1].iter_mut().zip(name.bytes()) {
        *to = from;
    }
    short
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A mistake would make the kernel read something else.
    #[test]
    fn requests_have_the_size_the_kernel_knows() {
        assert_eq!(size_of::<MapCreate>(), 44);
        assert_eq!(size_of::<MapElement>(), 32);
        assert_eq!(size_of::<Instruction>(), 8);
        assert_eq!(size_of::<ProgramLoad>(), 120);
        assert_eq!(std::mem::offset_of!(ProgramLoad, attach_to), 108);
        assert_eq!(size_of::<RawTracepointOpen>(), 16);
        assert_eq!(size_of::<Pin>(), 24);
        assert_eq!(size_of::<LinkCreate>(), 32);
        assert_eq!(size_of::<TypesInfo>(), 32);
    }

    #[test]
    fn names_are_cut_and_end_with_a_zero() {
        assert_eq!(short_name("krtek"), *b"krtek\0\0\0\0\0\0\0\0\0\0\0");
        assert_eq!(short_name("sixteen_letters_"), *b"sixteen_letters\0");
    }

    #[test]
    fn the_reason_of_a_refusal_is_found() {
        let log = "0: R1=ctx()\n0: (79) r6 = 1\nCannot access\nprocessed 2 insns (limit 1)\n";
        assert_eq!(refusal(log), "Cannot access");
        assert_eq!(refusal(""), "no reason given");
    }
}
