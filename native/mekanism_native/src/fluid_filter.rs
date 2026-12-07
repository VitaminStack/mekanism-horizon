//! Placeholder: written by the fluid filter port.
use mod_api::{ModFluidTanks, Registrar, ServerHost};

pub fn register(
    _r: &mut dyn Registrar,
    _block: &'static str,
    _tanks: ModFluidTanks,
    _accepts: impl Fn(&mut dyn ServerHost, usize, &str) -> bool + Send + Sync + 'static,
) {
}
