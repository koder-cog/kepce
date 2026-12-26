//! Tek PostgreSQL kuyruğu tabanlı menü, al-götür ve fiyat listesi alım hattı.

pub mod decision;
pub mod queue;
pub mod runner;
pub mod writer;

pub use decision::{
    ApproveTarget, DecisionOutcome, GateInput, evaluate_submission, is_transient_error,
};
pub use runner::{
    approve_submission, assign_submission_city, parse_file_polymorphic, process_submission_queue,
    reject_submission, reject_submission_with_kind, reprocess_submission, unblock_submission,
};
