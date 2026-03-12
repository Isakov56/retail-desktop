use crate::db::DbState;
use serde::{Deserialize, Serialize};
use tauri::State;

#[derive(Debug, Serialize, Deserialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct CachedProduct {
    pub id: String,
    pub product_id: String,
    pub store_id: String,
    pub sku: String,
    pub barcode: Option<String>,
    pub name: String,
    pub category_id: Option<String>,
    pub category_name: Option<String>,
    pub brand: Option<String>,
    pub image_url: Option<String>,
    pub selling_price: f64,
    pub cost_price: f64,
    pub min_price: Option<f64>,
    pub stock_quantity: f64,
    pub low_stock_threshold: i32,
    pub size: Option<String>,
    pub color: Option<String>,
    pub selling_unit: Option<String>,
    pub expiry_date: Option<String>,
    pub batch_number: Option<String>,
    pub pieces_per_strip: Option<i32>,
    pub strips_per_pack: Option<i32>,
    pub price_per_piece: Option<f64>,
    pub price_per_strip: Option<f64>,
    pub price_per_pack: Option<f64>,
    pub part_number: Option<String>,
    /// Full product JSON to pass through to the frontend unchanged
    pub product_json: String,
}

/// Cache products from the API response into SQLite
#[tauri::command]
pub fn cache_products(
    db: State<'_, DbState>,
    products: Vec<CachedProduct>,
) -> Result<usize, String> {
    let conn = db.0.lock().map_err(|e| e.to_string())?;

    // Clear existing cache for this batch's store
    if let Some(first) = products.first() {
        conn.execute(
            "DELETE FROM cached_products WHERE store_id = ?1",
            [&first.store_id],
        )
        .map_err(|e| e.to_string())?;
    }

    let mut count = 0;
    for p in &products {
        conn.execute(
            "INSERT OR REPLACE INTO cached_products (
                id, product_id, store_id, sku, barcode, name,
                category_id, category_name, brand, image_url,
                selling_price, cost_price, min_price, stock_quantity, low_stock_threshold,
                size, color, selling_unit,
                expiry_date, batch_number, pieces_per_strip, strips_per_pack,
                price_per_piece, price_per_strip, price_per_pack,
                part_number, product_json, cached_at
            ) VALUES (
                ?1, ?2, ?3, ?4, ?5, ?6,
                ?7, ?8, ?9, ?10,
                ?11, ?12, ?13, ?14, ?15,
                ?16, ?17, ?18,
                ?19, ?20, ?21, ?22,
                ?23, ?24, ?25,
                ?26, ?27, datetime('now')
            )",
            rusqlite::params![
                p.id, p.product_id, p.store_id, p.sku, p.barcode, p.name,
                p.category_id, p.category_name, p.brand, p.image_url,
                p.selling_price, p.cost_price, p.min_price, p.stock_quantity, p.low_stock_threshold,
                p.size, p.color, p.selling_unit,
                p.expiry_date, p.batch_number, p.pieces_per_strip, p.strips_per_pack,
                p.price_per_piece, p.price_per_strip, p.price_per_pack,
                p.part_number, p.product_json,
            ],
        )
        .map_err(|e| e.to_string())?;
        count += 1;
    }

    Ok(count)
}

/// Retrieve cached products, optionally filtered by store
#[tauri::command]
pub fn get_cached_products(
    db: State<'_, DbState>,
    store_id: Option<String>,
) -> Result<Vec<serde_json::Value>, String> {
    let conn = db.0.lock().map_err(|e| e.to_string())?;

    let mut stmt = if let Some(ref sid) = store_id {
        let mut s = conn
            .prepare("SELECT product_json FROM cached_products WHERE store_id = ?1")
            .map_err(|e| e.to_string())?;
        let rows: Vec<String> = s
            .query_map([sid], |row| row.get(0))
            .map_err(|e| e.to_string())?
            .filter_map(|r| r.ok())
            .collect();
        return parse_product_jsons(rows);
    } else {
        conn.prepare("SELECT product_json FROM cached_products")
            .map_err(|e| e.to_string())?
    };

    let rows: Vec<String> = stmt
        .query_map([], |row| row.get(0))
        .map_err(|e| e.to_string())?
        .filter_map(|r| r.ok())
        .collect();

    parse_product_jsons(rows)
}

/// Group cached variants back into the product shape the frontend expects
fn parse_product_jsons(jsons: Vec<String>) -> Result<Vec<serde_json::Value>, String> {
    use std::collections::HashMap;

    // Each product_json is the full product object with this variant embedded.
    // We need to deduplicate products and collect their variants.
    let mut products_map: HashMap<String, serde_json::Value> = HashMap::new();
    let mut variants_map: HashMap<String, Vec<serde_json::Value>> = HashMap::new();

    for json_str in jsons {
        let val: serde_json::Value =
            serde_json::from_str(&json_str).map_err(|e| e.to_string())?;

        if let Some(product_id) = val.get("id").and_then(|v| v.as_str()) {
            let pid = product_id.to_string();
            if !products_map.contains_key(&pid) {
                products_map.insert(pid.clone(), val.clone());
            }
            // Collect variants
            if let Some(variants) = val.get("variants").and_then(|v| v.as_array()) {
                variants_map
                    .entry(pid)
                    .or_default()
                    .extend(variants.iter().cloned());
            }
        }
    }

    // Rebuild products with all their variants
    let mut result: Vec<serde_json::Value> = Vec::new();
    for (pid, mut product) in products_map {
        if let Some(variants) = variants_map.remove(&pid) {
            // Deduplicate variants by id
            let mut seen = std::collections::HashSet::new();
            let unique_variants: Vec<serde_json::Value> = variants
                .into_iter()
                .filter(|v| {
                    v.get("id")
                        .and_then(|id| id.as_str())
                        .map(|id| seen.insert(id.to_string()))
                        .unwrap_or(false)
                })
                .collect();
            product["variants"] = serde_json::Value::Array(unique_variants);
        }
        result.push(product);
    }

    Ok(result)
}
