# luciwasmi

luciwasmi is our fork of [Wasmi](https://github.com/wasmi-labs/wasmi), the WebAssembly
interpreter written in Rust. We embed it behind our own engine API and need two things that
upstream does not offer: a way to name a handle that a store owns, and a way to see that a
linear memory was asked to grow.

## Base

The fork is cut from upstream Wasmi v2.0.5, commit
`b3e24c1ceb635df8248406784ff6970a550b8013`. The crate names stay `wasmi`, `wasmi_core`,
`wasmi_ir` and `wasmi_collections`, their versions are untouched, and no file is renamed,
reformatted or reordered. All of that is so that merging the next upstream release into this
fork stays a plain merge: every one of our hunks is small and marked.

## Licence

Upstream's licence and copyright are kept: MIT or Apache-2.0, at your option, as in
`LICENSE-MIT` and `LICENSE-APACHE`. We do not add copyright statements of our own.

## Our changes

Each change carries a one-line `// luciwasmi: ...` comment at the place of the change.

- **Handle identity** (`crates/wasmi/src/handle.rs`): `Func`, `Memory`, `Table`, `Global`,
  `Instance` and `ExternRef` gain `is_same(store, a, b)` and `identity_key(store)`, the two
  methods Wasmtime's maintainers settled on for `Func`. `identity_key` returns a `HandleKey`:
  one opaque public type for all kinds of handle, `Copy + Eq + Hash + Debug`, so it can key a
  hash map without keeping the store borrowed. It cannot be converted back into a handle, and
  keys of two different kinds of handle never compare equal, even for handles that share their
  index. A handle that does not belong to the given store panics, as the rest of the public
  API of this crate does, and the methods document that.
- **A grow counter on every memory** (`crates/core/src/memory/mod.rs`): `wasmi_core::Memory`
  counts its successful grow operations, including a grow by a delta of 0 pages. A grow that
  is denied or that fails does not count, and a fresh memory starts at 0. The counter is
  `u64` and wraps around. `wasmi::Memory::grow_count(store)` reads it, and all aliases of one
  memory — the ones obtained by importing and exporting it — read the same number. This is what
  a JS-API style host needs in order to know that it has to hand out a new buffer.
- **No `memory.size` rewrite for `memory.grow` by a constant 0**
  (`crates/wasmi/src/engine/translator/func/visit.rs`): the translator used to turn such a
  grow into a `memory.size`, which would leave the grow counter untouched. `table.grow` keeps
  its rewrite, since the JS API has no buffer to refresh for a table.

A grow by a delta of 0 still does not consult the `ResourceLimiter`. Upstream does that on its
3.0 line; our engine's limiter would need changes first.

## Tests

- `crates/wasmi/tests/integration/handle_identity.rs`
- `crates/wasmi/tests/integration/memory_grow_count.rs`
- `crates/core/src/memory/tests.rs` (the grow counter)

## Taking a new upstream release

1. Fetch the tag and merge it into `lucina`, the fork's main branch:
   `git merge --no-ff v2.0.6`. Resolve the conflicts by hand; our hunks are marked with
   `// luciwasmi:`, so a conflict is usually "keep both".
2. Run the tests of the four crates: `cargo test -p wasmi -p wasmi_core`, plus the `no_std`
   and the full-feature builds that `.github/workflows` describes for them.
3. Check that our changes still hold: the grow counter must still advance for a
   `memory.grow` by 0 (`memory_grow_of_constant_zero_advances_grow_count` catches a translator
   that re-introduced the `memory.size` rewrite), and every store-owned handle that
   `define_handle!` declares must still get the two identity methods — a new internal handle
   shows up as a `dead_code` warning, and a handle that upstream moves from `Stored` to
   `EngineOwned` simply stops having them.
4. Move the pin in the engine to the new merge commit of `lucina` and run its test suite.
