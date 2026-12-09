//! Menü verilerini okuma ve filtreleme servisi.
//!
//! Salt okunur sorgu ve filtrelemeyi yönetir; DTO hidrasyonu ve hibrit fiyat
//! çözümlemesi `hydration` modülüne devredilir.

use crate::modules::menus::dto::{ArchiveHighlightDto, MenuResponseDto};
use crate::modules::menus::hydration;
use chrono::NaiveDate;
use sea_orm::*;
use shared::entities::{cities, menus, prelude::*, sea_orm_active_enums::MenuStatusEnum};

#[derive(Debug)]
pub enum MenuError {
    NotFound,
    DatabaseError(DbErr),
}

pub struct MenuService;

impl MenuService {
    /// Şehir parametresini plaka ID (örn: 34) veya slug (örn: istanbul) üzerinden çözer.
    pub async fn resolve_city(
        db: &DatabaseConnection,
        city_param: &str,
    ) -> Result<Option<cities::Model>, DbErr> {
        if let Ok(id) = city_param.parse::<i32>() {
            cities::Entity::find_by_id(id).one(db).await
        } else {
            cities::Entity::find()
                .filter(cities::Column::Slug.eq(city_param.to_lowercase()))
                .one(db)
                .await
        }
    }

    /// Belirtilen menüyü ID ile getirir ve yemekleriyle birlikte hidrate eder.
    pub async fn get_menu_with_items(
        db: &DatabaseConnection,
        menu_id: i32,
        dietary_type: Option<String>,
        user_id: Option<uuid::Uuid>,
    ) -> Result<MenuResponseDto, MenuError> {
        let (menu, city_opt) = Menus::find_by_id(menu_id)
            .find_also_related(cities::Entity)
            .one(db)
            .await
            .map_err(MenuError::DatabaseError)?
            .ok_or(MenuError::NotFound)?;

        if menu.status != MenuStatusEnum::Approved {
            return Err(MenuError::NotFound);
        }

        let city = city_opt.ok_or(MenuError::NotFound)?;
        let mut hydrated = hydration::hydrate_menus(
            db,
            vec![(menu, Some(city))],
            dietary_type,
            user_id,
            false,
            false,
        )
        .await?;
        hydrated.pop().ok_or(MenuError::NotFound)
    }

    /// Şehir, tarih, aralık veya dönem filtrelerine göre onaylı menüleri döndürür.
    #[allow(clippy::too_many_arguments)]
    pub async fn get_menus_by_filter(
        db: &DatabaseConnection,
        city_slug: Option<String>,
        date: Option<NaiveDate>,
        date_range: Option<(NaiveDate, NaiveDate)>,
        dietary_type: Option<String>,
        year: Option<i32>,
        month: Option<u32>,
        user_id: Option<uuid::Uuid>,
    ) -> Result<Vec<MenuResponseDto>, MenuError> {
        let mut query = Menus::find().filter(menus::Column::Status.eq(MenuStatusEnum::Approved));

        if let Some(slug) = city_slug {
            let Some(c) = Self::resolve_city(db, &slug)
                .await
                .map_err(MenuError::DatabaseError)?
            else {
                return Ok(vec![]);
            };
            query = query.filter(menus::Column::CityId.eq(c.id));
        }

        if let Some(d) = date {
            query = query.filter(menus::Column::ServeDate.eq(d));
        } else if let Some((start_date, end_date)) = date_range {
            query = query
                .filter(menus::Column::ServeDate.gte(start_date))
                .filter(menus::Column::ServeDate.lte(end_date));
        } else if let (Some(y), Some(m)) = (year, month)
            && let Some(start_date) = NaiveDate::from_ymd_opt(y, m, 1)
        {
            let (next_y, next_m) = if m == 12 { (y + 1, 1) } else { (y, m + 1) };
            if let Some(end_date) = NaiveDate::from_ymd_opt(next_y, next_m, 1) {
                query = query
                    .filter(menus::Column::ServeDate.gte(start_date))
                    .filter(menus::Column::ServeDate.lt(end_date));
            }
        }

        let menus_with_cities = query
            .order_by_asc(menus::Column::ServeDate)
            .order_by_asc(menus::Column::MealType)
            .find_also_related(cities::Entity)
            .all(db)
            .await
            .map_err(MenuError::DatabaseError)?;

        hydration::hydrate_menus(db, menus_with_cities, dietary_type, user_id, true, true).await
    }

    /// Belirtilen şehir için verilen tarih aralığındaki onaylı menüleri çeker.
    pub async fn get_menus_by_range(
        db: &DatabaseConnection,
        city_slug: &str,
        start_date: NaiveDate,
        end_date: NaiveDate,
        dietary_type: Option<String>,
        user_id: Option<uuid::Uuid>,
    ) -> Result<Vec<MenuResponseDto>, MenuError> {
        Self::get_menus_by_filter(
            db,
            Some(city_slug.to_string()),
            None,
            Some((start_date, end_date)),
            dietary_type,
            None,
            None,
            user_id,
        )
        .await
    }

    pub async fn get_archive_years(
        db: &DatabaseConnection,
        city_slug: Option<String>,
    ) -> Result<Vec<i32>, MenuError> {
        let mut query = Menus::find().filter(menus::Column::Status.eq(MenuStatusEnum::Approved));

        if let Some(slug) = city_slug {
            let Some(c) = Self::resolve_city(db, &slug)
                .await
                .map_err(MenuError::DatabaseError)?
            else {
                return Ok(vec![]);
            };
            query = query.filter(menus::Column::CityId.eq(c.id));
        }

        use sea_orm::{QueryOrder, QuerySelect, sea_query::Expr};
        let res: Vec<(i32,)> = query
            .select_only()
            .column_as(Expr::cust("EXTRACT(YEAR FROM serve_date)::int"), "year")
            .group_by(Expr::cust("EXTRACT(YEAR FROM serve_date)::int"))
            .order_by_desc(Expr::cust("EXTRACT(YEAR FROM serve_date)::int"))
            .into_tuple()
            .all(db)
            .await
            .map_err(MenuError::DatabaseError)?;

        Ok(res.into_iter().map(|(y,)| y).collect())
    }

    /// Onaylı menüsü bulunan şehirlerin en son menü yıl ve ay bilgisini döner.
    pub async fn get_archive_highlights(
        db: &DatabaseConnection,
        limit: u64,
    ) -> Result<Vec<ArchiveHighlightDto>, MenuError> {
        let safe_limit = limit.clamp(1, 12) as i64;
        let sql = match db.get_database_backend() {
            DatabaseBackend::Sqlite => {
                r#"
                SELECT c.slug AS city_slug, c.name AS city_name,
                       CAST(strftime('%Y', m.max_date) AS INTEGER) AS year,
                       CAST(strftime('%m', m.max_date) AS INTEGER) AS month
                FROM (
                    SELECT city_id, MAX(serve_date) as max_date
                    FROM menus
                    WHERE status = 'approved'
                    GROUP BY city_id
                ) m
                JOIN cities c ON c.id = m.city_id
                ORDER BY RANDOM()
                LIMIT ?
            "#
            }
            _ => {
                r#"
                SELECT c.slug AS city_slug, c.name AS city_name,
                       EXTRACT(YEAR FROM m.max_date)::int AS year,
                       EXTRACT(MONTH FROM m.max_date)::int AS month
                FROM (
                    SELECT city_id, MAX(serve_date) as max_date
                    FROM menus
                    WHERE status = 'approved'
                    GROUP BY city_id
                ) m
                JOIN cities c ON c.id = m.city_id
                ORDER BY RANDOM()
                LIMIT $1
            "#
            }
        };

        let query =
            Statement::from_sql_and_values(db.get_database_backend(), sql, vec![safe_limit.into()]);

        ArchiveHighlightDto::find_by_statement(query)
            .all(db)
            .await
            .map_err(MenuError::DatabaseError)
    }
}
