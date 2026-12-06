# Contract: Policy & Residency Types (`orcinus-core`)

```rust
pub enum Region { EuCentral1, OtherEu(String), NonEu(String), Unknown }
pub enum ZdrStatus { PlatformManagedZdr, ByoKeyUnverified }
pub struct ProviderZdrMetadata { pub region: Region, pub zdr_status: ZdrStatus }

pub enum OrgResidency { Eu, Other }
pub struct Waiver { pub signed_by: Uuid, pub signed_at: DateTime<Utc> }

pub enum Decision { Allow, AllowWithWaiver(Waiver), Block(BlockReason) }
pub enum BlockReason { MissingMetadata, NonEuRegion, ZdrUnverified, InvalidWaiver }

/// Pure, deterministic, no I/O.
pub fn decide_provider(org: OrgResidency, meta: Option<&ProviderZdrMetadata>,
                       waiver: Option<&Waiver>, now: DateTime<Utc>) -> Decision;

/// Org-level overrides pushed to managed clients. `true` = surface forcibly disabled.
#[derive(Default)]
pub struct EnterprisePolicyLock {
    pub disable_local_pc: bool,
    pub disable_chrome_ext: bool,
    pub require_verified_marketplace: bool,
    pub disable_cloud_stt: bool,
}
pub enum Surface { LocalPc, ChromeExt, UnverifiedMarketplace, CloudStt }
/// Returns Err(Locked) if the lock forbids enabling; user preference never overrides.
pub fn may_enable(lock: &EnterprisePolicyLock, surface: Surface) -> Result<(), Locked>;
```

## Decision matrix (EU org)

| Metadata | Region | ZDR | Waiver | Result |
| --- | --- | --- | --- | --- |
| none | – | – | any | Block(MissingMetadata) |
| some | Unknown / NonEu | any | none | Block(NonEuRegion) |
| some | EU | ByoKeyUnverified | none | Block(ZdrUnverified) |
| some | EU | PlatformManagedZdr | – | Allow |
| some | non-EU or BYO | – | valid | AllowWithWaiver |
| some | non-EU or BYO | – | `signed_at` in future / nil signer | Block(InvalidWaiver) |

For `OrgResidency::Other`, region/ZDR mismatches are allowed but missing metadata still blocks.

## Surface defaults
Local-PC and Chrome-extension surfaces are **off** unless the user explicitly opts in locally; `EnterprisePolicyLock` flags only add restrictions. `Default` lock = no org-level restriction, never an implicit enable.

## Required tests
Exhaustive table test over the matrix; property test that no input combination yields Allow when metadata is `None`; `may_enable` returns `Locked` for every set flag.
