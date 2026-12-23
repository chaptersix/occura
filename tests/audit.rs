#![cfg(feature = "recurrence")]
use occura::recurrence::*;
fn t(s: &str) -> Instant {
    s.parse().unwrap()
}

#[test]
fn count_precedes_query_clipping_even_when_local_candidates_reverse() {
    // 01:45 is the only counted candidate. At 02:00 the clock jumps to
    // 03:00, so the *uncounted* second candidate would map to 01:00 UTC.
    let changes = [Transition {
        at: t("20240310T020000Z"),
        offset: 3600,
    }];
    let z = Zone::new("Test", "audit", 0, &changes).unwrap();
    let s = Schedule::parse(
        "DTSTART;TZID=Test:20240310T014500\nRRULE:FREQ=MINUTELY;INTERVAL=15;COUNT=1",
    )
    .unwrap();
    let p = s
        .compile_in(
            z,
            Policy {
                gap: Gap::ShiftBackward,
                overlap: Overlap::Both,
                ..PRE_TRANSITION
            },
        )
        .unwrap();
    let start = t("20240310T000000Z");
    let bad = t("20240310T010000Z");
    let real = t("20240310T014500Z");
    assert_eq!(p.next(start, 100), Ok(Next::At(real)));
    assert_eq!(p.matches(bad, 100), Ok(false));
    assert!(p
        .between(start..real, Limits::default())
        .unwrap()
        .items
        .is_empty());
}

// Invert the piecewise clock without using Occura's mapping or policy code.
// The transition is at Unix second zero. Each value is relative to that instant.
fn oracle(local: i64, old: i64, new: i64, policy: Policy) -> Vec<i64> {
    let mut utc: Vec<_> = [local - old, local - new]
        .into_iter()
        .filter(|&u| u + if u < 0 { old } else { new } == local)
        .collect();
    utc.sort_unstable();
    match utc.len() {
        0 => match policy.gap {
            Gap::ShiftBackward => vec![local - (new - old) - old],
            Gap::ShiftForward => vec![local + (new - old) - new],
            Gap::Transition => vec![0],
            Gap::Skip => vec![],
            Gap::Error => unreachable!(),
        },
        1 => utc,
        _ => match policy.overlap {
            Overlap::Both => utc,
            Overlap::Earlier => vec![utc[0]],
            Overlap::Later => vec![utc[1]],
            Overlap::Skip => vec![],
            Overlap::Error => unreachable!(),
        },
    }
}
fn instant(s: i64) -> Instant {
    Instant::from_unix(s).unwrap()
}
fn label(s: i64) -> String {
    instant(s).to_string().trim_end_matches('Z').into()
}

#[test]
fn counted_clock_against_full_expansion() {
    for width in [1800, 3600, 7200] {
        for (old, new) in [(0, width), (width, 0)] {
            let changes = [Transition {
                at: instant(0),
                offset: new as i32,
            }];
            let zone = Zone::new("Test", "1", old as i32, &changes).unwrap();
            for gap in [
                Gap::Skip,
                Gap::ShiftBackward,
                Gap::ShiftForward,
                Gap::Transition,
            ] {
                for overlap in [
                    Overlap::Skip,
                    Overlap::Earlier,
                    Overlap::Later,
                    Overlap::Both,
                ] {
                    let policy = Policy {
                        gap,
                        overlap,
                        ..PRE_TRANSITION
                    };
                    for count in 1..=10 {
                        let src = format!(
                            "DTSTART;TZID=Test:{}\n\
                             RRULE:FREQ=MINUTELY;INTERVAL=15;COUNT={count}\n\
                             RDATE;TZID=Test:{}\nEXDATE;TZID=Test:{}",
                            label(-900),
                            label(1350),
                            label(900)
                        );
                        let schedule = Schedule::parse(&src).unwrap();
                        let plan = schedule.compile_in(zone.clone(), policy).unwrap();
                        let map = |l| oracle(l, old, new, policy);
                        let mut full: Vec<_> = (0..30)
                            .map(|n| map((n - 1) * 900))
                            .filter(|v| !v.is_empty())
                            .take(count)
                            .flatten()
                            .chain(map(1350))
                            .filter(|s| !map(900).contains(s))
                            .collect();
                        full.sort_unstable();
                        full.dedup();
                        let context = (old, new, policy, count);
                        for q in (-9000..=10800).step_by(450) {
                            assert_eq!(
                                plan.matches(instant(q), 100),
                                Ok(full.contains(&q)),
                                "{context:?} {q}"
                            );
                            let next = full
                                .iter()
                                .find(|&&v| v > q)
                                .map_or(Next::Exhausted, |&v| Next::At(instant(v)));
                            assert_eq!(plan.next(instant(q), 100), Ok(next), "{context:?} {q}");
                        }
                        let limits = Limits {
                            work: 100,
                            items: 2,
                        };
                        let window = instant(-9000)..instant(20000);
                        let mut page = plan.between(window.clone(), limits).unwrap();
                        let mut result = page.items;
                        while let Some(cursor) = page.more {
                            assert!(result.len() < full.len());
                            page = plan.resume(window.clone(), cursor, limits).unwrap();
                            result.extend(page.items);
                        }
                        assert_eq!(
                            result,
                            full.into_iter().map(instant).collect::<Vec<_>>(),
                            "{context:?}"
                        );
                    }
                }
            }
        }
    }
}

#[test]
fn unix_bounds_from_clock_model() {
    for (seconds, stamp) in [
        (-62_135_596_800, "00010101T000000Z"),
        (-1, "19691231T235959Z"),
        (0, "19700101T000000Z"),
        (253_402_300_799, "99991231T235959Z"),
    ] {
        assert_eq!(Instant::from_unix(seconds), Ok(t(stamp)));
        assert_eq!(t(stamp).unix_seconds(), seconds);
    }
    for seconds in [i64::MIN, -62_135_596_801, 253_402_300_800, i64::MAX] {
        assert_eq!(Instant::from_unix(seconds), Err(Error::OutOfRange));
    }
}

#[test]
fn unix_input_matches_widened_arithmetic() {
    // Cover both calendar limits and the point at which i64 addition would overflow.
    const EPOCH: i64 = 62_135_596_800;
    for center in [
        i64::MIN,
        -EPOCH,
        0,
        253_402_300_800,
        i64::MAX - EPOCH,
        i64::MAX,
    ] {
        for delta in -128..=128 {
            let Some(s) = center.checked_add(delta) else {
                continue;
            };
            let tick = i128::from(s) + i128::from(EPOCH);
            let result = Instant::from_unix(s);
            if (0..315_537_897_600).contains(&tick) {
                assert_eq!(result.unwrap().unix_seconds(), s);
            } else {
                assert_eq!(result, Err(Error::OutOfRange), "seconds {s}");
            }
        }
    }
}

#[test]
fn gap_policy_determines_whether_count_reaches_fold_error() {
    let changes = [
        Transition {
            at: t("20250102T020000Z"),
            offset: 1800,
        },
        Transition {
            at: t("20250104T020000Z"),
            offset: 0,
        },
    ];
    let zone = Zone::new("Test", "audit", 0, &changes).unwrap();
    let s = Schedule::parse(
        "DTSTART;TZID=Test:20250101T021500\nRRULE:FREQ=DAILY;COUNT=3\nEXDATE;TZID=Test:20250103T021500",
    )
    .unwrap();
    // January 3 consumes quota even though EXDATE hides it. Only a skipped
    // January 2 leaves room for January 4's repeated local time.
    for (gap, expected) in [
        (Gap::Skip, Err(Error::RepeatedTime)),
        (Gap::ShiftForward, Ok(Next::Exhausted)),
        (Gap::ShiftBackward, Ok(Next::Exhausted)),
        (Gap::Transition, Ok(Next::Exhausted)),
        (Gap::Error, Err(Error::MissingTime)),
    ] {
        let p = s
            .compile_in(
                zone.clone(),
                Policy {
                    gap,
                    overlap: Overlap::Error,
                    ..PRE_TRANSITION
                },
            )
            .unwrap();
        assert_eq!(p.next(t("20250103T120000Z"), 100), expected, "{gap:?}");
    }
}

#[test]
fn overlap_error_uses_the_envelope_and_page_lookahead() {
    let changes = [Transition {
        at: t("20250104T020000Z"),
        offset: 0,
    }];
    let z = Zone::new("Test", "audit", 1800, &changes).unwrap();
    let s = Schedule::parse("DTSTART;TZID=Test:20250102T021500\nRRULE:FREQ=DAILY").unwrap();
    let p = s
        .compile_in(
            z.clone(),
            Policy {
                gap: Gap::Skip,
                overlap: Overlap::Error,
                ..PRE_TRANSITION
            },
        )
        .unwrap();
    let inside = t("20250104T020000Z");
    // The two inverses are 01:45 and 02:15. The error policy tests
    // intersection with their closed span, including both endpoints.
    for (stamp, expected) in [
        ("20250104T014459Z", Ok(false)),
        ("20250104T014500Z", Err(Error::RepeatedTime)),
        ("20250104T020000Z", Err(Error::RepeatedTime)),
        ("20250104T021500Z", Err(Error::RepeatedTime)),
        ("20250104T021501Z", Ok(false)),
    ] {
        assert_eq!(p.matches(t(stamp), 100), expected, "{stamp}");
    }
    let both = s.compile_in(z, LITERAL_CLOCK).unwrap();
    assert_eq!(both.matches(inside, 100), Ok(false));

    let window = t("20250101T000000Z")..t("20250105T000000Z");
    let one = Limits {
        work: 100,
        items: 1,
    };
    let first = t("20250102T014500Z");
    let second = t("20250103T014500Z");
    let page = p.between(window.clone(), one).unwrap();
    assert_eq!(page.items, [first]);
    assert_eq!(page.more, Some(first));
    assert_eq!(p.next(first, 100), Ok(Next::At(second)));
    // The second occurrence is known, but determining whether a third
    // exists requires inspecting the fold.
    assert_eq!(
        p.resume(window.clone(), first, one),
        Err(Error::RepeatedTime)
    );
    assert_eq!(
        p.between(window, Limits { items: 2, ..one }),
        Err(Error::RepeatedTime)
    );
}

#[test]
fn fold_pages_keep_the_earliest_distinct_hits_and_exact_cursor() {
    let changes = [Transition {
        at: instant(0),
        offset: 0,
    }];
    let zone = Zone::new("Test", "1", 3600, &changes).unwrap();
    // Preload duplicates and late hits. Each repeated local candidate
    // contributes two instants an hour apart, interleaved in UTC order.
    let src = format!(
        "DTSTART;TZID=Test:{}\nRRULE:FREQ=MINUTELY;INTERVAL=15;COUNT=6\n\
         RDATE;TZID=Test:{},{},{},{}\nEXDATE;TZID=Test:{}",
        label(-900),
        label(0),
        label(0),
        label(1350),
        label(5400),
        label(900)
    );
    let schedule = Schedule::parse(&src).unwrap();
    let plan = schedule.compile_in(zone, LITERAL_CLOCK).unwrap();
    let expected = [
        -4500, -3600, -2250, -1800, -900, 0, 1350, 1800, 2700, 3600, 5400,
    ]
    .map(instant);
    for lo in [-5000, -3600, -899, 0, 1351, 5401] {
        for hi in [2700, 5400, 6000] {
            if lo >= hi {
                continue;
            }
            let window = instant(lo)..instant(hi);
            let hits: Vec<_> = expected
                .iter()
                .copied()
                .filter(|v| window.contains(v))
                .collect();
            for items in 1..=hits.len() + 1 {
                let limits = Limits { work: 100, items };
                let mut page = plan.between(window.clone(), limits).unwrap();
                if let Some(cursor) = page.more {
                    // A change of page size must preserve the combined
                    // prefix and the continuation after that prefix.
                    for size in [1, 2, 5, hits.len() + 1] {
                        let second = plan
                            .resume(
                                window.clone(),
                                cursor,
                                Limits {
                                    items: size,
                                    ..limits
                                },
                            )
                            .unwrap();
                        let merged = plan
                            .between(
                                window.clone(),
                                Limits {
                                    items: items + size,
                                    ..limits
                                },
                            )
                            .unwrap();
                        assert_eq!(
                            merged.items,
                            [page.items.as_slice(), second.items.as_slice()].concat()
                        );
                        assert_eq!(merged.more, second.more);
                    }
                }
                let mut rest = hits.as_slice();
                loop {
                    let (want, tail) = rest.split_at(items.min(rest.len()));
                    assert_eq!(page.items, want);
                    if tail.is_empty() {
                        assert_eq!(page.more, None);
                        break;
                    }
                    assert_eq!(page.more, want.last().copied());
                    page = plan
                        .resume(window.clone(), page.more.unwrap(), limits)
                        .unwrap();
                    rest = tail;
                }
            }
        }
    }
}

#[test]
fn budget_charges_distinct_additions_empty_period_and_lookahead() {
    let s = Schedule::parse(
        "DTSTART:20250131T090000Z\nRRULE:FREQ=MONTHLY;BYMONTHDAY=31;BYHOUR=9,17;COUNT=4\n\
         RDATE:20250401T000000Z,20250401T000000Z\nEXDATE:20250131T170000Z",
    )
    .unwrap();
    let plan = s.compile().unwrap();
    let window = t("20250101T000000Z")..t("20250501T000000Z");
    // One distinct RDATE, two January candidates (one excluded), one
    // empty February, then two March candidates displacing the RDATE.
    let expected = Page {
        items: vec![t("20250131T090000Z"), t("20250331T090000Z")],
        more: Some(t("20250331T090000Z")),
    };
    for work in 0..=8 {
        let got = plan.between(window.clone(), Limits { work, items: 2 });
        if work < 6 {
            assert_eq!(got, Err(Error::BudgetExceeded), "work={work}");
        } else {
            assert_eq!(got.unwrap(), expected);
        }
    }
}

#[test]
fn charged_candidate_precedes_dst_error() {
    let changes = [Transition {
        at: instant(0),
        offset: 1800,
    }];
    let zone = Zone::new("Test", "1", 0, &changes).unwrap();
    let schedule = Schedule::parse(
        "DTSTART;TZID=Test:19691231T234500\nRRULE:FREQ=MINUTELY;INTERVAL=15;COUNT=3",
    )
    .unwrap();
    let plan = schedule
        .compile_in(
            zone,
            Policy {
                gap: Gap::Error,
                overlap: Overlap::Both,
                ..PRE_TRANSITION
            },
        )
        .unwrap();
    for work in 0..=4 {
        let error = if work < 2 {
            Error::BudgetExceeded
        } else {
            Error::MissingTime
        };
        assert_eq!(plan.next(instant(-900), work), Err(error));
    }
}

#[test]
fn backward_gap_shift_crosses_the_exclusive_window_end() {
    // The first local candidate is 01:45. At 02:00 the clock jumps
    // forward an hour, so the next period contributes 01:00 UTC.
    let changes = [Transition {
        at: t("20240310T020000Z"),
        offset: 3600,
    }];
    let zone = Zone::new("Test", "audit", 0, &changes).unwrap();
    let policy = Policy {
        gap: Gap::ShiftBackward,
        overlap: Overlap::Earlier,
        ..PRE_TRANSITION
    };
    for bound in ["", ";COUNT=2", ";UNTIL=20240310T014500Z"] {
        let s = Schedule::parse(&format!(
            "DTSTART;TZID=Test:20240310T014500\nRRULE:FREQ=MINUTELY;INTERVAL=15{bound}"
        ))
        .unwrap();
        let plan = s.compile_in(zone.clone(), policy).unwrap();
        let start = t("20240310T000000Z");
        let shifted = t("20240310T010000Z");
        let after = t("20240310T010001Z");
        let limits = Limits { items: 1, work: 2 };
        assert_eq!(plan.between(start..shifted, limits).unwrap().items, vec![]);
        assert_eq!(
            plan.between(start..after, limits),
            Ok(Page {
                items: vec![shifted],
                more: None
            }),
            "{bound}"
        );
        assert_eq!(
            plan.between(start..after, Limits { work: 1, ..limits }),
            Err(Error::BudgetExceeded)
        );
    }
}

#[test]
fn dynamic_cutoff_stops_before_the_duplicate_lookahead() {
    // Both additions arrive first. January 1 displaces January 10 and
    // moves the cutoff to January 2, exactly the next period start.
    let schedule = Schedule::parse(
        "DTSTART:20250101T000000Z\nRRULE:FREQ=DAILY;COUNT=31\nRDATE:20250102T000000Z,20250110T000000Z",
    )
    .unwrap();
    let p = schedule.compile().unwrap();
    let first = t("20250101T000000Z");
    let second = t("20250102T000000Z");
    let window = first..t("20250201T000000Z");
    let limits = Limits { items: 1, work: 3 };
    assert_eq!(
        p.between(window.clone(), Limits { work: 2, ..limits }),
        Err(Error::BudgetExceeded)
    );
    let page = p.between(window.clone(), limits).unwrap();
    assert_eq!(page.items, [first]);
    assert_eq!(page.more, Some(first));
    assert_eq!(p.next(first, 1), Ok(Next::At(second)));
    // On resume the duplicate is below the initial cutoff. It takes a
    // further distinct rule hit to replace the January 10 lookahead.
    assert_eq!(
        p.resume(window.clone(), first, limits),
        Err(Error::BudgetExceeded)
    );
    let resumed = p
        .resume(window, first, Limits { work: 4, ..limits })
        .unwrap();
    assert_eq!(resumed.items, [second]);
    assert_eq!(resumed.more, Some(second));
}

#[test]
fn shifted_gap_displaces_both_retained_hits_inside_one_period() {
    let changes = [Transition {
        at: t("20240310T020000Z"),
        offset: 3600,
    }];
    let zone = Zone::new("Test", "audit", 0, &changes).unwrap();
    let schedule = Schedule::parse(
        "DTSTART;TZID=Test:20240310T013000\nRRULE:FREQ=DAILY;BYHOUR=1,2;BYMINUTE=0,15,30,45;COUNT=6",
    )
    .unwrap();
    let plan = schedule
        .compile_in(
            zone,
            Policy {
                gap: Gap::ShiftBackward,
                overlap: Overlap::Both,
                ..PRE_TRANSITION
            },
        )
        .unwrap();
    // The first retained pair is 01:30, 01:45. The next two local slots
    // project to 01:00, 01:15. The remaining slots duplicate the first pair.
    let window = t("20240310T000000Z")..t("20240311T000000Z");
    let first = t("20240310T010000Z");
    let limits = Limits { items: 1, work: 6 };
    assert_eq!(
        plan.between(window.clone(), Limits { work: 5, ..limits }),
        Err(Error::BudgetExceeded)
    );
    let page = plan.between(window.clone(), limits).unwrap();
    assert_eq!(page.items, [first]);
    assert_eq!(page.more, Some(first));
    let full = plan.between(window, Limits::default()).unwrap();
    assert_eq!(
        full.items,
        [
            first,
            t("20240310T011500Z"),
            t("20240310T013000Z"),
            t("20240310T014500Z")
        ]
    );
    assert_eq!(full.more, None);
}

#[test]
fn budget_at_gap_depends_on_page_lookahead_and_exclusion() {
    let changes = [Transition {
        at: t("20250309T020000Z"),
        offset: 3600,
    }];
    let zone = Zone::new("Test", "audit", 0, &changes).unwrap();
    let window = t("20250309T000000Z")..t("20250310T000000Z");
    let first = t("20250309T001500Z");
    // At 02:15 local the earliest possible image is 01:15 UTC, exactly
    // the second retained tick. Removing that tick forces gap resolution.
    for excluded in [false, true] {
        let mut source = String::from(
            "DTSTART;TZID=Test:20250309T001500\nRRULE:FREQ=DAILY;BYHOUR=0,1,2;COUNT=3",
        );
        if excluded {
            source.push_str("\nEXDATE;TZID=Test:20250309T011500");
        }
        let schedule = Schedule::parse(&source).unwrap();
        let plan = schedule
            .compile_in(
                zone.clone(),
                Policy {
                    gap: Gap::Error,
                    overlap: Overlap::Error,
                    ..PRE_TRANSITION
                },
            )
            .unwrap();
        for items in 1..=2 {
            let reaches_gap = excluded || items == 2;
            let threshold = if reaches_gap { 3 } else { 2 };
            for work in [0, 1, 2, 3, 4, usize::MAX] {
                let result = plan.between(window.clone(), Limits { items, work });
                if work < threshold {
                    assert_eq!(result, Err(Error::BudgetExceeded));
                } else if reaches_gap {
                    assert_eq!(result, Err(Error::MissingTime));
                } else {
                    let page = result.unwrap();
                    assert_eq!(page.items, [first]);
                    assert_eq!(page.more, Some(first));
                }
            }
        }
    }
}

#[test]
fn empty_month_then_first_candidate_at_exclusive_cutoff() {
    let schedule =
        Schedule::parse("DTSTART:20250131T090000Z\nRRULE:FREQ=MONTHLY;BYMONTHDAY=31;COUNT=3")
            .unwrap();
    let plan = schedule.compile().unwrap();
    let start = t("20250101T000000Z");
    let january = t("20250131T090000Z");
    // February has no slot. Entering March costs one charge even when
    // its only candidate is exactly at the exclusive upper bound.
    for (end, threshold) in [("20250301T000000Z", 2), ("20250331T090000Z", 3)] {
        for work in 0..=4 {
            let result = plan.between(start..t(end), Limits { items: 1, work });
            if work < threshold {
                assert_eq!(result, Err(Error::BudgetExceeded));
            } else {
                assert_eq!(
                    result,
                    Ok(Page {
                        items: vec![january],
                        more: None
                    })
                );
            }
        }
    }
}

#[test]
fn hidden_first_group_counts_before_visible_backward_shift() {
    let changes = [
        Transition {
            at: t("20240310T020000Z"),
            offset: 3600,
        },
        Transition {
            at: t("20240312T020000Z"),
            offset: 0,
        },
    ];
    let zone = Zone::new("Test", "audit", 0, &changes).unwrap();
    let policy = Policy {
        gap: Gap::ShiftBackward,
        overlap: Overlap::Both,
        ..PRE_TRANSITION
    };
    let window = t("20240310T000000Z")..t("20240310T013000Z");
    // 01:45 is hidden above the window. 02:00 and 02:15 map back
    // into it, but only the former fits the remaining quota.
    let schedule = Schedule::parse(
        "DTSTART;TZID=Test:20240310T014500\nRRULE:FREQ=MINUTELY;INTERVAL=15;COUNT=2",
    )
    .unwrap();
    let plan = schedule.compile_in(zone, policy).unwrap();
    for work in 0..=4 {
        let page = plan.between(window.clone(), Limits { items: 1, work });
        if work < 2 {
            assert_eq!(page, Err(Error::BudgetExceeded));
        } else {
            assert_eq!(
                page,
                Ok(Page {
                    items: vec![t("20240310T010000Z")],
                    more: None
                })
            );
        }
    }
    assert_eq!(plan.matches(t("20240310T011500Z"), 2), Ok(false));
}

#[test]
fn civil_until_charges_empty_february_before_stopping() {
    let zone = Zone::new("Test", "audit", 0, &[]).unwrap();
    let schedule = Schedule::parse(
        "DTSTART:20250131T090000\nRRULE:FREQ=MONTHLY;BYMONTHDAY=31;UNTIL=20250228T090000",
    )
    .unwrap();
    let plan = schedule.compile_in(zone, PRE_TRANSITION).unwrap();
    let window = t("20250101T000000Z")..t("20250401T000000Z");
    // The only positioned candidate before March is January 31. February
    // still costs a visit, and March starts beyond the inclusive bound.
    assert_eq!(
        plan.between(window.clone(), Limits { items: 1, work: 1 }),
        Err(Error::BudgetExceeded)
    );
    assert_eq!(
        plan.between(window, Limits { items: 1, work: 2 }),
        Ok(Page {
            items: vec![t("20250131T090000Z")],
            more: None
        })
    );
}

#[test]
fn civil_until_excludes_gap_before_policy_and_keeps_later_addition() {
    let changes = [Transition {
        at: t("20250309T020000Z"),
        offset: 3600,
    }];
    let zone = Zone::new("Test", "audit", 0, &changes).unwrap();
    let schedule = Schedule::parse(
        "DTSTART:20250309T011500\nRRULE:FREQ=DAILY;BYHOUR=1,2;UNTIL=20250309T011500\nRDATE:20250309T041500",
    ).unwrap();
    let plan = schedule
        .compile_in(
            zone,
            Policy {
                gap: Gap::Error,
                overlap: Overlap::Error,
                ..PRE_TRANSITION
            },
        )
        .unwrap();
    let window = t("20250309T000000Z")..t("20250310T000000Z");
    assert_eq!(
        plan.between(window.clone(), Limits { items: 2, work: 1 }),
        Err(Error::BudgetExceeded)
    );
    assert_eq!(
        plan.between(window, Limits { items: 2, work: 2 }),
        Ok(Page {
            items: vec![t("20250309T011500Z"), t("20250309T031500Z")],
            more: None
        })
    );
}

#[test]
fn distant_zoned_seek_keeps_the_first_tick_at_the_minimum_offset() {
    // The earliest civil search key is exactly the start of a selected
    // minute. Two minutes later the query lies in a stride gap.
    let zone = Zone::new("Test", "audit", -1800, &[]).unwrap();
    let schedule =
        Schedule::parse("DTSTART;TZID=Test:00010101T000000\nRRULE:FREQ=MINUTELY;INTERVAL=3")
            .unwrap();
    let plan = schedule.compile_in(zone, LITERAL_CLOCK).unwrap();
    let edge = t("99991231T003000Z");
    assert_eq!(plan.matches(edge, 1), Ok(true));
    assert_eq!(plan.next(edge, 1), Err(Error::BudgetExceeded));
    assert_eq!(plan.next(edge, 2), Ok(Next::At(t("99991231T003300Z"))));
    let gap = t("99991231T003200Z");
    assert_eq!(plan.next(gap, 2), Ok(Next::At(t("99991231T003300Z"))));
}

#[test]
fn month_seek_clamps_only_the_search_key() {
    let west = Zone::new("Test", "audit", -3600, &[]).unwrap();
    let east = Zone::new("Test", "audit", 3600, &[]).unwrap();
    for frequency in ["MONTHLY", "YEARLY"] {
        let schedule = Schedule::parse(&format!(
            "DTSTART;TZID=Test:00010101T010000\nRRULE:FREQ={frequency};INTERVAL=2"
        ))
        .unwrap();
        let first = t("00010101T000000Z");
        // The westward offset places the lower search key before year one.
        let plan = schedule.compile_in(west.clone(), LITERAL_CLOCK).unwrap();
        assert_eq!(plan.next(first, 1), Ok(Next::At(t("00010101T020000Z"))));
        let plan = schedule.compile_in(east.clone(), LITERAL_CLOCK).unwrap();
        assert_eq!(plan.matches(t("99990101T000000Z"), 1), Ok(true));
        // The local key is in year 10000. Clamping to December must
        // neither wrap to January nor manufacture a final occurrence.
        assert_eq!(plan.next(t("99991231T233000Z"), 1), Ok(Next::Exhausted));
    }
}

#[test]
fn ranked_count_skips_history_but_charges_exclusions_and_duplicate_additions() {
    let seed = t("20240229T174253Z");
    for (freq, width) in [
        ("SECONDLY", 1),
        ("MINUTELY", 60),
        ("HOURLY", 3600),
        ("DAILY", 86400),
        ("WEEKLY", 604800),
    ] {
        let at = |i: i64| instant(seed.unix_seconds() + i * 3 * width);
        let source = format!(
            "DTSTART:{seed}\nRRULE:FREQ={freq};INTERVAL=3;COUNT=43;WKST=SU\nEXDATE:{},{}\nRDATE:{},{}",
            at(10), at(40), at(41), at(44)
        );
        let schedule = Schedule::parse(&source).unwrap();
        let plan = schedule.compile().unwrap();
        // The skipped 40 groups include an exclusion. The window costs
        // two additions and three visits, including a duplicate and a removal.
        for work in 0..=6 {
            let result = plan.between(at(40)..at(45), Limits { items: 2, work });
            let expected = if work < 5 {
                Err(Error::BudgetExceeded)
            } else {
                Ok(Page {
                    items: vec![at(41), at(42)],
                    more: Some(at(42)),
                })
            };
            assert_eq!(result, expected, "{freq} work={work}");
        }
        assert_eq!(plan.matches(at(43), 0), Ok(false), "{freq}");
        assert_eq!(plan.next(at(42), 1), Ok(Next::At(at(44))), "{freq}");
        assert_eq!(plan.next(at(44), 0), Ok(Next::Exhausted), "{freq}");
    }
}

#[test]
fn ranked_weekly_count_charges_the_last_partial_period_only_when_visited() {
    let seed = t("99991226T090000Z"); // Sunday
    let end = t("99991231T235959Z"); // Friday
    for wkst in ["MO", "TU", "WE", "TH", "FR", "SA", "SU"] {
        for (count, interval) in [(1, 1), (2, 1), (2, 2)] {
            let source = format!(
                "DTSTART:{seed}\nRRULE:FREQ=WEEKLY;WKST={wkst};COUNT={count};INTERVAL={interval}"
            );
            let schedule = Schedule::parse(&source).unwrap();
            let plan = schedule.compile().unwrap();
            // The next Sunday is outside the era. Its week can still begin in December.
            let visit = count == 2 && interval == 1 && !matches!(wkst, "SA" | "SU");
            for work in 0..=1 {
                let short = visit && work == 0;
                let next = if short {
                    Err(Error::BudgetExceeded)
                } else {
                    Ok(Next::Exhausted)
                };
                assert_eq!(plan.next(seed, work), next, "{source} work={work}");
                let page = if short {
                    Err(Error::BudgetExceeded)
                } else {
                    Ok(Page {
                        items: vec![seed],
                        more: None,
                    })
                };
                assert_eq!(
                    plan.between(
                        seed..end,
                        Limits {
                            items: 1,
                            work: work + 1
                        }
                    ),
                    page,
                    "{source} work={work}"
                );
            }
        }
    }
}

#[test]
fn capped_explicit_dates_are_charged_before_the_first_gap_error() {
    let changes = [Transition {
        at: instant(0),
        offset: 1800,
    }];
    let zone = Zone::new("Test", "1", 0, &changes).unwrap();
    let schedule = Schedule::parse(concat!(
        "DTSTART;TZID=Test:19691231T234500\nRRULE:FREQ=MINUTELY;INTERVAL=15;COUNT=3\n",
        "RDATE;TZID=Test:19691231T230000,19700101T010000,19700101T010000,",
        "19700101T020000,19700101T030000,19700101T040000,19700101T050000\n",
        "EXDATE;TZID=Test:19700101T020000"
    ))
    .unwrap();
    let plan = schedule
        .compile_in(
            zone,
            Policy {
                gap: Gap::Error,
                overlap: Overlap::Both,
                ..PRE_TRANSITION
            },
        )
        .unwrap();
    // Three distinct additions survive in the window. next takes one,
    // between takes items + 1 for lookahead. The counted scan then
    // debits the seed before attempting midnight in the gap.
    for work in 0..=6 {
        let error = |extras| {
            if work < extras + 2 {
                Error::BudgetExceeded
            } else {
                Error::MissingTime
            }
        };
        assert_eq!(plan.next(instant(-900), work), Err(error(1)));
        for items in 1..=4 {
            let result = plan.between(instant(-899)..instant(16200), Limits { items, work });
            assert_eq!(
                result,
                Err(error((items + 1).min(3))),
                "items={items} work={work}"
            );
        }
    }
}

#[test]
fn maximum_table_matches_utc_segments_at_partition_boundaries() {
    const DAY: i64 = 86400;
    let changes: Vec<_> = (0..65536)
        .map(|i| Transition {
            at: instant(i * 2 * DAY),
            offset: if i % 2 == 0 { 86399 } else { -86399 },
        })
        .collect();
    let zone = Zone::new("Test", "max", -86399, &changes).unwrap();
    for i in [0, 1, 32767, 32768, 65534, 65535] {
        for delta in [-DAY, -DAY + 1, 0, DAY - 2, DAY - 1, DAY, DAY + 1] {
            let local = i * 2 * DAY + delta;
            // Invert every UTC segment without the one-day search key.
            let mut expected = Vec::new();
            let mut start = i64::MIN;
            let mut offset = -86399;
            for change in &changes {
                let end = change.at.unix_seconds();
                let u = local - offset;
                if (start..end).contains(&u) {
                    expected.push(instant(u));
                }
                start = end;
                offset = i64::from(change.offset);
            }
            if local - offset >= start {
                expected.push(instant(local - offset));
            }
            let s = Schedule::parse(&format!("DTSTART;TZID=Test:{}", label(local))).unwrap();
            let plan = s.compile_in(zone.clone(), LITERAL_CLOCK).unwrap();
            let page = plan
                .between(
                    instant(local - DAY)..instant(local + DAY),
                    Limits::default(),
                )
                .unwrap();
            assert_eq!(page.items, expected, "index={i} delta={delta}");
        }
    }
}

#[test]
fn zone_constructor_checks_the_last_pair_and_preserves_error_order() {
    let mut table: Vec<_> = (0..65536)
        .map(|i| Transition {
            at: instant(i * 172800),
            offset: 0,
        })
        .collect();
    let check = |xs: &[Transition]| Zone::new("Test", "v", 0, xs).map(|_| ());
    let last = table.len() - 1;
    let boundary = table[last].at.unix_seconds();
    assert_eq!(check(&table), Ok(()));
    table[last].at = instant(boundary - 1);
    assert_eq!(
        check(&table),
        Err(Error::Unsupported(Reason::TransitionSpacing))
    );
    table[last].at = table[last - 1].at;
    assert_eq!(check(&table), Err(Error::Invalid(Reason::TransitionOrder)));
    for invalid in [-86400, 86400] {
        table[last].offset = invalid;
        assert_eq!(check(&table), Err(Error::Unsupported(Reason::ZoneOffset)));
    }
    assert_eq!(
        Zone::new("", "v", 0, &table).unwrap_err(),
        Error::Invalid(Reason::ZoneIdentity)
    );
    table.push(table[last]);
    assert_eq!(
        Zone::new("", "v", 0, &table).unwrap_err(),
        Error::InputLimit
    );
}

#[test]
fn final_offset_extremum_controls_the_exact_query_budget() {
    let at = instant(65535 * 172800);
    let target = instant(at.unix_seconds() + 86400);
    for (old, new) in [(3601, 3600), (-3601, -3600)] {
        let mut changes: Vec<_> = (0..65536)
            .map(|i| Transition {
                at: instant(i * 172800),
                offset: old,
            })
            .collect();
        changes.last_mut().unwrap().offset = new;
        let zone = Zone::new("Test", "max", old, &changes).unwrap();
        let schedule =
            Schedule::parse("DTSTART;TZID=Test:19700105T120000\nRRULE:FREQ=SECONDLY").unwrap();
        let plan = schedule.compile_in(zone, LITERAL_CLOCK).unwrap();
        // The candidate envelope spans two seconds. A spurious zero
        // offset would widen either the seek or the stopping bound.
        // Request lookahead so a first hit cannot tighten the cutoff.
        let query = |work| {
            plan.between(
                target..instant(target.unix_seconds() + 1),
                Limits { items: 1, work },
            )
        };
        assert_eq!(query(1), Err(Error::BudgetExceeded));
        assert_eq!(query(2).unwrap().items, vec![target]);
        // matches can stop early when the first candidate is the hit.
        let first = if new < old {
            Ok(true)
        } else {
            Err(Error::BudgetExceeded)
        };
        assert_eq!(plan.matches(target, 1), first);
    }
}

#[test]
fn overlap_crossing_the_civil_end_checks_the_entire_relevant_pair() {
    let changes = [
        Transition {
            at: t("99991225T000000Z"),
            offset: 0,
        },
        Transition {
            at: t("99991231T233000Z"),
            offset: -3600,
        },
    ];
    // A past positive offset makes the final candidate pass the conservative
    // search guard even when the upper bound hides its entire envelope.
    let zone = Zone::new("Test", "edge", 3600, &changes).unwrap();
    let seed = t("99991230T231500Z");
    let early = t("99991231T231500Z");
    let source =
        Schedule::parse("DTSTART;TZID=Test:99991230T231500\nRRULE:FREQ=DAILY;COUNT=2").unwrap();
    let plan = source.compile_in(zone.clone(), LITERAL_CLOCK).unwrap();
    // Local 23:15 resolves to 23:15 and 00:15 the following year.
    let before = t("99991231T231459Z");
    assert_eq!(plan.matches(before, 1), Err(Error::BudgetExceeded));
    assert_eq!(plan.matches(before, 2), Ok(false));
    assert_eq!(plan.matches(early, 1), Err(Error::BudgetExceeded));
    assert_eq!(plan.matches(early, 2), Err(Error::OutOfRange));
    assert_eq!(plan.next(seed, 2), Err(Error::OutOfRange));
    for (overlap, expected) in [
        (Overlap::Earlier, Ok(true)),
        (Overlap::Later, Err(Error::OutOfRange)),
        (Overlap::Skip, Ok(false)),
        (Overlap::Error, Err(Error::RepeatedTime)),
    ] {
        let plan = source
            .compile_in(
                zone.clone(),
                Policy {
                    gap: Gap::Skip,
                    overlap,
                    ..PRE_TRANSITION
                },
            )
            .unwrap();
        assert_eq!(plan.matches(early, 2), expected, "{overlap:?}");
    }
}

#[test]
fn counted_page_exposes_a_gap_only_after_the_lookahead_charge() {
    let changes = [Transition {
        at: t("20250309T020000Z"),
        offset: 3600,
    }];
    let zone = Zone::new("Test", "gap", 0, &changes).unwrap();
    let window = t("20250307T000000Z")..t("20250311T000000Z");
    let first = t("20250307T023000Z");
    let policy = Policy {
        gap: Gap::Error,
        overlap: Overlap::Both,
        ..PRE_TRANSITION
    };
    for count in [2, 3] {
        let schedule = Schedule::parse(&format!(
            "DTSTART;TZID=Test:20250307T023000\nRRULE:FREQ=DAILY;COUNT={count}\nRDATE;TZID=Test:20250307T023000"
        )).unwrap();
        let plan = schedule.compile_in(zone.clone(), policy).unwrap();
        for work in 0..=5 {
            // A duplicate RDATE costs one debit, then two daily visits
            // suffice for a one-item page and its distinct lookahead.
            let page = plan.between(window.clone(), Limits { items: 1, work });
            if work < 3 {
                assert_eq!(page, Err(Error::BudgetExceeded));
            } else {
                assert_eq!(
                    page,
                    Ok(Page {
                        items: vec![first],
                        more: Some(first)
                    })
                );
            }
            // A two-item page needs a third visit only if COUNT permits it.
            let page = plan.between(window.clone(), Limits { items: 2, work });
            let expected = if work < 3 || (count == 3 && work == 3) {
                Err(Error::BudgetExceeded)
            } else if count == 3 {
                Err(Error::MissingTime)
            } else {
                Ok(Page {
                    items: vec![first, t("20250308T023000Z")],
                    more: None,
                })
            };
            assert_eq!(page, expected, "work={work} count={count}");
        }
    }
}

#[test]
fn known_empty_and_exhausted_have_distinct_work_requirements() {
    let before = t("20241231T235959Z");
    let seed = "DTSTART:20250101T000000Z\nEXDATE:20250101T000000Z";
    let explicit = Schedule::parse(seed).unwrap();
    assert_eq!(
        explicit.compile().unwrap().next(before, 0),
        Ok(Next::KnownEmpty)
    );

    let counted = Schedule::parse(&format!("{seed}\nRRULE:FREQ=DAILY;COUNT=1")).unwrap();
    let plan = counted.compile().unwrap();
    assert_eq!(plan.next(before, 0), Err(Error::BudgetExceeded));
    assert_eq!(plan.next(before, 100), Ok(Next::Exhausted));
}

#[test]
fn final_tick_and_cursor_validation_precede_collection() {
    let schedule = Schedule::parse("DTSTART:99991231T235959Z").unwrap();
    let plan = schedule.compile().unwrap();
    let prev = t("99991231T235958Z");
    let last = t("99991231T235959Z");
    assert_eq!(plan.next(prev, 1), Ok(Next::At(last)));
    assert_eq!(plan.matches(last, 1), Ok(true));
    assert_eq!(plan.next(last, 0), Ok(Next::Exhausted));
    let limits = Limits {
        work: 0,
        items: 65536,
    };
    assert_eq!(
        plan.resume(prev..last, prev, limits),
        Ok(Page {
            items: vec![],
            more: None
        })
    );
    let oversized = Limits {
        items: usize::MAX,
        ..limits
    };
    assert_eq!(
        plan.resume(prev..last, last, oversized),
        Err(Error::Invalid(Reason::Cursor))
    );
    assert_eq!(
        plan.resume(prev..last, prev, oversized),
        Err(Error::InputLimit)
    );
}

#[test]
fn tightened_lookahead_hides_gap_at_equality_until_resume() {
    let changes = [Transition {
        at: t("20240310T020000Z"),
        offset: 3600,
    }];
    let zone = Zone::new("Test", "audit", 0, &changes).unwrap();
    let schedule = Schedule::parse(
        "DTSTART;TZID=Test:20240310T000000\nRRULE:FREQ=HOURLY;COUNT=4\nRDATE;TZID=Test:20240310T010000,20240310T040000",
    ).unwrap();
    let plan = schedule
        .compile_in(
            zone,
            Policy {
                gap: Gap::Error,
                overlap: Overlap::Both,
                ..PRE_TRANSITION
            },
        )
        .unwrap();
    let midnight = t("20240310T000000Z");
    let window = midnight..t("20240311T000000Z");
    let limits = |work| Limits { items: 1, work };
    // Two additions, then midnight displaces 03:00 UTC. The duplicate
    // 01:00 costs one visit. The gap's earliest image equals the new
    // 01:00 cutoff, so no fifth debit or resolution is allowed.
    assert_eq!(
        plan.between(window.clone(), limits(3)),
        Err(Error::BudgetExceeded)
    );
    assert_eq!(
        plan.between(window.clone(), limits(4)),
        Ok(Page {
            items: vec![midnight],
            more: Some(midnight),
        })
    );
    // The cursor now excludes midnight. COUNT still visits it, but
    // the retained maximum stays at 03:00 and the gap becomes relevant.
    assert_eq!(
        plan.resume(window.clone(), midnight, limits(4)),
        Err(Error::BudgetExceeded)
    );
    assert_eq!(
        plan.resume(window, midnight, limits(5)),
        Err(Error::MissingTime)
    );
}

#[test]
fn counted_point_queries_charge_through_the_first_eligible_hit() {
    // BYSECOND disables the plain-grid shortcut. Both selected periods
    // begin on their candidate, as in the standalone collector check.
    let at = |second| t(&format!("20250101T0000{second:02}Z"));
    for count in [1, 2] {
        for extra in [None, Some(1), Some(2), Some(3), Some(4)] {
            for excluded in [None, Some(1), Some(2), Some(3), Some(4)] {
                let mut source = format!(
                    "DTSTART:{}\nRRULE:FREQ=SECONDLY;INTERVAL=2;BYSECOND=1,3;COUNT={count}",
                    at(1)
                );
                if let Some(x) = extra {
                    source.push_str(&format!("\nRDATE:{}", at(x)));
                }
                if let Some(x) = excluded {
                    source.push_str(&format!("\nEXDATE:{}", at(x)));
                }
                let schedule = Schedule::parse(&source).unwrap();
                let plan = schedule.compile().unwrap();
                for cursor in 0..=4 {
                    for point in [false, true] {
                        let window = if point {
                            cursor..cursor + 1
                        } else {
                            cursor + 1..5
                        };
                        let mut due = extra.filter(|x| window.contains(x) && Some(*x) != excluded);
                        let mut cost = usize::from(due.is_some());
                        for tick in [1, 3].into_iter().take(count) {
                            if tick >= due.unwrap_or(window.end) {
                                break;
                            }
                            cost += 1;
                            if window.contains(&tick) && Some(tick) != excluded {
                                due = Some(tick);
                            }
                        }
                        for work in 0..=3 {
                            let result = if work < cost {
                                Err(Error::BudgetExceeded)
                            } else {
                                Ok(due.map(at))
                            };
                            if point {
                                assert_eq!(
                                    plan.matches(at(cursor), work),
                                    result.map(|x| x.is_some()),
                                    "{source} cursor={cursor} work={work}"
                                );
                            } else {
                                assert_eq!(
                                    plan.next(at(cursor), work),
                                    result.map(|x| x.map_or(Next::Exhausted, Next::At)),
                                    "{source} cursor={cursor} work={work}"
                                );
                            }
                        }
                    }
                }
            }
        }
    }
}

#[test]
fn interleaved_fold_successors_charge_per_local_group() {
    // Two local starts in the repeated interval give four UTC instants.
    // A page containing the later image of the first start still needs
    // the second local group to rule out an earlier successor.
    for width in [2, 1800, 3600, 86399] {
        let changes = [Transition {
            at: instant(0),
            offset: 0,
        }];
        let zone = Zone::new("Test", "1", width, &changes).unwrap();
        let gap = i64::from(width);
        let step = gap - 1;
        for count in [1, 2] {
            let source = format!(
                "DTSTART;TZID=Test:{}\nRRULE:FREQ=SECONDLY;INTERVAL={step};COUNT={count}",
                label(0)
            );
            let schedule = Schedule::parse(&source).unwrap();
            let plan = schedule.compile_in(zone.clone(), LITERAL_CLOCK).unwrap();
            let ordered: &[i64] = if count == 1 {
                &[-gap, 0]
            } else {
                &[-gap, -1, 0, step]
            };
            for cursor in [-gap - 1, -gap, -1, 0, step] {
                let cost = if cursor < -gap { 1 } else { count };
                let expected = ordered
                    .iter()
                    .find(|&&x| x > cursor)
                    .map_or(Next::Exhausted, |&x| Next::At(instant(x)));
                assert_eq!(
                    plan.next(instant(cursor), cost - 1),
                    Err(Error::BudgetExceeded)
                );
                assert_eq!(plan.next(instant(cursor), cost), Ok(expected));
            }
        }
    }
}

#[test]
fn gap_count_two_distinguishes_skips_duplicates_and_reordering() {
    // At 00:00 UTC, local time jumps to 01:00. The second nominal
    // tick is 00:15, with backward image -2700 and forward image 900.
    let changes = [Transition {
        at: instant(0),
        offset: 3600,
    }];
    let zone = Zone::new("Test", "1", 0, &changes).unwrap();
    for step in [2700, 3600, 4500] {
        let seed = 900 - step;
        let source = format!(
            "DTSTART;TZID=Test:{}\nRRULE:FREQ=SECONDLY;INTERVAL={step};COUNT=2",
            label(seed)
        );
        let schedule = Schedule::parse(&source).unwrap();
        for (gap, second) in [
            (Gap::Skip, Some(step - 2700)),
            (Gap::ShiftBackward, Some(-2700)),
            (Gap::ShiftForward, Some(900)),
            (Gap::Transition, Some(0)),
            (Gap::Error, None),
        ] {
            let plan = schedule
                .compile_in(
                    zone.clone(),
                    Policy {
                        gap,
                        overlap: Overlap::Both,
                        ..PRE_TRANSITION
                    },
                )
                .unwrap();
            for cursor in [-3601, -2701, -2700, seed, 0, 900, 1800] {
                let (work, expected) = if cursor < seed && step >= 3600 {
                    // The entire image envelope starts at or after the retained seed.
                    (1, Ok(Next::At(instant(seed))))
                } else if let Some(t) = second {
                    let cost = if gap == Gap::Skip && cursor >= seed {
                        3
                    } else {
                        2
                    };
                    let next = [seed, t]
                        .into_iter()
                        .filter(|x| *x > cursor)
                        .min()
                        .map_or(Next::Exhausted, |x| Next::At(instant(x)));
                    (cost, Ok(next))
                } else {
                    (2, Err(Error::MissingTime))
                };
                assert_eq!(
                    plan.next(instant(cursor), work - 1),
                    Err(Error::BudgetExceeded),
                    "{gap:?} {step} {cursor}"
                );
                assert_eq!(
                    plan.next(instant(cursor), work),
                    expected,
                    "{gap:?} {step} {cursor}"
                );
            }
            assert_eq!(plan.next(t("99991231T235959Z"), 0), Ok(Next::Exhausted));
        }
    }
}

#[test]
fn until_splits_utc_images_but_civil_midnight_keeps_both() {
    let early = t("20241231T230000Z");
    let late = t("20250101T000000Z");
    let extra = t("20250103T000000Z");
    let changes = [Transition {
        at: late,
        offset: 0,
    }];
    let zone = Zone::new("Test", "1", 3600, &changes).unwrap();
    let window = early..t("20250104T000000Z");
    for (start, bound, addition, both) in [
        (
            ";TZID=Test:20250101T000000",
            "20241231T230000Z",
            ";TZID=Test:20250103T000000",
            false,
        ),
        (
            ";TZID=Test:20250101T000000",
            "20241231T235959Z",
            ";TZID=Test:20250103T000000",
            false,
        ),
        (
            ";TZID=Test:20250101T000000",
            "20250101T000000Z",
            ";TZID=Test:20250103T000000",
            true,
        ),
        (
            ":20250101T000000",
            "20250101T000000",
            ":20250103T000000",
            true,
        ),
        (
            ";VALUE=DATE:20250101",
            "20250101",
            ";VALUE=DATE:20250103",
            true,
        ),
    ] {
        let fragment = format!("DTSTART{start}\nRRULE:FREQ=DAILY;UNTIL={bound}\nRDATE{addition}");
        let s = Schedule::parse(&fragment).unwrap();
        let p = s.compile_in(zone.clone(), LITERAL_CLOCK).unwrap();
        let expected = if both {
            vec![early, late, extra]
        } else {
            vec![early, extra]
        };
        let all = p.between(window.clone(), Limits::default()).unwrap();
        assert_eq!(all.items, expected, "{fragment}");
        assert_eq!(p.matches(late, 10), Ok(both));
        assert_eq!(p.next(early, 2), Ok(Next::At(expected[1])));
        if bound.ends_with('Z') {
            let last = t(bound);
            assert_eq!(p.next(last, 0), Err(Error::BudgetExceeded));
            assert_eq!(p.next(last, 1), Ok(Next::At(extra)));
        }
        let excluded = Schedule::parse(&format!("{fragment}\nEXDATE{addition}")).unwrap();
        let plan = excluded.compile_in(zone.clone(), LITERAL_CLOCK).unwrap();
        assert_eq!(plan.next(late, 10), Ok(Next::Exhausted));
    }
}

#[test]
fn distant_fixed_grids_keep_seed_phase_across_the_civil_era() {
    // Midnight on day zero is Monday. A seed later that day exercises
    // a clipped first week for every other week start.
    let seed = t("00010101T235959Z");
    let end = t("99991231T235959Z");
    let span = end.unix_seconds() - seed.unix_seconds();
    for (frequency, width) in [
        ("SECONDLY", 1),
        ("MINUTELY", 60),
        ("HOURLY", 3600),
        ("DAILY", 86400),
        ("WEEKLY", 604800),
    ] {
        for interval in [1, 37, 2147483647] {
            let stride = interval * width;
            let rank = span / stride;
            let last = seed.unix_seconds() + rank * stride;
            for wkst in ["MO", "TU", "WE", "TH", "FR", "SA", "SU"] {
                let source = format!(
                    "DTSTART:{seed}\nRRULE:FREQ={frequency};INTERVAL={interval};WKST={wkst}"
                );
                let schedule = Schedule::parse(&source).unwrap();
                let plan = schedule.compile().unwrap();
                assert_eq!(
                    plan.next(instant(last - 1), 1),
                    Ok(Next::At(instant(last))),
                    "{source}"
                );
                assert_eq!(plan.matches(instant(last), 1), Ok(true), "{source}");
                assert_eq!(plan.next(instant(last), 1), Ok(Next::Exhausted), "{source}");
                if rank > 0 {
                    assert_eq!(
                        plan.next(instant(last - stride), 1),
                        Ok(Next::At(instant(last))),
                        "{source}"
                    );
                }
            }
        }
    }
}

#[test]
fn distant_exclusion_debits_retry_only_while_count_remains() {
    // Unix second 2,000,000,001 is excluded after a direct seek.
    for (count, retries) in [(2000000002, false), (2000000003, true)] {
        let fragment = format!(
            "DTSTART:19700101T000000Z\nRRULE:FREQ=SECONDLY;COUNT={count}\nEXDATE:20330518T033321Z"
        );
        let schedule = Schedule::parse(&fragment).unwrap();
        let plan = schedule.compile().unwrap();
        let cursor = instant(2000000000);
        assert_eq!(plan.next(cursor, 0), Err(Error::BudgetExceeded));
        if retries {
            assert_eq!(plan.next(cursor, 1), Err(Error::BudgetExceeded));
            assert_eq!(plan.next(cursor, 2), Ok(Next::At(instant(2000000002))));
        } else {
            assert_eq!(plan.next(cursor, 1), Ok(Next::Exhausted));
        }
        assert_eq!(plan.next(instant(2000000002), 0), Ok(Next::Exhausted));
    }
}

#[test]
fn clock_periods_charge_filtered_days_before_count_exhaustion() {
    let monday = t("20240101T000000Z");
    let wednesday = t("20240103T000000Z");
    let friday = t("20240105T000000Z");
    // Visit one complete period per day. In the SECONDLY case BYSECOND
    // filters the current second. In the other cases it expands the period.
    // Position 1 leaves one hit in either case. The excluded Monday still
    // consumes COUNT and the empty Tuesday still costs a period visit.
    for (freq, interval) in [
        ("SECONDLY", 86400),
        ("MINUTELY", 1440),
        ("HOURLY", 24),
        ("DAILY", 1),
    ] {
        let source = format!(
            "DTSTART:{monday}\nRRULE:FREQ={freq};INTERVAL={interval};COUNT=2;BYDAY=MO,WE,FR;BYSECOND=10,0;BYSETPOS=1\nEXDATE:{monday}"
        );
        let schedule = Schedule::parse(&source).unwrap();
        let p = schedule.compile().unwrap();
        assert_eq!(p.next(monday, 2), Err(Error::BudgetExceeded), "{freq}");
        assert_eq!(p.next(monday, 3), Ok(Next::At(wednesday)), "{freq}");
        assert_eq!(p.next(wednesday, 3), Ok(Next::Exhausted), "{freq}");
        assert_eq!(p.matches(friday, 3), Ok(false), "{freq}");
        // Two identical late additions cost one preload. The earlier
        // Wednesday result displaces that addition for a strict next.
        let added = Schedule::parse(&format!("{source}\nRDATE:{friday},{friday}")).unwrap();
        let plan = added.compile().unwrap();
        assert_eq!(plan.next(monday, 3), Err(Error::BudgetExceeded), "{freq}");
        assert_eq!(plan.next(monday, 4), Ok(Next::At(wednesday)), "{freq}");
        assert_eq!(plan.next(wednesday, 4), Ok(Next::At(friday)), "{freq}");
        let limits = Limits { items: 1, work: 4 };
        let range = monday..t("20240106T000000Z");
        let page = plan.between(range.clone(), limits).unwrap();
        assert_eq!(page.items, [wednesday]);
        assert_eq!(page.more, Some(wednesday));
        let last = plan.resume(range, wednesday, limits).unwrap();
        assert_eq!(last.items, [friday]);
        assert_eq!(last.more, None);
        for work in [2, 3] {
            let page = p.between(monday..friday, Limits { items: 1, work });
            if work == 2 {
                assert_eq!(page, Err(Error::BudgetExceeded), "{freq}");
            } else {
                assert_eq!(
                    page,
                    Ok(Page {
                        items: vec![wednesday],
                        more: None
                    }),
                    "{freq}"
                );
            }
        }
    }
}

#[test]
fn filtered_and_expanded_seconds_agree_with_different_visit_costs() {
    let start = t("00010101T000000Z");
    let second = t("00010101T000002Z");
    let extra = t("00010101T000003Z");
    for count in [1, 2] {
        for exclude in [false, true] {
            for add in [false, true] {
                let expected = if count == 2 && !exclude {
                    Next::At(second)
                } else if add {
                    Next::At(extra)
                } else {
                    Next::Exhausted
                };
                for (freq, visits) in [("SECONDLY", 3), ("MINUTELY", 2)] {
                    let mut source =
                        format!("DTSTART:{start}\nRRULE:FREQ={freq};COUNT={count};BYSECOND=2,0");
                    if exclude {
                        source.push_str(&format!("\nEXDATE:{second}"));
                    }
                    if add {
                        source.push_str(&format!("\nRDATE:{extra}"));
                    }
                    let schedule = Schedule::parse(&source).unwrap();
                    let plan = schedule.compile().unwrap();
                    let cost = usize::from(add) + if count == 1 { 1 } else { visits };
                    assert_eq!(
                        plan.next(start, cost - 1),
                        Err(Error::BudgetExceeded),
                        "{source}"
                    );
                    assert_eq!(plan.next(start, cost).as_ref(), Ok(&expected), "{source}");
                }
            }
        }
    }
}

#[test]
fn explicit_dates_distinguish_global_cancellation_from_empty_suffix() {
    let ticks = [
        t("00010101T000000Z"),
        t("19700101T000000Z"),
        t("99991231T235959Z"),
    ];
    for seed in ticks {
        for add in ticks {
            for remove in ticks {
                let s = Schedule::parse(&format!("DTSTART:{seed}\nRDATE:{add}\nEXDATE:{remove}"))
                    .unwrap();
                let plan = s.compile().unwrap();
                let kept: Vec<_> = ticks
                    .into_iter()
                    .filter(|&x| (x == seed || x == add) && x != remove)
                    .collect();
                for after in ticks {
                    for work in [0, 1, usize::MAX] {
                        let answer = match kept.iter().find(|&&x| x > after) {
                            None if kept.is_empty() => Ok(Next::KnownEmpty),
                            None => Ok(Next::Exhausted),
                            Some(_) if work == 0 => Err(Error::BudgetExceeded),
                            Some(&x) => Ok(Next::At(x)),
                        };
                        assert_eq!(
                            plan.next(after, work),
                            answer,
                            "{} after {after} work {work}",
                            s.source()
                        );
                    }
                }
            }
        }
    }
}

#[test]
fn explicit_projection_excludes_instants_across_transitions() {
    let change = [Transition {
        at: t("20241103T060000Z"),
        offset: -5 * 3600,
    }];
    let zone = Zone::new("Test", "audit", -4 * 3600, &change).unwrap();
    let early = t("20241103T053000Z");
    let late = t("20241103T063000Z");
    let before = t("20241103T052959Z");
    for (removed, cancelled) in [("013000", true), ("013001", false)] {
        let s = Schedule::parse(&format!("DTSTART;TZID=Test:20241103T013000\nRDATE;TZID=Test:20241103T013000\nEXDATE;TZID=Test:20241103T{removed}")).unwrap();
        let plan = s.compile_in(zone.clone(), LITERAL_CLOCK).unwrap();
        if cancelled {
            assert_eq!(plan.next(before, 0), Ok(Next::KnownEmpty));
            assert!(!plan.matches(early, 0).unwrap());
            assert!(!plan.matches(late, 0).unwrap());
        } else {
            assert_eq!(plan.next(before, 1), Ok(Next::At(early)));
            assert_eq!(plan.next(early, 0), Err(Error::BudgetExceeded));
            assert_eq!(plan.next(early, 1), Ok(Next::At(late)));
            assert_eq!(plan.next(late, 0), Ok(Next::Exhausted));
        }
    }

    // Under pre-transition resolution, 02:30 in the gap and the real
    // 03:30 have the same UTC image. Removing labels first would miss it.
    let change = [Transition {
        at: t("20240310T070000Z"),
        offset: -4 * 3600,
    }];
    let zone = Zone::new("Test", "audit", -5 * 3600, &change).unwrap();
    let s = Schedule::parse("DTSTART;TZID=Test:20240310T033000\nEXDATE;TZID=Test:20240310T023000")
        .unwrap();
    let before = t("20240310T070000Z");
    assert_eq!(
        s.compile_in(zone.clone(), PRE_TRANSITION)
            .unwrap()
            .next(before, 0),
        Ok(Next::KnownEmpty)
    );
    assert_eq!(
        s.compile_in(zone, LITERAL_CLOCK).unwrap().next(before, 1),
        Ok(Next::At(t("20240310T073000Z")))
    );
}

#[test]
fn literal_explicit_compilation_matches_forward_clock_across_changes() {
    // Invert by walking UTC seconds, independently of the local search key.
    let changes = [
        Transition {
            at: instant(0),
            offset: 1800,
        },
        Transition {
            at: instant(172800),
            offset: -3600,
        },
        Transition {
            at: instant(345600),
            offset: 0,
        },
    ];
    let zone = Zone::new("Test", "matrix", 0, &changes).unwrap();
    let labels = [
        -1, 0, 1799, 1800, 169199, 169200, 174599, 174600, 341999, 342000, 345599, 345600,
    ];
    let projected: Vec<_> = (-1..=345600)
        .filter_map(|u| {
            let local = u + match u {
                ..0 => 0,
                0..172800 => 1800,
                172800..345600 => -3600,
                _ => 0,
            };
            labels.contains(&local).then_some((instant(u), local))
        })
        .collect();
    for seed in labels {
        for add in labels {
            for remove in labels {
                let input = format!(
                    "DTSTART;TZID=Test:{}\nRDATE;TZID=Test:{}\nEXDATE;TZID=Test:{}",
                    label(seed),
                    label(add),
                    label(remove)
                );
                let schedule = Schedule::parse(&input).unwrap();
                let plan = schedule.compile_in(zone.clone(), LITERAL_CLOCK).unwrap();
                let hits: Vec<_> = projected
                    .iter()
                    .filter_map(|&(u, l)| ((l == seed || l == add) && l != remove).then_some(u))
                    .collect();
                let before = instant(-2);
                assert_eq!(
                    plan.between(before..instant(345601), Limits::default())
                        .unwrap()
                        .items,
                    hits,
                    "{input}"
                );
                for cursor in core::iter::once(before).chain(hits.iter().copied()) {
                    let next = hits.iter().find(|&&u| u > cursor);
                    let expected = match next {
                        Some(&u) => Next::At(u),
                        None if hits.is_empty() => Next::KnownEmpty,
                        None => Next::Exhausted,
                    };
                    assert_eq!(
                        plan.next(cursor, usize::from(next.is_some())),
                        Ok(expected),
                        "{input}"
                    );
                    if next.is_some() {
                        assert_eq!(plan.next(cursor, 0), Err(Error::BudgetExceeded));
                    }
                }
            }
        }
    }
}

#[test]
fn literal_compilation_rejects_out_of_range_even_when_cancelled() {
    for (edge, offset) in [("00010101T000000", 1), ("99991231T235959", -1)] {
        let zone = Zone::new("Test", "edge", offset, &[]).unwrap();
        let safe = "DTSTART;TZID=Test:19700101T000000";
        for source in [
            format!("{safe}\nEXDATE;TZID=Test:{edge}"),
            format!("{safe}\nRDATE;TZID=Test:{edge}"),
            format!("DTSTART;TZID=Test:{edge}\nEXDATE;TZID=Test:{edge}"),
        ] {
            let schedule = Schedule::parse(&source).unwrap();
            assert_eq!(
                schedule
                    .compile_in(zone.clone(), LITERAL_CLOCK)
                    .unwrap_err(),
                Error::OutOfRange,
                "{source}"
            );
        }
    }
}

#[test]
fn daily_count_uses_local_rank_across_multiple_transitions() {
    const DAY: i64 = 86400;
    let changes = [2, 4, 6, 8].map(|day| Transition {
        at: instant(day * DAY),
        offset: if day % 4 == 2 { 1800 } else { 0 },
    });
    let zone = Zone::new("Test", "rank", 0, &changes).unwrap();
    // Scan UTC forward. Midnight is missing on days 2 and 6, repeated
    // on days 4 and 8. A label's rank is independent of its image count.
    let mut by_day = [const { Vec::new() }; 13];
    for u in 0..=12 * DAY {
        let offset = if (2 * DAY..4 * DAY).contains(&u) || (6 * DAY..8 * DAY).contains(&u) {
            1800
        } else {
            0
        };
        let local = u + offset;
        if local % DAY == 0 {
            by_day[(local / DAY) as usize].push(instant(u));
        }
    }
    let eligible: Vec<_> = (0..by_day.len())
        .filter(|&i| !by_day[i].is_empty())
        .collect();
    let window = instant(-DAY)..instant(13 * DAY);
    for count in 1..=eligible.len() {
        let visits = eligible[count - 1] + 1;
        for add in [2, 4, 8, 12] {
            for remove in [0, 4, 6, 8, 12] {
                let input = format!(
                    "DTSTART;TZID=Test:19700101T000000\nRRULE:FREQ=DAILY;COUNT={count}\nRDATE;TZID=Test:{}\nEXDATE;TZID=Test:{}",
                    label(add as i64*DAY),label(remove as i64*DAY)
                );
                let schedule = Schedule::parse(&input).unwrap();
                let plan = schedule.compile_in(zone.clone(), LITERAL_CLOCK).unwrap();
                let expected: Vec<_> = by_day
                    .iter()
                    .enumerate()
                    .filter(|(i, _)| *i != remove && (*i == add || eligible[..count].contains(i)))
                    .flat_map(|(_, xs)| xs.iter().copied())
                    .collect();
                let work = visits + if add == remove { 0 } else { by_day[add].len() };
                let query = |work| plan.between(window.clone(), Limits { work, items: 64 });
                assert_eq!(query(work - 1), Err(Error::BudgetExceeded), "{input}");
                let page = query(work).unwrap();
                assert_eq!(page.items, expected, "{input}");
                assert_eq!(page.more, None);
                let mut cursor = window.start;
                for hit in expected {
                    assert_eq!(plan.next(cursor, work), Ok(Next::At(hit)), "{input}");
                    cursor = hit;
                }
                assert_eq!(plan.next(cursor, work), Ok(Next::Exhausted), "{input}");
            }
        }
    }
}

#[test]
fn counted_civil_failure_depends_on_quota_lookahead_and_preload() {
    let changes = [Transition {
        at: t("99991231T233000Z"),
        offset: -3600,
    }];
    let zone = Zone::new("Test", "edge", 0, &changes).unwrap();
    let first = t("99991229T231500Z");
    let second = t("99991230T231500Z");
    let window = first..t("99991231T235959Z");
    // The third label maps to both 23:15 on the last day and 00:15
    // outside the civil era. It fails only if the whole pair is visited.
    for count in [2, 3] {
        for items in [1, 2] {
            for exclude in [false, true] {
                for duplicate in [false, true] {
                    let mut source = format!(
                        "DTSTART;TZID=Test:99991229T231500\nRRULE:FREQ=DAILY;COUNT={count}"
                    );
                    if exclude {
                        source.push_str("\nEXDATE;TZID=Test:99991229T231500");
                    }
                    if duplicate {
                        source.push_str("\nRDATE;TZID=Test:99991230T231500,99991230T231500");
                    }
                    let schedule = Schedule::parse(&source).unwrap();
                    let plan = schedule.compile_in(zone.clone(), LITERAL_CLOCK).unwrap();
                    let filled = items == 1 && !exclude;
                    let fault = count == 3 && !filled;
                    // A preloaded second hit can fill lookahead as soon as
                    // the first is inserted. Its own period starts at 00:00,
                    // so entering that period still costs a visit.
                    let cost = usize::from(duplicate) + 2 + usize::from(fault);
                    for work in 0..=5 {
                        let result = plan.between(window.clone(), Limits { items, work });
                        let expected = if work < cost {
                            Err(Error::BudgetExceeded)
                        } else if fault {
                            Err(Error::OutOfRange)
                        } else {
                            Ok(Page {
                                items: if exclude {
                                    vec![second]
                                } else if filled {
                                    vec![first]
                                } else {
                                    vec![first, second]
                                },
                                more: filled.then_some(first),
                            })
                        };
                        assert_eq!(result, expected, "{source} items={items} work={work}");
                    }
                }
            }
        }
    }
}

#[test]
fn counted_policy_and_civil_faults_follow_first_funded_visit() {
    let changes = [
        Transition {
            at: t("99991229T233000Z"),
            offset: 1800,
        },
        Transition {
            at: t("99991231T233000Z"),
            offset: -3600,
        },
    ];
    let zone = Zone::new("Test", "end", 0, &changes).unwrap();
    let seed = t("99991228T234500Z");
    let window = seed..t("99991231T235959Z");
    for count in [3, 4] {
        let s = Schedule::parse(&format!(
            "DTSTART;TZID=Test:99991228T234500\nRRULE:FREQ=DAILY;COUNT={count}\nEXDATE;TZID=Test:99991230T234500\nRDATE;TZID=Test:99991228T234500"
        )).unwrap();
        for gap in [
            Gap::Skip,
            Gap::ShiftBackward,
            Gap::ShiftForward,
            Gap::Transition,
            Gap::Error,
        ] {
            for overlap in [
                Overlap::Earlier,
                Overlap::Later,
                Overlap::Both,
                Overlap::Skip,
                Overlap::Error,
            ] {
                let policy = Policy {
                    gap,
                    overlap,
                    ..PRE_TRANSITION
                };
                let p = s.compile_in(zone.clone(), policy).unwrap();
                // The duplicate seed costs one preload. The excluded
                // third day still consumes COUNT. A skipped gap does not.
                let reaches_fold = count == 4 || gap == Gap::Skip;
                let mut hits = vec![seed];
                match gap {
                    Gap::ShiftBackward => hits.push(t("99991229T231500Z")),
                    Gap::ShiftForward => hits.push(t("99991229T234500Z")),
                    Gap::Transition => hits.push(t("99991229T233000Z")),
                    _ => (),
                }
                let (visits, fault) = if gap == Gap::Error {
                    (2, Some(Error::MissingTime))
                } else if !reaches_fold {
                    (3, None)
                } else {
                    // The later image lands in year 10000. Both must
                    // validate the full pair before clipping to the window.
                    (
                        4,
                        match overlap {
                            Overlap::Earlier => {
                                hits.push(t("99991231T231500Z"));
                                None
                            }
                            Overlap::Skip => None,
                            Overlap::Error => Some(Error::RepeatedTime),
                            Overlap::Later | Overlap::Both => Some(Error::OutOfRange),
                        },
                    )
                };
                for work in 0..=6 {
                    let expected = if work < 1 + visits {
                        Err(Error::BudgetExceeded)
                    } else if let Some(e) = fault.clone() {
                        Err(e)
                    } else {
                        Ok(Page {
                            items: hits.clone(),
                            more: None,
                        })
                    };
                    assert_eq!(
                        p.between(window.clone(), Limits { items: 8, work }),
                        expected,
                        "{count} {policy:?} work={work}"
                    );
                }
            }
        }
    }
}

#[test]
fn utc_until_seeks_into_overlap_before_charging_rule_work() {
    let change = [Transition {
        at: t("20250104T020000Z"),
        offset: 0,
    }];
    let zone = Zone::new("Test", "until", 3600, &change).unwrap();
    let early = t("20250104T011500Z");
    let late = t("20250104T021500Z");
    let extra = t("20250105T021500Z");
    let end = t("20250106T000000Z");
    let bounds = [
        early.unix_seconds() - 1,
        early.unix_seconds(),
        late.unix_seconds() - 1,
        late.unix_seconds(),
    ];
    for last in bounds.map(instant) {
        for lo in bounds.map(instant) {
            for overlap in [
                Overlap::Earlier,
                Overlap::Later,
                Overlap::Both,
                Overlap::Skip,
                Overlap::Error,
            ] {
                for excluded in [false, true] {
                    let mut input = format!("DTSTART;TZID=Test:00010102T021500\nRRULE:FREQ=DAILY;UNTIL={last}\nRDATE;TZID=Test:20250105T021500");
                    if excluded {
                        input.push_str("\nEXDATE;TZID=Test:20250105T021500");
                    }
                    let s = Schedule::parse(&input).unwrap();
                    let plan = s
                        .compile_in(
                            zone.clone(),
                            Policy {
                                gap: Gap::Error,
                                overlap,
                                ..PRE_TRANSITION
                            },
                        )
                        .unwrap();
                    // The UTC seek key is in January 4. The period starts
                    // before both images even when UNTIL hides the pair.
                    let cost = usize::from(!excluded) + usize::from(lo <= last);
                    let reject =
                        overlap == Overlap::Error && lo <= last && early <= last && lo <= late;
                    let mut expected = Vec::new();
                    if matches!(overlap, Overlap::Earlier | Overlap::Both)
                        && lo <= early
                        && early <= last
                    {
                        expected.push(early);
                    }
                    if matches!(overlap, Overlap::Later | Overlap::Both)
                        && lo <= late
                        && late <= last
                    {
                        expected.push(late);
                    }
                    if !excluded {
                        expected.push(extra);
                    }
                    for work in 0..=3 {
                        let answer = if work < cost {
                            Err(Error::BudgetExceeded)
                        } else if reject {
                            Err(Error::RepeatedTime)
                        } else {
                            Ok(Page {
                                items: expected.clone(),
                                more: None,
                            })
                        };
                        assert_eq!(
                            plan.between(lo..end, Limits { items: 4, work }),
                            answer,
                            "{input} {overlap:?} {lo} work={work}"
                        );
                    }
                }
            }
        }
    }
}

#[test]
fn clipped_first_week_stops_before_debit_at_negative_offset_boundary() {
    let zone = Zone::new("Test", "first-week", -3600, &[]).unwrap();
    let first = t("00010101T010000Z");
    for wkst in ["MO", "TU", "WE", "TH", "FR", "SA", "SU"] {
        let schedule = Schedule::parse(&format!(
            "DTSTART;TZID=Test:00010101T000000\nRRULE:FREQ=WEEKLY;WKST={wkst};COUNT=1"
        ))
        .unwrap();
        let plan = schedule.compile_in(zone.clone(), LITERAL_CLOCK).unwrap();
        // The guard is max(0, start) - maxOffset. Equality with the
        // exclusive upper bound stops before even the first period debit.
        assert_eq!(plan.matches(t("00010101T005959Z"), 0), Ok(false), "{wkst}");
        assert_eq!(plan.matches(first, 0), Err(Error::BudgetExceeded), "{wkst}");
        assert_eq!(plan.matches(first, 1), Ok(true), "{wkst}");
    }
}

#[test]
fn distant_period_guard_stops_at_equality_across_frequencies() {
    let zone = Zone::new("Test", "fixed", 3600, &[]).unwrap();
    let seed = t("19991231T230000Z");
    // Local 2000-01-01 is Saturday. A 28-year span ends on another
    // Saturday and fits the signed RFC interval even in seconds.
    let target = t("20271231T230000Z");
    let seconds = target.unix_seconds() - seed.unix_seconds();
    for (freq, interval) in [
        ("SECONDLY", seconds),
        ("MINUTELY", seconds / 60),
        ("HOURLY", seconds / 3600),
        ("DAILY", seconds / 86400),
        ("WEEKLY", seconds / 604800),
        ("MONTHLY", 28 * 12),
        ("YEARLY", 28),
    ] {
        let source = format!("DTSTART;TZID=Test:20000101T000000\nRRULE:FREQ={freq};INTERVAL={interval};WKST=SA;COUNT=2\nEXDATE;TZID=Test:20000101T000000");
        let s = Schedule::parse(&source).unwrap();
        let plan = s.compile_in(zone.clone(), LITERAL_CLOCK).unwrap();
        let query = |end, work| plan.between(seed..end, Limits { items: 1, work });
        assert_eq!(query(target, 0), Err(Error::BudgetExceeded), "{freq}");
        assert!(query(target, 1).unwrap().items.is_empty(), "{freq}");
        let later = instant(target.unix_seconds() + 1);
        assert_eq!(query(later, 1), Err(Error::BudgetExceeded), "{freq}");
        assert_eq!(query(later, 2).unwrap().items, [target], "{freq}");
    }
}

#[test]
fn ranked_count_matches_zero_offset_traversal_at_civil_edges() {
    let zone = Zone::new("Test", "1", 0, &[]).unwrap();
    let end = t("99991231T235959Z");
    for freq in ["SECONDLY", "MINUTELY", "HOURLY", "DAILY", "WEEKLY"] {
        for wkst in ["MO", "TU", "WE", "TH", "FR", "SA", "SU"] {
            for seed in [t("00010101T000000Z"), t("99991226T090000Z")] {
                for interval in [1, 2] {
                    let rule = format!("RRULE:FREQ={freq};WKST={wkst};INTERVAL={interval};COUNT=4");
                    let utc = Schedule::parse(&format!("DTSTART:{seed}\n{rule}")).unwrap();
                    let local = Schedule::parse(&format!(
                        "DTSTART;TZID=Test:{}\n{rule}",
                        label(seed.unix_seconds())
                    ))
                    .unwrap();
                    let ranked = utc.compile().unwrap();
                    let ordinary = local.compile_in(zone.clone(), LITERAL_CLOCK).unwrap();
                    for work in 0..=4 {
                        // The ordinary path pays for the seed that UTC skips after it.
                        let case = format!("{seed} {rule} work={work}");
                        assert_eq!(
                            ranked.next(seed, work),
                            ordinary.next(seed, work + 1),
                            "{case}"
                        );
                        let after = instant(seed.unix_seconds() + 1);
                        assert_eq!(
                            ranked.matches(after, work),
                            ordinary.matches(after, work + 1),
                            "{case}"
                        );
                        assert_eq!(
                            ranked.resume(seed..end, seed, Limits { items: 2, work }),
                            ordinary.resume(
                                seed..end,
                                seed,
                                Limits {
                                    items: 2,
                                    work: work + 1
                                }
                            ),
                            "{case}"
                        );
                        for skip in [0, 1] {
                            let lo = instant(seed.unix_seconds() + skip);
                            assert_eq!(
                                ranked.between(lo..end, Limits { items: 2, work }),
                                ordinary.between(
                                    lo..end,
                                    Limits {
                                        items: 2,
                                        work: work + skip as usize
                                    }
                                ),
                                "{case} skip={skip}"
                            );
                        }
                    }
                }
            }
        }
    }
}

#[test]
fn ranked_until_charges_later_additions_independently() {
    let seed = t("00010101T000000Z");
    for (freq, width) in [
        ("SECONDLY", 1_i64),
        ("MINUTELY", 60),
        ("HOURLY", 3600),
        ("DAILY", 86400),
        ("WEEKLY", 604800),
    ] {
        let at = |rank: i64| instant(seed.unix_seconds() + rank * width);
        let last = at(4);
        let extra = at(8);
        let source = format!(
            "DTSTART:{seed}\nRRULE:FREQ={freq};INTERVAL=2;WKST=SU;UNTIL={last}\nRDATE:{},{}\nEXDATE:{}",
            at(6), extra, at(6)
        );
        let schedule = Schedule::parse(&source).unwrap();
        let plan = schedule.compile().unwrap();
        // The inclusive last hit and the surviving addition each cost one.
        assert_eq!(plan.next(at(3), 1), Err(Error::BudgetExceeded), "{freq}");
        assert_eq!(plan.next(at(3), 2), Ok(Next::At(last)), "{freq}");
        assert_eq!(plan.next(last, 0), Err(Error::BudgetExceeded), "{freq}");
        assert_eq!(plan.next(last, 1), Ok(Next::At(extra)), "{freq}");
        assert_eq!(plan.next(extra, 0), Ok(Next::Exhausted), "{freq}");
        assert_eq!(plan.matches(at(6), 0), Ok(false), "{freq}");
        assert_eq!(plan.matches(extra, 1), Ok(true), "{freq}");
        let window = last..at(9);
        let page = plan
            .between(window.clone(), Limits { items: 1, work: 2 })
            .unwrap();
        assert_eq!(
            page,
            Page {
                items: vec![last],
                more: Some(last)
            },
            "{freq}"
        );
        let tail = plan
            .resume(window, last, Limits { items: 1, work: 1 })
            .unwrap();
        assert_eq!(
            tail,
            Page {
                items: vec![extra],
                more: None
            },
            "{freq}"
        );
    }
}

#[test]
fn open_ended_window_matches_inclusive_last_second() {
    // UTC epoch is the transition. Both explicit dates are outside the
    // affected labels so a rejection must originate in the query itself.
    let check = |open: &Plan, capped: &Plan, end: i64, policy: Policy| {
        let tick = instant(end - 1);
        for work in 0..=14 {
            assert_eq!(
                open.matches(tick, work),
                capped.matches(tick, work),
                "{tick} {policy:?} work={work}"
            );
        }
        for start in [-3601, -1, 0, end - 1] {
            for work in 0..=14 {
                let limits = Limits { items: 3, work };
                let window = instant(start)..instant(end);
                let actual = open.between(window.clone(), limits);
                let expected = capped.between(window.clone(), limits);
                assert_eq!(actual, expected, "{window:?} {policy:?} work={work}");
                if let Ok(Page {
                    more: Some(last), ..
                }) = actual
                {
                    assert_eq!(
                        open.resume(window.clone(), last, limits),
                        capped.resume(window.clone(), last, limits),
                        "{window:?} {policy:?} work={work}"
                    );
                }
            }
        }
    };
    for end in [1, 900, 901, 3601, 5401] {
        let until = format!(";UNTIL={}", instant(end - 1));
        let utc = "DTSTART:19691231T220000Z\nRDATE:19700101T013000Z\nEXDATE:19691231T230000Z\nRRULE:FREQ=MINUTELY;INTERVAL=15";
        let open = Schedule::parse(utc).unwrap();
        let capped = Schedule::parse(&format!("{utc}{until}")).unwrap();
        check(
            &open.compile().unwrap(),
            &capped.compile().unwrap(),
            end,
            PRE_TRANSITION,
        );
        let local = "DTSTART;TZID=Test:19691231T220000\nRDATE;TZID=Test:19700101T013000\nEXDATE;TZID=Test:19691231T230000\nRRULE:FREQ=MINUTELY;INTERVAL=15";
        let open = Schedule::parse(local).unwrap();
        let capped = Schedule::parse(&format!("{local}{until}")).unwrap();
        for (old, new) in [(0, 3600), (3600, 0)] {
            let changes = [Transition {
                at: instant(0),
                offset: new,
            }];
            let zone = Zone::new("Test", "1", old, &changes).unwrap();
            for gap in [
                Gap::Skip,
                Gap::ShiftForward,
                Gap::ShiftBackward,
                Gap::Transition,
                Gap::Error,
            ] {
                for overlap in [
                    Overlap::Earlier,
                    Overlap::Later,
                    Overlap::Both,
                    Overlap::Skip,
                    Overlap::Error,
                ] {
                    let policy = Policy {
                        gap,
                        overlap,
                        ..PRE_TRANSITION
                    };
                    check(
                        &open.compile_in(zone.clone(), policy).unwrap(),
                        &capped.compile_in(zone.clone(), policy).unwrap(),
                        end,
                        policy,
                    );
                }
            }
        }
    }
}

#[test]
fn civil_until_guards_midnight_before_policy_errors() {
    let reject = Policy {
        gap: Gap::Error,
        overlap: Overlap::Error,
        ..PRE_TRANSITION
    };
    for (old, new, fault) in [
        (0, 3600, Error::MissingTime),
        (3600, 0, Error::RepeatedTime),
    ] {
        let changes = [Transition {
            at: instant(0),
            offset: new,
        }];
        let zone = Zone::new("Test", "1", old, &changes).unwrap();
        for (param, time) in [("", "T000000"), (";VALUE=DATE", "")] {
            for (until, included) in [("19691231", false), ("19700101", true)] {
                let source = format!("DTSTART{param}:00010102{time}\nRRULE:FREQ=DAILY;UNTIL={until}{time}\nRDATE{param}:19700103{time}");
                let schedule = Schedule::parse(&source).unwrap();
                // At +01:00 the first civil midnight projects into year zero.
                if old > 0 {
                    let first_day =
                        Schedule::parse(&source.replace("00010102", "00010101")).unwrap();
                    assert_eq!(
                        first_day.compile_in(zone.clone(), reject).unwrap_err(),
                        Error::OutOfRange
                    );
                }
                let plan = schedule.compile_in(zone.clone(), reject).unwrap();
                // The addition is preloaded even after UNTIL. Only an inclusive
                // bound permits charging and resolving the transition label.
                let extra = instant(2 * 86400 - i64::from(new));
                for work in 0..=3 {
                    let expected = if work == 0 || (included && work == 1) {
                        Err(Error::BudgetExceeded)
                    } else if included {
                        Err(fault.clone())
                    } else {
                        Ok(Next::At(extra))
                    };
                    assert_eq!(
                        plan.next(instant(-1), work),
                        expected,
                        "{source} work={work} old={old}"
                    );
                }
                assert_eq!(plan.matches(extra, 1), Ok(true));
            }
        }
    }
}

#[test]
fn floating_secondly_seeks_to_last_transition_label() {
    for width in [1, 1800, 86399] {
        for (old, new) in [(width, 0), (0, width)] {
            let changes = [Transition {
                at: instant(0),
                offset: new as i32,
            }];
            let zone = Zone::new("Test", "1", old as i32, &changes).unwrap();
            for local in [0, width / 2, width - 1] {
                for included in [true, false] {
                    let last = local - i64::from(!included);
                    let source = format!(
                        "DTSTART:00010102T000000\nRRULE:FREQ=SECONDLY;UNTIL={}\nRDATE:{}",
                        label(last),
                        label(width + new)
                    );
                    let schedule = Schedule::parse(&source).unwrap();
                    for gap in [
                        Gap::ShiftBackward,
                        Gap::ShiftForward,
                        Gap::Skip,
                        Gap::Transition,
                        Gap::Error,
                    ] {
                        for overlap in [
                            Overlap::Earlier,
                            Overlap::Later,
                            Overlap::Both,
                            Overlap::Skip,
                            Overlap::Error,
                        ] {
                            let policy = Policy {
                                gap,
                                overlap,
                                ..PRE_TRANSITION
                            };
                            let plan = schedule.compile_in(zone.clone(), policy).unwrap();
                            let funded = if !included {
                                Ok(Next::At(instant(width)))
                            } else if new > old && gap == Gap::Error {
                                Err(Error::MissingTime)
                            } else if old > new && overlap == Overlap::Error {
                                Err(Error::RepeatedTime)
                            } else {
                                let hit = oracle(local, old, new, policy)
                                    .into_iter()
                                    .filter(|&t| t >= local)
                                    .min()
                                    .unwrap_or(width);
                                Ok(Next::At(instant(hit)))
                            };
                            for work in 0..=2 {
                                let result = plan.next(instant(local - 1), work);
                                if work < 1 + usize::from(included) {
                                    assert_eq!(result, Err(Error::BudgetExceeded));
                                } else {
                                    assert_eq!(
                                        result, funded,
                                        "{source} {policy:?} old={old} local={local}"
                                    );
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}

#[test]
fn floating_first_day_checks_every_affected_second() {
    let midnight = t("00010101T000000Z").unix_seconds();
    let at = midnight + 3600;
    let width = 1800;
    let extra = instant(at + width);
    for (old, new) in [(0, width), (width, 0)] {
        let changes = [Transition {
            at: instant(at),
            offset: new as i32,
        }];
        let zone = Zone::new("test", "1", old as i32, &changes).unwrap();
        for delta in 0..width {
            let local = at + delta;
            for included in [true, false] {
                let source = format!(
                    "DTSTART:00010101T003000\nRRULE:FREQ=SECONDLY;UNTIL={}\nRDATE:{}",
                    label(local - i64::from(!included)),
                    label(at + width + new)
                );
                let schedule = Schedule::parse(&source).unwrap();
                for (gap, overlap) in [
                    (Gap::Skip, Overlap::Skip),
                    (Gap::ShiftBackward, Overlap::Earlier),
                    (Gap::ShiftForward, Overlap::Later),
                    (Gap::Transition, Overlap::Both),
                    (Gap::Error, Overlap::Error),
                ] {
                    let policy = Policy {
                        gap,
                        overlap,
                        ..PRE_TRANSITION
                    };
                    let plan = schedule.compile_in(zone.clone(), policy).unwrap();
                    let expected = if !included {
                        Ok(Next::At(extra))
                    } else if gap == Gap::Error {
                        Err(if old == 0 {
                            Error::MissingTime
                        } else {
                            Error::RepeatedTime
                        })
                    } else {
                        let first = oracle(delta, old, new, policy)
                            .into_iter()
                            .filter(|&t| t >= delta)
                            .min()
                            .unwrap_or(width);
                        Ok(Next::At(instant(at + first)))
                    };
                    let after = instant(local - 1);
                    let cost = 1 + usize::from(included);
                    assert_eq!(plan.next(after, cost - 1), Err(Error::BudgetExceeded));
                    assert_eq!(
                        plan.next(after, cost),
                        expected,
                        "{source} {policy:?} old={old}"
                    );
                }
            }
        }
    }
}

#[test]
fn explicit_dates_do_not_repair_a_filtered_start() {
    for freq in ["SECONDLY", "MINUTELY"] {
        for second in 0..60 {
            let start = format!("00010101T0000{second:02}Z");
            for count in [1, 2] {
                for exclusion in ["", "\nEXDATE:00010101T000002Z"] {
                    for addition in ["", "\nRDATE:00010101T000003Z", &format!("\nRDATE:{start}")] {
                        let source = format!(
                        "DTSTART:{start}\nRRULE:FREQ={freq};COUNT={count};BYSECOND=2,0{exclusion}{addition}"
                    );
                        let parsed = Schedule::parse(&source);
                        if matches!(second, 0 | 2) {
                            parsed.unwrap().compile().unwrap();
                        } else {
                            assert_eq!(parsed.unwrap_err(), Error::Unsynchronized, "{source}");
                        }
                    }
                }
            }
        }
    }
}

#[path = "../src/recurrence/filtered_oracle.rs"]
mod filtered_oracle;

#[test]
fn parsed_seconds_match_every_certified_budget_class() {
    use filtered_oracle::{decision, Decision};
    let seed = t("00010101T000000Z");
    let second = t("00010101T000002Z");
    let extra = t("00010101T000003Z");
    for (minute, freq) in [(false, "SECONDLY"), (true, "MINUTELY")] {
        for count in [1, 2] {
            for exclude in [false, true] {
                for add in [false, true] {
                    let mut source =
                        format!("DTSTART:{seed}\r\nRRULE:FREQ={freq};COUNT={count};BYSECOND=0,2");
                    if exclude {
                        source.push_str(&format!("\r\nEXDATE:{second}"));
                    }
                    if add {
                        source.push_str(&format!("\r\nRDATE:{extra}"));
                    }
                    let schedule = Schedule::parse(&source).unwrap();
                    assert_eq!(schedule.source(), source);
                    let plan = schedule.compile().unwrap();
                    for work in [0, 1, 2, 3, 4, usize::MAX] {
                        let expected = match decision(minute, count, exclude, add, work.min(4)) {
                            Decision::Budget => Err(Error::BudgetExceeded),
                            Decision::Second => Ok(Next::At(second)),
                            Decision::Addition => Ok(Next::At(extra)),
                            Decision::Exhausted => Ok(Next::Exhausted),
                        };
                        assert_eq!(plan.next(seed, work), expected, "{source}, work={work}");
                        let membership = match decision(minute, count, exclude, false, work.min(4))
                        {
                            Decision::Budget => Err(Error::BudgetExceeded),
                            Decision::Second => Ok(true),
                            Decision::Exhausted => Ok(false),
                            Decision::Addition => unreachable!("addition outside point window"),
                        };
                        assert_eq!(
                            plan.matches(second, work),
                            membership,
                            "{source}, work={work}"
                        );
                    }
                }
            }
        }
    }
}

#[test]
fn counted_pages_recharge_the_prefix_on_resume() {
    let seed = t("00010101T000000Z");
    let second = t("00010101T000002Z");
    let extra = t("00010101T000003Z");
    let window = seed..t("00010101T000004Z");
    for (freq, visits) in [("SECONDLY", 3), ("MINUTELY", 2)] {
        for count in [1, 2] {
            for exclude in [false, true] {
                for add in [false, true] {
                    let mut source =
                        format!("DTSTART:{seed}\nRRULE:FREQ={freq};COUNT={count};BYSECOND=2,0");
                    let mut expected = vec![seed];
                    if exclude {
                        source.push_str(&format!("\nEXDATE:{second}"));
                    } else if count == 2 {
                        expected.push(second);
                    }
                    if add {
                        source.push_str(&format!("\nRDATE:{extra}"));
                        expected.push(extra);
                    }
                    let schedule = Schedule::parse(&source).unwrap();
                    let plan = schedule.compile().unwrap();
                    let cost = usize::from(add) + if count == 1 { 1 } else { visits };
                    let mut cursor = None;
                    for (i, &item) in expected.iter().enumerate() {
                        let page = |work| {
                            let limits = Limits { items: 1, work };
                            match cursor {
                                None => plan.between(window.clone(), limits),
                                Some(last) => plan.resume(window.clone(), last, limits),
                            }
                        };
                        assert_eq!(page(cost - 1), Err(Error::BudgetExceeded), "{source}, {i}");
                        let result = page(cost).unwrap();
                        assert_eq!(result.items, [item], "{source}, {i}");
                        assert_eq!(result.more, (i + 1 < expected.len()).then_some(item));
                        cursor = result.more;
                    }
                }
            }
        }
    }
}

#[test]
fn filtered_lookahead_and_resume_share_a_counted_prefix() {
    let seed = t("00010101T000000Z");
    let one = t("00010101T000001Z");
    let two = t("00010101T000002Z");
    let three = t("00010101T000003Z");
    let end = t("00010101T000004Z");
    for (freq, visits) in [("SECONDLY", 3), ("MINUTELY", 2)] {
        for count in [1, 2] {
            for exclude in [false, true] {
                for add in [false, true] {
                    let mut source =
                        format!("DTSTART:{seed}\nRRULE:FREQ={freq};COUNT={count};BYSECOND=0,2");
                    if exclude {
                        source.push_str(&format!("\nEXDATE:{two}"));
                    }
                    if add {
                        source.push_str(&format!("\nRDATE:{three}"));
                    }
                    let schedule = Schedule::parse(&source).unwrap();
                    let plan = schedule.compile().unwrap();
                    let cost = usize::from(add) + if count == 1 { 1 } else { visits };
                    for work in [0, 1, 2, 3, 4, usize::MAX] {
                        let limits = Limits { items: 1, work };
                        let expected = |past_two: bool| {
                            if work < cost {
                                return Err(Error::BudgetExceeded);
                            }
                            let mut hits = vec![];
                            if !past_two && count == 2 && !exclude {
                                hits.push(two);
                            }
                            if add {
                                hits.push(three);
                            }
                            Ok(Page {
                                more: (hits.len() > 1).then_some(two),
                                items: hits.into_iter().take(1).collect(),
                            })
                        };
                        assert_eq!(plan.between(one..end, limits), expected(false));
                        assert_eq!(plan.resume(seed..end, seed, limits), expected(false));
                        assert_eq!(plan.resume(one..end, two, limits), expected(true));
                    }
                }
            }
        }
    }
}

#[test]
fn variable_page_sizes_retry_without_losing_the_counted_prefix() {
    let tick = |s| Instant::from_unix(s).unwrap();
    let window = tick(0)..tick(10);
    // The explicit six duplicates a generated hit. Four consumes COUNT
    // despite exclusion. Nine can only come from the explicit dates.
    let all = [0, 2, 3, 6, 8, 9];
    let extras = [3, 6, 9];
    for freq in ["SECONDLY", "MINUTELY"] {
        let source = format!(
            "DTSTART:19700101T000000Z\nRRULE:FREQ={freq};BYSECOND=0,2,4,6,8;COUNT=5\n\
             EXDATE:19700101T000004Z\nRDATE:19700101T000003Z,19700101T000006Z,19700101T000009Z"
        );
        let schedule = Schedule::parse(&source).unwrap();
        let plan = schedule.compile().unwrap();
        let zero = Limits { items: 1, work: 0 };
        let empty = Page {
            items: vec![],
            more: None,
        };
        assert_eq!(plan.between(tick(9)..tick(9), zero).unwrap(), empty);
        assert_eq!(plan.resume(window.clone(), tick(9), zero).unwrap(), empty);
        for sizes in [[1, 2, 1, 2], [2, 1, 3, 4], [3, 2, 1, 1], [1, 1, 2, 65536]] {
            let mut seen = vec![];
            let mut last = None;
            for size in sizes {
                let request = |items, work| {
                    let limits = Limits { items, work };
                    match last {
                        None => plan.between(window.clone(), limits),
                        Some(cursor) => plan.resume(window.clone(), cursor, limits),
                    }
                };
                // A failed request may be retried with a different page size.
                assert_eq!(request(1, 0), Err(Error::BudgetExceeded));
                let remaining = &all[seen.len()..];
                let preload = extras
                    .iter()
                    .filter(|&&x| x >= remaining[0])
                    .count()
                    .min(size + 1);
                // If lookahead was preloaded, stop before visiting its tick.
                // Otherwise the scan must generate it. COUNT ends at eight.
                let stop = remaining
                    .get(size)
                    .map_or(9, |&x| x + i64::from(!extras.contains(&x)));
                let visits = (0..stop)
                    .filter(|x| freq == "SECONDLY" || x % 2 == 0)
                    .count();
                let cost = preload + visits;
                assert_eq!(
                    request(size, cost - 1),
                    Err(Error::BudgetExceeded),
                    "{freq} {last:?} {size}"
                );
                let page = request(size, cost).unwrap();
                let want: Vec<_> = remaining.iter().copied().take(size).map(tick).collect();
                assert_eq!(page.items, want);
                let more = (size < remaining.len()).then(|| tick(remaining[size - 1]));
                assert_eq!(page.more, more);
                seen.extend(page.items);
                last = page.more;
                if last.is_none() {
                    break;
                }
            }
            assert_eq!(seen, all.map(tick));
            assert_eq!(last, None);
        }
    }
}

#[test]
fn explicit_pages_retry_at_both_cursor_boundaries() {
    for (a, b) in [
        ("00010101T000000Z", "99991231T235958Z"),
        ("19691231T235959Z", "19700101T000000Z"),
        ("99991231T235957Z", "99991231T235958Z"),
    ] {
        let end = Instant::from_unix(t(b).unix_seconds() + 1).unwrap();
        for exception in [String::new(), format!("\nEXDATE:{end}")] {
            let s = Schedule::parse(&format!("DTSTART:{a}\nRDATE:{b}{exception}")).unwrap();
            let plan = s.compile().unwrap();
            let (a, b) = (t(a), t(b));
            let window = a..end;
            for items in [1, 2, 65536] {
                assert_eq!(
                    plan.between(window.clone(), Limits { items, work: 1 }),
                    Err(Error::BudgetExceeded)
                );
                let first = plan
                    .between(window.clone(), Limits { items: 1, work: 2 })
                    .unwrap();
                assert_eq!(first.items, [a]);
                assert_eq!(first.more, Some(a));
                let cursor = first.more.unwrap();
                assert_eq!(
                    plan.resume(window.clone(), cursor, Limits { items: 1, work: 0 }),
                    Err(Error::BudgetExceeded)
                );
                let last = plan
                    .resume(window.clone(), cursor, Limits { items, work: 1 })
                    .unwrap();
                assert_eq!(last.items, [b]);
                assert_eq!(last.more, None);
            }
        }
    }
}

#[test]
fn ranked_pages_cross_the_inclusive_bound_with_an_explicit_suffix() {
    let start = t("00010101T000000Z");
    for (freq, width) in [
        ("SECONDLY", 1_i64),
        ("MINUTELY", 60),
        ("HOURLY", 3600),
        ("DAILY", 86400),
        ("WEEKLY", 604800),
    ] {
        let at = |index: i64| instant(start.unix_seconds() + 3 * index * width);
        let last = at(100000);
        let extra = at(100002);
        let end = at(100003);
        // These bounds denote the same grid, including the last generated tick.
        for bound in [format!("UNTIL={last}"), "COUNT=100001".to_string()] {
            let input =
                format!("DTSTART:{start}\nRRULE:FREQ={freq};INTERVAL=3;{bound}\nRDATE:{extra}");
            let schedule = Schedule::parse(&input).unwrap();
            let plan = schedule.compile().unwrap();
            for items in [1, 2, 65536] {
                for work in [0, 1, 2, usize::MAX] {
                    let limits = Limits { items, work };
                    let expected = if work < 2 {
                        Err(Error::BudgetExceeded)
                    } else if items == 1 {
                        Ok(Page {
                            items: vec![last],
                            more: Some(last),
                        })
                    } else {
                        Ok(Page {
                            items: vec![last, extra],
                            more: None,
                        })
                    };
                    assert_eq!(plan.between(last..end, limits), expected, "{input}");
                    let tail = if work == 0 {
                        Err(Error::BudgetExceeded)
                    } else {
                        Ok(Page {
                            items: vec![extra],
                            more: None,
                        })
                    };
                    assert_eq!(plan.resume(last..end, last, limits), tail, "{input}");
                    assert_eq!(
                        plan.resume(last..end, extra, limits),
                        Ok(Page {
                            items: vec![],
                            more: None
                        }),
                        "{input}"
                    );
                }
            }
        }
    }
}

#[test]
fn zoned_retry_changes_lookahead_before_reaching_a_rejected_transition() {
    let window = t("20250102T000000Z")..t("20250105T000000Z");
    for fold in [false, true] {
        let (before, after, error) = if fold {
            (1800, 0, Error::RepeatedTime)
        } else {
            (0, 1800, Error::MissingTime)
        };
        let changes = [Transition {
            at: t("20250104T020000Z"),
            offset: after,
        }];
        let zone = Zone::new("Test", "retry", before, &changes).unwrap();
        let first = if fold {
            t("20250102T014500Z")
        } else {
            t("20250102T021500Z")
        };
        let policy = Policy {
            gap: Gap::Error,
            overlap: Overlap::Error,
            ..PRE_TRANSITION
        };
        for (start, end) in [
            (";TZID=Test:20250102T021500", ";COUNT=3"),
            (";TZID=Test:20250102T021500", ";UNTIL=20250104T030000Z"),
            (":20250102T021500", ";UNTIL=20250104T021500"),
            (":20250102T021500", ""),
        ] {
            let source = format!("DTSTART{start}\nRRULE:FREQ=DAILY{end}");
            let schedule = Schedule::parse(&source).unwrap();
            let p = schedule.compile_in(zone.clone(), policy).unwrap();
            assert_eq!(
                p.between(window.clone(), Limits { items: 2, work: 2 }),
                Err(Error::BudgetExceeded),
                "{source}"
            );
            let page = p
                .between(window.clone(), Limits { items: 1, work: 2 })
                .unwrap();
            assert_eq!(page.items, [first]);
            assert_eq!(page.more, Some(first));
            let cursor = page.more.unwrap();
            // Enough work exposes the transition. Invalid cursors and
            // sizes must still fail before consulting the zone.
            for (items, expected) in [
                (0, Error::Invalid(Reason::RangeOrPageSize)),
                (65537, Error::InputLimit),
            ] {
                for work in [0, 3] {
                    let limits = Limits { items, work };
                    assert_eq!(
                        p.resume(window.clone(), window.end, limits),
                        Err(Error::Invalid(Reason::Cursor)),
                        "{source}"
                    );
                    assert_eq!(
                        p.resume(window.clone(), cursor, limits),
                        Err(expected.clone()),
                        "{source}"
                    );
                }
            }
            for items in [1, 2, 65536] {
                assert_eq!(
                    p.resume(window.clone(), cursor, Limits { items, work: 2 }),
                    Err(Error::BudgetExceeded),
                    "{source}"
                );
                assert_eq!(
                    p.resume(window.clone(), cursor, Limits { items, work: 3 }),
                    Err(error.clone()),
                    "{source}"
                );
            }
            assert_eq!(
                p.between(window.clone(), Limits { items: 2, work: 3 }),
                Err(error.clone())
            );
            assert_eq!(
                p.between(window.clone(), Limits { items: 1, work: 2 })
                    .unwrap(),
                page
            );
        }
    }
}

#[test]
fn repeated_label_consumes_one_count_across_page_boundaries() {
    for width in [1, 1800, 3600, 43201, 86399] {
        let changes = [Transition {
            at: instant(0),
            offset: 0,
        }];
        let zone = Zone::new("Test", "repeat", width, &changes).unwrap();
        let d = i64::from(width);
        for local in [0, d - 1, 86399 - d, 86400 - d, 86401 - d] {
            if local >= d {
                continue;
            }
            let early = instant(local - i64::from(width));
            let late = instant(local);
            let tomorrow = instant(local + 86400);
            let window = early..instant(local + 86401);
            for count in [1, 2] {
                let s = Schedule::parse(&format!(
                    "DTSTART;TZID=Test:{}\nRRULE:FREQ=DAILY;COUNT={count}",
                    label(local)
                ))
                .unwrap();
                let plan = s.compile_in(zone.clone(), LITERAL_CLOCK).unwrap();
                // A wide backward shift can put the next midnight before the
                // cutoff even though its selected time is too late.
                let guard = 86400 - i64::from(width);
                let work = 1 + usize::from(count == 2 && guard < local);
                let one = Limits { items: 1, work };
                assert_eq!(
                    plan.between(
                        window.clone(),
                        Limits {
                            items: 1,
                            work: work - 1
                        }
                    ),
                    Err(Error::BudgetExceeded)
                );
                let first = plan.between(window.clone(), one).unwrap();
                assert_eq!(first.items, [early]);
                assert_eq!(first.more, Some(early));
                let cursor = first.more.unwrap();
                assert_eq!(
                    plan.resume(
                        window.clone(),
                        cursor,
                        Limits {
                            items: 1,
                            work: count - 1
                        }
                    ),
                    Err(Error::BudgetExceeded)
                );
                let second = plan
                    .resume(
                        window.clone(),
                        cursor,
                        Limits {
                            items: 1,
                            work: count,
                        },
                    )
                    .unwrap();
                assert_eq!(second.items, [late]);
                assert_eq!(second.more, (count == 2).then_some(late));
                let rest = plan
                    .resume(
                        window.clone(),
                        late,
                        Limits {
                            items: 1,
                            work: count,
                        },
                    )
                    .unwrap();
                assert_eq!(rest.items, if count == 2 { vec![tomorrow] } else { vec![] });
                assert_eq!(rest.more, None);
            }
        }
    }
}

#[test]
fn daily_gap_costs_a_visit_but_preserves_the_remaining_count() {
    for width in [1, 1800, 3600, 43201, 86399] {
        let changes = [Transition {
            at: instant(0),
            offset: width,
        }];
        let zone = Zone::new("Test", "gap", 0, &changes).unwrap();
        for clock in [0, i64::from(width) / 2, i64::from(width) - 1] {
            let seed = instant(clock - 86400);
            let next = instant(clock + 86400 - i64::from(width));
            let window = seed..instant(clock + 2 * 86400 + 1);
            for count in [1, 2] {
                let schedule = Schedule::parse(&format!(
                    "DTSTART;TZID=Test:{}\nRRULE:FREQ=DAILY;COUNT={count}",
                    label(clock - 86400)
                ))
                .unwrap();
                let plan = schedule.compile_in(zone.clone(), LITERAL_CLOCK).unwrap();
                let cost = if count == 1 { 1 } else { 3 };
                for work in [0, 1, 2, 3, usize::MAX] {
                    let limits = Limits { items: 1, work };
                    let first = plan.between(window.clone(), limits);
                    let rest = plan.resume(window.clone(), seed, limits);
                    if work < cost {
                        assert_eq!(first, Err(Error::BudgetExceeded));
                        assert_eq!(rest, Err(Error::BudgetExceeded));
                    } else {
                        assert_eq!(
                            first.unwrap(),
                            Page {
                                items: vec![seed],
                                more: (count == 2).then_some(seed)
                            }
                        );
                        assert_eq!(
                            rest.unwrap(),
                            Page {
                                items: if count == 2 { vec![next] } else { vec![] },
                                more: None
                            }
                        );
                    }
                }
                assert_eq!(
                    plan.next(seed, cost),
                    Ok(if count == 2 {
                        Next::At(next)
                    } else {
                        Next::Exhausted
                    })
                );
                assert_eq!(plan.matches(next, cost), Ok(count == 2));
            }
        }
    }
}

#[test]
fn shifted_start_and_successor_share_a_hit_but_spend_two_counts() {
    for width in [1, 1800, 3600, 43201, 86399] {
        let changes = [Transition {
            at: instant(0),
            offset: width,
        }];
        let zone = Zone::new("Test", "gap", 0, &changes).unwrap();
        for clock in [0, i64::from(width) / 2, i64::from(width) - 1] {
            let seed = instant(clock);
            let next = instant(clock + i64::from(width));
            let window = seed..instant(clock + 3 * i64::from(width) + 1);
            for count in [2, 3] {
                let schedule = Schedule::parse(&format!(
                    "DTSTART;TZID=Test:{}\nRRULE:FREQ=SECONDLY;INTERVAL={width};COUNT={count}",
                    label(clock)
                ))
                .unwrap();
                let plan = schedule.compile_in(zone.clone(), PRE_TRANSITION).unwrap();
                let cost = count;
                for work in [0, 1, 2, 3, usize::MAX] {
                    let limits = Limits { items: 1, work };
                    let first = plan.between(window.clone(), limits);
                    let rest = plan.resume(window.clone(), seed, limits);
                    if work < cost {
                        assert_eq!(first, Err(Error::BudgetExceeded));
                        assert_eq!(rest, Err(Error::BudgetExceeded));
                    } else {
                        assert_eq!(
                            first.unwrap(),
                            Page {
                                items: vec![seed],
                                more: (count == 3).then_some(seed)
                            }
                        );
                        assert_eq!(
                            rest.unwrap(),
                            Page {
                                items: if count == 3 { vec![next] } else { vec![] },
                                more: None
                            }
                        );
                    }
                }
                assert_eq!(
                    plan.next(seed, cost),
                    Ok(if count == 3 {
                        Next::At(next)
                    } else {
                        Next::Exhausted
                    })
                );
                assert_eq!(plan.matches(next, cost), Ok(count == 3));
            }
        }
    }
}

#[test]
fn new_york_gap_exclusion_removes_both_images_without_refilling_count() {
    let changes = [Transition {
        at: t("20070311T070000Z"),
        offset: -4 * 3600,
    }];
    let zone = Zone::new("America/New_York", "RFC5545", -5 * 3600, &changes).unwrap();
    let rule = "DTSTART;TZID=America/New_York:20070311T023000\nRRULE:FREQ=HOURLY;COUNT=3";
    let shared = t("20070311T073000Z");
    let last = t("20070311T083000Z");
    for (suffix, expected) in [
        ("", vec![shared, last]),
        ("\nEXDATE;TZID=America/New_York:20070311T033000", vec![last]),
        (
            "\nRDATE;TZID=America/New_York:20070311T033000\nEXDATE;TZID=America/New_York:20070311T023000",
            vec![last],
        ),
    ] {
        let schedule = Schedule::parse(&format!("{rule}{suffix}")).unwrap();
        let plan = schedule.compile_in(zone.clone(), PRE_TRANSITION).unwrap();
        let page = plan
            .between(
                t("20070311T070000Z")..t("20070311T110000Z"),
                Limits::default(),
            )
            .unwrap();
        assert_eq!(page.items, expected);
        assert_eq!(page.more, None);
    }
}

#[test]
fn excluded_gap_images_do_not_refill_quota_or_leave_phantom_cursors() {
    let changes = [Transition {
        at: instant(0),
        offset: 3600,
    }];
    let zone = Zone::new("Test", "gap", 0, &changes).unwrap();
    let shared = instant(900);
    let last = instant(4500);
    let window = shared..instant(12000);
    for count in [2, 3] {
        for (suffix, visible) in [
            ("", vec![shared, last]),
            ("\nEXDATE;TZID=Test:19700101T011500", vec![last]),
            ("\nEXDATE;TZID=Test:19700101T001500", vec![last]),
            (
                "\nEXDATE;TZID=Test:19700101T011500,19700101T001500",
                vec![last],
            ),
            (
                "\nEXDATE;TZID=Test:19700101T000001,19700101T031500",
                vec![shared, last],
            ),
            ("\nEXDATE;TZID=Test:19700101T021500", vec![shared]),
            ("\nEXDATE;TZID=Test:19700101T001500,19700101T021500", vec![]),
        ] {
            let schedule = Schedule::parse(&format!(
                "DTSTART;TZID=Test:19700101T001500\nRRULE:FREQ=SECONDLY;INTERVAL=3600;COUNT={count}{suffix}"
            )).unwrap();
            let plan = schedule.compile_in(zone.clone(), PRE_TRANSITION).unwrap();
            for after in [None, Some(shared)] {
                let query = |work| {
                    let limits = Limits { items: 1, work };
                    match after {
                        None => plan.between(window.clone(), limits),
                        Some(cursor) => plan.resume(window.clone(), cursor, limits),
                    }
                };
                let mut expected = visible.iter().copied().filter(|&t| {
                    (count == 3 || t != last) && after.is_none_or(|cursor| t > cursor)
                });
                let first = expected.next();
                let more = expected.next().and(first);
                assert_eq!(query(count - 1), Err(Error::BudgetExceeded));
                assert_eq!(
                    query(count),
                    Ok(Page {
                        items: first.into_iter().collect(),
                        more
                    })
                );
            }
        }
    }
}

#[test]
fn zoned_compilation_orders_errors_and_merges_explicit_images_before_paging() {
    const DAY: i64 = 86400;
    let changes = [
        Transition {
            at: instant(0),
            offset: 1800,
        },
        Transition {
            at: instant(3 * DAY),
            offset: 0,
        },
    ];
    let zone = Zone::new("Test", "compile", 0, &changes).unwrap();
    let missing = label(900);
    let repeated = label(3 * DAY + 900);
    for reverse in [false, true] {
        let (remove, add) = if reverse {
            (&repeated, &missing)
        } else {
            (&missing, &repeated)
        };
        // RDATE comes first in the source. Compilation processes EXDATE first.
        let schedule = Schedule::parse(&format!(
            "DTSTART;TZID=Test:{}\nRRULE:FREQ=DAILY;COUNT=1\nRDATE;TZID=Test:{add},{add}\nEXDATE;TZID=Test:{remove}",
            label(-DAY)
        )).unwrap();
        for gap in [
            Gap::Skip,
            Gap::ShiftForward,
            Gap::ShiftBackward,
            Gap::Transition,
            Gap::Error,
        ] {
            for overlap in [
                Overlap::Earlier,
                Overlap::Later,
                Overlap::Both,
                Overlap::Skip,
                Overlap::Error,
            ] {
                let policy = Policy {
                    gap,
                    overlap,
                    ..PRE_TRANSITION
                };
                let plan = schedule.compile_in(zone.clone(), policy);
                let fault = match (gap, overlap) {
                    (Gap::Error, Overlap::Error) if reverse => Some(Error::RepeatedTime),
                    (Gap::Error, _) => Some(Error::MissingTime),
                    (_, Overlap::Error) => Some(Error::RepeatedTime),
                    _ => None,
                };
                if let Some(error) = fault {
                    assert_eq!(plan.unwrap_err(), error);
                    continue;
                }
                let plan = plan.unwrap();
                let mut expected = vec![instant(-DAY)];
                let (at, old, new) = if reverse {
                    (0, 0, 1800)
                } else {
                    (3 * DAY, 1800, 0)
                };
                expected.extend(
                    oracle(900, old, new, policy)
                        .into_iter()
                        .map(|t| instant(at + t)),
                );
                let window = instant(-2 * DAY)..instant(4 * DAY);
                let limits = Limits { items: 1, work: 3 };
                let mut page = plan.between(window.clone(), limits).unwrap();
                for (i, &hit) in expected.iter().enumerate() {
                    assert_eq!(page.items, [hit]);
                    assert_eq!(page.more, (i + 1 < expected.len()).then_some(hit));
                    if let Some(cursor) = page.more {
                        page = plan.resume(window.clone(), cursor, limits).unwrap();
                    }
                }
            }
        }
    }
}

#[test]
fn resumed_page_at_zone_guard_preserves_budget_and_fault_order() {
    let seed = t("20000101T000000Z");
    let target = t("20280101T000000Z");
    let changes = [Transition {
        at: target,
        offset: 3600,
    }];
    let zone = Zone::new("Test", "guard", 0, &changes).unwrap();
    let threshold = target.unix_seconds() - 3600;
    let seconds = target.unix_seconds() - seed.unix_seconds();
    let extra = t("20000101T000010Z");
    for (freq, interval) in [
        ("SECONDLY", seconds),
        ("MINUTELY", seconds / 60),
        ("HOURLY", seconds / 3600),
        ("DAILY", seconds / 86400),
        ("WEEKLY", seconds / 604800),
        ("MONTHLY", 28 * 12),
        ("YEARLY", 28),
    ] {
        for bound in ["", ";COUNT=2", ";UNTIL=20280101T000000Z"] {
            let s = Schedule::parse(&format!("DTSTART;TZID=Test:20000101T000000\nRRULE:FREQ={freq};INTERVAL={interval};WKST=SA{bound}\nRDATE;TZID=Test:20000101T000010")).unwrap();
            let plan = s
                .compile_in(
                    zone.clone(),
                    Policy {
                        gap: Gap::Error,
                        overlap: Overlap::Both,
                        ..PRE_TRANSITION
                    },
                )
                .unwrap();
            // Capacity one lets the addition hide the fault from next(seed).
            // Advancing past the addition exposes it on the second visit.
            assert_eq!(plan.next(seed, 1), Err(Error::BudgetExceeded));
            assert_eq!(plan.next(seed, 2), Ok(Next::At(extra)));
            assert_eq!(plan.next(extra, 1), Err(Error::BudgetExceeded));
            assert_eq!(plan.next(extra, 2), Err(Error::MissingTime));
            assert_eq!(plan.matches(extra, 1), Err(Error::BudgetExceeded));
            assert_eq!(plan.matches(extra, 2), Ok(true));
            // The rule must visit the seed even where its hit is clipped.
            assert_eq!(plan.matches(instant(threshold - 1), 1), Ok(false));
            assert_eq!(
                plan.matches(instant(threshold), 1),
                Err(Error::BudgetExceeded)
            );
            assert_eq!(plan.matches(instant(threshold), 2), Err(Error::MissingTime));
            assert_eq!(plan.next(t("99991231T235959Z"), 0), Ok(Next::Exhausted));
            for delta in [0, 1] {
                let window = seed..instant(threshold + delta);
                // Lookahead tightens the first page's cutoff to the addition.
                let first = plan
                    .between(window.clone(), Limits { items: 1, work: 2 })
                    .unwrap();
                assert_eq!(first.items, [seed]);
                assert_eq!(first.more, Some(seed));
                let resume = |work| plan.resume(window.clone(), seed, Limits { items: 3, work });
                assert_eq!(resume(1), Err(Error::BudgetExceeded));
                if delta == 0 {
                    assert_eq!(
                        resume(2),
                        Ok(Page {
                            items: vec![extra],
                            more: None
                        })
                    );
                } else {
                    // The backward edge of the rejected gap is now relevant.
                    assert_eq!(resume(2), Err(Error::BudgetExceeded));
                    assert_eq!(resume(3), Err(Error::MissingTime));
                }
            }
        }
    }
}

#[test]
fn explicit_zoned_cancellation_and_exhaustion_across_gap_and_fold() {
    let fold = 3 * 86400;
    let changes = [
        Transition {
            at: instant(0),
            offset: 1800,
        },
        Transition {
            at: instant(fold),
            offset: 0,
        },
    ];
    let zone = Zone::new("Test", "explicit", 0, &changes).unwrap();
    let start = label(900);
    let repeat = label(fold + 900);
    for remove_start in [false, true] {
        for remove_repeat in [false, true] {
            let mut source =
                format!("DTSTART;TZID=Test:{start}\nRDATE;TZID=Test:{repeat},{repeat}");
            if remove_start {
                source.push_str(&format!("\nEXDATE;TZID=Test:{start}"));
            }
            if remove_repeat {
                source.push_str(&format!("\nEXDATE;TZID=Test:{repeat}"));
            }
            let schedule = Schedule::parse(&source).unwrap();
            for gap in [
                Gap::Skip,
                Gap::ShiftForward,
                Gap::ShiftBackward,
                Gap::Transition,
                Gap::Error,
            ] {
                for overlap in [
                    Overlap::Earlier,
                    Overlap::Later,
                    Overlap::Both,
                    Overlap::Skip,
                    Overlap::Error,
                ] {
                    let policy = Policy {
                        gap,
                        overlap,
                        ..PRE_TRANSITION
                    };
                    let plan = schedule.compile_in(zone.clone(), policy);
                    // An excluded start is resolved first. Otherwise the repeated
                    // addition is resolved before the missing start.
                    if remove_start && gap == Gap::Error {
                        assert_eq!(plan.unwrap_err(), Error::MissingTime);
                        continue;
                    }
                    if overlap == Overlap::Error {
                        assert_eq!(plan.unwrap_err(), Error::RepeatedTime);
                        continue;
                    }
                    if gap == Gap::Error {
                        assert_eq!(plan.unwrap_err(), Error::MissingTime);
                        continue;
                    }
                    let plan = plan.unwrap();
                    let mut hits = vec![];
                    if !remove_start {
                        hits.extend(oracle(900, 0, 1800, policy).into_iter().map(instant));
                    }
                    if !remove_repeat {
                        hits.extend(
                            oracle(900, 1800, 0, policy)
                                .into_iter()
                                .map(|u| instant(fold + u)),
                        );
                    }
                    for t in [-901, -900, 0, 900, fold - 900, fold + 900].map(instant) {
                        let next = hits.iter().copied().find(|&x| x > t);
                        let answer = next.map_or(
                            if hits.is_empty() {
                                Next::KnownEmpty
                            } else {
                                Next::Exhausted
                            },
                            Next::At,
                        );
                        assert_eq!(plan.next(t, 1).as_ref(), Ok(&answer));
                        assert_eq!(
                            plan.next(t, 0),
                            if next.is_some() {
                                Err(Error::BudgetExceeded)
                            } else {
                                Ok(answer)
                            }
                        );
                        assert_eq!(plan.matches(t, 1), Ok(hits.contains(&t)));
                        assert_eq!(
                            plan.matches(t, 0),
                            if hits.contains(&t) {
                                Err(Error::BudgetExceeded)
                            } else {
                                Ok(false)
                            }
                        );
                    }
                    let window = instant(-901)..instant(fold + 901);
                    let mut remaining = hits.as_slice();
                    let mut cursor = None;
                    loop {
                        let get = |work| {
                            let limits = Limits { items: 1, work };
                            match cursor {
                                None => plan.between(window.clone(), limits),
                                Some(t) => plan.resume(window.clone(), t, limits),
                            }
                        };
                        let cost = remaining.len().min(2);
                        if cost > 0 {
                            assert_eq!(get(cost - 1), Err(Error::BudgetExceeded));
                        }
                        let page = get(cost).unwrap();
                        assert_eq!(page.items, &remaining[..remaining.len().min(1)]);
                        assert_eq!(
                            page.more,
                            remaining.first().copied().filter(|_| remaining.len() > 1)
                        );
                        if page.more.is_none() {
                            break;
                        }
                        cursor = page.more;
                        remaining = &remaining[1..];
                    }
                }
            }
        }
    }
}

#[test]
fn first_minute_position_changes_work_without_changing_membership() {
    for (position, hit_cost) in [("", 2), (";BYSETPOS=-1", 1)] {
        let schedule = Schedule::parse(&format!(
            "DTSTART:00010101T000002Z\nRRULE:FREQ=MINUTELY;COUNT=1;BYSECOND=0,2{position}"
        ))
        .unwrap();
        let plan = schedule.compile().unwrap();
        for second in 0..60 {
            let tick = t(&format!("00010101T0000{second:02}Z"));
            // The minute visit includes its first candidate. A later
            // candidate costs work only inside the upper bound.
            let cost = if second < 2 { 1 } else { hit_cost };
            assert_eq!(plan.matches(tick, cost - 1), Err(Error::BudgetExceeded));
            assert_eq!(plan.matches(tick, cost), Ok(second == 2));
        }
    }
}

#[test]
fn terminal_calendar_probe_never_costs_a_visit() {
    let seed = t("00010101T000000Z");
    let end = t("99991231T235959Z");
    for (freq, periods, last) in [
        ("MONTHLY", 119988, t("99991201T000000Z")),
        ("YEARLY", 9999, t("99990101T000000Z")),
    ] {
        for interval in [periods - 1, periods, periods + 1, i32::MAX] {
            for counted in [false, true] {
                // COUNT never binds, but forces the history to be visited.
                let count = if counted { ";COUNT=3" } else { "" };
                let text = format!("DTSTART:{seed}\nRRULE:FREQ={freq};INTERVAL={interval}{count}");
                let schedule = Schedule::parse(&text).unwrap();
                let plan = schedule.compile().unwrap();
                let reaches_last = interval < periods;
                let after = if reaches_last { last } else { seed };
                let cost = if counted && reaches_last { 2 } else { 1 };
                assert_eq!(
                    plan.next(after, cost - 1),
                    Err(Error::BudgetExceeded),
                    "{text}"
                );
                assert_eq!(plan.next(after, cost), Ok(Next::Exhausted), "{text}");
                let items = if reaches_last {
                    vec![seed, last]
                } else {
                    vec![seed]
                };
                let limits = Limits {
                    items: 2,
                    work: items.len(),
                };
                assert_eq!(
                    plan.between(seed..end, limits),
                    Ok(Page { items, more: None }),
                    "{text}"
                );
            }
        }
    }
}

#[test]
fn calendar_history_and_seek_at_exact_page_budgets() {
    for (freq, seed, middle, last, month) in [
        ("MONTHLY", "999910", "999911", "999912", ""),
        ("YEARLY", "999701", "999801", "999901", ";BYMONTH=1"),
    ] {
        let day = |prefix: &str, n: u8| t(&format!("{prefix}{n:02}T000000Z"));
        let excluded = day(middle, 1);
        let cursor = day(middle, 2);
        let first = day(last, 1);
        let second = day(last, 2);
        let extra = day(last, 3);
        let window = excluded..day(last, 4);
        for bound in [
            "".to_owned(),
            format!(";UNTIL={second}"),
            ";COUNT=6".to_owned(),
        ] {
            let text = format!(
                "DTSTART:{seed}01T000000Z\nRRULE:FREQ={freq}{month};BYMONTHDAY=2,1;BYSETPOS=-1,1{bound}\nEXDATE:{excluded}\nRDATE:{extra}"
            );
            let schedule = Schedule::parse(&text).unwrap();
            let plan = schedule.compile().unwrap();
            // COUNT must replay the two seed-period candidates on every call.
            let history = if bound.starts_with(";COUNT") { 2 } else { 0 };
            let limits = |work| Limits { items: 1, work };
            // The addition is preloaded. The excluded hit and cursor both
            // cost work. The next period's first hit completes lookahead.
            let cost = history + 4;
            assert_eq!(
                plan.between(window.clone(), limits(cost - 1)),
                Err(Error::BudgetExceeded),
                "{text}"
            );
            assert_eq!(
                plan.between(window.clone(), limits(cost)),
                Ok(Page {
                    items: vec![cursor],
                    more: Some(cursor)
                }),
                "{text}"
            );
            // Resume still visits both candidates in the cursor period.
            let retry = |work| plan.resume(window.clone(), cursor, limits(work));
            assert_eq!(retry(cost), Err(Error::BudgetExceeded), "{text}");
            assert_eq!(
                retry(cost + 1),
                Ok(Page {
                    items: vec![first],
                    more: Some(first)
                }),
                "{text}"
            );
            // Membership has its own lower bound and excludes the addition.
            let point_cost = if history == 0 { 2 } else { 6 };
            assert_eq!(
                plan.matches(second, point_cost - 1),
                Err(Error::BudgetExceeded),
                "{text}"
            );
            assert_eq!(plan.matches(second, point_cost), Ok(true), "{text}");
            // UTC UNTIL bypasses the rule here. The other two variants
            // visit the final period before reaching the end or quota.
            let tail = match bound.as_str() {
                "" => 3,
                ";COUNT=6" => 7,
                _ => 1,
            };
            assert_eq!(
                plan.next(second, tail - 1),
                Err(Error::BudgetExceeded),
                "{text}"
            );
            assert_eq!(plan.next(second, tail), Ok(Next::At(extra)), "{text}");
        }
    }
}

#[test]
fn fixed_zone_seek_past_era_costs_no_work() {
    let zone = Zone::new("East", "audit", 3601, &[]).unwrap();
    let schedule =
        Schedule::parse("DTSTART;TZID=East:00010101T010001\nRRULE:FREQ=SECONDLY").unwrap();
    let plan = schedule.compile_in(zone, LITERAL_CLOCK).unwrap();
    let end = t("99991231T235959Z");
    let last = instant(end.unix_seconds() - 3601);
    assert_eq!(plan.matches(last, 0), Err(Error::BudgetExceeded));
    assert_eq!(plan.matches(last, 1), Ok(true));
    assert_eq!(plan.next(last, 0), Ok(Next::Exhausted));
    // The last UTC tick seeks to END + 3600 on the local second grid.
    assert_eq!(plan.matches(end, 0), Ok(false));
}

#[test]
fn fixed_rank_and_replay_same_hits_distinct_work() {
    let seed = t("19700105T000000Z"); // Monday
    for (freq, width, selector) in [
        ("SECONDLY", 1, "BYMONTH=1"),
        ("MINUTELY", 60, "BYSECOND=0"),
        ("HOURLY", 3600, "BYMINUTE=0"),
        ("DAILY", 86400, "BYHOUR=0"),
        ("WEEKLY", 604800, "BYDAY=MO"),
    ] {
        let hit = |i: i64| instant(seed.unix_seconds() + i * width);
        for (filter, replay) in [(String::new(), false), (format!(";{selector}"), true)] {
            let schedule = Schedule::parse(&format!(
                "DTSTART:{seed}\nRRULE:FREQ={freq};COUNT=6{filter}\nEXDATE:{}",
                hit(3)
            ))
            .unwrap();
            let plan = schedule.compile().unwrap();
            let early = if replay { 3 } else { 0 };
            // The excluded fourth hit still consumes COUNT.
            assert_eq!(plan.next(hit(2), early + 1), Err(Error::BudgetExceeded));
            assert_eq!(plan.next(hit(2), early + 2), Ok(Next::At(hit(4))));
            assert_eq!(
                plan.matches(hit(5), if replay { 5 } else { 0 }),
                Err(Error::BudgetExceeded)
            );
            assert_eq!(plan.matches(hit(5), if replay { 6 } else { 1 }), Ok(true));
            assert_eq!(
                plan.next(hit(5), if replay { 6 } else { 0 }),
                Ok(Next::Exhausted)
            );
            let page = |work| plan.between(hit(3)..hit(7), Limits { items: 1, work });
            assert_eq!(page(early + 2), Err(Error::BudgetExceeded));
            assert_eq!(
                page(early + 3),
                Ok(Page {
                    items: vec![hit(4)],
                    more: Some(hit(4))
                })
            );
        }
    }
}

#[test]
fn ranked_retry_recomputes_quota_after_explicit_cursor() {
    let seed = t("19991231T235957Z");
    for (freq, width) in [
        ("SECONDLY", 1),
        ("MINUTELY", 60),
        ("HOURLY", 3600),
        ("DAILY", 86400),
        ("WEEKLY", 604800),
    ] {
        let at = |i: i64| instant(seed.unix_seconds() + 3 * width * i);
        let cursor = instant(at(2).unix_seconds() + 1);
        let window = at(2)..at(8);
        // A duplicate addition at rank 4 and an excluded rank 3 leave the
        // cursor between grid points. The last addition outlives the rule.
        for bound in ["COUNT=6".to_owned(), format!("UNTIL={}", at(5))] {
            let input = format!(
                "DTSTART:{seed}\nRRULE:FREQ={freq};INTERVAL=3;WKST=SU;{bound}\nRDATE:{cursor},{},{}\nEXDATE:{}",
                at(4), at(7), at(3)
            );
            let schedule = Schedule::parse(&input).unwrap();
            let plan = schedule.compile().unwrap();
            let first = plan
                .between(window.clone(), Limits { items: 2, work: 20 })
                .unwrap();
            assert_eq!(first.items, [at(2), cursor], "{input}");
            assert_eq!(first.more, Some(cursor));
            // Two additions and three visits, including the excluded hit.
            let retry = |work| plan.resume(window.clone(), cursor, Limits { items: 3, work });
            assert_eq!(retry(4), Err(Error::BudgetExceeded), "{input}");
            // Retry with a different capacity, then follow only cursors
            // returned by the engine, always using the original window.
            let mut page = first;
            let mut seen = page.items;
            for items in [1, 1, 65536] {
                let last = page.more.unwrap();
                let resume = |work| plan.resume(window.clone(), last, Limits { items, work });
                assert_eq!(resume(0), Err(Error::BudgetExceeded), "{input}");
                page = resume(20).unwrap();
                assert!(page.items[0] > last, "{input}");
                seen.extend(page.items);
            }
            assert_eq!(page.more, None, "{input}");
            assert_eq!(seen, [at(2), cursor, at(4), at(5), at(7)], "{input}");
            assert_eq!(
                retry(5),
                Ok(Page {
                    items: vec![at(4), at(5), at(7)],
                    more: None
                }),
                "{input}"
            );
        }
    }
}

#[test]
fn ranked_next_after_two_hits() {
    // Same boundary as the collector harness, through parsing and compilation.
    // Repeat with a non-midnight seed and a partial first week.
    for seed in [t("00010101T000017Z"), t("20240229T235959Z")] {
        for (freq, width) in [
            ("SECONDLY", 1),
            ("MINUTELY", 60),
            ("HOURLY", 3600),
            ("DAILY", 86400),
            ("WEEKLY", 604800),
        ] {
            let third = instant(seed.unix_seconds() + 2 * width);
            let fourth = instant(seed.unix_seconds() + 3 * width);
            let cursor = instant(third.unix_seconds() - 1);
            for count in [1, 2, 3, 4, 2147483647] {
                for exclude in [false, true] {
                    let mut input = format!("DTSTART:{seed}\nRRULE:FREQ={freq};COUNT={count}");
                    if exclude {
                        input.push_str(&format!("\nEXDATE:{third}"));
                    }
                    let schedule = Schedule::parse(&input).unwrap();
                    let plan = schedule.compile().unwrap();
                    let (cost, answer) = match (count, exclude) {
                        (1 | 2, _) => (0, Next::Exhausted),
                        (_, false) => (1, Next::At(third)),
                        (3, true) => (1, Next::Exhausted),
                        _ => (2, Next::At(fourth)),
                    };
                    if cost > 0 {
                        assert_eq!(
                            plan.next(cursor, cost - 1),
                            Err(Error::BudgetExceeded),
                            "{input}"
                        );
                    }
                    assert_eq!(plan.next(cursor, cost), Ok(answer), "{input}");
                }
            }
        }
    }
}

#[test]
fn ranked_utc_preload_debits_only_surviving_prefix() {
    let start = t("20240101T000000Z");
    let at = |i: i64| instant(start.unix_seconds() + i);
    let window = start..at(6);
    // The same surviving dates with different spellings and grouping.
    // Second 2 overlaps the rule. The second input cancels second 3.
    for dates in [
        "RDATE:20240101T000002Z,20240101T000004Z,20240101T000005Z\nEXDATE:20240101T000001Z",
        concat!(
            "EXDATE:20240101T000003Z,20240101T000001Z\n",
            "RDATE:20240101T000005Z,20240101t000003z,20240101T000004Z\n",
            "RDATE:20240101T000002Z,20240101t000002z,20240101T000005Z\n",
            "EXDATE:20240101t000001z",
        ),
    ] {
        let source = format!(
            "DTSTART:{start}\nRRULE:FREQ=SECONDLY;UNTIL={}\n{dates}",
            at(2)
        );
        let schedule = Schedule::parse(&source).unwrap();
        let plan = schedule.compile().unwrap();
        // Page one preloads 2 and 4, then visits 0 and 1. On page two
        // the same preload leaves 4 as the largest hit, so 1 and 2
        // both cost work even though 1 is removed and 2 is a duplicate.
        let mut cursor = None;
        for (hit, cost, more) in [(0, 4, true), (2, 4, true), (4, 2, true), (5, 1, false)] {
            let request = |work| {
                let limits = Limits { items: 1, work };
                match cursor {
                    None => plan.between(window.clone(), limits),
                    Some(last) => plan.resume(window.clone(), last, limits),
                }
            };
            assert_eq!(
                request(cost - 1),
                Err(Error::BudgetExceeded),
                "{source} at {hit}"
            );
            let page = request(cost).unwrap();
            assert_eq!(page.items, [at(hit)], "{source}");
            assert_eq!(page.more, more.then_some(at(hit)));
            cursor = page.more;
        }
    }
}

#[test]
fn ranked_points_with_duplicate_final_second() {
    let last = t("99991231T235959Z");
    let before = instant(last.unix_seconds() - 1);
    for (freq, width) in [
        ("SECONDLY", 1),
        ("MINUTELY", 60),
        ("HOURLY", 3600),
        ("DAILY", 86400),
        ("WEEKLY", 604800),
    ] {
        let seed = instant(last.unix_seconds() - width);
        for excluded in [false, true] {
            let mut source =
                format!("DTSTART:{seed}\nRRULE:FREQ={freq};COUNT=2\nRDATE:{last},99991231t235959z");
            if excluded {
                source.push_str(&format!("\nEXDATE:{last}"));
            }
            let schedule = Schedule::parse(&source).unwrap();
            let plan = schedule.compile().unwrap();
            // The surviving addition fills the one-item collector. Only
            // SECONDLY starts its last period at that exact cutoff.
            // Exclusion removes the preload but leaves a charged rule visit.
            let cost = if excluded || width == 1 { 1 } else { 2 };
            assert_eq!(plan.next(last, 0), Ok(Next::Exhausted), "{source}");
            assert_eq!(
                plan.matches(last, cost - 1),
                Err(Error::BudgetExceeded),
                "{source}"
            );
            assert_eq!(
                plan.next(before, cost - 1),
                Err(Error::BudgetExceeded),
                "{source}"
            );
            assert_eq!(plan.matches(last, cost), Ok(!excluded), "{source}");
            let expected = if excluded {
                Next::Exhausted
            } else {
                Next::At(last)
            };
            assert_eq!(plan.next(before, cost), Ok(expected), "{source}");
        }
    }
}

#[test]
fn ranked_public_window_guards_precede_work() {
    let seed = t("99991231T235950Z");
    let at = |i: i64| instant(seed.unix_seconds() + i);
    let schedule =
        Schedule::parse("DTSTART:99991231T235950Z\nRRULE:FREQ=SECONDLY;INTERVAL=2;COUNT=5")
            .unwrap();
    let plan = schedule.compile().unwrap();
    for items in [0, 1, 65536, 65537, usize::MAX] {
        let limits = Limits { items, work: 0 };
        let invalid = Err(Error::Invalid(Reason::RangeOrPageSize));
        assert_eq!(plan.between(at(9)..seed, limits), invalid);
        for last in [seed, at(9)] {
            assert_eq!(
                plan.resume(at(1)..at(9), last, limits),
                Err(Error::Invalid(Reason::Cursor))
            );
        }
        // The last included second is a hit. Its strict suffix is empty.
        let empty = match items {
            0 => invalid,
            1..=65536 => Ok(Page {
                items: vec![],
                more: None,
            }),
            _ => Err(Error::InputLimit),
        };
        assert_eq!(plan.resume(seed..at(9), at(8), limits), empty);
        assert_eq!(plan.between(at(9)..at(9), limits), empty);
    }
    // An off-grid cursor is a lower bound, independent of prior pages.
    let resume = |items, work| plan.resume(seed..at(9), at(3), Limits { items, work });
    assert_eq!(resume(1, 1), Err(Error::BudgetExceeded));
    assert_eq!(
        resume(1, 2),
        Ok(Page {
            items: vec![at(4)],
            more: Some(at(4))
        })
    );
    assert_eq!(
        resume(65536, 3),
        Ok(Page {
            items: vec![at(4), at(6), at(8)],
            more: None
        })
    );
}

#[test]
fn cutoff_charges_a_new_period_but_skips_a_late_additional_candidate() {
    let first = t("20250101T001500Z");
    let second = t("20250101T011500Z");
    // Both plans generate 00:15 and 01:15. With an exclusive end at
    // 01:15, the hourly plan has already entered the 01:00 period.
    // The daily plan can stop before charging for its second candidate.
    for (rule, cost) in [("HOURLY;BYMINUTE=15", 2), ("DAILY;BYHOUR=0,1", 1)] {
        let source = format!("DTSTART:{first}\nRRULE:FREQ={rule};COUNT=2");
        let schedule = Schedule::parse(&source).unwrap();
        let plan = schedule.compile().unwrap();
        let page = |end, work| plan.between(first..end, Limits { items: 1, work });
        assert_eq!(page(second, cost - 1), Err(Error::BudgetExceeded));
        assert_eq!(
            page(second, cost),
            Ok(Page {
                items: vec![first],
                more: None
            })
        );
        let later = instant(second.unix_seconds() + 1);
        assert_eq!(page(later, 1), Err(Error::BudgetExceeded));
        assert_eq!(
            page(later, 2),
            Ok(Page {
                items: vec![first],
                more: Some(first)
            })
        );
    }
}

#[test]
fn maximum_count_and_work_on_filtered_candidates() {
    let seed = t("20250201T000000Z");
    let second = t("20250201T000001Z");
    let extra = t("20250201T000002Z");
    let end = t("20250201T000003Z");
    let input = |bound: &str| {
        format!(
            "DTSTART:{seed}\nRRULE:FREQ=MINUTELY;BYSECOND=0,1{bound}\nEXDATE:{seed}\nRDATE:{extra}"
        )
    };
    assert!(matches!(
        Schedule::parse(&input(";COUNT=2147483648")),
        Err(Error::Invalid(_))
    ));
    for bound in [";COUNT=2147483647", ""] {
        let schedule = Schedule::parse(&input(bound)).unwrap();
        let plan = schedule.compile().unwrap();
        let page = |work| plan.between(seed..end, Limits { items: 2, work });
        // Preload the addition, charge the period whose first hit is
        // excluded, then pay separately for the second candidate.
        for work in 0..3 {
            assert_eq!(page(work), Err(Error::BudgetExceeded));
        }
        for work in [3, usize::MAX] {
            assert_eq!(
                page(work),
                Ok(Page {
                    items: vec![second, extra],
                    more: None
                })
            );
        }
    }
}

#[test]
fn ranked_seek_beyond_maximum_count_charges_only_surviving_additions() {
    let seed = t("00010101T000000Z");
    let count = i64::from(i32::MAX);
    for (freq, width) in [("SECONDLY", 1), ("MINUTELY", 60)] {
        let at = |rank: i64| instant(seed.unix_seconds() + width * rank);
        let last = at(count - 1);
        let far = at(1_i64 << 32);
        let end = at((1_i64 << 32) + 1);
        let source = format!(
            "DTSTART:{seed}\nRRULE:FREQ={freq};COUNT={count}\nRDATE:{far},{far},{}\nEXDATE:{}",
            at(count),
            at(count)
        );
        let schedule = Schedule::parse(&source).unwrap();
        let plan = schedule.compile().unwrap();
        let page = |lo, work| plan.between(lo..end, Limits { items: 1, work });
        assert_eq!(page(last, 1), Err(Error::BudgetExceeded));
        let first = page(last, 2).unwrap();
        assert_eq!(first.items, [last]);
        let suffix = Page {
            items: vec![far],
            more: None,
        };
        for lo in [at(count), far] {
            assert_eq!(page(lo, 0), Err(Error::BudgetExceeded));
            assert_eq!(page(lo, 1).unwrap(), suffix);
        }
        assert_eq!(
            plan.resume(last..end, first.more.unwrap(), Limits { items: 1, work: 1 })
                .unwrap(),
            suffix
        );
        assert_eq!(plan.next(far, 0), Ok(Next::Exhausted));
    }
}

#[test]
fn ranked_weekly_inherits_seed_weekday_across_every_week_start() {
    // Monday is the first supported date. With WKST=TU it is the
    // last day in each period and the initial week is clipped to one day.
    let seed = t("00010101T000017Z");
    let third = t("00010115T000017Z");
    let fourth = t("00010122T000017Z");
    for wkst in ["MO", "TU", "WE", "TH", "FR", "SA", "SU"] {
        let source =
            format!("DTSTART:{seed}\nRRULE:FREQ=WEEKLY;WKST={wkst};COUNT=4\nEXDATE:{third}");
        let schedule = Schedule::parse(&source).unwrap();
        let plan = schedule.compile().unwrap();
        let after = instant(third.unix_seconds() - 1);
        assert_eq!(plan.next(after, 1), Err(Error::BudgetExceeded), "{wkst}");
        assert_eq!(plan.next(after, 2), Ok(Next::At(fourth)), "{wkst}");
        assert_eq!(plan.next(fourth, 0), Ok(Next::Exhausted), "{wkst}");
    }
}

#[test]
fn counted_weekday_cycles_match_generic_at_every_debit() {
    let start = t("20240101T012317Z"); // Monday
    let at = |days: i64| instant(start.unix_seconds() + days * 86400);
    for interval in [1, 2, 7, 13] {
        for days in ["MO", "MO,FR,SU", "MO,TU,WE,TH,FR"] {
            for count in [1, 5, 6, 11, 30] {
                let rule = format!("DTSTART:{start}\nRRULE:FREQ=DAILY;INTERVAL={interval};BYDAY={days};COUNT={count}");
                let dates = format!(
                    "\nRDATE:{},{}\nEXDATE:{},{}",
                    at(22 * interval),
                    at(24 * interval),
                    start,
                    at(21 * interval)
                );
                let a = Schedule::parse(&format!("{rule}{dates}")).unwrap();
                let b = Schedule::parse(&format!("{rule};BYSECOND=17{dates}")).unwrap();
                let fast = a.compile().unwrap();
                let slow = b.compile().unwrap();
                let lo = at(21 * interval);
                let window = lo..at(30 * interval);
                for work in 0..=33 {
                    let limits = Limits { items: 1, work };
                    assert_eq!(fast.next(lo, work), slow.next(lo, work), "{rule} {work}");
                    assert_eq!(
                        fast.matches(lo, work),
                        slow.matches(lo, work),
                        "{rule} {work}"
                    );
                    assert_eq!(
                        fast.between(window.clone(), limits),
                        slow.between(window.clone(), limits),
                        "{rule} {work}"
                    );
                    assert_eq!(
                        fast.resume(window.clone(), at(22 * interval), limits),
                        slow.resume(window.clone(), at(22 * interval), limits),
                        "{rule} {work}"
                    );
                }
            }
        }
    }
}

#[test]
fn counted_uniform_periods_match_generic_at_every_debit() {
    // Listing every month keeps the same candidates but disables the skip.
    let start = t("20240101T012317Z"); // Monday
    let at = |days: i64| instant(start.unix_seconds() + days * 86400);
    for (rule, generic, step) in [
        ("FREQ=WEEKLY;BYDAY=MO,WE,FR", "", 7),
        ("FREQ=WEEKLY;INTERVAL=2;BYDAY=MO,TU,WE,TH,FR", "", 14),
        ("FREQ=WEEKLY;BYDAY=MO,SU;BYHOUR=1,5", "", 7),
        ("FREQ=WEEKLY;BYDAY=MO,TU,SA;BYSETPOS=1,-1", "", 7),
        ("FREQ=WEEKLY;BYDAY=MO,TU;BYSETPOS=1,9", "", 7),
        ("FREQ=DAILY;BYHOUR=1,9;BYMINUTE=23,40", "", 1),
        ("FREQ=MONTHLY", "", 31),
        ("FREQ=MONTHLY;INTERVAL=3;BYMONTHDAY=1,15,28", "", 92),
        ("FREQ=MONTHLY;BYMONTHDAY=-28,-31", "", 31),
        ("FREQ=MONTHLY;BYDAY=1MO,3WE,4SU", "", 31),
        ("FREQ=MONTHLY;BYDAY=1MO,-1FR", "", 31),
        ("FREQ=MONTHLY;BYDAY=1MO,5WE", "", 31),
        ("FREQ=YEARLY", ";BYMONTH=1", 366),
    ] {
        let all = ";BYMONTH=1,2,3,4,5,6,7,8,9,10,11,12";
        let generic = if generic.is_empty() { all } else { generic };
        for count in [1, 3, 4, 10, 11, 13, 40] {
            for periods in [0, 1, 2, 4, 6] {
                let lo = at(periods * step);
                let dates = format!(
                    "\nRDATE:{},{}\nEXDATE:{},{}",
                    at(periods * step + 1),
                    at(3 * step),
                    start,
                    lo
                );
                let a = format!("DTSTART:{start}\nRRULE:{rule};COUNT={count}{dates}");
                let b = format!("DTSTART:{start}\nRRULE:{rule}{generic};COUNT={count}{dates}");
                let fast = Schedule::parse(&a).unwrap();
                let slow = Schedule::parse(&b).unwrap();
                let (fast, slow) = (fast.compile().unwrap(), slow.compile().unwrap());
                let window = lo..at((periods + 3) * step);
                for work in 0..=45 {
                    let limits = Limits { items: 2, work };
                    assert_eq!(fast.next(lo, work), slow.next(lo, work), "{a} {work}");
                    assert_eq!(fast.matches(lo, work), slow.matches(lo, work), "{a} {work}");
                    let page = fast.between(window.clone(), limits);
                    assert_eq!(page, slow.between(window.clone(), limits), "{a} {work}");
                    if let Ok(Page { more: Some(m), .. }) = page {
                        assert_eq!(
                            fast.resume(window.clone(), m, limits),
                            slow.resume(window.clone(), m, limits),
                            "{a} {work}"
                        );
                    }
                }
            }
        }
    }
}

#[test]
fn counted_skip_makes_distant_queries_cheap_without_changing_the_debit() {
    // Sixty years of weeks cost 3,131 logical periods but need no scan.
    // The fifth weekday of each skipped week is charged as an extra candidate.
    let s = Schedule::parse(
        "DTSTART:19900101T090000Z\nRRULE:FREQ=WEEKLY;BYDAY=MO,TU,WE,TH,FR;COUNT=20000\nEXDATE:20500103T090000Z",
    )
    .unwrap();
    let plan = s.compile().unwrap();
    let after = t("20500101T090000Z");
    let cost = (0..40000)
        .find(|&w| plan.next(after, w) != Err(Error::BudgetExceeded))
        .unwrap();
    assert_eq!(plan.next(after, cost), Ok(Next::At(t("20500104T090000Z"))));
    let generic = Schedule::parse(
        "DTSTART:19900101T090000Z\nRRULE:FREQ=WEEKLY;BYDAY=MO,TU,WE,TH,FR;COUNT=20000;BYMONTH=1,2,3,4,5,6,7,8,9,10,11,12\nEXDATE:20500103T090000Z",
    )
    .unwrap();
    let generic = generic.compile().unwrap();
    assert_eq!(generic.next(after, cost - 1), Err(Error::BudgetExceeded));
    assert_eq!(generic.next(after, cost), plan.next(after, cost));
}
