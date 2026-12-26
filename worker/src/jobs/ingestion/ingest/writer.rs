use anyhow::Result;
use sea_orm::DatabaseConnection;

pub use shared::domain::ingest::publisher::{PublishReport, filter_to_scope};

use crate::domain::models::{ApproveTarget, ParsedDocumentPayload};

pub async fn write_payload(
    db: &DatabaseConnection,
    city_slug: &str,
    source_type: &str,
    payload: ParsedDocumentPayload,
    scope_month: Option<(i32, u32)>,
    target: ApproveTarget,
    filename: &str,
) -> Result<PublishReport> {
    shared::domain::ingest::publisher::publish_payload_with_fallback(
        db,
        city_slug,
        source_type,
        payload,
        scope_month,
        target,
        filename,
        Some(&crate::quality::takeaway::parse_takeaway_menu),
    )
    .await
}
