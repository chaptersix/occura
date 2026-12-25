//! The attributes of Kani, without an effect. See kani.rs.
use proc_macro::TokenStream;

/// Keeps the harness as an unused function, so that it is type-checked.
#[proc_macro_attribute]
pub fn proof(_: TokenStream, harness: TokenStream) -> TokenStream {
    let mut out: TokenStream = "#[allow(dead_code)]".parse().unwrap();
    out.extend(harness);
    out
}

macro_rules! ignored {
    ($($name:ident)*) => {$(
        #[proc_macro_attribute]
        pub fn $name(_: TokenStream, item: TokenStream) -> TokenStream {
            item
        }
    )*};
}
ignored!(unwind stub loop_invariant loop_modifies);
