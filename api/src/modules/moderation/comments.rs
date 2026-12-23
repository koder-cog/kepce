//! Yorum moderasyonu uç noktaları.

use super::error::ModerationError;
use crate::core::error::AppError;
use crate::core::extractors::auth::AdminUser;
use crate::modules::community::reaction_service::ReactionService;
use crate::modules::moderation::dto::moderation::{
    VoteModerationReactionSummaryDto, VoteModerationResponseDto, VoteModerationUserDto,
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
        .route("/votes/:vote_id/approve", post(approve_vote))
        .route("/votes/:vote_id/reject", post(reject_vote))
        .route("/votes/:vote_id/purge", delete(purge_vote))
}

/// Axum `Query` (`serde_urlencoded`) `#[serde(flatten)]` altındaki sayısal alanları
/// çözümleyemediği için sayfalama alanları burada düz tutulur.
#[derive(Debug, serde::Deserialize)]
pub struct VotesQuery {
    pub page: Option<u64>,
    pub limit: Option<u64>,
    pub offset: Option<u64>,
    pub search: Option<String>,
}

impl VotesQuery {
    fn pagination(&self) -> PaginationQuery {
        PaginationQuery {
            page: self.page,
            limit: self.limit,
            offset: self.offset,
        }
    }
}

async fn get_all_votes(
    State(db): State<DatabaseConnection>,
    _admin: AdminUser,
    Query(query): Query<VotesQuery>,
) -> Result<Json<PaginatedResponse<VoteModerationResponseDto>>, AppError> {
    let pagination = query.pagination();
    let limit = pagination.limit_num();
    let offset = pagination.offset();

    let mut base = Comments::find();
    if let Some(search) = &query.search {
        let term = search.trim().to_lowercase();
        if !term.is_empty() {
            let pattern = format!("%{term}%");
            let matching_user_ids: Vec<Uuid> = Users::find()
                .filter(
                    sea_orm::sea_query::Expr::expr(sea_orm::sea_query::Func::lower(
                        sea_orm::sea_query::Expr::col(users::Column::Nickname),
                    ))
                    .like(pattern.clone()),
                )
                .all(&db)
                .await
                .map_err(ModerationError::DatabaseError)?
                .into_iter()
                .map(|u| u.id)
                .collect();

            let mut cond = Condition::any().add(
                sea_orm::sea_query::Expr::expr(sea_orm::sea_query::Func::lower(
                    sea_orm::sea_query::Expr::col(comments::Column::Content),
                ))
                .like(pattern),
            );
            if !matching_user_ids.is_empty() {
                cond = cond.add(comments::Column::UserId.is_in(matching_user_ids));
            }
            if let Ok(comment_uuid) = Uuid::parse_str(search.trim()) {
                cond = cond.add(comments::Column::Id.eq(comment_uuid));
            }
            base = base.filter(cond);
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
                menu_id: c.menu_id,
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

#[cfg(test)]
mod tests {
    use super::VotesQuery;
    use axum::extract::Query;
    use axum::http::Uri;

    #[test]
    fn test_votes_query_deserializes_limit_offset_and_search() {
        let uri: Uri = "/votes/all?limit=20&offset=0&search=pilav".parse().unwrap();
        let Query(q) = Query::<VotesQuery>::try_from_uri(&uri).unwrap();
        assert_eq!(q.limit, Some(20));
        assert_eq!(q.offset, Some(0));
        assert_eq!(q.search.as_deref(), Some("pilav"));
        assert_eq!(q.pagination().limit_num(), 20);
        assert_eq!(q.pagination().offset(), 0);
    }
}
