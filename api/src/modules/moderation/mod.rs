pub mod admin_routes;
pub mod admin_service;
pub mod bot;
pub mod comments;
pub mod db_admin;
pub mod dto;
pub mod error;
pub mod infra;
pub mod menu_ops;
pub mod menus;
pub mod migration_service;
pub mod report_routes;
pub mod submission_files;
pub mod submissions;
pub mod users;

use axum::Router;

pub fn router() -> Router<crate::core::config::AppState> {
    Router::new()
        .merge(submissions::router())
        .merge(menus::router())
        .merge(users::router())
        .merge(comments::router())
        .merge(bot::router())
        .merge(infra::router())
}
