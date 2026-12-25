//! The names of Kani that the harnesses in `src/` use, with their types and
//! nothing else. `mise run kani-types` compiles the harnesses against them.
//!
//! THIS PROVES NOTHING. No harness runs, no value is chosen, and no assertion,
//! bound, stub or witness is checked. It only shows that the harnesses still
//! compile after a change. Only `mise run kani` checks them.
pub use kani_macros::*;

pub trait Arbitrary: Sized {}
macro_rules! arbitrary {
    ($($type:ty)*) => {$(impl Arbitrary for $type {})*};
}
arbitrary!(u8 u16 u32 u64 u128 usize i8 i16 i32 i64 i128 isize bool char);
impl<T: Arbitrary, const N: usize> Arbitrary for [T; N] {}
impl<T: Arbitrary> Arbitrary for Option<T> {}
impl<A: Arbitrary, B: Arbitrary> Arbitrary for (A, B) {}
impl<A: Arbitrary, B: Arbitrary, C: Arbitrary> Arbitrary for (A, B, C) {}
impl<A: Arbitrary, B: Arbitrary, C: Arbitrary, D: Arbitrary> Arbitrary for (A, B, C, D) {}
impl<A: Arbitrary, B: Arbitrary, C: Arbitrary, D: Arbitrary, E: Arbitrary> Arbitrary
    for (A, B, C, D, E)
{
}

const TYPES_ONLY: &str = "design/kani_types gives types only and proves nothing";

pub fn any<T: Arbitrary>() -> T {
    unimplemented!("{TYPES_ONLY}")
}
pub fn assume(_: bool) {
    unimplemented!("{TYPES_ONLY}")
}
#[macro_export]
macro_rules! cover {
    ($condition:expr $(, $message:literal)? $(,)?) => {
        let _: bool = $condition;
    };
}
pub mod arbitrary {
    pub fn any_slice_ref_unbounded<T>() -> &'static [T] {
        unimplemented!("{}", super::TYPES_ONLY)
    }
}
pub mod vec {
    pub fn exact_vec<T: super::Arbitrary, const N: usize>() -> Vec<T> {
        unimplemented!("{}", super::TYPES_ONLY)
    }
}
