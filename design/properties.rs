mod model;
use occura::recurrence::*;
use proptest::prelude::*;
use proptest::test_runner::FileFailurePersistence;

fn config() -> ProptestConfig {
    ProptestConfig {
        failure_persistence: Some(Box::new(FileFailurePersistence::WithSource(
            "proptest-regressions",
        ))),
        ..ProptestConfig::default()
    }
}
proptest! {
    #![proptest_config(config())]
    #[test]
    fn reference(input in any::<[u8;12]>()) {
        model::check(input);
    }

    // Invert a piecewise clock by trying every distinct offset in each
    // interval. Literal matching includes every inverse, even across a fold.
    #[test]
    fn invert_clock(old in -43200i32..43200, delta in 1i32..7201,
                    forward in any::<bool>(), distance in -7201i64..7202) {
        let new = if forward {old+delta} else {old-delta};
        let transition=Transition{at:Instant::from_unix(0).unwrap(),offset:new};
        let changes=[transition];
        let z=Zone::new("Test","1",old,&changes).unwrap();
        let local=i64::from(old)+distance;
        let nominal=Instant::from_unix(local).unwrap().to_string();
        let schedule=Schedule::parse(&format!("DTSTART;TZID=Test:{}",nominal.trim_end_matches('Z'))).unwrap();
        let plan=schedule.compile_in(z,LITERAL_CLOCK).unwrap();
        let expected:Vec<_>=[old,new].into_iter().map(|o|local-i64::from(o))
            .filter(|&t| t+i64::from(if t<0{old}else{new})==local)
            .map(|t|Instant::from_unix(t).unwrap()).collect();
        let page=plan.between(Instant::from_unix(-20000).unwrap()..Instant::from_unix(20000).unwrap(),Limits::default()).unwrap();
        prop_assert_eq!(page.items,expected);
    }

    #[test]
    fn text_is_total(s in ".{0,256}"){
        if let Ok(schedule)=Schedule::parse(&s) {
            prop_assert_eq!(schedule.source(),s.as_str());
        }
        if let Ok(rule)=RRule::parse(&s){
            prop_assert_eq!(rule.source(),s.as_str());
        }
    }
}
