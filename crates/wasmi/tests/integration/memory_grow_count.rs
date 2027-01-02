//! Tests for the grow counter of [`Memory`], see [`Memory::grow_count`].

use wasmi::{
    Engine,
    Error,
    Extern,
    Instance,
    Memory,
    MemoryType,
    Module,
    Store,
    StoreLimitsBuilder,
    TypedFunc,
};

fn test_setup() -> Store<()> {
    let engine = Engine::default();
    Store::new(&engine, ())
}

/// Instantiates `wasm` in `store` and returns the instance.
///
/// # Panics
///
/// If the module cannot be compiled or instantiated.
fn instantiate(store: &mut Store<()>, wasm: &str) -> Result<Instance, Error> {
    let module = Module::new(store.engine(), wasm)?;
    Instance::new(store, &module, &[])
}

/// Returns the exported `func` of type `(i32) -> i32` named `grow`.
fn grow_func(store: &Store<()>, instance: &Instance) -> Result<TypedFunc<i32, i32>, Error> {
    instance
        .get_func(store, "grow")
        .unwrap()
        .typed::<i32, i32>(store)
}

#[test]
fn memory_grow_of_constant_zero_advances_grow_count() -> Result<(), Error> {
    let mut store = test_setup();
    let instance = instantiate(
        &mut store,
        r#"
            (module
                (memory (export "mem") 1)
                (func (export "grow") (param $delta i32) (result i32)
                    (memory.grow (i32.const 0))
                )
            )
        "#,
    )?;
    let memory = instance.get_memory(&store, "mem").unwrap();
    let grow = grow_func(&store, &instance)?;
    assert_eq!(memory.grow_count(&store), 0);
    // a `memory.grow` of 0 pages must not be translated into a `memory.size`
    // since it still counts as a grow operation
    assert_eq!(grow.call(&mut store, 0)?, 1);
    assert_eq!(memory.grow_count(&store), 1);
    assert_eq!(memory.size(&store), 1);
    assert_eq!(grow.call(&mut store, 0)?, 1);
    assert_eq!(memory.grow_count(&store), 2);
    assert_eq!(memory.size(&store), 1);
    Ok(())
}

#[test]
fn memory_grow_of_zero_from_a_local_advances_grow_count() -> Result<(), Error> {
    let mut store = test_setup();
    let instance = instantiate(
        &mut store,
        r#"
            (module
                (memory (export "mem") 1)
                (func (export "grow") (param $delta i32) (result i32)
                    (memory.grow (local.get $delta))
                )
            )
        "#,
    )?;
    let memory = instance.get_memory(&store, "mem").unwrap();
    let grow = grow_func(&store, &instance)?;
    assert_eq!(memory.grow_count(&store), 0);
    assert_eq!(grow.call(&mut store, 0)?, 1);
    assert_eq!(memory.grow_count(&store), 1);
    assert_eq!(memory.size(&store), 1);
    Ok(())
}

#[test]
fn memory_grow_by_a_positive_delta_advances_grow_count() -> Result<(), Error> {
    let mut store = test_setup();
    let instance = instantiate(
        &mut store,
        r#"
            (module
                (memory (export "mem") 1)
                (func (export "grow") (param $delta i32) (result i32)
                    (memory.grow (local.get $delta))
                )
            )
        "#,
    )?;
    let memory = instance.get_memory(&store, "mem").unwrap();
    let grow = grow_func(&store, &instance)?;
    assert_eq!(memory.grow_count(&store), 0);
    assert_eq!(grow.call(&mut store, 2)?, 1);
    assert_eq!(memory.grow_count(&store), 1);
    assert_eq!(memory.size(&store), 3);
    assert_eq!(grow.call(&mut store, 0)?, 3);
    assert_eq!(memory.grow_count(&store), 2);
    assert_eq!(memory.size(&store), 3);
    Ok(())
}

#[test]
fn refused_memory_grow_does_not_advance_grow_count() -> Result<(), Error> {
    let mut store = test_setup();
    let instance = instantiate(
        &mut store,
        r#"
            (module
                (memory (export "mem") 1 2)
                (func (export "grow") (param $delta i32) (result i32)
                    (memory.grow (local.get $delta))
                )
            )
        "#,
    )?;
    let memory = instance.get_memory(&store, "mem").unwrap();
    let grow = grow_func(&store, &instance)?;
    assert_eq!(memory.grow_count(&store), 0);
    // beyond the declared maximum of 2 pages the growth is refused
    assert_eq!(grow.call(&mut store, 5)?, -1);
    assert_eq!(memory.grow_count(&store), 0);
    assert_eq!(memory.size(&store), 1);
    // growing by 1 page is allowed and thus counts
    assert_eq!(grow.call(&mut store, 1)?, 1);
    assert_eq!(memory.grow_count(&store), 1);
    assert!(memory.grow(&mut store, 5).is_err());
    assert_eq!(memory.grow_count(&store), 1);
    assert!(memory.grow(&mut store, 0).is_ok());
    assert_eq!(memory.grow_count(&store), 2);
    Ok(())
}

#[test]
fn limiter_denied_memory_grow_does_not_advance_grow_count() -> Result<(), Error> {
    let engine = Engine::default();
    let limits = StoreLimitsBuilder::new().memory_size(65536).build();
    let mut store = Store::new(&engine, limits);
    store.limiter(|limits| limits);
    let wasm = r#"
        (module
            (memory (export "mem") 1)
            (func (export "grow") (param $delta i32) (result i32)
                (memory.grow (local.get $delta))
            )
        )
    "#;
    let module = Module::new(store.engine(), wasm)?;
    let instance = Instance::new(&mut store, &module, &[])?;
    let memory = instance.get_memory(&store, "mem").unwrap();
    let grow = instance
        .get_func(&store, "grow")
        .unwrap()
        .typed::<i32, i32>(&store)?;
    assert_eq!(memory.grow_count(&store), 0);
    // the store limits allow for a single page, so growing by 1 page is denied
    assert_eq!(grow.call(&mut store, 1)?, -1);
    assert_eq!(memory.grow_count(&store), 0);
    assert_eq!(memory.size(&store), 1);
    // a grow by 0 pages does not consult the store limits and thus succeeds
    assert_eq!(grow.call(&mut store, 0)?, 1);
    assert_eq!(memory.grow_count(&store), 1);
    assert!(memory.grow(&mut store, 1).is_err());
    assert_eq!(memory.grow_count(&store), 1);
    Ok(())
}

#[test]
fn host_memory_grow_advances_grow_count() -> Result<(), Error> {
    let mut store = test_setup();
    let memory = Memory::new(&mut store, MemoryType::new(1, None))?;
    assert_eq!(memory.grow_count(&store), 0);
    assert_eq!(memory.grow(&mut store, 0)?, 1);
    assert_eq!(memory.grow_count(&store), 1);
    assert_eq!(memory.grow(&mut store, 2)?, 1);
    assert_eq!(memory.grow_count(&store), 2);
    assert_eq!(memory.size(&store), 3);
    Ok(())
}

#[test]
fn two_memories_have_separate_grow_counts() -> Result<(), Error> {
    let mut store = test_setup();
    let fst = Memory::new(&mut store, MemoryType::new(1, None))?;
    let snd = Memory::new(&mut store, MemoryType::new(1, None))?;
    fst.grow(&mut store, 1)?;
    fst.grow(&mut store, 0)?;
    assert_eq!(fst.grow_count(&store), 2);
    assert_eq!(snd.grow_count(&store), 0);
    snd.grow(&mut store, 0)?;
    assert_eq!(fst.grow_count(&store), 2);
    assert_eq!(snd.grow_count(&store), 1);
    Ok(())
}

#[test]
fn alias_of_a_memory_shows_the_same_grow_count() -> Result<(), Error> {
    let mut store = test_setup();
    let memory = Memory::new(&mut store, MemoryType::new(1, None))?;
    let wasm = r#"
        (module
            (import "env" "mem" (memory $mem 1))
            (export "mem" (memory $mem))
            (func (export "grow") (param $delta i32) (result i32)
                (memory.grow (local.get $delta))
            )
        )
    "#;
    let module = Module::new(store.engine(), wasm)?;
    let instance = Instance::new(&mut store, &module, &[Extern::Memory(memory)])?;
    let alias = instance.get_memory(&store, "mem").unwrap();
    let grow = grow_func(&store, &instance)?;
    assert_eq!(alias.grow_count(&store), 0);
    // the host grows the memory through its own alias
    memory.grow(&mut store, 1)?;
    assert_eq!(alias.grow_count(&store), 1);
    // Wasm grows the memory through the imported alias
    assert_eq!(grow.call(&mut store, 0)?, 2);
    assert_eq!(memory.grow_count(&store), 2);
    assert_eq!(alias.grow_count(&store), 2);
    Ok(())
}

#[test]
#[should_panic(expected = "failed to resolve stored")]
fn grow_count_panics_for_a_memory_of_another_store() {
    let engine = Engine::default();
    let mut fst = Store::new(&engine, ());
    let snd = Store::new(&engine, ());
    let memory = Memory::new(&mut fst, MemoryType::new(1, None)).unwrap();
    let _ = memory.grow_count(&snd);
}
