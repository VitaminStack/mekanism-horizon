//! The upgrade input and output slots' work shared by every block with upgrade slots (W8): the
//! machines (`process.rs`), the Digital Miner, the Electric Pump and the Fluidic Plenisher.
//!
//! Upstream: `TileComponentUpgrade` (the input slot installs what it holds up to the kind's maximum,
//! the uninstall button moves one into the output slot).

use mod_api::{Host, ItemStack};

use crate::compat;
use crate::upgrade::Upgrade;

use super::shrink;

/// One tick's slot work. `counts[i]` is the installed number of `kinds[i]`; `allow` filters the kinds
/// the block takes (a machine's `supports`); `uninstall` is a pending request (`kinds` position + 1, or
/// 0 for none).
pub fn manage(
    host: &dyn Host,
    items: &mut [Option<ItemStack>],
    (input, output): (usize, usize),
    kinds: &[Upgrade],
    allow: &dyn Fn(Upgrade) -> bool,
    counts: &mut [u32],
    uninstall: i32,
) {
    if let Some(stack) = items.get(input).and_then(Option::as_ref) {
        let item = compat::item_id(host, stack);
        if let Some(i) = kinds.iter().position(|k| k.item() == item && allow(*k)) {
            let n = kinds[i].max().saturating_sub(counts[i]).min(stack.count());
            if n > 0 {
                counts[i] += n;
                let rest = shrink(stack, n);
                items[input] = rest;
            }
        }
    }
    let Some(i) = usize::try_from(uninstall - 1).ok().filter(|i| *i < kinds.len()) else { return };
    if counts[i] == 0 {
        return;
    }
    let item = kinds[i].item();
    match &items[output] {
        None => {
            if let Some(one) = host.item_from_snbt(&format!("{{id:\"{item}\",count:1}}")) {
                items[output] = Some(one);
                counts[i] -= 1;
            }
        }
        Some(have) if compat::item_id(host, have) == item && have.count() < host.max_stack_size(have.item()).unwrap_or(64) => {
            let mut more = have.clone();
            if more.set_count(have.count() + 1).is_ok() {
                items[output] = Some(more);
                counts[i] -= 1;
            }
        }
        Some(_) => {}
    }
}
