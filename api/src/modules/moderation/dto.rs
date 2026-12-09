pub mod admin {
    use serde::{Deserialize, Serialize};
    use validator::Validate;

    #[derive(Deserialize, Validate)]
    pub struct UpdateDishDto {
        #[validate(length(min = 1, max = 255))]
        pub name: Option<String>,
        pub category: Option<String>,
        pub is_celiac: Option<bool>,
        pub is_vegan: Option<bool>,
        pub is_vegetarian: Option<bool>,
        pub estimated_calories: Option<i32>,
    }

    #[derive(Deserialize, Validate)]
    pub struct CreateDishDto {
        #[validate(length(min = 1, max = 255))]
        pub name: String,
        pub category: Option<String>,
        pub is_celiac: Option<bool>,
        pub is_vegan: Option<bool>,
        pub is_vegetarian: Option<bool>,
        pub estimated_calories: Option<i32>,
    }

    #[derive(Deserialize)]
    pub struct MergeDishesDto {
        pub source_dish_id: i32,
        pub target_dish_id: i32,
    }

    #[derive(Deserialize, Validate)]
    pub struct SplitDishDto {
        pub dish_id: i32,
        #[validate(length(min = 1, max = 50))]
        pub delimiter: String,
    }

    #[derive(Deserialize)]
    pub struct DetachDishDto {
        pub alias_id: i32,
    }

    #[derive(Serialize)]
    pub struct DishAliasDto {
        pub id: i32,
        pub name: String,
    }

    #[derive(Serialize)]
    pub struct DishModerationStatsDto {
        pub id: i32,
        pub name: String,
        pub category: Option<String>,
        pub estimated_calories: Option<i32>,
        pub is_celiac: bool,
        pub is_vegan: bool,
        pub is_vegetarian: bool,
        pub constraints: Vec<String>,
        pub usage_count: i64,
        pub aliases: Vec<DishAliasDto>,
    }
}

pub mod moderation {
    //! Moderasyon ve yönetim paneli veri transfer nesneleri (DTO).
    //!
    //! Menü onaylama/reddetme, yorum şikayetleri, kullanıcı durum yönetimi ve
    //! moderatör işlem loglarına ait girdi ve çıktı modellerini içerir.

    use serde::{Deserialize, Serialize};
    use uuid::Uuid;
    use validator::Validate;

    #[derive(Debug, Deserialize)]
    pub struct GetMenusQuery {
        pub status: Option<String>,
        pub city_slug: Option<String>,
        pub month: Option<String>,
    }

    /// Moderasyon panelinden yeni menü oluşturma isteği
    #[derive(Debug, Deserialize, Validate)]
    pub struct CreateMenuDto {
        pub city_id: i32,
        pub serve_date: chrono::NaiveDate,
        #[validate(length(min = 1, max = 50))]
        pub meal_type: String,
        pub source_type: Option<String>,
        pub notice: Option<String>,
    }

    #[derive(Debug, Deserialize, Validate)]
    pub struct ReportCommentRequestDto {
        #[validate(length(
            min = 1,
            max = 500,
            message = "Şikayet nedeni 1 ile 500 karakter arasında olmalıdır"
        ))]
        pub reason: String,
    }

    #[derive(Debug, Deserialize, Validate)]
    pub struct BlockUserDto {
        pub blocked_user_id: Uuid,
    }

    /// Moderasyon panelinden tetiklenen AI yorum üretme isteği
    #[derive(Debug, Deserialize, Validate)]
    pub struct BotGenerateRequestDto {
        #[validate(length(
            min = 1,
            max = 200,
            message = "Yemek adı 1 ile 200 karakter arasında olmalıdır"
        ))]
        pub dish_name: String,
        #[validate(length(min = 1, max = 20, message = "Sentiment geçersiz"))]
        pub sentiment: String,
    }

    /// Bot yanıtı
    #[derive(Serialize)]
    pub struct BotGenerateResponseDto {
        pub generated_comment: String,
    }

    #[derive(Debug, Deserialize, Validate)]
    pub struct UpdateMenuCommentaryDto {
        #[validate(length(min = 1, max = 1000))]
        pub content: String,
    }

    #[derive(Debug, Serialize)]
    pub struct MenuDishItemDto {
        pub id: i32,
        pub name: String,
        pub order_index: i32,
        pub is_alternative: bool,
        pub package_name: String,
        pub category: Option<String>,
    }

    #[derive(Debug, Deserialize, Serialize, Clone)]
    pub struct MenuDishItemInputDto {
        pub dish_id: i32,
        #[serde(default)]
        pub order_index: i32,
        #[serde(default)]
        pub is_alternative: bool,
        #[serde(default = "default_package_name")]
        pub package_name: String,
    }

    fn default_package_name() -> String {
        "NORMAL".to_string()
    }

    /// Moderasyon panelinde menü içerisindeki yemek eşleşmelerini güncellemek için kullanılan girdi modeli.
    #[derive(Debug, Deserialize, Validate)]
    pub struct UpdateMenuItemsDto {
        #[serde(default)]
        pub dish_ids: Vec<i32>,
        pub items: Option<Vec<MenuDishItemInputDto>>,
        pub notice: Option<String>,
        pub source_type: Option<String>,
    }

    #[derive(Debug, Deserialize, Validate)]
    pub struct UpdateUserDto {
        pub is_verified: Option<bool>,
        pub is_admin: Option<bool>,
        pub is_banned: Option<bool>,
    }

    #[derive(Debug, Deserialize, Validate)]
    pub struct UpdateUserStatusDto {
        pub status: String,
    }

    #[derive(Debug, Deserialize, Validate)]
    pub struct CreateTagDto {
        #[validate(length(min = 1, max = 100))]
        pub name: String,
        #[validate(length(min = 1, max = 50))]
        pub category: String,
        pub sort_order: i32,
    }

    #[derive(Debug, Deserialize, Validate)]
    pub struct ResolveReportDto {
        #[validate(length(min = 1, max = 255))]
        pub action_taken: String,
    }

    #[derive(Debug, Serialize)]
    pub struct MenuModerationCityDto {
        pub name: String,
    }

    #[derive(Debug, Serialize)]
    pub struct MenuModerationResponseDto {
        pub id: i32,
        pub date: String,
        pub meal_type: String,
        pub status: String,
        pub source_type: Option<String>,
        pub notice: Option<String>,
        pub bot_commentary: Option<String>,
        pub city: Option<MenuModerationCityDto>,
    }

    #[derive(Debug, Serialize)]
    pub struct VoteModerationUserDto {
        pub username: String,
    }

    #[derive(Debug, Serialize)]
    pub struct VoteModerationReactionSummaryDto {
        pub up: i32,
        pub down: i32,
    }

    #[derive(Debug, Serialize)]
    pub struct VoteModerationResponseDto {
        pub id: Uuid,
        pub comment: String,
        pub is_deleted: bool,
        pub user: Option<VoteModerationUserDto>,
        pub created_at: Option<String>,
        pub reaction_summary: VoteModerationReactionSummaryDto,
        pub status: String,
        pub sentiment: String,
    }

    #[derive(Debug, Serialize)]
    pub struct ReportModerationResponseDto {
        pub id: String,
        pub reason: Option<String>,
        pub reported_comment_id: Option<Uuid>,
        pub status: String,
        pub comment: Option<String>,
        pub author_id: Option<String>,
        pub user_id: Option<String>,
        pub created_at: Option<String>,
        pub tags: Option<String>,
        pub report_count: Option<i32>,
    }

    #[derive(Debug, Serialize)]
    pub struct UserModerationResponseDto {
        pub id: Uuid,
        pub username: String,
        pub role: String,
        pub status: String,
        pub is_admin: bool,
        pub is_verified: bool,
        pub is_banned: bool,
        pub created_at: chrono::DateTime<chrono::Utc>,
        pub avatar_url: Option<String>,
    }

    #[derive(Debug, Serialize)]
    pub struct TagResponseDto {
        pub id: i32,
        pub name: String,
        pub category: String,
    }

    #[derive(Debug, Deserialize, Validate)]
    pub struct CreateIncidentDto {
        #[validate(length(min = 1, max = 100))]
        pub component: String,
        #[validate(length(min = 1, max = 255))]
        pub title: String,
        #[validate(length(min = 1))]
        pub message: String,
        #[validate(length(min = 1, max = 50))]
        pub impact: String,
    }

    #[derive(Debug, Deserialize, Validate)]
    pub struct UpdateIncidentDto {
        #[validate(length(min = 1, max = 50))]
        pub status: String,
    }

    #[derive(Debug, Serialize)]
    pub struct IncidentAdminDto {
        pub id: i32,
        pub component: String,
        pub title: String,
        pub message: String,
        pub status: String,
        pub impact: String,
        pub created_at: Option<String>,
        pub resolved_at: Option<String>,
    }
    #[derive(Debug, Deserialize, Validate)]
    pub struct WarnUserDto {
        #[validate(length(
            min = 1,
            max = 1000,
            message = "Uyarı mesajı 1 ile 1000 karakter arasında olmalıdır"
        ))]
        pub message: String,
    }

    /// GET /moderation/bot/export-monthly sorgu parametreleri
    #[derive(Debug, Deserialize)]
    pub struct BotExportMonthlyQuery {
        pub city_slug: String,
        pub month: String,
    }

    /// export-monthly yanıtı
    #[derive(Debug, Serialize)]
    pub struct BotExportMonthlyResponseDto {
        pub directive: String,
        pub menu_data: String,
        pub prompt: String,
        pub schema: serde_json::Value,
    }

    /// POST /moderation/bot/inject isteği
    #[derive(Debug, Deserialize, Validate)]
    pub struct InjectBotCommentsDto {
        #[validate(length(min = 1, message = "Şehir slug boş olamaz"))]
        pub city_slug: String,
        pub comments: Vec<InjectBotCommentEntryDto>,
    }

    #[derive(Debug, Deserialize, Validate)]
    pub struct InjectBotCommentEntryDto {
        #[validate(length(min = 1, message = "Tarih boş olamaz"))]
        pub date: String,
        #[validate(length(min = 1, max = 2000, message = "Yorum 1-2000 karakter arası olmalı"))]
        pub commentary: String,
    }

    /// inject yanıtı
    #[derive(Debug, Serialize)]
    pub struct InjectBotCommentsResponseDto {
        pub updated_count: usize,
    }

    #[derive(Debug, Deserialize, Validate)]
    pub struct BulkUpdateMenuStatusDto {
        #[validate(length(min = 1, message = "En az bir menü seçilmelidir"))]
        pub menu_ids: Vec<i32>,
        #[validate(length(min = 1, max = 20, message = "Durum geçerli olmalıdır"))]
        pub status: String,
    }

    #[derive(Debug, Serialize)]
    pub struct BulkUpdateMenuStatusResponseDto {
        pub updated_count: usize,
    }

    #[derive(Debug, Serialize)]
    pub struct SubmissionItemDto {
        pub id: i32,
        pub user_id: Option<Uuid>,
        pub username: Option<String>,
        pub user_is_banned: Option<bool>,
        pub city_slug: String,
        pub year: i32,
        pub month: i32,
        pub notes: Option<String>,
        pub files: Vec<String>,
        pub status: String,
        pub created_at: Option<chrono::DateTime<chrono::Utc>>,
    }

    #[derive(Debug, Deserialize, Validate)]
    pub struct UpdateSubmissionStatusDto {
        #[validate(length(min = 1, max = 50))]
        pub status: String,
    }
}

pub use admin::*;
pub use moderation::*;
