# Session w5-networks: transmitter networks (cables, pipes, tubes)

Branch `claude/w5-networks-c80cd6`. TODO M03 (Universal Cables), M06 (pipes, tubes, conductors), M08 (transporters: unchanged).
State: **built, compiles (`cargo check` against the local SDK checkout `8a268c6`, 0 errors), not tested in game.**

## What changed

The per-block evening-out (`transmitter::distribute`, `transmitter::push_plan`) is gone. Universal Cables,
Mechanical Pipes and Pressurized Tubes form networks as in Mekanism 26.3.

| File | Role |
|---|---|
| `native/mekanism_native/src/network.rs` | New, host-free: registry (formation, merge, split), even split, per-member tick, connection modes. Tests in `logic/energy` (`network::tests`, 15). |
| `native/mekanism_native/src/transmitters.rs` | Glue: registry per dimension and kind, `network::World` over the host, arms, Configurator, conductor heat with modes. |
| `native/mekanism_native/src/transmitter.rs` | Tier table and heat cell only; the old push logic and its tests are removed. |
| `native/mekanism_native/src/compat.rs` | `has_energy`, `energy_insert`, `energy_extract` over Horizon's `ENERGY` capability. |
| `native/mekanism_native/src/lib.rs` | One-line hooks: `mod network`, `server_tick`, `block_changed`, `chunk_load` (new), `chunk_unload`, `level_unload`, `server_stopping` (new); `give` refuses a cable's Push/None side. |
| `native/mekanism_native/src/sideconfigs.rs` | The Configurator in a Configurate mode hands transmitters to `transmitters::configure`. |

## Upstream sources and how they map

Mekanism 26.3 (`upstream/mekanism-26.3`, read only):

- `lib/transmitter/DynamicNetwork`, `DynamicBufferedNetwork`, `DynamicBufferedResourceNetwork`:
  - The buffer capacity is the sum of the transmitters' capacities.
  - `tickEmit` sends the whole buffer every tick.
  - `adoptTransmittersAndAcceptorsFrom` merges, and `absorbBuffer` takes a transmitter's saved share back in.
  - `isCompatibleWith` keeps networks of different resources apart.
- `content/network/EnergyNetwork`, `FluidNetwork`, `ChemicalNetwork`: same scheme, energy or one resource.
- `content/network/HeatNetwork` has no shared buffer. It runs each conductor's `simulate` and keeps statistics.
  The conductors keep their per-block heat; they only gain the None mode.
- `content/network/transmitter/BufferedResourceTransmitter`, `UniversalCable`:
  - `pullFromAcceptors`: a pipe or tube pulls up to `getTransferRate` (the tier's pull amount) per Pull side
    and tick. A cable pulls what the network has room for.
  - `SaveShareJournal`: shares are kept for the save.
  - `isValidTransmitter`: a transmitter joins only one holding the same resource, or one that is empty.
- `content/network/transmitter/Transmitter`, `lib/transmitter/ConnectionType`:
  - Normal, Push, Pull, None.
  - `canSendTo` is Normal or Push. `canAccept` is Normal or Pull.
  - None connects nothing.
- `tile/transmitter/TileEntityTransmitter.onSneakRightClick`: sneaking with the Configurator cycles the side
  looked at. Here that side is the clicked face.
- `util/EmitUtils`, `lib/distribution/SplitInfo`, `Target`: an even split, the remainder one each to the first
  targets, and what one target needs less is shared by the others.

## Design (why it differs inside)

Horizon offers no per-block-entity save hook. The chunk is saved before `chunk_unload`, and changes made there
are lost. `level_save` and `world_saved` fire around the save, not before each chunk write. So the buffer must
never live only in memory between ticks:

- **Shares are the truth.** Each transmitter's own saved data holds its share:
  - a cable: `energy`;
  - a pipe or tube: the tank under `fluids`.

  The network's buffer is their sum. A save or chunk unload at any moment holds every unit exactly once.
- **The registry holds only the topology** (`network::Networks`, in memory): members, acceptors, summed
  capacity, and a mirror of the shares used to plan. It is rebuilt whenever it is unsure. Dropping it (restart,
  crash) loses nothing.
- **Emission.** In its own tick, each member sends its own share to all acceptors of the whole network with the
  EmitUtils split. It keeps what they refused. Over one tick the network sends its whole buffer, as upstream.
  - Once the acceptors refused part of a send, the other members skip sending in that tick (saturation). This
    bounds block-entity writes on a backed-up network.
  - The saturation ends when the member that saw it ticks again. It does not depend on the server tick
    counter.
- **Shared capacity.** A member above the network's fill level passes its excess to up to 4 of the emptiest
  members below the level, up to their room.
  - Only members that ticked in this server tick or the one before take part, as spill targets and as the side
    an acceptor is reached through.
  - A member in a loaded chunk that does not tick (a border chunk) would never send a share on. It may also be
    the next to unload, and a write next to a leaving chunk can be lost.
  - So the first tick after a network forms reaches only the acceptors of the members that ticked already.
  - Energy or fluid that entered one transmitter spreads over the network.
  - The network holds the sum of its capacities.
- **Formation.** A transmitter that is in no network searches its network breadth-first in its tick. The search
  goes through sides that are not None at either end. It takes only transmitters holding nothing or the
  network's fluid, and at most 16,384 members.
  - Members of other networks it reaches leave them. This is a merge.
  - A member of another network counts as holding that network's fluid. So an empty pipe between water and lava
    stays with its own network, and the networks do not take it from each other every tick.
  - Placing, breaking or replacing a block next to a member, or a mode change, dissolves the network. The next
    member to tick searches it again: split or merge.
  - A chunk unload dissolves the networks with members in it. A chunk load makes neighbouring networks find
    their acceptors again.
- **Acceptors:**
  - Mekanism blocks through `give`: cubes through Input sides, machines with their side config and upgraded
    capacity, Induction Ports.
  - Other mods' blocks through Horizon's `ENERGY` or `FLUIDS` capability: `compat::energy_insert` and
    `fluid_insert`.
  - Pipes do not send up into a Mekanism tank above them. The tank ejects down into the pipe, and sending
    back up would loop, as before.
  - No transmitter is ever an acceptor.
- **Re-entrancy.** Host calls during a network tick can change blocks, for example an arm state. So block,
  chunk and level events try the registry lock, queue the event while a tick holds it, and apply it before the
  next tick.

## NBT

| Key | Type | Who | Meaning |
|---|---|---|---|
| `energy` | Int | cable | its share of the energy network (Horizon's energy buffer, unchanged key) |
| `fluids` | List of one Compound (`Fluid`, `Amount`) | pipe, tube | its share of the fluid or chemical network (Horizon's tank, unchanged) |
| `mekanism_modes` | ByteArray(6) | cable, pipe, tube, conductor | side modes `down, up, north, south, west, east`; 0 Normal, 1 Push, 2 Pull, 3 None (`ConnectionType` ordinals, the transporters' key and encoding) |
| `mekanism_heat` | Double | conductor | heat, unchanged |

**Migration of old per-block buffers.** None is needed. An old cable's `energy` and an old pipe's tank are read
as its share. A missing `mekanism_modes` means all Normal. A share above the tier's capacity, from an old save of
a lower tier, is cut to the capacity on the first tick, as the old code did.

**Rollback.** An older build reads the same keys: the shares become per-block buffers again, and
`mekanism_modes` is ignored.

## Throughput (per tier, as upstream)

- Capacity: cable 8,000 / 128,000 / 1,024,000 / 8,192,000; pipe 2,000 / 8,000 / 32,000 / 128,000 mB; tube
  4,000 / 16,000 / 256,000 / 1,024,000 mB. The network's capacity is their sum.
- Emission: the whole buffer per tick.
- Pull per Pull side and tick: pipe 250 / 1,000 / 8,000 / 32,000 mB, tube 750 / 2,000 / 64,000 / 256,000 mB
  (`getTransferRate`). A cable pulls what fits.
- Ingress: one push goes into the transmitter it touches, up to that transmitter's free room. That is at most its
  tier capacity per insert. Upstream accepts up to the whole network's free room. Spilling frees the room again
  every tick.

## Gaps

- **Ingress is not gated per side.**
  - Horizon's energy buffer and tank are declared per block type, with insert faces on all six sides.
  - So other mods and Horizon's own `FLUIDS` path can still push into a Push or None side.
  - Mekanism's `give` respects the mode for cables.
  - `fluid_filter` gets no position, so it cannot ask a pipe's mode.
- **Ingress per insert** is the touched transmitter's free room (see Throughput), not the network's.
- **Removed transmitter.** A broken transmitter's share goes with it. Its saved data is dropped with the block, as
  the old per-block buffer was. In upstream, `DynamicNetwork.invalidate` makes each remaining transmitter take
  back its save share (`takeShare`), and the old network's container, with the broken one's share, is dropped.
  As far as read, that is the same result.
- **Acceptor limits per insert.** Each member sends its own share separately. An acceptor's per-insert limit (an
  Energy Cube's rate, another mod's `max_insert`) can therefore be met once per member in one tick, until the
  acceptor is full or refuses (saturation). Upstream inserts once per tick.
- **Fluid ingress.** An empty pipe accepts any fluid of its family, also one other than its network's. It then
  leaves that network and forms its own. Upstream's network container refuses the other fluid at insert.
- **Possible follow-up for side gating.** Register a `before_game` `ENERGY` provider per cable that reads
  `mekanism_modes`, as `sideconfigs::register` does for machines and cubes.
- **Not ported:**
  - the network's redstone mode;
  - network statistics and the Network Reader;
  - the fill-level scale (`currentScale`) and the look of Push and Pull arms (arms are only on or off);
  - upgrading a placed transmitter;
  - fluid leaks.
- **Configurator.**
  - The clicked face is the side, not upstream's sub-hitbox under the cursor.
  - The message is English text, not the lang key.
  - Only the four Configurate modes reach transmitters. Wrench and Rotate keep their old behaviour.
- **A closing level or a stopping server drops all networks.** They are searched again from the shares, and
  nothing is lost.
- **Events reach all dimensions.**
  - Block, chunk-load and chunk-unload events dissolve or refresh networks in every dimension at those
    coordinates.
  - `block_changed` spells the dimension through `LevelDimension`, the tick through `host.dimension()`, and
    nothing checked shows they match.
  - Extra searches lose nothing.
- **Heat** has no network object. Upstream's has only statistics.
- **Logistical Transporters:**
  - Routing is unchanged.
  - They share `ConnectionType` (`transporter::Connection`) and the `mekanism_modes` key, but keep their own
    sneak + empty-hand mode switch.
- **Not tested in game.**
  - The local check used the SDK of `8a268c6`; the pin is `11cd4438`, whose SDK source is not staged locally
    (only `sdk.json`).
  - `mod_api::ENERGY` and the `EnergyHandler` calls compiled; Wave 4 `sideconfigs` already uses `ENERGY` at the pin.
  - **New at the pin, check in the manager's build:** `Hooks::chunk_load` (`ChunkLoadEvent`) and
    `Hooks::server_stopping` (`ServerStoppingEvent`).

## Checks

| Check | Result |
|---|---|
| `cargo check` (`native/mekanism_native`, launcher Rust 1.99.1, SDK junction to `upstream/horizon` `8a268c6`) | 0 errors, 38 warnings (as before) |
| `cargo test --manifest-path logic/energy/Cargo.toml` | 373 passed |
| `python scripts/validate_content.py` | OK |
| `python scripts/parity.py --check` | 0 regressions |

## In-game checklist

Cables:
1. Solar or Heat Generator into a line of Basic cables to an Energy Cube 20 blocks away. The cube charges, and
   the energy arrives in the same tick it enters (no walking along the line).
2. Shared capacity: with the cube full, a line of 10 Basic cables stores up to 80,000. Break one in the middle
   and check that the two halves keep their energy (minus the broken cable's share).
3. **Load test, 100+ cables:**
   - Build a 150-cable Basic line (several chunks long) from 4 generators to 6 machines.
   - Check TPS (`/debug start` or F3) with the line empty, flowing and backed up (machines off). There must be no
     visible lag spike.
   - Save and quit, reload, and compare the stored energy (use the Network Reader, which exists since Wave 5, or read a few
     cables with `/data get block`). The sum must be unchanged.
4. Chunk borders: walk away until half the line unloads, come back, and check that the energy flows again and
   the total is unchanged.
5. Configurator (Configurate mode):
   - Right click shows "Connection type: Normal". Sneak + right click cycles Push, Pull, None.
   - None removes the arm and cuts the network.
   - Pull on the side of an Energy Cube draws from it.
   - Push into a machine sends, but a generator pushing into a Push side is refused (`give`).
6. Other mods' blocks (if a mod with FE blocks is installed): the cable shows an arm and charges them. Pull
   takes from them.

Pipes and tubes:
1. A pump into 30 Basic pipes to a Fluid Tank. Water arrives, the network holds 60,000 mB when the tank is full.
2. Two lines with water and lava joined by an empty pipe: they stay two networks and never mix.
3. Pull mode on the side of a Fluid Tank: 250 mB/t (Basic). A Mekanism tank above a pipe is not filled from it.
4. A tube with hydrogen from an Electrolytic Separator to a Chemical Tank. Restart and check the amounts.

Conductors: None on a side stops heat through it.

## Review (Wave 5 manager), after merging `test/wave5-acceptance`

1. **Lock re-entry.** `with_networks` holds the registry lock while it calls the host: `give`, `fluid_insert`,
   `energy_insert`, `fluid_extract_exact` and `change_mod_block_entity`.
   - Those calls run other mods' capability handlers and our own providers.
   - Nothing read proves that none of them can tick a block entity or fire a hook that reaches `with_networks`
     on the same thread. A std `Mutex` is not re-entrant, so that would deadlock.
   - Fix: `with_networks` now uses `try_lock`, as `post` does. A nested call skips that transmitter's network
     step for the tick, and its share stays in its own saved data. Events from inside are queued, as before.
2. **Chunk unload order.** Horizon fires `chunk_unload` after the chunk's last save.
   - In `horizon-client/src/game/native_hooks/shared.rs`, `native_chunks_unloaded` is documented as "after
     their last save".
   - The hook doc in `on_chunk_unloaded.rs` says "the chunk is saved before it unloads".
   - So the comment in `network.rs` was right. The `lib.rs` `chunk_unload` comment ("before it is saved") was
     wrong and is corrected.
   - Rule: the unload path writes no NBT. Transmitters only drop members from memory.
   - Found in passing: `entangloporter::unloaded` moves the windows into the pool in that hook. The chunk on disk
     keeps its full windows, so the content can exist twice after a reload.
   - That code belongs to another session and is not changed here. It is marked `TODO(w5-review)` in
     `entangloporter.rs` and reported to the manager.

Gates after the merge: `cargo check` 0 errors (42 warnings, none in the files of this session);
`cargo test -q` 429 passed; `validate_content.py` OK; `parity.py --check` 0 regressions.
