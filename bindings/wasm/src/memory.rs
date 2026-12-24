//! The buffers that the caller writes and reads.
//!
//! The module owns each buffer and knows its size, so an address is looked up
//! and never dereferenced. A wrong address or length is then a status, and no
//! code here is unsafe.
use crate::problem::{Own, Problem};
use std::collections::BTreeMap;

/// Enough for every field, and for a typed array over any column.
const ALIGN: usize = 8;

/// The buffer is the part of `bytes` from `offset`.
#[derive(Debug)]
struct Block {
    bytes: Vec<u8>,
    offset: usize,
}

/// Live buffers by address.
#[derive(Debug, Default)]
pub struct Memory(BTreeMap<usize, Block>);

impl Memory {
    /// A zeroed buffer of `len` bytes, aligned to 8. 0 if there is no memory.
    pub fn alloc(&mut self, len: usize) -> usize {
        // One byte at least, so that every buffer has its own address.
        let Some(size) = len.max(1).checked_add(ALIGN - 1) else {
            return 0;
        };
        let mut bytes = Vec::new();
        if bytes.try_reserve_exact(size).is_err() {
            return 0;
        }
        bytes.resize(size, 0);
        // The caller writes through this address between calls. Exposing the
        // pointer tells the compiler that the bytes can change then. The
        // vector never grows or shrinks, so the address stays valid.
        let base = bytes.as_mut_ptr().expose_provenance();
        let offset = base.next_multiple_of(ALIGN) - base;
        bytes.truncate(offset + len.max(1));
        self.0.insert(base + offset, Block { bytes, offset });
        base + offset
    }

    /// Release the buffer that starts at `address`.
    pub fn free(&mut self, address: usize) -> Result<(), Problem> {
        let block = self.0.remove(&address);
        block.map(drop).ok_or(Problem::Own(Own::BadBuffer))
    }

    /// The bytes of a range within one buffer. An empty range needs none.
    pub fn read(&self, address: usize, len: usize) -> Result<&[u8], Problem> {
        if len == 0 {
            return Ok(&[]);
        }
        let found = self.0.range(..=address).next_back();
        found
            .and_then(|(&start, block)| {
                let from = block.offset + (address - start);
                block.bytes.get(from..from.checked_add(len)?)
            })
            .ok_or(Problem::Own(Own::BadBuffer))
    }

    fn write(&mut self, address: usize, len: usize) -> Result<&mut [u8], Problem> {
        if len == 0 {
            return Ok(&mut []);
        }
        let found = self.0.range_mut(..=address).next_back();
        found
            .and_then(|(&start, block)| {
                let from = block.offset + (address - start);
                block.bytes.get_mut(from..from.checked_add(len)?)
            })
            .ok_or(Problem::Own(Own::BadBuffer))
    }

    /// Check that a column of `n` values is within one buffer.
    pub fn check<T: Field>(&self, address: usize, n: usize) -> Result<(), Problem> {
        self.read(address, size::<T>(n)?).map(drop)
    }

    /// Copy a column of `n` values out.
    pub fn load<T: Field>(&self, address: usize, n: usize) -> Result<Vec<T>, Problem> {
        let bytes = self.read(address, size::<T>(n)?)?;
        Ok(bytes.chunks_exact(T::SIZE).map(T::get).collect())
    }

    /// Copy a column in.
    pub fn store<T: Field>(&mut self, address: usize, values: &[T]) -> Result<(), Problem> {
        let bytes = self.write(address, size::<T>(values.len())?)?;
        for (field, value) in bytes.chunks_exact_mut(T::SIZE).zip(values) {
            value.put(field);
        }
        Ok(())
    }
}

fn size<T: Field>(n: usize) -> Result<usize, Problem> {
    n.checked_mul(T::SIZE).ok_or(Problem::Own(Own::BadBuffer))
}

/// A value of fixed width, little-endian. `get` and `put` take `SIZE` bytes.
pub trait Field: Copy {
    /// Its width in bytes.
    const SIZE: usize;
    /// Read it.
    fn get(bytes: &[u8]) -> Self;
    /// Write it.
    fn put(self, bytes: &mut [u8]);
}

macro_rules! field {
    ($($type:ty)*) => {$(
        impl Field for $type {
            const SIZE: usize = size_of::<$type>();
            fn get(bytes: &[u8]) -> Self {
                let mut value = [0; size_of::<$type>()];
                value.copy_from_slice(bytes);
                Self::from_le_bytes(value)
            }
            fn put(self, bytes: &mut [u8]) {
                bytes.copy_from_slice(&self.to_le_bytes());
            }
        }
    )*};
}
field!(u8 u32 i64);
