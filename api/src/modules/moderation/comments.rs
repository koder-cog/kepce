//! Yorum ve şikayet moderasyonu uç noktaları.

use super::error::ModerationError;
use crate::core::error::AppError;
use crate::core::extractors::auth::AdminUser;
use crate::modules::community::reaction_service::ReactionService;
use crate::modules::moderation::dto::moderation::{
    ReportModerationResponseDto, VoteModerationReactionSummaryDto, VoteModerationResponseDto,
    VoteModerationUserDto,
};
use crate::modules::platform::dto::pagination::{PaginatedResponse, PaginationQuery};
use axum::{
    Json, Router,
    extract::{Path, Query, State},
    routing::{delete, get, post},
};
use sea_orm::*;
use shared::entities::{
    comments,
    prelude::*,
    reports,
    sea_orm_active_enums::{ReactionTypeEnum, ReportStatusEnum, SentimentEnum},
    users, vote_reactions,
};
use std::collections::HashMap;
use uuid::Uuid;

pub fn router() -> Router<crate::core::config::AppState> {
    Router::new()
        .route("/votes/all", get(get_all_votes))
        .route("/votes/complaints", get(get_complaints))
        .route("/votes/:vote_id/approve", post(approve_vote))
        .route("/votes/:vote_id/reject", post(reject_vote))
        .route("/votes/:vote_id/reset", post(reset_vote))
        .route("/votes/:vote_id/purge", delete(purge_vote))
}

#[derive(Debug, serde::Deserialize)]
pub struct VotesQuery {
    #[serde(flatten)]
    pub pagination: PaginationQuery,
    pub search: Option<String>,
}

async fn get_all_votes(
    State(db): State<DatabaseConnection>,
    _admin: AdminUser,
    Query(query): Query<VotesQuery>,
) -> Result<Json<PaginatedResponse<VoteModerationResponseDto>>, AppError> {
    let limit = query.pagination.limit_num();
    let offset = query.pagination.offset();

    let mut base = Comments::find();
    if let Some(search) = &query.search {
        let term = search.trim().to_lowercase();
        if !term.is_empty() {
            let pattern = format!("%{term}%");
            base = base.filter(
                sea_orm::sea_query::Expr::expr(sea_orm::sea_query::Func::lower(
                    sea_orm::sea_query::Expr::col(comments::Column::Content),
                ))
                .like(pattern),
            );
        }
    }

    let total = base.clone().count(&db).await.unwrap_or(0);
    let comments_list = base
        .order_by_desc(comments::Column::CreatedAt)
        .limit(limit)
        .offset(offset)
        .all(&db)
        .await
        .map_err(ModerationError::DatabaseError)?;

    let user_ids: Vec<Uuid> = comments_list.iter().filter_map(|c| c.user_id).collect();
    let user_map: HashMap<Uuid, String> = if user_ids.is_empty() {
        HashMap::new()
    } else {
        Users::find()
            .filter(users::Column::Id.is_in(user_ids))
            .all(&db)
            .await
            .map_err(ModerationError::DatabaseError)?
            .into_iter()
            .map(|u| (u.id, u.nickname))
            .collect()
    };

    let comment_ids: Vec<Uuid> = comments_list.iter().map(|c| c.id).collect();
    let mut reaction_counts: HashMap<Uuid, (i32, i32)> = HashMap::new();
    if !comment_ids.is_empty() {
        let reactions = vote_reactions::Entity::find()
            .filter(vote_reactions::Column::CommentId.is_in(comment_ids))
            .all(&db)
            .await
            .map_err(ModerationError::DatabaseError)?;
        for r in reactions {
            let entry = reaction_counts.entry(r.comment_id).or_insert((0, 0));
            match r.reaction_type {
                ReactionTypeEnum::Upvote => entry.0 += 1,
                ReactionTypeEnum::Downvote => entry.1 += 1,
            }
        }
    }

    let items = comments_list
        .into_iter()
        .map(|c| {
            let user_dto =
                c.user_id
                    .and_then(|uid| user_map.get(&uid))
                    .map(|name| VoteModerationUserDto {
                        username: name.clone(),
                    });
            let (up, down) = reaction_counts.get(&c.id).copied().unwrap_or((0, 0));
            let sentiment_str = match c.sentiment {
                SentimentEnum::Positive => "positive",
                SentimentEnum::Negative => "negative",
                SentimentEnum::Neutral => "neutral",
            }
            .to_string();

            VoteModerationResponseDto {
                id: c.id,
                comment: c.content.unwrap_or_default(),
                is_deleted: c.is_deleted,
                user: user_dto,
                created_at: c.created_at.map(|dt| dt.to_rfc3339()),
                reaction_summary: VoteModerationReactionSummaryDto { up, down },
                status: "published".to_string(),
                sentiment: sentiment_str,
            }
        })
        .collect();

    let total_pages = ((total as f64) / (limit as f64)).ceil().max(1.0) as u64;
    let current_page = (offset / limit) + 1;

    Ok(Json(PaginatedResponse {
        items,
        total_items: total,
        total_pages,
        current_page,
    }))
}

async fn get_complaints(
    State(db): State<DatabaseConnection>,
    _admin: AdminUser,
) -> Result<Json<Vec<ReportModerationResponseDto>>, AppError> {
    let pending_reports = Reports::find()
        .filter(reports::Column::Status.eq(ReportStatusEnum::Pending))
        .filter(reports::Column::ReportedCommentId.is_not_null())
        .order_by_desc(reports::Column::CreatedAt)
        .all(&db)
        .await
        .map_err(ModerationError::DatabaseError)?;

    let comment_ids: Vec<Uuid> = pending_reports
        .iter()
        .filter_map(|r| r.reported_comment_id)
        .collect();
    let comment_map: HashMap<Uuid, comments::Model> = if comment_ids.is_empty() {
        HashMap::new()
    } else {
        Comments::find()
            .filter(comments::Column::Id.is_in(comment_ids.clone()))
            .all(&db)
            .await
            .map_err(ModerationError::DatabaseError)?
            .into_iter()
            .map(|c| (c.id, c))
            .collect()
    };

    let mut report_counts: HashMap<Uuid, i32> = HashMap::new();
    for cid in &comment_ids {
        *report_counts.entry(*cid).or_insert(0) += 1;
    }

    let mut user_ids: Vec<Uuid> = pending_reports
        .iter()
        .filter_map(|r| r.reporter_id)
        .collect();
    user_ids.extend(comment_map.values().filter_map(|c| c.user_id));

    let user_map: HashMap<Uuid, String> = if user_ids.is_empty() {
        HashMap::new()
    } else {
        Users::find()
            .filter(users::Column::Id.is_in(user_ids))
            .all(&db)
            .await
            .map_err(ModerationError::DatabaseError)?
            .into_iter()
            .map(|u| (u.id, u.nickname))
            .collect()
    };

    let result = pending_reports
        .into_iter()
        .filter_map(|r| {
            let comment_id = r.reported_comment_id?;
            let comment_opt = comment_map.get(&comment_id);
            let comment_content = comment_opt.and_then(|c| c.content.clone());
            let author_id = comment_opt.and_then(|c| c.user_id).map(|uid| {
                user_map
                    .get(&uid)
                    .cloned()
                    .unwrap_or_else(|| uid.to_string())
            });
            let reporter_id = r.reporter_id.map(|rid| {
                user_map
                    .get(&rid)
                    .cloned()
                    .unwrap_or_else(|| rid.to_string())
            });

            Some(ReportModerationResponseDto {
                id: r.id.to_string(),
                reason: r.reason.clone(),
                reported_comment_id: Some(comment_id),
                status: "pending".to_string(),
                comment: comment_content,
                author_id: author_id.or_else(|| Some("Anonim".to_string())),
                user_id: reporter_id.or_else(|| Some("Kullanıcı".to_string())),
                created_at: r.created_at.map(|dt| dt.to_rfc3339()),
                tags: r.reason,
                report_count: Some(*report_counts.get(&comment_id).unwrap_or(&1)),
            })
        })
        .collect();

    Ok(Json(result))
}

async fn update_comment_reports_status(
    db: &DatabaseConnection,
    vote_id: Uuid,
    only_pending: bool,
    target_status: ReportStatusEnum,
    set_resolved_at: bool,
) -> Result<(), ModerationError> {
    let mut query = Reports::find().filter(reports::Column::ReportedCommentId.eq(vote_id));
    if only_pending {
        query = query.filter(reports::Column::Status.eq(ReportStatusEnum::Pending));
    }
    let items = query
        .all(db)
        .await
        .map_err(ModerationError::DatabaseError)?;
    let now = chrono::Utc::now().into();

    for r in items {
        let mut active: reports::ActiveModel = r.into();
        active.status = Set(target_status.clone());
        if set_resolved_at {
            active.resolved_at = Set(Some(now));
        }
        active
            .update(db)
            .await
            .map_err(ModerationError::DatabaseError)?;
    }
    Ok(())
}

async fn restore_comment(db: &DatabaseConnection, vote_id: Uuid) -> Result<(), AppError> {
    let comment = Comments::find_by_id(vote_id)
        .one(db)
        .await
        .map_err(ModerationError::DatabaseError)?
        .ok_or(ModerationError::CommentNotFound)?;

    let mut active: comments::ActiveModel = comment.into();
    active.is_deleted = Set(false);
    active
        .update(db)
        .await
        .map_err(ModerationError::DatabaseError)?;
    Ok(())
}

async fn approve_vote(
    State(db): State<DatabaseConnection>,
    _admin: AdminUser,
    Path(vote_id): Path<Uuid>,
) -> Result<Json<()>, AppError> {
    restore_comment(&db, vote_id).await?;
    update_comment_reports_status(&db, vote_id, true, ReportStatusEnum::Dismissed, true).await?;
    Ok(Json(()))
}

async fn reject_vote(
    State(db): State<DatabaseConnection>,
    AdminUser(user): AdminUser,
    Path(vote_id): Path<Uuid>,
) -> Result<Json<()>, AppError> {
    ReactionService::delete_comment(&db, user.id, &user.role, vote_id)
        .await
        .map_err(|e| AppError::Internal(format!("{e:?}")))?;
    update_comment_reports_status(&db, vote_id, true, ReportStatusEnum::Resolved, true).await?;
    Ok(Json(()))
}

async fn reset_vote(
    State(db): State<DatabaseConnection>,
    _admin: AdminUser,
    Path(vote_id): Path<Uuid>,
) -> Result<Json<()>, AppError> {
    restore_comment(&db, vote_id).await?;
    update_comment_reports_status(&db, vote_id, false, ReportStatusEnum::Pending, false).await?;
    Ok(Json(()))
}

async fn purge_vote(
    State(db): State<DatabaseConnection>,
    _admin: AdminUser,
    Path(vote_id): Path<Uuid>,
) -> Result<Json<()>, AppError> {
    vote_reactions::Entity::delete_many()
        .filter(vote_reactions::Column::CommentId.eq(vote_id))
        .exec(&db)
        .await
        .map_err(ModerationError::DatabaseError)?;

    reports::Entity::delete_many()
        .filter(reports::Column::ReportedCommentId.eq(vote_id))
        .exec(&db)
        .await
        .map_err(ModerationError::DatabaseError)?;

    Comments::delete_by_id(vote_id)
        .exec(&db)
        .await
        .map_err(ModerationError::DatabaseError)?;

    Ok(Json(()))
}
