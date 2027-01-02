use super::*;
// luciwasmi: imports for the tests of the grow counter of [`Memory::grow_count`].
use crate::{LimiterError, ResourceLimiter, ResourceLimiterRef};

fn memory_type(minimum: u32, maximum: impl Into<Option<u32>>) -> MemoryType {
    let mut b = MemoryType::builder();
    b.min(u64::from(minimum));
    b.max(maximum.into().map(u64::from));
    b.build().unwrap()
}

#[test]
fn subtyping_works() {
    assert!(memory_type(0, 1).is_subtype_of(&memory_type(0, 1)));
    assert!(memory_type(0, 1).is_subtype_of(&memory_type(0, 2)));
    assert!(!memory_type(0, 2).is_subtype_of(&memory_type(0, 1)));
    assert!(memory_type(2, None).is_subtype_of(&memory_type(1, None)));
    assert!(memory_type(0, None).is_subtype_of(&memory_type(0, None)));
    assert!(memory_type(0, 1).is_subtype_of(&memory_type(0, None)));
    assert!(!memory_type(0, None).is_subtype_of(&memory_type(0, 1)));
}

#[test]
fn memory32_absolute_max_with_1_byte_pages() {
    let build = |min: u64, max: Option<u64>| {
        let mut b = MemoryType::builder();
        b.page_size_log2(0).min(min).max(max);
        b.build()
    };
    assert!(build(u64::from(u32::MAX), None).is_ok());
    assert!(build(0, Some(u64::from(u32::MAX))).is_ok());
    assert!(build(1 << 32, None).is_err());
    assert!(build(0, Some(1 << 32)).is_err());
}

// luciwasmi: tests for the grow counter of [`Memory::grow_count`].

/// A [`ResourceLimiter`] that denies every requested memory growth.
struct DenyGrowth;

impl ResourceLimiter for DenyGrowth {
    fn memory_growing(
        &mut self,
        _current: usize,
        _desired: usize,
        _maximum: Option<usize>,
    ) -> Result<bool, LimiterError> {
        Ok(false)
    }

    fn table_growing(
        &mut self,
        _current: usize,
        _desired: usize,
        _maximum: Option<usize>,
    ) -> Result<bool, LimiterError> {
        Ok(false)
    }

    fn instances(&self) -> usize {
        usize::MAX
    }

    fn tables(&self) -> usize {
        usize::MAX
    }

    fn memories(&self) -> usize {
        usize::MAX
    }
}

/// Grows `memory` by `delta` pages without any resource limits.
fn grow(memory: &mut Memory, delta: u64) -> Result<u64, MemoryError> {
    memory.grow(delta, None, &mut ResourceLimiterRef::default())
}

#[test]
fn grow_count_starts_at_zero() {
    let memory = Memory::new(memory_type(1, None), &mut ResourceLimiterRef::default()).unwrap();
    assert_eq!(memory.grow_count(), 0);
}

#[test]
fn grow_count_counts_every_successful_grow() {
    let mut memory = Memory::new(memory_type(1, None), &mut ResourceLimiterRef::default()).unwrap();
    assert_eq!(grow(&mut memory, 2).unwrap(), 1);
    assert_eq!(memory.grow_count(), 1);
    assert_eq!(memory.size(), 3);
    assert_eq!(grow(&mut memory, 1).unwrap(), 3);
    assert_eq!(memory.grow_count(), 2);
    assert_eq!(memory.size(), 4);
}

#[test]
fn grow_count_counts_grow_by_zero() {
    let mut memory = Memory::new(memory_type(1, None), &mut ResourceLimiterRef::default()).unwrap();
    assert_eq!(grow(&mut memory, 0).unwrap(), 1);
    assert_eq!(memory.grow_count(), 1);
    assert_eq!(memory.size(), 1);
    assert_eq!(grow(&mut memory, 0).unwrap(), 1);
    assert_eq!(memory.grow_count(), 2);
}

#[test]
fn grow_count_ignores_denied_grows() {
    // the growth is denied by the declared maximum of the memory
    let mut memory = Memory::new(memory_type(1, 2), &mut ResourceLimiterRef::default()).unwrap();
    assert!(grow(&mut memory, 5).is_err());
    assert_eq!(memory.grow_count(), 0);
    assert_eq!(memory.size(), 1);
    // the growth is denied by the resource limiter
    let mut limiter = DenyGrowth;
    let mut memory = Memory::new(memory_type(1, None), &mut ResourceLimiterRef::default()).unwrap();
    let error = memory
        .grow(
            1,
            None,
            &mut ResourceLimiterRef::from(&mut limiter as &mut dyn ResourceLimiter),
        )
        .unwrap_err();
    assert!(matches!(error, MemoryError::OutOfBoundsGrowth));
    assert_eq!(memory.grow_count(), 0);
    assert_eq!(memory.size(), 1);
}

#[test]
fn memories_have_separate_grow_counts() {
    let mut fst = Memory::new(memory_type(1, None), &mut ResourceLimiterRef::default()).unwrap();
    let snd = Memory::new(memory_type(1, None), &mut ResourceLimiterRef::default()).unwrap();
    grow(&mut fst, 0).unwrap();
    grow(&mut fst, 1).unwrap();
    assert_eq!(fst.grow_count(), 2);
    assert_eq!(snd.grow_count(), 0);
}
