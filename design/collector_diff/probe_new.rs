// Appended to a copy of query.rs. Records each `reached` call as its index,
// used, start and the length of `items` after the retained instants are added.
// It panics at call number `most`, so that a huge budget cannot scan for long.
impl super::Plan {
    #[allow(clippy::too_many_arguments)]
    pub fn probe(
        &self,
        restart: (i64, i64),
        window: Range<i64>,
        cap: usize,
        work: usize,
        most: usize,
        steps: &mut Vec<(i64, i64, i64, usize)>,
        items: &mut Vec<i64>,
    ) -> Result<Vec<i64>, Error> {
        fn read<S: Instants>(from: &Retained<S>, to: &mut Vec<i64>) {
            match from {
                Retained::Point(t) => to.extend(t),
                Retained::Page(set) => to.extend(set.iter()),
                Retained::Spans(_) => unreachable!("no search for spans"),
            }
        }
        struct Trace<'a> {
            most: usize,
            steps: &'a mut Vec<(i64, i64, i64, usize)>,
            items: &'a mut Vec<i64>,
        }
        impl Reached for Trace<'_> {
            fn reached<S: Instants>(&mut self, index: i64, used: i64, start: i64, out: &Retained<S>) {
                read(out, self.items);
                self.steps.push((index, used, start, self.items.len()));
                assert!(self.steps.len() < self.most);
            }
        }
        let mut trace = Trace { most, steps, items };
        let found = self.0.collect_from(restart, &mut trace, window, cap, work)?;
        let mut all = Vec::new();
        read(&found, &mut all);
        Ok(all)
    }
}
impl super::Plan {
    /// Whether the rule has COUNT and as many candidates in every period.
    pub fn uniform(&self) -> bool {
        let (rule, seed) = (self.0.schedule.rule.as_ref(), self.0.schedule.start);
        rule.zip(seed)
            .is_some_and(|(rule, seed)| rule.count.is_some() && rule.uniform(date(seed / DAY)))
    }
}
impl super::Plan {
    /// The public inclusive query, whose name differs between the trees.
    pub fn at_or_after(&self, t: Instant, work: usize) -> Result<Next, Error> {
        self.next_at_or_after(t, work)
    }
}
