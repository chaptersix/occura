//! The seeds of the batch fuzz target. They are bytes in the encoding of
//! fuzz/batch.rs, so a change to it could leave them running and testing
//! little. Each must reach what its name says.
#[path = "../../fuzz/batch.rs"]
mod batch;
use batch::{run, Call, Kind, Reached};
use occura_host::{Format, Status};
use std::{collections::BTreeSet, path::Path};

const KINDS: [Kind; 4] = [Kind::Next, Kind::Due, Kind::Earliest, Kind::Least];
/// The older seeds make no `spans` call.
const ALL: [Kind; 5] = [
    Kind::Next,
    Kind::Due,
    Kind::Earliest,
    Kind::Least,
    Kind::Spans,
];

fn kinds(seed: &Reached, which: impl Fn(&Call) -> bool) -> Vec<Kind> {
    let has = |kind: &Kind| seed.calls.iter().any(|c| c.kind == *kind && which(c));
    ALL.into_iter().filter(has).collect()
}

fn statuses(seed: &Reached) -> BTreeSet<u32> {
    let all = seed.calls.iter().flat_map(|c| &c.status);
    all.copied().collect()
}

/// Whether some call of these kinds answered at least `rows` rows.
fn answers(seed: &Reached, want: &[Kind], rows: usize) -> bool {
    let ok = |c: &Call| c.status.contains(&Status::Ok.code());
    kinds(seed, |c| c.attempted >= Some(rows) && ok(c)) == want
}

/// Whether calls of this kind were cut short and then continued.
fn resumes(seed: &Reached, kind: Kind) -> bool {
    kinds(seed, |c| c.cut).contains(&kind) && kinds(seed, |c| !c.cut && c.start > 0).contains(&kind)
}

fn reaches(name: &str, seed: &Reached) -> bool {
    let has = |status: &[Status]| status.iter().all(|s| statuses(seed).contains(&s.code()));
    match name {
        "formats" => seed.formats.len() == Format::ALL.len() && answers(seed, &KINDS, 40),
        "near-equal" => answers(seed, &KINDS[..2], 40),
        "five-chunks" => {
            // 16, 16, 32, 64 and up to 128 rows.
            answers(seed, &[Kind::Next, Kind::Due, Kind::Least], 129)
        }
        "ranges" => kinds(seed, |c| c.start > 0 && c.attempted > Some(0)) == KINDS,
        "shapes" => kinds(seed, |c| c.attempted.is_none()) == KINDS,
        "errors" => has(&[
            Status::KnownEmpty,
            Status::Invalid,
            Status::Unsupported,
            Status::MissingZone,
            Status::MissingTime,
            Status::RepeatedTime,
        ]),
        "long-text" => has(&[Status::Ok, Status::InputLimit]),
        "raw-text" => {
            let want = ["cron-posix-2017", "cron-temporal"];
            seed.formats.iter().eq(want) && answers(seed, &[Kind::Next], 5)
        }
        "resume-next" => resumes(seed, Kind::Next),
        "resume-due" => resumes(seed, Kind::Due),
        "resume-earliest" => resumes(seed, Kind::Earliest),
        "resume-least" => resumes(seed, Kind::Least),
        // Every row has a length, and one row is of each schedule.
        "spans" => answers(seed, &[Kind::Spans], 40) && seed.formats.len() == 2,
        "resume-spans" => resumes(seed, Kind::Spans),
        _ => panic!("{name}: say here what this seed reaches"),
    }
}

#[test]
fn each_seed_reaches_what_its_name_says() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../fuzz/seeds/batch");
    let mut names = BTreeSet::new();
    let mut missed = vec![];
    for file in std::fs::read_dir(dir).unwrap() {
        let file = file.unwrap();
        let name = file.file_name().into_string().unwrap();
        let seed = run(&std::fs::read(file.path()).unwrap());
        if !reaches(&name, &seed) {
            let calls: Vec<_> = seed.calls.iter().take(4).collect();
            missed.push(format!(
                "{name}: {} rows, {:?}, {calls:?}",
                seed.rows, seed.formats
            ));
        }
        names.insert(name);
    }
    assert!(missed.is_empty(), "{}", missed.join("\n"));
    assert_eq!(names.len(), 14);
}
