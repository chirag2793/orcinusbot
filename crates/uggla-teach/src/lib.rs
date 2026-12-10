pub mod error;
pub mod proposal;
pub mod recorder;
pub mod replay;

pub use error::TeachError;
pub use proposal::ProposalService;
pub use recorder::{
    AccessibilityRef, RawTakeControlEvent, RecordedActionKind, SanitizedTeachStep,
    TaughtProposalDraft, TeachRecorder,
};
pub use replay::{PageSnapshot, ReplayEngine, ReplayOutcome, SnapshotNode};
