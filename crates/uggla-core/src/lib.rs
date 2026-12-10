//! Core domain types, errors, residency/ZDR policy decisions, and enterprise policy locks.

pub mod config;
pub mod error;
pub mod ids;
pub mod origin;
pub mod policy;
pub mod private_fs;
pub mod residency;
pub mod zdr;

pub const CRATE_NAME: &str = "uggla-core";

pub use config::Edition;
pub use error::CoreError;
pub use ids::{ActorId, LOCAL_ORG_ID, OrgId, SandboxId, SubjectId};
pub use origin::{NormalizedOrigin, OriginError, normalize_origin, origin_matches};
pub use policy::{
    EnterprisePolicyLock, LocalSurfaceSettings, Locked, Surface, may_enable, may_use_surface,
};
pub use residency::{BlockReason, Decision, OrgResidency, Waiver, decide_provider};
pub use zdr::{ProviderZdrMetadata, Region, ZdrStatus};
