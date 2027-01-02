// luciwasmi: `HandleKey` needs the store identity and the `Stored` check of `AsStoreId`.
use crate::{
    AsContext,
    collections::arena::ArenaKey,
    store::{AsStoreId, InternalStoreError, StoreId, Stored},
};
use core::{any::type_name, fmt, marker::PhantomData};

/// A handle for a stored owned entity.
pub trait Handle: Copy {
    /// The raw representation of the handle.
    type Raw: ArenaKey;
    /// The store owned entity type of the handle.
    ///
    /// This may be unsized: [`InstanceEntity`](crate::InstanceEntity) is a dynamically
    /// sized type and thus owned as a `Box<InstanceEntity>` by its arena.
    type Entity: ?Sized;
    /// The owner associating reference.
    type Owned<T>;

    /// Returns a shared reference to the raw handle to the store owned entity.
    fn as_raw(&self) -> &Self::Owned<RawHandle<Self>>;

    /// Creates `Self` from its raw representation.
    fn from_raw(raw: Self::Owned<RawHandle<Self>>) -> Self;
}

/// A raw handle with an associated handle type.
pub struct RawHandle<T: Handle> {
    /// The raw underlying handle.
    raw: <T as Handle>::Raw,
    /// Marker to signal the associated handle type.
    marker: PhantomData<T>,
}

impl<T: Handle> RawHandle<T> {
    /// Creates a new [`RawHandle`] from the underlying raw representation.]
    // TODO: this is pub for `Nullable<ExternRef,Func>::from_raw_parts`, not sure if really necessary
    #[inline]
    pub(crate) fn new(raw: <T as Handle>::Raw) -> Self {
        Self {
            raw,
            marker: PhantomData,
        }
    }

    /// Returns the raw underlying handle value.
    #[inline]
    pub(crate) fn raw(self) -> <T as Handle>::Raw {
        self.raw
    }
}

impl<T: Handle> ArenaKey for RawHandle<T> {
    #[inline]
    fn into_usize(self) -> usize {
        self.raw.into_usize()
    }

    #[inline]
    fn from_usize(value: usize) -> Option<Self> {
        <<T as Handle>::Raw as ArenaKey>::from_usize(value).map(Self::new)
    }
}

impl<T: Handle> Clone for RawHandle<T> {
    #[inline]
    fn clone(&self) -> Self {
        *self
    }
}
impl<T: Handle> Copy for RawHandle<T> {}

impl<T: Handle> PartialEq for RawHandle<T>
where
    T::Raw: PartialEq,
{
    #[inline]
    fn eq(&self, other: &Self) -> bool {
        self.raw == other.raw
    }
}

impl<T: Handle> Eq for RawHandle<T> where T::Raw: Eq {}

impl<T: Handle> PartialOrd for RawHandle<T>
where
    T::Raw: PartialOrd,
{
    #[inline]
    fn partial_cmp(&self, other: &Self) -> Option<core::cmp::Ordering> {
        self.raw.partial_cmp(&other.raw)
    }
}

impl<T: Handle> Ord for RawHandle<T>
where
    T::Raw: Ord,
{
    #[inline]
    fn cmp(&self, other: &Self) -> core::cmp::Ordering {
        self.raw.cmp(&other.raw)
    }
}

impl<T> fmt::Debug for RawHandle<T>
where
    T: Handle<Raw: fmt::Debug>,
{
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("RawHandle")
            .field("key", &self.raw)
            .field("marker", &::core::any::type_name::<T>())
            .finish()
    }
}

// luciwasmi: the identity methods of a handle, see [`HandleKey`].
macro_rules! define_handle_identity {
    // The type-erased handle that handles are cast to is not a kind of handle of its own.
    ( RawAnyHandle, Stored ) => {};
    // A handle owned by a [`Store`](crate::Store).
    ( $name:ident, Stored ) => {
        impl $name {
            /// Returns `true` if `a` and `b` refer to the same handle of `Self` in `store`.
            ///
            /// # Note
            ///
            /// Equivalent to comparing the [`crate::HandleKey`]s of `a` and `b`, obtained by
            /// [`Self::identity_key`].
            ///
            /// # Panics
            ///
            /// If `store` does not own `a` or `b`.
            #[inline]
            pub fn is_same(store: impl $crate::AsContext, a: &Self, b: &Self) -> bool {
                $crate::handle::handles_same::<Self>(store, &a.0, &b.0)
            }

            /// Returns the [`crate::HandleKey`] identifying `self` within `store`.
            ///
            /// # Note
            ///
            /// The key is `Copy + Eq + Hash` and thus usable as the key of a hash map without
            /// borrowing `store`. It cannot be converted back into a handle.
            ///
            /// # Panics
            ///
            /// If `store` does not own `self`.
            #[inline]
            pub fn identity_key(&self, store: impl $crate::AsContext) -> $crate::HandleKey {
                $crate::handle::handle_key::<Self>(store, &self.0)
            }
        }
    };
    // A handle owned by an [`Engine`](crate::Engine) does not belong to a store.
    ( $name:ident, $owned:ident ) => {};
}

macro_rules! define_handle {
    (
        $( #[$docs:meta] )*
        struct $name:ident($raw:ty, $owned:ident) => $entity:ty;
    ) => {
        $( #[$docs] )*
        #[derive(
            ::core::fmt::Debug,
            ::core::marker::Copy,
            ::core::clone::Clone,
        )]
        #[repr(transparent)]
        pub struct $name(<Self as $crate::Handle>::Owned<$crate::RawHandle<Self>>);

        impl $crate::Handle for $name {
            type Raw = $raw;
            type Entity = $entity;
            type Owned<T> = $owned<T>;

            #[inline]
            fn as_raw(&self) -> &Self::Owned<$crate::RawHandle<Self>> {
                &self.0
            }

            #[inline]
            fn from_raw(raw: <Self as $crate::Handle>::Owned::<$crate::RawHandle<Self>>) -> Self {
                Self(raw)
            }
        }

        // luciwasmi: handle identity, defined for the store-owned handles only.
        define_handle_identity!($name, $owned);
    };
}

// luciwasmi: public handle identity for the handles defined via `define_handle!`.
/// The opaque identity of a store-owned handle.
///
/// Obtained from the `identity_key` method of [`Func`](crate::Func), [`Memory`](crate::Memory),
/// [`Table`](crate::Table), [`Global`](crate::Global), [`Instance`](crate::Instance) and
/// [`ExternRef`](crate::ExternRef).
///
/// # Note
///
/// Two [`HandleKey`]s are equal if and only if they belong to handles of the same kind, allocated
/// by the same [`Store`](crate::Store), with the same index within that store. Therefore keys of
/// different handle kinds never compare equal, even if the handles do share their index.
///
/// A [`HandleKey`] cannot be converted back into a handle: it is merely a name, and the handle it
/// was derived from may not even exist anymore when the key is used again.
#[derive(Debug, Copy, Clone, PartialEq, Eq, Hash)]
pub struct HandleKey(HandleKeyId);

/// The parts that make up the identity of a handle.
#[derive(Debug, Copy, Clone, PartialEq, Eq, Hash)]
struct HandleKeyId {
    /// The name of the handle type.
    ///
    /// Distinct handle types have distinct names, and thus can never collide.
    kind: &'static str,
    /// The identity of the store that owns the handle.
    store: StoreId,
    /// The index of the handle within the arena of its store.
    index: usize,
}

/// Returns the [`HandleKey`] of the handle stored in `stored` with respect to the store of `ctx`.
///
/// # Panics
///
/// If `stored` does not originate from the store of `ctx`.
pub(crate) fn handle_key<T>(ctx: impl AsContext, stored: &Stored<RawHandle<T>>) -> HandleKey
where
    T: Handle,
{
    let ctx = ctx.as_context();
    let store = &ctx.store.inner;
    let Some(raw) = store.unwrap(stored) else {
        let error = InternalStoreError::store_mismatch();
        panic!("failed to unwrap stored entity: {error}");
    };
    HandleKey(HandleKeyId {
        kind: type_name::<T>(),
        store: store.id(),
        index: raw.into_usize(),
    })
}

/// Returns `true` if `fst` and `snd` refer to the same handle of `T` in the store of `ctx`.
///
/// # Panics
///
/// If `fst` or `snd` does not originate from the store of `ctx`.
pub(crate) fn handles_same<T>(
    ctx: impl AsContext,
    fst: &Stored<RawHandle<T>>,
    snd: &Stored<RawHandle<T>>,
) -> bool
where
    T: Handle,
{
    let ctx = ctx.as_context();
    handle_key::<T>(&ctx, fst) == handle_key::<T>(&ctx, snd)
}
