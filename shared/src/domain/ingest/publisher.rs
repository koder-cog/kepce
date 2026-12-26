use std::collections::{HashMap, HashSet};
use std::sync::{Mutex, OnceLock};

use anyhow::{Context, Result};
use chrono::{Datelike, Local, NaiveDate};
use sea_orm::*;

use crate::domain::ingest::models::{
    ApproveTarget, MenuComponent, MenuDatabase, MenuItem, OfficialPricingData,
    ParsedDocumentPayload, TakeawayData,
};
use crate::domain::menu::categorizer;
use crate::domain::quality::content_guard::ContentGuard;
use crate::domain::quality::cqs_score::{DishInput, MenuQualityInput, QualityScoreService};
use crate::domain::quality::dictionary::calculate_match_ratio;
use crate::domain::quality::normalizer::normalize_food_name;
use crate::entities::sea_orm_active_enums::{MealTypeEnum, MenuStatusEnum};
use crate::entities::{
    cities, comments, dish_aliases, dishes, meal_category_prices, menu_dishes, menu_history,
    menu_votes, menus, pricing_periods, reports, takeaway_packages, takeaway_slot_items,
    takeaway_slots,
};
use crate::infra::immutable_store::ImmutableStore;
use crate::infra::source_registry::{SourceRegistry, TrustTier};

pub type TakeawayResolvedPackage = (String, Vec<Vec<MenuComponent>>);
pub type TakeawayFallbackFn<'a> =
    &'a (dyn Fn(&str, &str, &str) -> Option<Vec<TakeawayResolvedPackage>> + Sync);

#[derive(Debug, Clone)]
pub struct PublishReport {
    pub summary: String,
    pub menu_written: bool,
    pub pricing_written: bool,
    pub takeaway_written: bool,
}

static INSERTED_MENUS: OnceLock<Mutex<HashSet<(i32, NaiveDate)>>> = OnceLock::new();

fn inserted_registry() -> &'static Mutex<HashSet<(i32, NaiveDate)>> {
    INSERTED_MENUS.get_or_init(|| Mutex::new(HashSet::new()))
}

fn record_inserted_menu(city_id: i32, date: NaiveDate) {
    if let Ok(mut set) = inserted_registry().lock() {
        set.insert((city_id, date));
    }
}

pub fn take_inserted_menus() -> Vec<(i32, NaiveDate)> {
    match inserted_registry().lock() {
        Ok(mut set) => set.drain().collect(),
        Err(_) => Vec::new(),
    }
}

pub fn extract_takeaway_package_numbers(text: &str) -> Vec<u32> {
    let mut menu_ids = Vec::new();
    let mut current_num = String::new();
    for c in text.chars() {
        if c.is_ascii_digit() {
            current_num.push(c);
        } else if !current_num.is_empty() {
            if let Ok(num) = current_num.parse::<u32>() {
                menu_ids.push(num);
            }
            current_num.clear();
        }
    }
    if !current_num.is_empty()
        && let Ok(num) = current_num.parse::<u32>()
    {
        menu_ids.push(num);
    }
    menu_ids
}

fn extract_leading_package_number(name: &str) -> Option<u32> {
    let nums = extract_takeaway_package_numbers(name);
    nums.into_iter().next()
}

pub async fn load_city_takeaway_packages_from_db(
    db: &DatabaseConnection,
    city_slug: &str,
) -> Result<Vec<(u32, String, Vec<Vec<MenuComponent>>)>> {
    let packages = takeaway_packages::Entity::find()
        .filter(takeaway_packages::Column::CitySlug.eq(city_slug))
        .filter(takeaway_packages::Column::IsActive.eq(true))
        .all(db)
        .await?;

    if packages.is_empty() {
        return Ok(Vec::new());
    }

    let pkg_ids: Vec<i32> = packages.iter().map(|p| p.id).collect();
    let slots = takeaway_slots::Entity::find()
        .filter(takeaway_slots::Column::PackageId.is_in(pkg_ids))
        .order_by_asc(takeaway_slots::Column::SlotIndex)
        .all(db)
        .await?;

    let slot_ids: Vec<i32> = slots.iter().map(|s| s.id).collect();
    let slot_items = if slot_ids.is_empty() {
        Vec::new()
    } else {
        takeaway_slot_items::Entity::find()
            .filter(takeaway_slot_items::Column::SlotId.is_in(slot_ids))
            .find_also_related(dishes::Entity)
            .all(db)
            .await?
    };

    let mut items_by_slot: HashMap<i32, Vec<MenuComponent>> = HashMap::new();
    for (item, dish_opt) in slot_items {
        if let Some(dish) = dish_opt {
            items_by_slot
                .entry(item.slot_id)
                .or_default()
                .push(MenuComponent {
                    name: dish.name,
                    amount: item.portion_override,
                    calories: None,
                    category: dish.category,
                });
        }
    }

    let mut slots_by_pkg: HashMap<i32, Vec<Vec<MenuComponent>>> = HashMap::new();
    for slot in slots {
        if let Some(comps) = items_by_slot.remove(&slot.id)
            && !comps.is_empty()
        {
            slots_by_pkg.entry(slot.package_id).or_default().push(comps);
        }
    }

    let mut out = Vec::new();
    for (idx, pkg) in packages.into_iter().enumerate() {
        let Some(pkg_slots) = slots_by_pkg.remove(&pkg.id) else {
            continue;
        };
        let num = extract_leading_package_number(&pkg.package_name).unwrap_or((idx + 1) as u32);
        out.push((num, pkg.package_name, pkg_slots));
    }
    out.sort_by_key(|(num, _, _)| *num);
    Ok(out)
}

async fn resolve_takeaway_packages_from_db(
    db: &DatabaseConnection,
    city_slug: &str,
    takeaway_text: &str,
) -> Result<Option<Vec<TakeawayResolvedPackage>>> {
    let loaded = load_city_takeaway_packages_from_db(db, city_slug).await?;
    if loaded.is_empty() {
        return Ok(None);
    }

    let requested_nums = extract_takeaway_package_numbers(takeaway_text);
    let upper = takeaway_text.to_uppercase();
    let mut matched = Vec::new();
    for (num, name, slots) in loaded {
        let by_num = requested_nums.contains(&num);
        let by_name = requested_nums.is_empty() && upper.contains(&name.to_uppercase());
        if by_num || by_name {
            matched.push((name, slots));
        }
    }

    if matched.is_empty() {
        Ok(None)
    } else {
        Ok(Some(matched))
    }
}

pub fn check_dish_consensus(
    existing_dishes: &[(menu_dishes::Model, Option<dish_aliases::Model>)],
    incoming_dishes: &[Vec<MenuComponent>],
) -> bool {
    let existing_names: HashSet<String> = existing_dishes
        .iter()
        .filter(|(md, _)| !md.is_alternative)
        .filter_map(|(_, alias)| alias.as_ref().map(|a| normalize_food_name(&a.name)))
        .filter(|n| !n.is_empty())
        .collect();

    let incoming_names: HashSet<String> = incoming_dishes
        .iter()
        .filter_map(|group| group.first().map(|c| normalize_food_name(&c.name)))
        .filter(|n| !n.is_empty())
        .collect();

    if existing_names.is_empty() || incoming_names.is_empty() {
        return false;
    }

    let common_count = existing_names.intersection(&incoming_names).count();
    common_count >= 2
        || (common_count >= 1
            && (common_count * 2 >= existing_names.len()
                || common_count * 2 >= incoming_names.len()))
}

fn parse_dish_calories(raw: &Option<String>) -> Option<i32> {
    let s = raw.as_ref()?;
    let cleaned = s
        .to_lowercase()
        .replace("kcal", "")
        .replace("kkal", "")
        .replace("kalori", "")
        .trim()
        .to_string();
    if let Ok(v) = cleaned.parse::<i32>() {
        return Some(v);
    }
    if cleaned.contains('/') {
        for part in cleaned.split('/') {
            if let Ok(v) = part.trim().parse::<i32>() {
                return Some(v);
            }
        }
    }
    let parts: Vec<&str> = cleaned.split(&['-', '–'][..]).map(|p| p.trim()).collect();
    if parts.len() == 2
        && let (Ok(a), Ok(b)) = (parts[0].parse::<i32>(), parts[1].parse::<i32>())
    {
        return Some((a + b) / 2);
    }
    None
}

#[derive(Hash, PartialEq, Eq, Clone, Debug)]
pub enum DishSlotKey {
    Primary(String, i32),
    Alternative(String, i32, i32),
}

#[allow(clippy::too_many_arguments)]
pub async fn upsert_menu(
    db: &DatabaseConnection,
    city_id: i32,
    date: NaiveDate,
    meal_type: MealTypeEnum,
    source_type: String,
    submitted_by: Option<uuid::Uuid>,
    dishes: Vec<Vec<MenuComponent>>,
    celiac_dishes: Vec<Vec<MenuComponent>>,
    takeaways: Vec<TakeawayResolvedPackage>,
    target_status_override: Option<MenuStatusEnum>,
    calorie_range_min: Option<i32>,
    calorie_range_max: Option<i32>,
) -> Result<bool> {
    let dishes: Vec<Vec<MenuComponent>> = dishes
        .into_iter()
        .map(|group| {
            group
                .into_iter()
                .filter(|c| {
                    let trimmed = c.name.trim();
                    !trimmed.is_empty() && !ContentGuard::is_junk_dish_text(trimmed)
                })
                .collect::<Vec<_>>()
        })
        .filter(|group| !group.is_empty())
        .collect();

    let celiac_dishes: Vec<Vec<MenuComponent>> = celiac_dishes
        .into_iter()
        .map(|group| {
            group
                .into_iter()
                .filter(|c| {
                    let trimmed = c.name.trim();
                    !trimmed.is_empty() && !ContentGuard::is_junk_dish_text(trimmed)
                })
                .collect::<Vec<_>>()
        })
        .filter(|group| !group.is_empty())
        .collect();

    let takeaways: Vec<TakeawayResolvedPackage> = takeaways
        .into_iter()
        .map(|(pkg, groups)| {
            let filtered_groups: Vec<Vec<MenuComponent>> = groups
                .into_iter()
                .map(|group| {
                    group
                        .into_iter()
                        .filter(|c| {
                            let trimmed = c.name.trim();
                            !trimmed.is_empty() && !ContentGuard::is_junk_dish_text(trimmed)
                        })
                        .collect::<Vec<_>>()
                })
                .filter(|group| !group.is_empty())
                .collect();
            (pkg, filtered_groups)
        })
        .filter(|(_, groups)| !groups.is_empty())
        .collect();

    let valid_primary_count = dishes.len();
    let has_celiac = !celiac_dishes.is_empty();
    let has_takeaways = !takeaways.is_empty();

    if valid_primary_count < 2 && !has_celiac && !has_takeaways {
        tracing::warn!(
            "upsert_menu reddedildi: yetersiz veya çöp yemek listesi (geçerli kap: {}, city_id: {}, tarih: {}, öğün: {:?}, kaynak: {})",
            valid_primary_count,
            city_id,
            date,
            meal_type,
            source_type
        );
        return Ok(false);
    }

    let target_status = match target_status_override {
        Some(status) => status,
        None => {
            let meta = SourceRegistry::resolve(&source_type);
            if meta.is_auto_approvable {
                MenuStatusEnum::Approved
            } else {
                MenuStatusEnum::Pending
            }
        }
    };
    let incoming_priority = SourceRegistry::resolve(&source_type).priority;

    let txn = db.begin().await?;

    let existing_menu = menus::Entity::find()
        .filter(menus::Column::CityId.eq(city_id))
        .filter(menus::Column::ServeDate.eq(date))
        .filter(menus::Column::MealType.eq(meal_type.clone()))
        .one(&txn)
        .await?;

    let mut existing_map = HashMap::new();
    let mut existing_dishes_list = Vec::new();

    if let Some(ref m) = existing_menu {
        if m.status == MenuStatusEnum::Rejected && m.source_type.as_deref() == Some(&source_type) {
            txn.rollback().await?;
            return Ok(false);
        }

        let existing_dishes = menu_dishes::Entity::find()
            .filter(menu_dishes::Column::MenuId.eq(m.id))
            .find_also_related(dish_aliases::Entity)
            .all(&txn)
            .await?;

        for (d, _) in &existing_dishes {
            let key = if d.is_alternative {
                DishSlotKey::Alternative(d.package_name.clone(), d.order_index, d.dish_alias_id)
            } else {
                DishSlotKey::Primary(d.package_name.clone(), d.order_index)
            };
            existing_map.insert(key, d.clone());
        }
        existing_dishes_list = existing_dishes;

        let current_priority =
            SourceRegistry::resolve(m.source_type.as_deref().unwrap_or("")).priority;
        let existing_source = m.source_type.as_deref().unwrap_or("");
        let incoming_is_quarantined = SourceRegistry::is_quarantined(&source_type);
        let existing_is_quarantined = SourceRegistry::is_quarantined(existing_source);

        let existing_dish_inputs: Vec<DishInput> = existing_dishes_list
            .iter()
            .map(|(d, alias)| {
                let name = alias.as_ref().map(|a| a.name.clone()).unwrap_or_default();
                let weight = d.amount.as_ref().and_then(|a| {
                    let num: String = a.chars().filter(|c| c.is_ascii_digit()).collect();
                    num.parse::<i32>().ok()
                });
                DishInput {
                    name,
                    weight_g: weight,
                    calories: d.calories,
                    is_alternative: d.is_alternative,
                }
            })
            .collect();

        let existing_meal_str = match m.meal_type {
            MealTypeEnum::Breakfast => "breakfast",
            MealTypeEnum::Lunch => "lunch",
            MealTypeEnum::Dinner => "dinner",
        };

        let existing_quality_input = MenuQualityInput {
            meal_type: existing_meal_str.to_string(),
            primary_dishes: existing_dish_inputs,
            has_celiac: existing_dishes_list
                .iter()
                .any(|(d, _)| d.package_name == "celiac" || d.package_name == "glutensiz"),
            has_takeaways: existing_dishes_list.iter().any(|(d, _)| {
                d.package_name != "standard"
                    && d.package_name != "celiac"
                    && d.package_name != "glutensiz"
            }),
            calorie_min: m.calorie_range_min,
            calorie_max: m.calorie_range_max,
            anomaly_score: None,
            dictionary_match_ratio: None,
        };
        let existing_quality = QualityScoreService::calculate(&existing_quality_input);

        let incoming_meal_str = match meal_type {
            MealTypeEnum::Breakfast => "breakfast",
            MealTypeEnum::Lunch => "lunch",
            MealTypeEnum::Dinner => "dinner",
        };

        let mut incoming_dish_inputs = Vec::new();
        for group in &dishes {
            for (idx, comp) in group.iter().enumerate() {
                if comp.name.trim().is_empty() {
                    continue;
                }
                let cal = parse_dish_calories(&comp.calories);
                let weight = comp.amount.as_ref().and_then(|a| {
                    let num: String = a.chars().filter(|c| c.is_ascii_digit()).collect();
                    num.parse::<i32>().ok()
                });
                incoming_dish_inputs.push(DishInput {
                    name: comp.name.clone(),
                    weight_g: weight,
                    calories: cal,
                    is_alternative: idx > 0,
                });
            }
        }

        let all_text = dishes
            .iter()
            .flat_map(|g| g.iter().map(|c| c.name.as_str()))
            .collect::<Vec<_>>()
            .join(" ");
        let dict_ratio = calculate_match_ratio(&all_text);

        let incoming_quality_input = MenuQualityInput {
            meal_type: incoming_meal_str.to_string(),
            primary_dishes: incoming_dish_inputs,
            has_celiac,
            has_takeaways,
            calorie_min: calorie_range_min,
            calorie_max: calorie_range_max,
            anomaly_score: None,
            dictionary_match_ratio: Some(dict_ratio),
        };
        let incoming_quality = QualityScoreService::calculate(&incoming_quality_input);

        let existing_meta = SourceRegistry::resolve(existing_source);
        let incoming_meta = SourceRegistry::resolve(&source_type);

        let quality_delta = incoming_quality.total - existing_quality.total;
        let priority_delta = incoming_priority - current_priority;

        let should_archive_incoming = if (incoming_is_quarantined && !existing_is_quarantined)
            || (existing_meta.tier == TrustTier::GroundTruth
                && incoming_meta.tier < TrustTier::GroundTruth)
        {
            true
        } else if source_type == existing_source {
            quality_delta < -15 && valid_primary_count < 4
        } else if !incoming_is_quarantined
            && (quality_delta >= 15
                || (existing_quality.total < 45 && incoming_quality.total >= 50))
        {
            false
        } else if quality_delta <= -15 && current_priority >= 4 {
            true
        } else {
            priority_delta < 0 || (priority_delta == 0 && quality_delta < 0)
        };

        if should_archive_incoming {
            let payload = serde_json::json!({
                "dishes": dishes,
                "takeaways": takeaways
            });
            let meal_str = match meal_type {
                MealTypeEnum::Breakfast => "breakfast",
                MealTypeEnum::Lunch => "lunch",
                MealTypeEnum::Dinner => "dinner",
            };
            let existing_hist = menu_history::Entity::find()
                .filter(menu_history::Column::CityId.eq(city_id))
                .filter(menu_history::Column::ServeDate.eq(date))
                .filter(menu_history::Column::MealType.eq(meal_str))
                .filter(menu_history::Column::SourceType.eq(&source_type))
                .one(&txn)
                .await?;

            let already_in_hist = existing_hist
                .as_ref()
                .is_some_and(|eh| eh.dishes_payload == payload);

            if !already_in_hist {
                let hist = menu_history::ActiveModel {
                    city_id: Set(city_id),
                    serve_date: Set(date),
                    meal_type: Set(meal_str.to_string()),
                    source_type: Set(source_type.clone()),
                    submitted_by: Set(submitted_by),
                    dishes_payload: Set(payload),
                    ..Default::default()
                };
                hist.insert(&txn).await?;
            }

            if m.status == MenuStatusEnum::Approved
                && (calorie_range_min.is_some() || calorie_range_max.is_some())
                && SourceRegistry::is_cross_family_consensus(existing_source, &source_type)
                && check_dish_consensus(&existing_dishes_list, &dishes)
            {
                let mut update_m: menus::ActiveModel = m.clone().into();
                let mut changed = false;
                if m.calorie_range_min.is_none() && calorie_range_min.is_some() {
                    update_m.calorie_range_min = Set(calorie_range_min);
                    changed = true;
                }
                if m.calorie_range_max.is_none() && calorie_range_max.is_some() {
                    update_m.calorie_range_max = Set(calorie_range_max);
                    changed = true;
                }
                if changed {
                    update_m.update(&txn).await?;
                }
            }

            txn.commit().await?;
            return Ok(!already_in_hist);
        }
    }

    let mut target_map: HashMap<DishSlotKey, (i32, i32, Option<String>, Option<i32>)> =
        HashMap::new();
    let mut seen_package_dishes: HashSet<(String, i32, i32)> = HashSet::new();
    let mut seen_package_aliases: HashSet<(String, i32)> = HashSet::new();

    for (i, dish_group) in dishes.into_iter().enumerate() {
        let order_index = i as i32;
        for (j, comp) in dish_group.into_iter().enumerate() {
            let is_alternative = j > 0;
            let (alias_id, dish_id) =
                get_or_create_dish_alias(&txn, &comp.name, comp.category.clone()).await?;
            let package_name = "NORMAL".to_string();
            let cals = parse_dish_calories(&comp.calories);

            if !seen_package_dishes.insert((package_name.clone(), order_index, dish_id)) {
                continue;
            }

            let key = if is_alternative {
                DishSlotKey::Alternative(package_name.clone(), order_index, alias_id)
            } else {
                DishSlotKey::Primary(package_name.clone(), order_index)
            };

            if let Some((_, _, existing_amt, existing_cals)) = target_map.get_mut(&key) {
                *existing_amt = comp
                    .amount
                    .filter(|s| !s.trim().is_empty())
                    .or(existing_amt.take());
                *existing_cals = cals.or(*existing_cals);
            } else if seen_package_aliases.insert((package_name, alias_id)) {
                target_map.insert(key, (alias_id, dish_id, comp.amount, cals));
            }
        }
    }

    for (i, dish_group) in celiac_dishes.into_iter().enumerate() {
        let order_index = i as i32;
        for (j, comp) in dish_group.into_iter().enumerate() {
            let is_alternative = j > 0;
            let (alias_id, dish_id) =
                get_or_create_dish_alias(&txn, &comp.name, comp.category.clone()).await?;
            let package_name = "ÇÖLYAK MENÜSÜ".to_string();
            let cals = parse_dish_calories(&comp.calories);

            if !seen_package_dishes.insert((package_name.clone(), order_index, dish_id)) {
                continue;
            }

            let key = if is_alternative {
                DishSlotKey::Alternative(package_name.clone(), order_index, alias_id)
            } else {
                DishSlotKey::Primary(package_name.clone(), order_index)
            };

            if let Some((_, _, existing_amt, existing_cals)) = target_map.get_mut(&key) {
                *existing_amt = comp
                    .amount
                    .filter(|s| !s.trim().is_empty())
                    .or(existing_amt.take());
                *existing_cals = cals.or(*existing_cals);
            } else if seen_package_aliases.insert((package_name, alias_id)) {
                target_map.insert(key, (alias_id, dish_id, comp.amount, cals));
            }
        }
    }

    for (package, package_dishes) in takeaways.into_iter() {
        let sanitized_package = sanitize_dish_name(&package);
        for (i, dish_group) in package_dishes.into_iter().enumerate() {
            let order_index = i as i32;
            for (j, comp) in dish_group.into_iter().enumerate() {
                let is_alternative = j > 0;
                let (alias_id, dish_id) =
                    get_or_create_dish_alias(&txn, &comp.name, comp.category.clone()).await?;
                let cals = parse_dish_calories(&comp.calories);

                if !seen_package_dishes.insert((sanitized_package.clone(), order_index, dish_id)) {
                    continue;
                }

                let key = if is_alternative {
                    DishSlotKey::Alternative(sanitized_package.clone(), order_index, alias_id)
                } else {
                    DishSlotKey::Primary(sanitized_package.clone(), order_index)
                };

                if let Some((_, _, existing_amt, existing_cals)) = target_map.get_mut(&key) {
                    *existing_amt = comp
                        .amount
                        .filter(|s| !s.trim().is_empty())
                        .or(existing_amt.take());
                    *existing_cals = cals.or(*existing_cals);
                } else if seen_package_aliases.insert((sanitized_package.clone(), alias_id)) {
                    target_map.insert(key, (alias_id, dish_id, comp.amount, cals));
                }
            }
        }
    }

    let menu_id = if let Some(ref m) = existing_menu {
        let same_len = existing_map.len() == target_map.len();
        let same_dishes = same_len
            && target_map
                .iter()
                .all(|(key, (alias_id, _dish_id, amt, cals))| {
                    if let Some(existing) = existing_map.get(key) {
                        existing.dish_alias_id == *alias_id
                            && (amt.is_none() || amt.as_deref() == existing.amount.as_deref())
                            && (cals.is_none() || *cals == existing.calories)
                    } else {
                        false
                    }
                });
        let same_calories =
            m.calorie_range_min == calorie_range_min && m.calorie_range_max == calorie_range_max;
        let same_source = m.source_type.as_deref() == Some(&source_type);

        if same_dishes && same_calories && same_source {
            txn.rollback().await?;
            return Ok(false);
        }

        let payload = serde_json::json!(
            existing_dishes_list
                .iter()
                .map(|(md, alias)| {
                    serde_json::json!({
                        "name": alias.as_ref().map(|a| a.name.clone()).unwrap_or_default(),
                        "package_name": md.package_name.clone(),
                        "order_index": md.order_index,
                        "is_alternative": md.is_alternative
                    })
                })
                .collect::<Vec<_>>()
        );

        let hist = menu_history::ActiveModel {
            city_id: Set(m.city_id),
            serve_date: Set(m.serve_date),
            meal_type: Set(match m.meal_type {
                MealTypeEnum::Breakfast => "breakfast".to_string(),
                MealTypeEnum::Lunch => "lunch".to_string(),
                MealTypeEnum::Dinner => "dinner".to_string(),
            }),
            source_type: Set(m
                .source_type
                .clone()
                .unwrap_or_else(|| "unknown".to_string())),
            submitted_by: Set(m.submitted_by),
            dishes_payload: Set(payload),
            ..Default::default()
        };
        hist.insert(&txn).await?;

        let mut update_m: menus::ActiveModel = m.clone().into();
        update_m.source_type = Set(Some(source_type));
        update_m.submitted_by = Set(submitted_by);
        update_m.status = Set(target_status.clone());
        if calorie_range_min.is_some() || calorie_range_max.is_some() {
            update_m.calorie_range_min = Set(calorie_range_min.or(m.calorie_range_min));
            update_m.calorie_range_max = Set(calorie_range_max.or(m.calorie_range_max));
        }
        update_m.update(&txn).await?;

        m.id
    } else {
        let new_menu = menus::ActiveModel {
            city_id: Set(city_id),
            serve_date: Set(date),
            meal_type: Set(meal_type),
            source_type: Set(Some(source_type)),
            submitted_by: Set(submitted_by),
            status: Set(target_status.clone()),
            calorie_range_min: Set(calorie_range_min),
            calorie_range_max: Set(calorie_range_max),
            ..Default::default()
        };
        let res = new_menu.insert(&txn).await?;
        record_inserted_menu(city_id, date);
        res.id
    };

    let mut matched_existing_ids = HashSet::new();
    let mut existing_alias_owner: HashMap<(String, i32), i32> = HashMap::new();
    let mut existing_dish_in_slot: HashMap<(String, i32, i32), i32> = HashMap::new();
    for (d, alias) in &existing_dishes_list {
        existing_alias_owner.insert((d.package_name.clone(), d.dish_alias_id), d.id);
        if let Some(a) = alias
            && let Some(did) = a.dish_id
        {
            existing_dish_in_slot.insert((d.package_name.clone(), d.order_index, did), d.id);
        }
    }

    for (key, (alias_id, dish_id, amount, calories)) in target_map.into_iter() {
        let (package_name, order_index, is_alternative) = match &key {
            DishSlotKey::Primary(pkg, idx) => (pkg.clone(), *idx, false),
            DishSlotKey::Alternative(pkg, idx, _) => (pkg.clone(), *idx, true),
        };

        if let Some(existing) = existing_map.get(&key) {
            matched_existing_ids.insert(existing.id);

            if let Some(owner_id) = existing_alias_owner.get(&(package_name.clone(), alias_id))
                && *owner_id != existing.id
            {
                continue;
            }
            if let Some(owner_id) =
                existing_dish_in_slot.get(&(package_name.clone(), order_index, dish_id))
                && *owner_id != existing.id
            {
                continue;
            }

            let final_amount = amount
                .filter(|s| !s.trim().is_empty())
                .or(existing.amount.clone());
            let final_calories = calories.or(existing.calories);

            let mut active: menu_dishes::ActiveModel = existing.clone().into();
            active.dish_alias_id = Set(alias_id);
            active.amount = Set(final_amount);
            active.calories = Set(final_calories);
            active.update(&txn).await?;
            continue;
        }

        if existing_dish_in_slot.contains_key(&(package_name.clone(), order_index, dish_id)) {
            continue;
        }

        let stmt = Statement::from_sql_and_values(
            DbBackend::Postgres,
            r#"
            INSERT INTO menu_dishes (menu_id, dish_alias_id, order_index, is_alternative, package_name, amount, calories)
            VALUES ($1, $2, $3, $4, $5, $6, $7)
            ON CONFLICT (menu_id, dish_alias_id, package_name)
            DO UPDATE SET order_index = EXCLUDED.order_index,
                          is_alternative = EXCLUDED.is_alternative,
                          amount = COALESCE(EXCLUDED.amount, menu_dishes.amount),
                          calories = COALESCE(EXCLUDED.calories, menu_dishes.calories)
            "#,
            vec![
                menu_id.into(),
                alias_id.into(),
                order_index.into(),
                is_alternative.into(),
                package_name.into(),
                amount.into(),
                calories.into(),
            ],
        );
        txn.execute(stmt).await?;
    }

    let obsolete_ids: Vec<i32> = existing_dishes_list
        .iter()
        .map(|(d, _)| d.id)
        .filter(|id| !matched_existing_ids.contains(id))
        .collect();

    if !obsolete_ids.is_empty() {
        menu_dishes::Entity::delete_many()
            .filter(menu_dishes::Column::Id.is_in(obsolete_ids))
            .exec(&txn)
            .await?;
    }

    txn.commit().await?;

    let menu = menus::Entity::find_by_id(menu_id).one(db).await?;
    if let Some(m) = menu
        && m.status == MenuStatusEnum::Approved
    {
        ImmutableStore::write_menu_hash(db, menu_id).await?;
    }

    Ok(true)
}

pub async fn get_or_create_dish_alias(
    txn: &DatabaseTransaction,
    raw_name: &str,
    category: Option<String>,
) -> Result<(i32, i32)> {
    let sanitized = sanitize_dish_name(raw_name);
    let canonical_name = normalize_food_name(&sanitized);
    let final_category = category.or_else(|| categorizer::categorize_dish(&canonical_name));

    let stmt = Statement::from_sql_and_values(
        DbBackend::Postgres,
        r#"
        WITH upsert_dish AS (
            INSERT INTO dishes (name, category) VALUES ($1, $2)
            ON CONFLICT ((LOWER(TRIM(name)))) DO UPDATE SET category = COALESCE(dishes.category, EXCLUDED.category)
            RETURNING id
        )
        INSERT INTO dish_aliases (name, dish_id)
        VALUES ($3, (SELECT id FROM upsert_dish))
        ON CONFLICT (name) DO UPDATE SET dish_id = COALESCE(dish_aliases.dish_id, EXCLUDED.dish_id)
        RETURNING id, dish_id
        "#,
        vec![
            canonical_name.into(),
            final_category.into(),
            sanitized.into(),
        ],
    );

    let query_res = txn.query_one(stmt).await?;

    if let Some(row) = query_res {
        let alias_id: i32 = row.try_get("", "id")?;
        let dish_id: i32 = row.try_get("", "dish_id")?;
        Ok((alias_id, dish_id))
    } else {
        Err(anyhow::anyhow!("Upsert işlemi alias ID döndüremedi."))
    }
}

pub fn sanitize_dish_name(name: &str) -> String {
    static RE_TAG: OnceLock<regex::Regex> = OnceLock::new();
    let re = RE_TAG.get_or_init(|| regex::Regex::new(r"</?[a-zA-Z0-9]+(?:\s+[^>]*)?>").unwrap());
    let result = re.replace_all(name, "").into_owned();

    let decoded = result
        .replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&apos;", "'");

    static RE_PLUS: OnceLock<regex::Regex> = OnceLock::new();
    let re_plus = RE_PLUS.get_or_init(|| regex::Regex::new(r"\s*\+\s*").unwrap());
    let spaced = re_plus.replace_all(&decoded, " + ").into_owned();

    spaced.split_whitespace().collect::<Vec<_>>().join(" ")
}

pub async fn delete_out_of_scope_menus(
    db: &DatabaseConnection,
    city_id: i32,
    source_prefix: &str,
    month_start: NaiveDate,
    keep: &HashSet<(NaiveDate, String)>,
    scoped_meal_types: Option<&HashSet<String>>,
) -> Result<usize> {
    let next_month = if month_start.month() == 12 {
        NaiveDate::from_ymd_opt(month_start.year() + 1, 1, 1)
    } else {
        NaiveDate::from_ymd_opt(month_start.year(), month_start.month() + 1, 1)
    }
    .ok_or_else(|| anyhow::anyhow!("geçersiz ay başlangıcı: {}", month_start))?;

    let existing = menus::Entity::find()
        .filter(menus::Column::CityId.eq(city_id))
        .filter(menus::Column::SourceType.like(format!("{}%", source_prefix)))
        .filter(menus::Column::ServeDate.gte(month_start))
        .filter(menus::Column::ServeDate.lt(next_month))
        .all(db)
        .await?;

    let meal_str = |m: &MealTypeEnum| -> String {
        match m {
            MealTypeEnum::Breakfast => "breakfast".to_string(),
            MealTypeEnum::Lunch => "lunch".to_string(),
            MealTypeEnum::Dinner => "dinner".to_string(),
        }
    };

    let obsolete: Vec<(i32, NaiveDate, String)> = existing
        .iter()
        .filter(|m| {
            let m_str = meal_str(&m.meal_type);
            if let Some(types) = scoped_meal_types
                && !types.contains(&m_str)
            {
                return false;
            }
            !keep.contains(&(m.serve_date, m_str))
        })
        .map(|m| (m.id, m.serve_date, meal_str(&m.meal_type)))
        .collect();

    if obsolete.is_empty() {
        return Ok(0);
    }

    let ids: Vec<i32> = obsolete.iter().map(|(id, _, _)| *id).collect();

    let commented_menu_ids: HashSet<i32> = comments::Entity::find()
        .filter(comments::Column::MenuId.is_in(ids.clone()))
        .all(db)
        .await?
        .into_iter()
        .map(|c| c.menu_id)
        .collect();

    let voted_menu_ids: HashSet<i32> = menu_votes::Entity::find()
        .filter(menu_votes::Column::MenuId.is_in(ids.clone()))
        .all(db)
        .await?
        .into_iter()
        .map(|v| v.menu_id)
        .collect();

    let reported_menu_ids: HashSet<i32> = reports::Entity::find()
        .filter(reports::Column::MenuId.is_in(ids.clone()))
        .all(db)
        .await?
        .into_iter()
        .filter_map(|r| r.menu_id)
        .collect();

    let mut hard_delete_ids = Vec::new();
    let mut soft_reject_ids = Vec::new();

    for id in ids {
        if commented_menu_ids.contains(&id)
            || voted_menu_ids.contains(&id)
            || reported_menu_ids.contains(&id)
        {
            soft_reject_ids.push(id);
        } else {
            hard_delete_ids.push(id);
        }
    }

    if !soft_reject_ids.is_empty() {
        menus::Entity::update_many()
            .filter(menus::Column::Id.is_in(soft_reject_ids))
            .col_expr(
                menus::Column::Status,
                sea_query::Expr::val(MenuStatusEnum::Rejected).into(),
            )
            .exec(db)
            .await?;
    }

    if !hard_delete_ids.is_empty() {
        menus::Entity::delete_many()
            .filter(menus::Column::Id.is_in(hard_delete_ids))
            .exec(db)
            .await?;
    }

    Ok(obsolete.len())
}

pub async fn save_menu_database_with_fallback(
    db: &DatabaseConnection,
    city_id: i32,
    source_type: &str,
    menu_db: MenuDatabase,
    city_slug: &str,
    takeaway_fallback: Option<TakeawayFallbackFn<'_>>,
) -> Result<()> {
    for (date_str, day_data) in menu_db {
        let date = NaiveDate::parse_from_str(&date_str, "%Y-%m-%d")?;

        let target_status = match day_data.metadata.as_ref().map(|m| m.status.as_str()) {
            Some("needs_review") => Some(MenuStatusEnum::Pending),
            Some("approved") => Some(MenuStatusEnum::Approved),
            _ => None,
        };

        let mut normal_breakfast: Vec<Vec<MenuComponent>> = Vec::new();
        let mut normal_lunch: Vec<Vec<MenuComponent>> = Vec::new();
        let mut normal_dinner: Vec<Vec<MenuComponent>> = Vec::new();
        let mut colyak_breakfast: Vec<Vec<MenuComponent>> = Vec::new();
        let mut colyak_lunch: Vec<Vec<MenuComponent>> = Vec::new();
        let mut colyak_dinner: Vec<Vec<MenuComponent>> = Vec::new();

        let mut takeaways_breakfast: Vec<TakeawayResolvedPackage> = Vec::new();
        let mut takeaways_lunch: Vec<TakeawayResolvedPackage> = Vec::new();
        let mut takeaways_dinner: Vec<TakeawayResolvedPackage> = Vec::new();

        async fn process_list(
            db: &DatabaseConnection,
            city_slug: &str,
            list: &[MenuItem],
            meal_str: &str,
            fallback: Option<TakeawayFallbackFn<'_>>,
        ) -> Result<(Vec<Vec<MenuComponent>>, Vec<TakeawayResolvedPackage>)> {
            let mut out = Vec::new();
            let mut t_out: Vec<TakeawayResolvedPackage> = Vec::new();

            for item in list {
                if let Some(ref num) = item.takeaway_id {
                    let text = format!("Al Götür {num}");
                    let resolved = resolve_takeaway_packages_from_db(db, city_slug, &text)
                        .await
                        .ok()
                        .flatten()
                        .or_else(|| fallback.and_then(|f| f(&text, city_slug, meal_str)));
                    if let Some(parsed_packages) = resolved {
                        t_out.extend(parsed_packages);
                    }
                } else if !item.alternatives.is_empty() {
                    out.push(item.alternatives.clone());
                }
            }
            Ok((out, t_out))
        }

        let (b_out, b_take) = process_list(
            db,
            city_slug,
            &day_data.normal.breakfast,
            "breakfast",
            takeaway_fallback,
        )
        .await?;
        normal_breakfast.extend(b_out);
        takeaways_breakfast.extend(b_take);

        let (l_out, l_take) = process_list(
            db,
            city_slug,
            &day_data.normal.lunch,
            "lunch",
            takeaway_fallback,
        )
        .await?;
        normal_lunch.extend(l_out);
        takeaways_lunch.extend(l_take);

        let (d_out, d_take) = process_list(
            db,
            city_slug,
            &day_data.normal.dinner,
            "dinner",
            takeaway_fallback,
        )
        .await?;
        normal_dinner.extend(d_out);
        takeaways_dinner.extend(d_take);

        let (cb_out, _) = process_list(
            db,
            city_slug,
            &day_data.colyak.breakfast,
            "breakfast",
            takeaway_fallback,
        )
        .await?;
        colyak_breakfast.extend(cb_out);

        let (cl_out, _) = process_list(
            db,
            city_slug,
            &day_data.colyak.lunch,
            "lunch",
            takeaway_fallback,
        )
        .await?;
        colyak_lunch.extend(cl_out);

        let (cd_out, _) = process_list(
            db,
            city_slug,
            &day_data.colyak.dinner,
            "dinner",
            takeaway_fallback,
        )
        .await?;
        colyak_dinner.extend(cd_out);

        takeaways_breakfast.dedup_by(|a, b| a.0 == b.0);
        takeaways_lunch.dedup_by(|a, b| a.0 == b.0);
        takeaways_dinner.dedup_by(|a, b| a.0 == b.0);

        let source_type_str = source_type.to_string();

        let parse_calories = |kcal_str: &Option<String>| -> (Option<i32>, Option<i32>) {
            if let Some(kcal) = kcal_str {
                let cleaned = kcal
                    .to_lowercase()
                    .replace("kcal", "")
                    .replace("kkal", "")
                    .replace("kalori", "")
                    .trim()
                    .to_string();
                let parts: Vec<&str> = cleaned.split('-').map(|s| s.trim()).collect();
                if parts.len() == 2 {
                    (parts[0].parse::<i32>().ok(), parts[1].parse::<i32>().ok())
                } else if parts.len() == 1 {
                    let val = parts[0].parse::<i32>().ok();
                    (val, val)
                } else {
                    (None, None)
                }
            } else {
                (None, None)
            }
        };

        if !normal_breakfast.is_empty()
            || !takeaways_breakfast.is_empty()
            || !colyak_breakfast.is_empty()
        {
            let (min_cal, max_cal) = parse_calories(&day_data.normal.breakfast_kcal);
            upsert_menu(
                db,
                city_id,
                date,
                MealTypeEnum::Breakfast,
                source_type_str.clone(),
                None,
                normal_breakfast,
                colyak_breakfast,
                takeaways_breakfast,
                target_status.clone(),
                min_cal,
                max_cal,
            )
            .await?;
        }

        if !normal_lunch.is_empty() || !takeaways_lunch.is_empty() || !colyak_lunch.is_empty() {
            let (min_cal, max_cal) = parse_calories(&day_data.normal.lunch_kcal);
            upsert_menu(
                db,
                city_id,
                date,
                MealTypeEnum::Lunch,
                source_type_str.clone(),
                None,
                normal_lunch,
                colyak_lunch,
                takeaways_lunch,
                target_status.clone(),
                min_cal,
                max_cal,
            )
            .await?;
        }

        if !normal_dinner.is_empty() || !takeaways_dinner.is_empty() || !colyak_dinner.is_empty() {
            let (min_cal, max_cal) = parse_calories(&day_data.normal.dinner_kcal);
            upsert_menu(
                db,
                city_id,
                date,
                MealTypeEnum::Dinner,
                source_type_str.clone(),
                None,
                normal_dinner,
                colyak_dinner,
                takeaways_dinner,
                target_status.clone(),
                min_cal,
                max_cal,
            )
            .await?;
        }
    }

    Ok(())
}

pub async fn save_menu_database(
    db: &DatabaseConnection,
    city_id: i32,
    source_type: &str,
    menu_db: MenuDatabase,
    city_slug: &str,
) -> Result<()> {
    save_menu_database_with_fallback(db, city_id, source_type, menu_db, city_slug, None).await
}

fn build_keep_set(db: &MenuDatabase) -> HashSet<(NaiveDate, String)> {
    let mut keep = HashSet::new();
    for (date_str, day) in db {
        let Ok(date) = NaiveDate::parse_from_str(date_str, "%Y-%m-%d") else {
            continue;
        };
        if !day.normal.breakfast.is_empty() || !day.colyak.breakfast.is_empty() {
            keep.insert((date, "breakfast".to_string()));
        }
        if !day.normal.lunch.is_empty() || !day.colyak.lunch.is_empty() {
            keep.insert((date, "lunch".to_string()));
        }
        if !day.normal.dinner.is_empty() || !day.colyak.dinner.is_empty() {
            keep.insert((date, "dinner".to_string()));
        }
    }
    keep
}

pub fn infer_dominant_scope_month(payload: &ParsedDocumentPayload) -> Option<(i32, u32)> {
    let menu_db = match payload {
        ParsedDocumentPayload::DailyMenu(db) => db,
        ParsedDocumentPayload::Compound { menu: Some(db), .. } => db,
        _ => return None,
    };
    let mut counts: HashMap<(i32, u32), usize> = HashMap::new();
    for date_str in menu_db.keys() {
        if let Ok(d) = NaiveDate::parse_from_str(date_str, "%Y-%m-%d") {
            *counts.entry((d.year(), d.month())).or_insert(0) += 1;
        }
    }
    counts
        .into_iter()
        .max_by_key(|&(_, count)| count)
        .map(|(ym, _)| ym)
}

pub fn filter_to_scope(db: MenuDatabase, scope_month: (i32, u32)) -> (MenuDatabase, Vec<String>) {
    let mut kept = MenuDatabase::new();
    let mut dropped = Vec::new();
    for (date_str, day) in db {
        match NaiveDate::parse_from_str(&date_str, "%Y-%m-%d") {
            Ok(d) if (d.year(), d.month()) == scope_month => {
                kept.insert(date_str, day);
            }
            _ => dropped.push(date_str),
        }
    }
    (kept, dropped)
}

async fn resolve_city_id(db: &DatabaseConnection, city_slug: &str) -> Result<i32> {
    let city = cities::Entity::find()
        .filter(cities::Column::Slug.eq(city_slug))
        .one(db)
        .await?
        .with_context(|| format!("Şehir bulunamadı: {city_slug}"))?;
    Ok(city.id)
}

pub async fn write_scoped_menu(
    db: &DatabaseConnection,
    city_slug: &str,
    source_type: &str,
    file_db: MenuDatabase,
    scope_month: Option<(i32, u32)>,
    filename: &str,
    takeaway_fallback: Option<TakeawayFallbackFn<'_>>,
) -> Result<usize> {
    let city_id = resolve_city_id(db, city_slug).await?;
    let (filtered, dropped) = match scope_month {
        Some(sm) => filter_to_scope(file_db, sm),
        None => (file_db, Vec::new()),
    };
    if !dropped.is_empty() {
        tracing::warn!(
            "{filename}: kapsam dışı {} tarih yazılmadan düşürüldü",
            dropped.len()
        );
    }

    let keep = build_keep_set(&filtered);
    let written_days = filtered.len();
    save_menu_database_with_fallback(
        db,
        city_id,
        source_type,
        filtered,
        city_slug,
        takeaway_fallback,
    )
    .await?;

    if let Some((y, m)) = scope_month
        && let Some(month_start) = NaiveDate::from_ymd_opt(y, m, 1)
    {
        let scoped_meal_types: HashSet<String> = keep.iter().map(|(_, mt)| mt.clone()).collect();
        if let Err(e) = delete_out_of_scope_menus(
            db,
            city_id,
            "kepce-",
            month_start,
            &keep,
            Some(&scoped_meal_types),
        )
        .await
        {
            tracing::error!("{filename}: ay atomikliği temizliği başarısız: {e:?}");
        }
    }

    Ok(written_days)
}

pub async fn write_official_pricing(
    db: &DatabaseConnection,
    city_slug: &str,
    pricing_data: &OfficialPricingData,
) -> Result<usize> {
    let now = Local::now().naive_local().date();
    let academic_year = if now.month() >= 9 {
        now.year()
    } else {
        now.year() - 1
    };

    let start_date = pricing_data
        .period_start
        .unwrap_or_else(|| NaiveDate::from_ymd_opt(academic_year, 9, 1).unwrap_or(now));
    let end_date = pricing_data
        .period_end
        .unwrap_or_else(|| NaiveDate::from_ymd_opt(academic_year + 1, 8, 31).unwrap_or(now));

    let period = match pricing_periods::Entity::find()
        .filter(pricing_periods::Column::CitySlug.eq(city_slug))
        .filter(pricing_periods::Column::PeriodStart.eq(start_date))
        .filter(pricing_periods::Column::PeriodEnd.eq(end_date))
        .one(db)
        .await?
    {
        Some(p) => p,
        None => {
            pricing_periods::ActiveModel {
                city_slug: Set(city_slug.to_string()),
                period_start: Set(start_date),
                period_end: Set(end_date),
                ..Default::default()
            }
            .insert(db)
            .await?
        }
    };

    let mut count = 0;
    for item in &pricing_data.items {
        let existing = meal_category_prices::Entity::find()
            .filter(meal_category_prices::Column::PricingPeriodId.eq(period.id))
            .filter(meal_category_prices::Column::MealType.eq(&item.meal_type))
            .filter(meal_category_prices::Column::CategoryName.eq(&item.category_name))
            .one(db)
            .await?;

        if let Some(mut active) = existing.map(|m| m.into_active_model()) {
            active.price = Set(item.price);
            active.portion_amount = Set(item.portion_amount.clone());
            active.update(db).await?;
        } else {
            meal_category_prices::ActiveModel {
                pricing_period_id: Set(period.id),
                meal_type: Set(item.meal_type.clone()),
                category_name: Set(item.category_name.clone()),
                portion_amount: Set(item.portion_amount.clone()),
                price: Set(item.price),
                ..Default::default()
            }
            .insert(db)
            .await?;
        }
        count += 1;
    }

    Ok(count)
}

pub async fn write_takeaway_data(
    db: &DatabaseConnection,
    city_slug: &str,
    takeaway_data: &TakeawayData,
) -> Result<usize> {
    let now = Local::now().naive_local().date();
    let default_year = if now.month() >= 9 {
        format!("{}-{}", now.year(), now.year() + 1)
    } else {
        format!("{}-{}", now.year() - 1, now.year())
    };
    let academic_year = takeaway_data
        .academic_year
        .as_deref()
        .unwrap_or(&default_year);

    let mut total_items = 0;
    for pkg_data in &takeaway_data.packages {
        let package = match takeaway_packages::Entity::find()
            .filter(takeaway_packages::Column::CitySlug.eq(city_slug))
            .filter(takeaway_packages::Column::PackageName.eq(&pkg_data.package_name))
            .filter(takeaway_packages::Column::AcademicYear.eq(academic_year))
            .one(db)
            .await?
        {
            Some(p) => p,
            None => {
                takeaway_packages::ActiveModel {
                    city_slug: Set(city_slug.to_string()),
                    package_name: Set(pkg_data.package_name.clone()),
                    academic_year: Set(academic_year.to_string()),
                    is_active: Set(true),
                    ..Default::default()
                }
                .insert(db)
                .await?
            }
        };

        for slot_data in &pkg_data.slots {
            let slot = match takeaway_slots::Entity::find()
                .filter(takeaway_slots::Column::PackageId.eq(package.id))
                .filter(takeaway_slots::Column::SlotIndex.eq(slot_data.slot_index))
                .one(db)
                .await?
            {
                Some(s) => s,
                None => {
                    takeaway_slots::ActiveModel {
                        package_id: Set(package.id),
                        slot_index: Set(slot_data.slot_index),
                        slot_title: Set(slot_data.slot_title.clone()),
                        is_required: Set(slot_data.is_required),
                        ..Default::default()
                    }
                    .insert(db)
                    .await?
                }
            };

            for item_data in &slot_data.items {
                let clean_name = item_data.dish_name.trim();
                if clean_name.is_empty() {
                    continue;
                }
                let dish = match dishes::Entity::find()
                    .filter(dishes::Column::Name.eq(clean_name))
                    .one(db)
                    .await?
                {
                    Some(d) => d,
                    None => {
                        dishes::ActiveModel {
                            name: Set(clean_name.to_string()),
                            ..Default::default()
                        }
                        .insert(db)
                        .await?
                    }
                };

                let exists = takeaway_slot_items::Entity::find()
                    .filter(takeaway_slot_items::Column::SlotId.eq(slot.id))
                    .filter(takeaway_slot_items::Column::DishId.eq(dish.id))
                    .one(db)
                    .await?;
                if exists.is_none() {
                    takeaway_slot_items::ActiveModel {
                        slot_id: Set(slot.id),
                        dish_id: Set(dish.id),
                        portion_override: Set(item_data.portion.clone()),
                        ..Default::default()
                    }
                    .insert(db)
                    .await?;
                }
                total_items += 1;
            }
        }
    }

    Ok(total_items)
}

#[allow(clippy::too_many_arguments)]
pub async fn publish_payload_with_fallback(
    db: &DatabaseConnection,
    city_slug: &str,
    source_type: &str,
    payload: ParsedDocumentPayload,
    scope_month: Option<(i32, u32)>,
    target: ApproveTarget,
    filename: &str,
    takeaway_fallback: Option<TakeawayFallbackFn<'_>>,
) -> Result<PublishReport> {
    let mut menu_written = false;
    let mut pricing_written = false;
    let mut takeaway_written = false;

    let summary = match payload {
        ParsedDocumentPayload::DailyMenu(menu_db) => {
            let days = write_scoped_menu(
                db,
                city_slug,
                source_type,
                menu_db,
                scope_month,
                filename,
                takeaway_fallback,
            )
            .await?;
            menu_written = true;
            format!("{city_slug}: {days} günlük menü yayına alındı.")
        }
        ParsedDocumentPayload::OfficialPricing(pricing) => {
            let n = write_official_pricing(db, city_slug, &pricing).await?;
            pricing_written = true;
            format!("{city_slug}: {n} fiyat kalemi yayına alındı.")
        }
        ParsedDocumentPayload::Takeaway(takeaway) => {
            let n = write_takeaway_data(db, city_slug, &takeaway).await?;
            takeaway_written = true;
            format!("{city_slug}: {n} al-götür ürünü yayına alındı.")
        }
        ParsedDocumentPayload::Compound {
            menu,
            takeaway,
            pricing,
        } => {
            let mut parts = Vec::new();
            if let Some(tw) = takeaway
                && matches!(target, ApproveTarget::Auto | ApproveTarget::Takeaway)
            {
                let n = write_takeaway_data(db, city_slug, &tw).await?;
                takeaway_written = true;
                parts.push(format!("{n} al-götür ürünü"));
            }
            if let Some(menu_db) = menu
                && matches!(target, ApproveTarget::Auto | ApproveTarget::Menu)
            {
                let days = write_scoped_menu(
                    db,
                    city_slug,
                    source_type,
                    menu_db,
                    scope_month,
                    filename,
                    takeaway_fallback,
                )
                .await?;
                menu_written = true;
                parts.push(format!("{days} gün menü"));
            }
            if let Some(pr) = pricing
                && matches!(target, ApproveTarget::Auto | ApproveTarget::Pricing)
            {
                let n = write_official_pricing(db, city_slug, &pr).await?;
                pricing_written = true;
                parts.push(format!("{n} fiyat kalemi"));
            }
            format!("{city_slug}: {} yayına alındı.", parts.join(", "))
        }
    };

    Ok(PublishReport {
        summary,
        menu_written,
        pricing_written,
        takeaway_written,
    })
}

pub async fn publish_payload(
    db: &DatabaseConnection,
    city_slug: &str,
    source_type: &str,
    payload: ParsedDocumentPayload,
    scope_month: Option<(i32, u32)>,
    target: ApproveTarget,
    filename: &str,
) -> Result<PublishReport> {
    publish_payload_with_fallback(
        db,
        city_slug,
        source_type,
        payload,
        scope_month,
        target,
        filename,
        None,
    )
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_sanitize_dish_name() {
        assert_eq!(sanitize_dish_name("<b>Kuru Fasulye</b>"), "Kuru Fasulye");
        assert_eq!(sanitize_dish_name("Tavuk &amp; Pilav"), "Tavuk & Pilav");
        assert_eq!(sanitize_dish_name("Köfte &lt;Leziz&gt;"), "Köfte <Leziz>");
        assert_eq!(sanitize_dish_name("Köfte < 100g"), "Köfte < 100g");
        assert_eq!(
            sanitize_dish_name("  Çorba   ve   Ekmek  "),
            "Çorba ve Ekmek"
        );
        assert_eq!(sanitize_dish_name("Bal+tereyağ"), "Bal + tereyağ");
    }

    #[test]
    fn test_extract_takeaway_package_numbers() {
        assert_eq!(
            extract_takeaway_package_numbers("Al Götür 1, 2, 3"),
            vec![1, 2, 3]
        );
        assert_eq!(
            extract_takeaway_package_numbers("AL GÖTÜR MENÜ 1 ve 4"),
            vec![1, 4]
        );
    }

    #[test]
    fn test_infer_dominant_scope_month() {
        use crate::domain::ingest::models::DayData;
        let mut db = MenuDatabase::new();
        for day in 1..=30 {
            db.insert(format!("2026-04-{day:02}"), DayData::default());
        }
        db.insert("2026-05-01".to_string(), DayData::default());
        let payload = ParsedDocumentPayload::DailyMenu(db);
        assert_eq!(infer_dominant_scope_month(&payload), Some((2026, 4)));
    }
}
