//! The seeds of the calendar fuzz target. They are bytes in the encoding of
//! fuzz/calendar.rs, so a change to it could leave them running and testing
//! little. Each must reach what its name says.
#![cfg(feature = "ical")]
#[path = "../../fuzz/calendar.rs"]
mod calendar;
use calendar::{run, Reached};
use occura_host::Status;
use std::{collections::BTreeSet, path::Path};

fn reaches(name: &str, seed: &Reached) -> bool {
    let rows = |status: &[Status]| status.iter().all(|s| seed.rows.contains(&s.code()));
    let queries = |status: &[Status]| status.iter().all(|s| seed.queries.contains(&s.code()));
    match name {
        "moved" => seed.moved && seed.resumed && queries(&[Status::Ok]),
        "cancelled" => queries(&[Status::KnownEmpty, Status::Exhausted]),
        "row-faults" => rows(&[
            Status::Ok,
            Status::Invalid,
            Status::Unsupported,
            Status::MissingZone,
        ]),
        "rejected" => rows(&[Status::MissingTime, Status::RepeatedTime, Status::Ok]),
        "messages" => {
            let methods = ["CANCEL", "REQUEST"];
            seed.methods.iter().eq(&methods) && seed.kinds.len() == 3 && rows(&[Status::Ok])
        }
        "projection" => seed.rows == [0, 0] && queries(&[Status::Ok]),
        "effort" => queries(&[Status::BudgetExceeded]),
        "cut-short" => seed.file == Status::Invalid.code(),
        "unknown-zone" => seed.file == Status::MissingZone.code(),
        "raw-text" => seed.file == Status::Ok.code() && rows(&[Status::Ok, Status::Invalid]),
        // Two objects define one name. The definition of the second has a fault.
        "definitions" => {
            let [first, second] = [Status::Ok, Status::Invalid].map(Status::code);
            seed.rows == [first, second, first] && queries(&[Status::Ok])
        }
        _ => panic!("{name}: say here what this seed reaches"),
    }
}

#[test]
fn each_seed_reaches_what_its_name_says() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../fuzz/seeds/calendar");
    let mut names = BTreeSet::new();
    let mut missed = vec![];
    for file in std::fs::read_dir(dir).unwrap() {
        let file = file.unwrap();
        let name = file.file_name().into_string().unwrap();
        let seed = run(&std::fs::read(file.path()).unwrap());
        if !reaches(&name, &seed) {
            missed.push(format!("{name}: {seed:?}"));
        }
        names.insert(name);
    }
    assert!(missed.is_empty(), "{}", missed.join("\n"));
    assert_eq!(names.len(), 11);
}
