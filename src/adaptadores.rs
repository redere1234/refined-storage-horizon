//! 2.2.0: the SDK's storage adapters (Horizon Nightly 2026-12-24, `ee172b7`) over the handlers a
//! capability lookup gives back.
//!
//! A lookup answers a `Capability<dyn ResourceHandler<R>>` that the mod borrows but cannot
//! unwrap, and the SDK's wrappers (`InsertionOnly`, `ExtractionOnly`, `CombinedResourceHandler`)
//! own a sized handler. [`Borrowed`] is that sized handler: a borrow of the looked-up one,
//! delegating every call, so the wrappers compose over it.
//!
//! Used by the External Storage (its access mode as the handler itself: insert only, extract
//! only), the Importer (reads its target through `ExtractionOnly` and `non_empty_views`), the
//! Exporter / Interface (write through `InsertionOnly`) and the fluid side of External Storage
//! (every reached tank as one `CombinedResourceHandler`, in priority order).

use mod_api::*;

/// A looked-up handler, borrowed, as a sized `ResourceHandler` the SDK's wrappers can hold.
pub struct Borrowed<'a, R>(pub &'a dyn ResourceHandler<R>);

impl<R> Clone for Borrowed<'_, R> {
    fn clone(&self) -> Self {
        *self
    }
}
impl<R> Copy for Borrowed<'_, R> {}

impl<R> ResourceHandler<R> for Borrowed<'_, R> {
    fn set_max_stack_size(&self, host: &mut dyn ServerHost, tx: &Transaction, limit: u32) -> bool {
        self.0.set_max_stack_size(host, tx, limit)
    }
    fn backing(&self, host: &mut dyn ServerHost, index: usize) -> Option<StorageSlot> {
        self.0.backing(host, index)
    }
    fn size(&self, host: &mut dyn ServerHost) -> usize {
        self.0.size(host)
    }
    fn resource(&self, host: &mut dyn ServerHost, index: usize) -> Option<R> {
        self.0.resource(host, index)
    }
    fn amount(&self, host: &mut dyn ServerHost, index: usize) -> u32 {
        self.0.amount(host, index)
    }
    fn capacity(&self, host: &mut dyn ServerHost, index: usize, resource: &R) -> u32 {
        self.0.capacity(host, index, resource)
    }
    fn is_valid(&self, host: &mut dyn ServerHost, index: usize, resource: &R) -> bool {
        self.0.is_valid(host, index, resource)
    }
    fn insert(&self, host: &mut dyn ServerHost, tx: &Transaction, index: usize, resource: &R, amount: u32) -> u32 {
        self.0.insert(host, tx, index, resource, amount)
    }
    fn extract(&self, host: &mut dyn ServerHost, tx: &Transaction, index: usize, resource: &R, amount: u32) -> u32 {
        self.0.extract(host, tx, index, resource, amount)
    }
    fn insert_any(&self, host: &mut dyn ServerHost, tx: &Transaction, resource: &R, amount: u32) -> u32 {
        self.0.insert_any(host, tx, resource, amount)
    }
    fn extract_any(&self, host: &mut dyn ServerHost, tx: &Transaction, resource: &R, amount: u32) -> u32 {
        self.0.extract_any(host, tx, resource, amount)
    }
}

/// RS 2's access modes of a storage (`rscfg::StoreCfg::access`).
pub const ACCESS_BOTH: i32 = 0;
pub const ACCESS_INSERT: i32 = 1;
pub const ACCESS_EXTRACT: i32 = 2;

/// `handler` as the network may use it under access mode `access`: insert and extract (0),
/// insert only (1, `InsertionOnly`) or extract only (2, `ExtractionOnly`). Reads always pass.
pub fn with_access<'a, R: 'a>(handler: &'a dyn ResourceHandler<R>, access: i32) -> Box<dyn ResourceHandler<R> + 'a> {
    let b = Borrowed(handler);
    match access {
        ACCESS_INSERT => Box::new(InsertionOnly::new(b)),
        ACCESS_EXTRACT => Box::new(ExtractionOnly::new(b)),
        _ => Box::new(b),
    }
}

/// Several looked-up handlers as one (`CombinedResourceHandler`): indices concatenated in the
/// order given, and `insert_any` / `extract_any` walking them in that order.
pub fn combined<'a, R: 'a>(parts: Vec<Box<dyn ResourceHandler<R> + 'a>>) -> CombinedResourceHandler<Box<dyn ResourceHandler<R> + 'a>> {
    CombinedResourceHandler::new(parts)
}
