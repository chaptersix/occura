//! Check the production map body once at an arbitrary index. Range and
//! Iterator::map supply the traversal order under their standard contracts.
struct Product<'a> {
    full: usize,
    positions: &'a [usize],
}
impl Product<'_> {
    fn at(&self, i: usize) -> i64 {
        assert!(i < self.full);
        i as i64
    }
}
include!("lookup.rs");

#[kani::proof]
fn positioned_lookup() {
    let full = kani::any::<u32>() as usize;
    let len = kani::any::<u16>() as usize;
    let explicit: bool = kani::any();
    kani::assume(full <= 31_622_400 && len <= 732 && len <= full);
    kani::assume(explicit || len == 0);
    let storage: [usize; 732] = kani::any();
    let product = Product {
        full,
        positions: &storage[..len],
    };
    let size = if explicit { len } else { full };
    kani::cover!(explicit && full > 0 && size == 0, "empty selection");
    let probe = kani::any::<u32>() as usize;
    kani::assume(probe < size);
    let expected = if explicit {
        let rank = storage[probe];
        kani::assume(rank < full);
        rank as i64
    } else {
        probe as i64
    };
    let actual = product.lookup(probe);
    assert!(actual == expected);
    kani::cover!(!explicit && actual == 31_622_399, "unfiltered last");
    kani::cover!(
        explicit && probe == 731 && actual == 31_622_399,
        "last selected"
    );
}
