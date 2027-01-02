//! Tests for the public identity of store-owned handles, see [`HandleKey`].

use std::collections::HashMap;
use wasmi::{
    Engine,
    Error,
    Extern,
    ExternRef,
    Func,
    Global,
    HandleKey,
    Instance,
    Memory,
    MemoryType,
    Module,
    Mutability,
    Nullable,
    Ref,
    RefType,
    Store,
    Table,
    TableType,
    Val,
};

/// Asserts that [`HandleKey`] satisfies the properties that its users rely on.
const _: fn() = || {
    fn assert_key<K: Copy + Eq + core::hash::Hash + core::fmt::Debug>() {}
    assert_key::<HandleKey>();
};

fn test_setup() -> Store<()> {
    let engine = Engine::default();
    Store::new(&engine, ())
}

/// Returns the [`Func`] stored in `table` at `index`.
///
/// # Panics
///
/// If the table slot does not hold a non-`null` `funcref`.
fn func_in_table(store: &Store<()>, table: &Table, index: u64) -> Func {
    let value = table.get(store, index).unwrap();
    match value.as_func() {
        Some(Nullable::Val(func)) => *func,
        _ => panic!("expected a non-null `funcref` at table index {index}"),
    }
}

/// Returns everything but the handle kind of the `Debug` representation of `key`.
///
/// A [`HandleKey`] is opaque, so this reads its `Debug` output. It is used by
/// [`keys_of_different_kinds_with_the_same_index_differ`] to show that handles of different
/// kinds do share their store and their index, and that only their kind differs.
fn key_but_for_kind(key: &HandleKey) -> String {
    let debug = format!("{key:?}");
    let (_, rest) = debug
        .split_once("store: ")
        .expect("the `Debug` of a `HandleKey` carries its store");
    rest.to_string()
}

/// Calls the exported function `name` of `instance`.
///
/// # Panics
///
/// If `instance` does not export a `func` of type `() -> ()` under `name`.
fn call_void_void(mut store: &mut Store<()>, instance: &Instance, name: &str) -> Result<(), Error> {
    let func = instance
        .get_func(&store, name)
        .unwrap()
        .typed::<(), ()>(&store)?;
    func.call(&mut store, ())
}

#[test]
fn func_written_to_table_by_wasm_is_the_same_func() -> Result<(), Error> {
    let mut store = test_setup();
    let wasm = r#"
        (module
            (func $f (export "f") (result i32) (i32.const 1))
            (func $g (export "g") (result i32) (i32.const 2))
            (table (export "t") 2 funcref)
            (func (export "publish")
                (table.set 0 (i32.const 0) (ref.func $f))
                (table.set 0 (i32.const 1) (ref.func $g))
            )
        )
    "#;
    let module = Module::new(store.engine(), wasm)?;
    let instance = Instance::new(&mut store, &module, &[])?;
    let f = instance.get_func(&store, "f").unwrap();
    let g = instance.get_func(&store, "g").unwrap();
    let table = instance.get_table(&store, "t").unwrap();
    call_void_void(&mut store, &instance, "publish")?;
    // the exported handles and the ones read back from the table are the same
    assert!(Func::is_same(&store, &f, &func_in_table(&store, &table, 0)));
    assert!(Func::is_same(&store, &g, &func_in_table(&store, &table, 1)));
    assert_eq!(
        f.identity_key(&store),
        func_in_table(&store, &table, 0).identity_key(&store)
    );
    assert_eq!(
        g.identity_key(&store),
        func_in_table(&store, &table, 1).identity_key(&store)
    );
    // the two table slots do not hold the same function
    assert!(!Func::is_same(&store, &f, &g));
    assert_ne!(f.identity_key(&store), g.identity_key(&store));
    Ok(())
}

#[test]
fn func_imported_into_second_instance_is_the_same_func() -> Result<(), Error> {
    let mut store = test_setup();
    let exporter = r#"
        (module
            (func (export "f") (result i32) (i32.const 1))
        )
    "#;
    let importer = r#"
        (module
            (import "env" "f" (func $f (result i32)))
            (export "g" (func $f))
        )
    "#;
    let exported = Module::new(store.engine(), exporter)?;
    let fst = Instance::new(&mut store, &exported, &[])?;
    let f = fst.get_func(&store, "f").unwrap();
    let imported = Module::new(store.engine(), importer)?;
    let snd = Instance::new(&mut store, &imported, &[Extern::Func(f)])?;
    let g = snd.get_func(&store, "g").unwrap();
    assert!(Func::is_same(&store, &f, &g));
    assert_eq!(f.identity_key(&store), g.identity_key(&store));
    Ok(())
}

#[test]
fn distinct_funcs_are_not_the_same() -> Result<(), Error> {
    let mut store = test_setup();
    let wasm = r#"
        (module
            (func (export "f") (result i32) (i32.const 1))
            (func (export "g") (result i32) (i32.const 2))
        )
    "#;
    let module = Module::new(store.engine(), wasm)?;
    let instance = Instance::new(&mut store, &module, &[])?;
    let f = instance.get_func(&store, "f").unwrap();
    let g = instance.get_func(&store, "g").unwrap();
    assert!(Func::is_same(&store, &f, &f));
    assert!(!Func::is_same(&store, &f, &g));
    assert_ne!(f.identity_key(&store), g.identity_key(&store));
    Ok(())
}

#[test]
fn aliased_memory_table_and_global_are_the_same() -> Result<(), Error> {
    let mut store = test_setup();
    let exporter = r#"
        (module
            (memory (export "mem") 1)
            (table (export "tab") 1 funcref)
            (global (export "glob") (mut i32) (i32.const 7))
        )
    "#;
    let importer = r#"
        (module
            (import "env" "mem" (memory $mem 1))
            (import "env" "tab" (table $tab 1 funcref))
            (import "env" "glob" (global $glob (mut i32)))
            (export "mem" (memory $mem))
            (export "tab" (table $tab))
            (export "glob" (global $glob))
        )
    "#;
    let exported = Module::new(store.engine(), exporter)?;
    let fst = Instance::new(&mut store, &exported, &[])?;
    let mem = fst.get_memory(&store, "mem").unwrap();
    let tab = fst.get_table(&store, "tab").unwrap();
    let glob = fst.get_global(&store, "glob").unwrap();
    let imported = Module::new(store.engine(), importer)?;
    // the externs follow `Module::imports`, which lists them by kind
    let externs = [
        Extern::Table(tab),
        Extern::Memory(mem),
        Extern::Global(glob),
    ];
    let snd = Instance::new(&mut store, &imported, &externs)?;
    let mem_alias = snd.get_memory(&store, "mem").unwrap();
    let tab_alias = snd.get_table(&store, "tab").unwrap();
    let glob_alias = snd.get_global(&store, "glob").unwrap();
    assert!(Memory::is_same(&store, &mem, &mem_alias));
    assert!(Table::is_same(&store, &tab, &tab_alias));
    assert!(Global::is_same(&store, &glob, &glob_alias));
    assert_eq!(mem.identity_key(&store), mem_alias.identity_key(&store));
    assert_eq!(tab.identity_key(&store), tab_alias.identity_key(&store));
    assert_eq!(glob.identity_key(&store), glob_alias.identity_key(&store));
    Ok(())
}

#[test]
fn instances_and_extern_refs_have_their_own_identity() -> Result<(), Error> {
    let mut store = test_setup();
    let wasm = "(module)";
    let module = Module::new(store.engine(), wasm)?;
    let fst = Instance::new(&mut store, &module, &[])?;
    let snd = Instance::new(&mut store, &module, &[])?;
    assert!(Instance::is_same(&store, &fst, &fst));
    assert!(!Instance::is_same(&store, &fst, &snd));
    assert_ne!(fst.identity_key(&store), snd.identity_key(&store));
    // an `ExternRef` written to a table by the host is the same when read back
    let table = Table::new(
        &mut store,
        TableType::new(RefType::Extern, 2, None),
        Ref::null(RefType::Extern),
    )?;
    let object = ExternRef::new(&mut store, 42u32);
    let other = ExternRef::new(&mut store, 43u32);
    table.set(&mut store, 0, Ref::from(Nullable::Val(object)))?;
    table.set(&mut store, 1, Ref::from(Nullable::Val(other)))?;
    let read_back = match table.get(&store, 0).unwrap().as_extern() {
        Some(Nullable::Val(extern_ref)) => *extern_ref,
        _ => panic!("expected a non-null `externref` at table index 0"),
    };
    assert!(ExternRef::is_same(&store, &object, &read_back));
    assert_eq!(object.identity_key(&store), read_back.identity_key(&store));
    assert!(!ExternRef::is_same(&store, &object, &other));
    assert_ne!(object.identity_key(&store), other.identity_key(&store));
    Ok(())
}

#[test]
fn keys_of_different_kinds_with_the_same_index_differ() {
    let mut store = test_setup();
    // In a fresh store each of the following is the first handle of its kind,
    // so the memory, the table and the global all share their index.
    let mem = Memory::new(&mut store, MemoryType::new(1, None)).unwrap();
    let tab = Table::new(
        &mut store,
        TableType::new(RefType::Func, 1, None),
        Ref::null(RefType::Func),
    )
    .unwrap();
    let glob = Global::new(&mut store, Val::I32(7), Mutability::Const);
    let keys = [
        mem.identity_key(&store),
        tab.identity_key(&store),
        glob.identity_key(&store),
    ];
    // the premise: the three handles share their store and their index
    assert_eq!(key_but_for_kind(&keys[0]), key_but_for_kind(&keys[1]));
    assert_eq!(key_but_for_kind(&keys[0]), key_but_for_kind(&keys[2]));
    // only their kinds differ, and that is what makes the keys differ
    assert_ne!(keys[0], keys[1]);
    assert_ne!(keys[0], keys[2]);
    assert_ne!(keys[1], keys[2]);
}

#[test]
fn keys_of_the_same_handle_in_different_stores_differ() {
    let engine = Engine::default();
    let mut fst = Store::new(&engine, ());
    let mut snd = Store::new(&engine, ());
    let mem_fst = Memory::new(&mut fst, MemoryType::new(1, None)).unwrap();
    let mem_snd = Memory::new(&mut snd, MemoryType::new(1, None)).unwrap();
    assert_ne!(mem_fst.identity_key(&fst), mem_snd.identity_key(&snd));
}

#[test]
fn handle_keys_find_their_entry_in_a_hash_map() -> Result<(), Error> {
    let mut store = test_setup();
    let mem = Memory::new(&mut store, MemoryType::new(1, None)).unwrap();
    let tab = Table::new(
        &mut store,
        TableType::new(RefType::Func, 1, None),
        Ref::null(RefType::Func),
    )?;
    let mut map: HashMap<HandleKey, &str> = HashMap::new();
    map.insert(mem.identity_key(&store), "memory");
    map.insert(tab.identity_key(&store), "table");
    assert_eq!(map.len(), 2);
    // the alias of the memory created by import and export finds the memory entry
    let wasm = r#"
        (module
            (import "env" "mem" (memory $mem 1))
            (export "mem" (memory $mem))
        )
    "#;
    let module = Module::new(store.engine(), wasm)?;
    let instance = Instance::new(&mut store, &module, &[Extern::Memory(mem)])?;
    let alias = instance.get_memory(&store, "mem").unwrap();
    assert_eq!(map.get(&alias.identity_key(&store)), Some(&"memory"));
    Ok(())
}

#[test]
#[should_panic(expected = "failed to unwrap stored entity")]
fn identity_key_panics_for_a_handle_of_another_store() {
    let engine = Engine::default();
    let mut fst = Store::new(&engine, ());
    let snd = Store::new(&engine, ());
    let mem = Memory::new(&mut fst, MemoryType::new(1, None)).unwrap();
    let _ = mem.identity_key(&snd);
}

#[test]
#[should_panic(expected = "failed to unwrap stored entity")]
fn is_same_panics_for_a_handle_of_another_store() {
    let engine = Engine::default();
    let mut fst = Store::new(&engine, ());
    let snd = Store::new(&engine, ());
    let mem = Memory::new(&mut fst, MemoryType::new(1, None)).unwrap();
    let _ = Memory::is_same(&snd, &mem, &mem);
}
