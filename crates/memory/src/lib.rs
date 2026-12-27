//! Takes memory in a way that can fail. The ordinary way restarts the radio when there is none, and
//! sound needs a lot of it, as much as strangers on the internet like.

#![no_std]

extern crate alloc;

use alloc::{boxed::Box, string::String, vec::Vec};
use core::fmt::{self, Write};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OutOfMemory;

/// Makes room for `more` values.
pub fn reserve<T>(all: &mut Vec<T>, more: usize) -> Result<(), OutOfMemory> {
    all.try_reserve(more).map_err(|_| OutOfMemory)
}

/// An empty list with room for `count` values and not much more.
pub fn room<T>(count: usize) -> Result<Vec<T>, OutOfMemory> {
    let mut all = Vec::new();
    all.try_reserve_exact(count).map_err(|_| OutOfMemory)?;
    Ok(all)
}

pub fn zeros<T: Clone + Default>(count: usize) -> Result<Vec<T>, OutOfMemory> {
    let mut all = room(count)?;
    all.resize(count, T::default());
    Ok(all)
}

/// Appends `more`.
pub fn append<T: Copy>(all: &mut Vec<T>, more: &[T]) -> Result<(), OutOfMemory> {
    reserve(all, more.len())?;
    all.extend_from_slice(more);
    Ok(())
}

/// Like `Box::new`; the array keeps the box free of tricks.
pub fn boxed<T>(value: T) -> Result<Box<[T; 1]>, OutOfMemory> {
    let mut one = room(1)?;
    one.push(value);
    one.into_boxed_slice().try_into().map_err(|_| OutOfMemory)
}

/// Like `to_owned`.
pub fn copied(text: &str) -> Result<String, OutOfMemory> {
    let mut copy = String::new();
    copy.try_reserve_exact(text.len()).map_err(|_| OutOfMemory)?;
    copy.push_str(text);
    Ok(copy)
}

/// Like `collect`.
pub fn collected(characters: impl IntoIterator<Item = char>) -> Result<String, OutOfMemory> {
    let mut text = Growing::default();
    characters.into_iter().try_for_each(|c| text.write_char(c)).map_err(|_| OutOfMemory)?;
    Ok(text.0)
}

/// Like `format!`, for `format_args!`.
pub fn composed(text: fmt::Arguments<'_>) -> Result<String, OutOfMemory> {
    let mut all = Growing::default();
    all.write_fmt(text).map_err(|_| OutOfMemory)?;
    Ok(all.0)
}

/// Like `String::from_utf8_lossy`.
pub fn lossy(data: &[u8]) -> Result<String, OutOfMemory> {
    collected(data.utf8_chunks().flat_map(|chunk| {
        let damaged = (!chunk.invalid().is_empty()).then_some(char::REPLACEMENT_CHARACTER);
        chunk.valid().chars().chain(damaged)
    }))
}

#[derive(Default)]
struct Growing(String);

impl Write for Growing {
    fn write_str(&mut self, text: &str) -> fmt::Result {
        self.0.try_reserve(text.len()).map_err(|_| fmt::Error)?;
        self.0.push_str(text);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn texts() {
        assert_eq!(copied("Кино").as_deref(), Ok("Кино"));
        assert_eq!(composed(format_args!("{}:{:02X}", "a", 7)).as_deref(), Ok("a:07"));
        for data in [&b"a\xFFb"[..], b"\xD0", b"", "Кино".as_bytes()] {
            assert_eq!(lossy(data), Ok(String::from_utf8_lossy(data).into_owned()));
        }
    }

    #[test]
    fn too_much_is_an_error() {
        assert_eq!(room::<u64>(usize::MAX / 8), Err(OutOfMemory));
        assert_eq!(boxed(5).map(|value| *value), Ok([5]));
    }
}
