//! The old `block_entity_accepts_fluid` hook over Horizon 8a268c6, which has none.
//!
//! For each block with tanks, a `FLUIDS` provider registered `before_game` answers ahead of the
//! game's own (the default handler `r.block_fluids` installs). It does not re-implement the
//! tanks: it asks the same capability again at the same position and side, with itself stepped
//! aside, gets the game's own handler (`GameFluids` in `fluid_capability.rs`) and wraps it. So
//! the saved `fluids` list, sync, face routing and transactions stay exactly the game's; the
//! wrapper only refuses a fill where `accepts(host, tank, fluid)` says no, as the old hook did.
//!
//! - `tank` is the block's own tank number, as the old hook got it (the old game's
//!   `fill_tanks` asked it per absolute tank). The capability numbers tanks per side, so the
//!   index is mapped back through `ModFluidTanks::faces` (the game's `side_tanks`).
//! - `fluid` is the id string: a registered fluid's id, or the retained name of an unresolved
//!   one (chemicals such as `mekanism:hydrogen`, which share the tanks but are no registered
//!   fluid: the game keeps them as `FluidIdentity::Unresolved` and writes their name back).
//! - A machine's side configuration (`sideconfigs::fluid_gate`, Wave 4) narrows a side to the
//!   tanks its fluid and chemical data types reach, each filling and draining only as its data
//!   type allows. Without a gate (other blocks, machines without a saved config) every tank the
//!   side's static faces list is reached, as before.
use std::cell::RefCell;
use std::sync::Arc;

use mod_api::{
    BlockEntityRef, BlockSide, Capability, FLUIDS, FluidIdentity, FluidResource, ModFluidTanks, Registrar,
    ResourceHandler, ServerHost, Transaction,
};

/// `(host, block position, tank, fluid id)`: the position lets a block look at its own state or network (Wave 8).
type Accepts = dyn Fn(&mut dyn ServerHost, [i32; 3], usize, &str) -> bool + Send + Sync;

/// The tanks a side reaches, by the block's own tank number, with whether each fills and drains
/// there; none for no narrowing. Asked once per lookup (a config change invalidates kept lookups).
pub type Gate = dyn Fn(&mut dyn ServerHost, BlockSide, Option<BlockEntityRef>) -> Option<Vec<(usize, bool, bool)>> + Send + Sync;

thread_local! {
    /// The positions and sides this thread is asking the game's own handler for right now: the
    /// provider answers none there, so the nested lookup falls through to the game.
    static ASKING: RefCell<Vec<BlockSide>> = const { RefCell::new(Vec::new()) };
}

/// Removes its entry from `ASKING` when dropped, also on unwind.
struct Asking(BlockSide);
impl Drop for Asking {
    fn drop(&mut self) {
        ASKING.with(|a| {
            let mut a = a.borrow_mut();
            if let Some(i) = a.iter().rposition(|s| *s == self.0) {
                a.remove(i);
            }
        });
    }
}

/// Register the filtering `FLUIDS` provider for `block`, whose tanks are `tanks` (the same table
/// lib.rs gives `r.block_fluids`), narrowed per side by `gate` if any.
pub fn register(
    r: &mut dyn Registrar,
    block: &'static str,
    tanks: ModFluidTanks,
    accepts: impl Fn(&mut dyn ServerHost, [i32; 3], usize, &str) -> bool + Send + Sync + 'static,
    gate: Option<Arc<Gate>>,
) {
    let key = r.block_key(block);
    let tanks = Arc::new(tanks);
    let accepts: Arc<Accepts> = Arc::new(accepts);
    r.block_capability_before_game(&FLUIDS, &key, move |host, at, _state, entity| {
        if ASKING.with(|a| a.borrow().contains(&at)) {
            return None;
        }
        let visible = gate.as_ref().and_then(|g| g(host, at, entity));
        let inner = {
            ASKING.with(|a| a.borrow_mut().push(at));
            let _guard = Asking(at);
            at.level.capability(host, &FLUIDS, at.pos, at.side)?
        };
        Some(Box::new(Filtered { inner, at, tanks: tanks.clone(), accepts: accepts.clone(), visible })
            as Box<dyn ResourceHandler<FluidResource>>)
    });
}

/// The game's own tanks handler at `at`, refusing what `accepts` refuses.
struct Filtered {
    inner: Capability<dyn ResourceHandler<FluidResource>>,
    at: BlockSide,
    tanks: Arc<ModFluidTanks>,
    accepts: Arc<Accepts>,
    /// The side config's narrowing: (tank, fills, drains) by this handler's index.
    visible: Option<Vec<(usize, bool, bool)>>,
}

impl Filtered {
    /// The block's own tank numbers in the game's side order (the game's `side_tanks`).
    fn side_tanks(&self) -> Box<dyn Iterator<Item = usize> + '_> {
        let n = self.tanks.tanks.len();
        match self.at.side {
            Some(face) => Box::new(self.tanks.faces[face as usize].iter().copied().filter(move |&t| t < n)),
            None => Box::new(0..n),
        }
    }
    /// The block's own tank number of this handler's index `index`.
    fn real(&self, index: usize) -> Option<usize> {
        match &self.visible {
            Some(v) => v.get(index).map(|e| e.0),
            None => self.side_tanks().nth(index),
        }
    }
    /// The game handler's index of this handler's index `index`, if the side lets it fill
    /// (`Some(true)`) or drain (`Some(false)`); any index as it is without a narrowing.
    fn inner_index(&self, index: usize, fill: Option<bool>) -> Option<usize> {
        let Some(v) = &self.visible else { return Some(index) };
        let &(real, fills, drains) = v.get(index)?;
        if fill.is_some_and(|f| if f { !fills } else { !drains }) {
            return None;
        }
        self.side_tanks().position(|t| t == real)
    }
    /// Whether the mod lets `resource` into side index `index`. Only fillable tanks are asked,
    /// as the old game asked only those; any other index answers true and the game refuses it.
    fn accepts(&self, host: &mut dyn ServerHost, index: usize, resource: &FluidResource) -> bool {
        let Some(real) = self.real(index) else { return true };
        if !self.tanks.inputs.contains(&real) {
            return true;
        }
        let id = match *resource.fluid() {
            FluidIdentity::Resolved(key) => key.id(&*host),
            FluidIdentity::Unresolved(u) => u.id(&*host),
            // pin-move: a new identity kind has no id string; the old hook only saw strings.
            #[allow(unreachable_patterns)]
            _ => return false,
        };
        (self.accepts)(host, self.at.pos, real, &id)
    }
}

impl ResourceHandler<FluidResource> for Filtered {
    fn set_max_stack_size(&self, host: &mut dyn ServerHost, tx: &Transaction, limit: u32) -> bool {
        self.inner.set_max_stack_size(host, tx, limit)
    }
    fn size(&self, host: &mut dyn ServerHost) -> usize {
        match &self.visible {
            Some(v) => v.len(),
            None => self.inner.size(host),
        }
    }
    fn resource(&self, host: &mut dyn ServerHost, index: usize) -> Option<FluidResource> {
        self.inner.resource(host, self.inner_index(index, None)?)
    }
    fn amount(&self, host: &mut dyn ServerHost, index: usize) -> u32 {
        self.inner_index(index, None).map_or(0, |i| self.inner.amount(host, i))
    }
    fn capacity(&self, host: &mut dyn ServerHost, index: usize, resource: &FluidResource) -> u32 {
        self.inner_index(index, None).map_or(0, |i| self.inner.capacity(host, i, resource))
    }
    fn is_valid(&self, host: &mut dyn ServerHost, index: usize, resource: &FluidResource) -> bool {
        self.inner_index(index, Some(true)).is_some_and(|i| self.inner.is_valid(host, i, resource))
            && self.accepts(host, index, resource)
    }
    fn insert(
        &self,
        host: &mut dyn ServerHost,
        tx: &Transaction,
        index: usize,
        resource: &FluidResource,
        amount: u32,
    ) -> u32 {
        let Some(inner) = self.inner_index(index, Some(true)) else { return 0 };
        if amount > 0 && !self.accepts(host, index, resource) {
            return 0;
        }
        self.inner.insert(host, tx, inner, resource, amount)
    }
    fn extract(
        &self,
        host: &mut dyn ServerHost,
        tx: &Transaction,
        index: usize,
        resource: &FluidResource,
        amount: u32,
    ) -> u32 {
        match self.inner_index(index, Some(false)) {
            Some(inner) => self.inner.extract(host, tx, inner, resource, amount),
            None => 0,
        }
    }
    /// The old game's fill order (fdc87ae `native_fluid_insert`): first the tanks that already
    /// hold this fluid, then the others, each pass in the side's order. The trait's default
    /// fills index by index, so a fluid could start a second tank while one holding it had room.
    fn insert_any(
        &self,
        host: &mut dyn ServerHost,
        tx: &Transaction,
        resource: &FluidResource,
        amount: u32,
    ) -> u32 {
        let n = self.size(host);
        let holding: Vec<bool> = (0..n)
            .map(|i| {
                self.amount(host, i) > 0
                    && self.resource(host, i).is_some_and(|held| held == *resource)
            })
            .collect();
        let mut went = 0u32;
        for pass in [true, false] {
            for (i, &holds) in holding.iter().enumerate() {
                if went >= amount {
                    return went;
                }
                if holds == pass {
                    went += self.insert(host, tx, i, resource, amount - went);
                }
            }
        }
        went
    }
}
