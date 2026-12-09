//! Kullanıcı engelleme ve çift taraflı izolasyon servisi.

use crate::modules::moderation::dto::moderation::BlockUserDto;
use sea_orm::*;
use shared::entities::{prelude::*, user_blocks};
use uuid::Uuid;

#[derive(Debug, Clone, Default)]
pub struct BlockedRelations {
    pub my_blocked_ids: Vec<Uuid>,
    pub blocked_me_ids: Vec<Uuid>,
}

#[derive(Debug)]
pub enum BlockError {
    UserNotFound,
    SelfBlockNotAllowed,
    AlreadyBlocked,
    DatabaseError(DbErr),
}

impl From<BlockError> for crate::core::error::AppError {
    fn from(err: BlockError) -> Self {
        match err {
            BlockError::UserNotFound => Self::NotFound("User not found".to_string()),
            BlockError::SelfBlockNotAllowed => {
                Self::BadRequest("Cannot block yourself".to_string())
            }
            BlockError::AlreadyBlocked => Self::BadRequest("Already blocked".to_string()),
            BlockError::DatabaseError(e) => {
                tracing::error!("Database error in BlockService: {}", e);
                Self::Internal("Database error".to_string())
            }
        }
    }
}

pub struct BlockService;

impl BlockService {
    /// Bir kullanıcıyı engeller.
    pub async fn block_user(
        db: &DatabaseConnection,
        blocker_id: Uuid,
        dto: BlockUserDto,
    ) -> Result<(), BlockError> {
        if blocker_id == dto.blocked_user_id {
            return Err(BlockError::SelfBlockNotAllowed);
        }

        let user_exists = Users::find_by_id(dto.blocked_user_id)
            .one(db)
            .await
            .map_err(BlockError::DatabaseError)?
            .is_some();

        if !user_exists {
            return Err(BlockError::UserNotFound);
        }

        let new_block = user_blocks::ActiveModel {
            blocker_id: Set(blocker_id),
            blocked_id: Set(dto.blocked_user_id),
            ..Default::default()
        };

        match new_block.insert(db).await {
            Ok(_) => Ok(()),
            Err(e) => {
                if crate::core::utils::db::is_unique_constraint_violation(&e) {
                    Err(BlockError::AlreadyBlocked)
                } else {
                    Err(BlockError::DatabaseError(e))
                }
            }
        }
    }

    /// Bir kullanıcının engelini kaldırır.
    pub async fn unblock_user(
        db: &DatabaseConnection,
        blocker_id: Uuid,
        blocked_user_id: Uuid,
    ) -> Result<(), BlockError> {
        let block = UserBlocks::find()
            .filter(user_blocks::Column::BlockerId.eq(blocker_id))
            .filter(user_blocks::Column::BlockedId.eq(blocked_user_id))
            .one(db)
            .await
            .map_err(BlockError::DatabaseError)?;

        if let Some(b) = block {
            b.delete(db).await.map_err(BlockError::DatabaseError)?;
        }

        Ok(())
    }

    /// Kullanıcının engellediği ve kullanıcıyı engelleyenlerin benzersiz ID listesini döner.
    pub async fn get_blocked_user_ids(
        db: &DatabaseConnection,
        user_id: Uuid,
    ) -> Result<Vec<Uuid>, BlockError> {
        let blocks = UserBlocks::find()
            .filter(
                sea_orm::Condition::any()
                    .add(user_blocks::Column::BlockerId.eq(user_id))
                    .add(user_blocks::Column::BlockedId.eq(user_id)),
            )
            .all(db)
            .await
            .map_err(BlockError::DatabaseError)?;

        let mut ids: Vec<Uuid> = blocks
            .into_iter()
            .map(|b| {
                if b.blocker_id == user_id {
                    b.blocked_id
                } else {
                    b.blocker_id
                }
            })
            .collect();

        ids.sort();
        ids.dedup();
        Ok(ids)
    }

    /// Çift taraflı engelleme ilişkilerini ayrıştırılmış olarak döner.
    pub async fn get_blocked_relations(
        db: &DatabaseConnection,
        user_id: Uuid,
    ) -> Result<BlockedRelations, BlockError> {
        let blocks = UserBlocks::find()
            .filter(
                sea_orm::Condition::any()
                    .add(user_blocks::Column::BlockerId.eq(user_id))
                    .add(user_blocks::Column::BlockedId.eq(user_id)),
            )
            .all(db)
            .await
            .map_err(BlockError::DatabaseError)?;

        let mut my_blocked_ids = Vec::new();
        let mut blocked_me_ids = Vec::new();

        for b in blocks {
            if b.blocker_id == user_id {
                my_blocked_ids.push(b.blocked_id);
            } else if b.blocked_id == user_id {
                blocked_me_ids.push(b.blocker_id);
            }
        }

        Ok(BlockedRelations {
            my_blocked_ids,
            blocked_me_ids,
        })
    }
}
