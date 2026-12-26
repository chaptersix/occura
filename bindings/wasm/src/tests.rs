//! What needs no 32-bit address. js/test.mjs has the rest.
use super::memory::Memory;
use super::module::{Module, Record, Text};
use super::problem::{Own, Problem};
use occura_host::Status;

/// A buffer with these bytes.
fn put(m: &mut Module, bytes: &[u8]) -> Text {
    let address = m.memory.alloc(bytes.len());
    m.memory.store(address, bytes).unwrap();
    (address, bytes.len())
}

fn record(m: &Module, out: usize) -> Record {
    let value = m.memory.load::<i64>(out, 1).unwrap()[0];
    let rest = m.memory.load::<u32>(out + 8, 4).unwrap();
    assert_eq!(rest[3], 0);
    Record {
        value,
        reason: rest[0],
        count: rest[1],
        more: rest[2],
    }
}

fn message(m: &mut Module, out: usize) -> String {
    let text = m.memory.alloc(100);
    assert_eq!(m.message(text, 100, out), 0);
    let count = record(m, out).count as usize;
    String::from_utf8(m.memory.read(text, count).unwrap().to_vec()).unwrap()
}

#[test]
fn buffers_are_aligned_zeroed_and_bounded() {
    let mut memory = Memory::default();
    let places: Vec<_> = (0..40).map(|len| (memory.alloc(len), len)).collect();
    for &(at, len) in &places {
        assert_eq!(at % 8, 0);
        // An empty buffer has one byte, so that its address is its own.
        let size = len.max(1);
        assert!(memory.read(at, size).unwrap().iter().all(|&b| b == 0));
        for (from, n) in [
            (at, size + 1),
            (at + size, 1),
            (at + 1, size),
            (at, usize::MAX),
        ] {
            assert!(memory.read(from, n).is_err(), "{len}: {} {n}", from - at);
            assert!(memory.check::<u8>(from, n).is_err());
        }
        assert!(memory.check::<i64>(at, usize::MAX / 4).is_err());
    }
    for &(at, _) in &places {
        assert_eq!(memory.free(at), Ok(()));
        assert_eq!(memory.free(at), Err(Problem::Own(Own::BadBuffer)));
        assert!(memory.read(at, 1).is_err());
    }
    assert_eq!(memory.alloc(usize::MAX), 0);
    assert!(memory.read(0, 1).is_err());
    assert_eq!(memory.read(0, 0), Ok(&[][..]));
}

#[test]
fn own_statuses_are_not_those_of_the_host() {
    for own in Own::ALL {
        for host in Status::ALL {
            assert_ne!(host.code(), own as u32);
            assert_ne!(host.name(), own.name());
        }
    }
}

/// The table of docs/wasm.md and the one of the wrapper.
#[test]
fn documented_statuses() {
    let wrapper = include_str!("../js/occura.ts");
    let (_, table) = wrapper.split_once("export const Status = {\n").unwrap();
    let table = table.split_once("\n}").unwrap().0;
    let host = Status::ALL.iter().map(|s| (s.name(), s.code()));
    let own = Own::ALL.iter().map(|&s| (s.name(), s as u32));
    let want: Vec<_> = host.chain(own.clone()).collect();
    let line = |(name, code): (&str, u32)| format!("  \"{name}\": {code},");
    let want: Vec<_> = want.into_iter().map(line).collect();
    assert_eq!(table.lines().collect::<Vec<_>>(), want);

    let document = include_str!("../../../docs/wasm.md");
    for (name, code) in own {
        assert!(
            document.contains(&format!("\n| {code} | `{name}` | ")),
            "{name}"
        );
    }
    for line in include_str!("lib.rs").lines() {
        if let Some(name) = line.trim().strip_prefix("fn occura_") {
            let name = name.split('(').next().unwrap();
            assert!(document.contains(&format!("`occura_{name}(")), "{name}");
        }
    }
}

#[test]
fn a_problem_keeps_its_message_until_the_next_call() {
    let mut m = Module::default();
    let out = m.memory.alloc(Record::SIZE);
    let none = (0, 0);
    let (format, text) = (put(&mut m, b"cron-vixie"), put(&mut m, b"0 0 * *"));
    assert_eq!(m.open(format, text, none, none, none, none, out), 3);
    assert_eq!(record(&m, out).reason, 166);
    let small = m.memory.alloc(4);
    let own = Own::BufferTooSmall as u32;
    assert_eq!(m.message(small, 4, out), own);
    let why = "invalid: expected five fields";
    assert_eq!(record(&m, out).count as usize, why.len());
    assert_eq!(message(&mut m, out), why);
    assert_eq!(m.close(7), Own::ClosedHandle as u32);
    assert_eq!(message(&mut m, out), "closed-handle");
    assert_eq!(m.versions(small, 4, out), own);
    let versions = m.memory.alloc(1000);
    assert_eq!(m.versions(versions, 1000, out), 0);
    assert_eq!(message(&mut m, out), "");
}
