use crate::db::DbState;
use serde::{Deserialize, Serialize};
use tauri::State;

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SyncResult {
    pub synced: i32,
    pub failed: i32,
    pub errors: Vec<String>,
}

/// Sync all pending transactions to the remote API
#[tauri::command]
pub async fn sync_pending_transactions(
    db: State<'_, DbState>,
    api_base_url: String,
    auth_token: String,
) -> Result<SyncResult, String> {
    // Read pending transactions
    let pending: Vec<(String, String, String)> = {
        let conn = db.0.lock().map_err(|e| e.to_string())?;
        let mut stmt = conn
            .prepare(
                "SELECT id, items_json,
                    json_object(
                        'storeId', store_id,
                        'cashierId', cashier_id,
                        'customerId', customer_id,
                        'type', transaction_type,
                        'paymentMethod', payment_method,
                        'amountPaid', amount_paid,
                        'tax', tax,
                        'discount', discount,
                        'notes', notes
                    ) as meta_json
                 FROM pending_transactions
                 WHERE sync_status = 'pending'
                 ORDER BY created_at ASC",
            )
            .map_err(|e| e.to_string())?;

        let rows: Vec<(String, String, String)> = stmt
            .query_map([], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, String>(2)?,
                ))
            })
            .map_err(|e| e.to_string())?
            .filter_map(|r| r.ok())
            .collect();
        rows
    };

    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(30))
        .build()
        .map_err(|e| e.to_string())?;

    let mut synced = 0;
    let mut failed = 0;
    let mut errors = Vec::new();

    for (id, items_json, meta_json) in &pending {
        // Build the transaction payload matching the API shape
        let mut payload: serde_json::Value =
            serde_json::from_str(meta_json).unwrap_or(serde_json::json!({}));

        let items: serde_json::Value =
            serde_json::from_str(items_json).unwrap_or(serde_json::json!([]));
        payload["items"] = items;
        payload["_offlineSync"] = serde_json::json!(true);
        // Idempotency key: the offline transaction UUID prevents duplicate creation on the server
        payload["_idempotencyKey"] = serde_json::json!(id);

        let url = format!("{}/transactions", api_base_url.trim_end_matches('/'));

        match client
            .post(&url)
            .header("Authorization", format!("Bearer {}", auth_token))
            .header("Content-Type", "application/json")
            .header("X-Idempotency-Key", id.as_str())
            .json(&payload)
            .send()
            .await
        {
            Ok(resp) if resp.status().is_success() => {
                let body: serde_json::Value = resp
                    .json()
                    .await
                    .unwrap_or(serde_json::json!({}));

                // API returns { success: true, data: { id: "..." } }
                let server_id = body
                    .get("data")
                    .and_then(|d| d.get("id"))
                    .or_else(|| body.get("id"))
                    .and_then(|v| v.as_str())
                    .unwrap_or("");

                let conn = db.0.lock().map_err(|e| e.to_string())?;
                conn.execute(
                    "UPDATE pending_transactions SET sync_status = 'synced', server_transaction_id = ?1, synced_at = datetime('now'), sync_error = NULL WHERE id = ?2",
                    rusqlite::params![server_id, id],
                ).map_err(|e| e.to_string())?;
                synced += 1;
            }
            Ok(resp) => {
                let status = resp.status().as_u16();
                // Truncate error body to avoid storing sensitive data
                let error_body = resp.text().await.unwrap_or_default();
                let truncated = if error_body.len() > 200 { &error_body[..200] } else { &error_body };
                let err_msg = format!("HTTP {} for tx {}: {}", status, &id[..8], truncated);
                errors.push(err_msg.clone());

                let conn = db.0.lock().map_err(|e| e.to_string())?;
                conn.execute(
                    "UPDATE pending_transactions SET sync_error = ?1 WHERE id = ?2",
                    rusqlite::params![err_msg, id],
                )
                .map_err(|e| e.to_string())?;
                failed += 1;
            }
            Err(e) => {
                let err_msg = format!("Network error for tx {}: {}", &id[..8], e);
                errors.push(err_msg);
                failed += 1;
                // Stop trying if network is down
                break;
            }
        }
    }

    Ok(SyncResult {
        synced,
        failed,
        errors,
    })
}

/// Refresh the product cache by fetching from the remote API
#[tauri::command]
pub async fn refresh_products_cache(
    db: State<'_, DbState>,
    api_base_url: String,
    auth_token: String,
    store_id: String,
) -> Result<usize, String> {
    if store_id.is_empty() {
        return Err("store_id is required".to_string());
    }

    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(30))
        .build()
        .map_err(|e| e.to_string())?;

    // URL-encode storeId to prevent query injection
    let encoded_store_id = urlencoding::encode(&store_id);
    let url = format!(
        "{}/products?storeId={}&isActive=true",
        api_base_url.trim_end_matches('/'),
        encoded_store_id
    );

    let resp = client
        .get(&url)
        .header("Authorization", format!("Bearer {}", auth_token))
        .send()
        .await
        .map_err(|e| format!("Failed to fetch products: {}", e))?;

    if !resp.status().is_success() {
        return Err(format!("API returned {}", resp.status()));
    }

    // API returns { success: true, data: [...products...] }
    let body: serde_json::Value = resp
        .json()
        .await
        .map_err(|e| format!("Failed to parse products response: {}", e))?;

    let products: Vec<serde_json::Value> = body
        .get("data")
        .and_then(|d| d.as_array())
        .cloned()
        .or_else(|| body.as_array().cloned())
        .unwrap_or_default();

    // Flatten products into variant rows — atomic replacement
    let conn = db.0.lock().map_err(|e| e.to_string())?;

    conn.execute_batch("BEGIN IMMEDIATE").map_err(|e| e.to_string())?;

    let result = (|| -> Result<usize, String> {
        conn.execute(
            "DELETE FROM cached_products WHERE store_id = ?1",
            [&store_id],
        )
        .map_err(|e| e.to_string())?;

        let mut count = 0;
        for product in &products {
            let variants = product
                .get("variants")
                .and_then(|v| v.as_array())
                .cloned()
                .unwrap_or_default();

            // Serialize product JSON once outside the variant loop
            let product_json = serde_json::to_string(product).unwrap_or_default();

            let pid = product.get("id").and_then(|v| v.as_str()).unwrap_or("");
            let name = product.get("name").and_then(|v| v.as_str()).unwrap_or("");
            let cat_id = product.get("categoryId").and_then(|v| v.as_str());
            let cat_name = product
                .get("category")
                .and_then(|c| c.get("name"))
                .and_then(|v| v.as_str());
            let brand = product.get("brand").and_then(|v| v.as_str());
            let image_url = product.get("imageUrl").and_then(|v| v.as_str());
            let selling_unit = product.get("sellingUnit").and_then(|v| v.as_str());

            for variant in &variants {
                let vid = variant.get("id").and_then(|v| v.as_str()).unwrap_or("");
                if vid.is_empty() {
                    continue;
                }
                let sku = variant.get("sku").and_then(|v| v.as_str()).unwrap_or("");
                let barcode = variant.get("barcode").and_then(|v| v.as_str());
                let selling_price = variant
                    .get("sellingPrice")
                    .and_then(|v| v.as_f64())
                    .unwrap_or(0.0);
                let cost_price = variant
                    .get("costPrice")
                    .and_then(|v| v.as_f64())
                    .unwrap_or(0.0);
                let min_price = variant.get("minPrice").and_then(|v| v.as_f64());
                let stock_qty = variant
                    .get("stockQuantity")
                    .and_then(|v| v.as_f64())
                    .unwrap_or(0.0);
                let low_stock = variant
                    .get("lowStockThreshold")
                    .and_then(|v| v.as_i64())
                    .unwrap_or(0) as i32;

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
                        vid, pid, store_id, sku, barcode, name,
                        cat_id, cat_name, brand, image_url,
                        selling_price, cost_price, min_price, stock_qty, low_stock,
                        variant.get("size").and_then(|v| v.as_str()),
                        variant.get("color").and_then(|v| v.as_str()),
                        selling_unit,
                        variant.get("expiryDate").and_then(|v| v.as_str()),
                        variant.get("batchNumber").and_then(|v| v.as_str()),
                        variant.get("piecesPerStrip").and_then(|v| v.as_i64()).map(|v| v as i32),
                        variant.get("stripsPerPack").and_then(|v| v.as_i64()).map(|v| v as i32),
                        variant.get("pricePerPiece").and_then(|v| v.as_f64()),
                        variant.get("pricePerStrip").and_then(|v| v.as_f64()),
                        variant.get("pricePerPack").and_then(|v| v.as_f64()),
                        variant.get("partNumber").and_then(|v| v.as_str()),
                        product_json,
                    ],
                )
                .map_err(|e| e.to_string())?;
                count += 1;
            }
        }

        Ok(count)
    })();

    match result {
        Ok(count) => {
            conn.execute_batch("COMMIT").map_err(|e| e.to_string())?;
            Ok(count)
        }
        Err(e) => {
            conn.execute_batch("ROLLBACK").ok();
            Err(e)
        }
    }
}
