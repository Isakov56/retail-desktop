use crate::db::DbState;
use serde::{Deserialize, Serialize};
use tauri::State;

#[derive(Debug, Serialize, Deserialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct CachedPromotion {
    pub variant_id: String,
    pub store_id: Option<String>,
    pub promotion_id: String,
    pub promotion_name: String,
    pub discount_type: String,
    pub discount_value: f64,
    pub original_price: f64,
    pub promotional_price: f64,
    pub valid_until: String,
}

/// Cache active promotions from API response
#[tauri::command]
pub fn cache_promotions(
    db: State<'_, DbState>,
    promotions: Vec<CachedPromotion>,
) -> Result<usize, String> {
    let conn = db.0.lock().map_err(|e| e.to_string())?;

    let mut count = 0;
    for p in &promotions {
        conn.execute(
            "INSERT OR REPLACE INTO cached_promotions (
                variant_id, store_id, promotion_id, promotion_name,
                discount_type, discount_value, original_price, promotional_price,
                valid_until, cached_at
            ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, datetime('now'))",
            rusqlite::params![
                p.variant_id,
                p.store_id,
                p.promotion_id,
                p.promotion_name,
                p.discount_type,
                p.discount_value,
                p.original_price,
                p.promotional_price,
                p.valid_until,
            ],
        )
        .map_err(|e| e.to_string())?;
        count += 1;
    }

    Ok(count)
}

/// Get cached promotions for a list of variant IDs (matches POST /promotions/variants/active shape)
#[tauri::command]
pub fn get_cached_promotions(
    db: State<'_, DbState>,
    variant_ids: Vec<String>,
) -> Result<serde_json::Value, String> {
    let conn = db.0.lock().map_err(|e| e.to_string())?;

    let mut result = serde_json::Map::new();

    for vid in &variant_ids {
        let mut stmt = conn
            .prepare(
                "SELECT promotion_id, promotion_name, discount_type, discount_value,
                        original_price, promotional_price, valid_until
                 FROM cached_promotions
                 WHERE variant_id = ?1 AND valid_until >= datetime('now')
                 ORDER BY promotional_price ASC
                 LIMIT 1",
            )
            .map_err(|e| e.to_string())?;

        let promo = stmt
            .query_row([vid], |row| {
                Ok(serde_json::json!({
                    "promotionId": row.get::<_, String>(0)?,
                    "promotionName": row.get::<_, String>(1)?,
                    "discountType": row.get::<_, String>(2)?,
                    "discountValue": row.get::<_, f64>(3)?,
                    "originalPrice": row.get::<_, f64>(4)?,
                    "promotionalPrice": row.get::<_, f64>(5)?,
                    "validUntil": row.get::<_, String>(6)?,
                }))
            })
            .ok();

        if let Some(p) = promo {
            result.insert(vid.clone(), p);
        }
    }

    Ok(serde_json::Value::Object(result))
}
