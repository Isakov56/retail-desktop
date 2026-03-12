use crate::db::DbState;
use serde::{Deserialize, Serialize};
use tauri::State;
use uuid::Uuid;

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OfflineTransaction {
    pub store_id: String,
    pub cashier_id: String,
    pub customer_id: Option<String>,
    pub transaction_type: Option<String>,
    pub items: serde_json::Value, // JSON array of transaction items
    pub payment_method: String,
    pub amount_paid: f64,
    pub tax: Option<f64>,
    pub discount: Option<f64>,
    pub subtotal: Option<f64>,
    pub total: Option<f64>,
    pub change_amount: Option<f64>,
    pub notes: Option<String>,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PendingTransaction {
    pub id: String,
    pub store_id: String,
    pub cashier_id: String,
    pub customer_id: Option<String>,
    pub transaction_type: String,
    pub items_json: String,
    pub payment_method: String,
    pub amount_paid: f64,
    pub tax: f64,
    pub discount: f64,
    pub subtotal: f64,
    pub total: f64,
    pub change_amount: f64,
    pub notes: Option<String>,
    pub sync_status: String,
    pub sync_error: Option<String>,
    pub server_transaction_id: Option<String>,
    pub offline_receipt_no: String,
    pub created_at: String,
    pub synced_at: Option<String>,
}

/// Queue a transaction for offline sync, returns synthetic response matching API shape
#[tauri::command]
pub fn queue_transaction(
    db: State<'_, DbState>,
    transaction: OfflineTransaction,
) -> Result<serde_json::Value, String> {
    // ── Input validation ──
    if transaction.store_id.is_empty() {
        return Err("store_id is required".to_string());
    }
    if transaction.cashier_id.is_empty() {
        return Err("cashier_id is required".to_string());
    }
    if transaction.amount_paid < 0.0 {
        return Err("amount_paid cannot be negative".to_string());
    }
    if let Some(total) = transaction.total {
        if total < 0.0 {
            return Err("total cannot be negative".to_string());
        }
    }
    if let Some(subtotal) = transaction.subtotal {
        if subtotal < 0.0 {
            return Err("subtotal cannot be negative".to_string());
        }
    }
    if !transaction.items.is_array() || transaction.items.as_array().map_or(true, |a| a.is_empty()) {
        return Err("items must be a non-empty array".to_string());
    }

    let conn = db.0.lock().map_err(|e| e.to_string())?;

    let id = Uuid::new_v4().to_string();
    let offline_receipt_no = format!("OFFLINE-{}", &id[..8].to_uppercase());
    let items_json = serde_json::to_string(&transaction.items).map_err(|e| e.to_string())?;
    let tx_type = transaction.transaction_type.as_deref().unwrap_or("SALE");
    let tax = transaction.tax.unwrap_or(0.0);
    let discount = transaction.discount.unwrap_or(0.0);
    let subtotal = transaction.subtotal.unwrap_or(0.0);
    let total = transaction.total.unwrap_or(0.0);
    let change = transaction.change_amount.unwrap_or(0.0);

    // ── Atomic transaction: insert + stock deduction ──
    conn.execute_batch("BEGIN IMMEDIATE").map_err(|e| e.to_string())?;

    let result = (|| -> Result<(), String> {
        conn.execute(
            "INSERT INTO pending_transactions (
                id, store_id, cashier_id, customer_id, transaction_type,
                items_json, payment_method, amount_paid,
                tax, discount, subtotal, total, change_amount,
                notes, sync_status, offline_receipt_no
            ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, 'pending', ?15)",
            rusqlite::params![
                id,
                transaction.store_id,
                transaction.cashier_id,
                transaction.customer_id,
                tx_type,
                items_json,
                transaction.payment_method,
                transaction.amount_paid,
                tax,
                discount,
                subtotal,
                total,
                change,
                transaction.notes,
                offline_receipt_no,
            ],
        )
        .map_err(|e| e.to_string())?;

        // Deduct stock locally from cached_products for each item
        if let Some(items_array) = transaction.items.as_array() {
            for item in items_array {
                let variant_id = item.get("productVariantId").and_then(|v| v.as_str()).unwrap_or("");
                let quantity = item.get("quantity").and_then(|v| v.as_f64()).unwrap_or(0.0);
                let unit_type = item.get("unitType").and_then(|v| v.as_str()).unwrap_or("");

                if variant_id.is_empty() || quantity <= 0.0 {
                    continue;
                }

                // Read pieces_per_strip and strips_per_pack from cached_products
                let (pps, spp): (i32, i32) = conn
                    .query_row(
                        "SELECT COALESCE(pieces_per_strip, 1), COALESCE(strips_per_pack, 1) FROM cached_products WHERE id = ?1",
                        [variant_id],
                        |row| Ok((row.get(0)?, row.get(1)?)),
                    )
                    .unwrap_or((1, 1));

                // Calculate pieces to deduct (mirrors backend calculatePiecesToDeduct)
                let pieces: f64 = match unit_type {
                    "PIECE" => quantity,
                    "STRIP" => quantity * pps as f64,
                    "PACK" => quantity * pps as f64 * spp as f64,
                    _ => quantity,
                };

                // Update flat stock_quantity column
                conn.execute(
                    "UPDATE cached_products SET stock_quantity = MAX(0, stock_quantity - ?1) WHERE id = ?2",
                    rusqlite::params![pieces, variant_id],
                )
                .map_err(|e| e.to_string())?;

                // Update stockQuantity inside product_json so get_cached_products returns correct value
                if let Ok(product_json_str) = conn.query_row(
                    "SELECT product_json FROM cached_products WHERE id = ?1",
                    [variant_id],
                    |row| row.get::<_, String>(0),
                ) {
                    if let Ok(mut product) = serde_json::from_str::<serde_json::Value>(&product_json_str) {
                        if let Some(variants) = product.get_mut("variants").and_then(|v| v.as_array_mut()) {
                            for v in variants.iter_mut() {
                                if v.get("id").and_then(|id| id.as_str()) == Some(variant_id) {
                                    let current = v.get("stockQuantity").and_then(|sq| sq.as_f64()).unwrap_or(0.0);
                                    v["stockQuantity"] = serde_json::json!((current - pieces).max(0.0));
                                }
                            }
                        }
                        if let Ok(updated_json) = serde_json::to_string(&product) {
                            conn.execute(
                                "UPDATE cached_products SET product_json = ?1 WHERE id = ?2",
                                rusqlite::params![updated_json, variant_id],
                            )
                            .map_err(|e| e.to_string())?;
                        }
                    }
                }
            }
        }

        Ok(())
    })();

    match result {
        Ok(()) => {
            conn.execute_batch("COMMIT").map_err(|e| e.to_string())?;
        }
        Err(e) => {
            conn.execute_batch("ROLLBACK").ok();
            return Err(e);
        }
    }

    // Return synthetic transaction response matching frontend expectations
    Ok(serde_json::json!({
        "id": id,
        "transactionNo": offline_receipt_no,
        "type": tx_type,
        "storeId": transaction.store_id,
        "cashierId": transaction.cashier_id,
        "customerId": transaction.customer_id,
        "subtotal": subtotal,
        "tax": tax,
        "discount": discount,
        "total": total,
        "paymentMethod": transaction.payment_method,
        "amountPaid": transaction.amount_paid,
        "change": change,
        "notes": transaction.notes,
        "items": transaction.items,
        "createdAt": chrono::Utc::now().to_rfc3339(),
        "updatedAt": chrono::Utc::now().to_rfc3339(),
        "_offline": true,
        "_offlineReceiptNo": offline_receipt_no,
    }))
}

/// Get count of pending (unsynced) transactions
#[tauri::command]
pub fn get_pending_count(db: State<'_, DbState>) -> Result<i64, String> {
    let conn = db.0.lock().map_err(|e| e.to_string())?;
    conn.query_row(
        "SELECT COUNT(*) FROM pending_transactions WHERE sync_status = 'pending'",
        [],
        |row| row.get(0),
    )
    .map_err(|e| e.to_string())
}

/// Get all pending transactions
#[tauri::command]
pub fn get_pending_transactions(db: State<'_, DbState>) -> Result<Vec<PendingTransaction>, String> {
    let conn = db.0.lock().map_err(|e| e.to_string())?;
    let mut stmt = conn
        .prepare(
            "SELECT id, store_id, cashier_id, customer_id, transaction_type,
                    items_json, payment_method, amount_paid,
                    tax, discount, subtotal, total, change_amount,
                    notes, sync_status, sync_error, server_transaction_id,
                    offline_receipt_no, created_at, synced_at
             FROM pending_transactions
             ORDER BY created_at ASC",
        )
        .map_err(|e| e.to_string())?;

    let rows = stmt
        .query_map([], |row| {
            Ok(PendingTransaction {
                id: row.get(0)?,
                store_id: row.get(1)?,
                cashier_id: row.get(2)?,
                customer_id: row.get(3)?,
                transaction_type: row.get(4)?,
                items_json: row.get(5)?,
                payment_method: row.get(6)?,
                amount_paid: row.get(7)?,
                tax: row.get(8)?,
                discount: row.get(9)?,
                subtotal: row.get(10)?,
                total: row.get(11)?,
                change_amount: row.get(12)?,
                notes: row.get(13)?,
                sync_status: row.get(14)?,
                sync_error: row.get(15)?,
                server_transaction_id: row.get(16)?,
                offline_receipt_no: row.get(17)?,
                created_at: row.get(18)?,
                synced_at: row.get(19)?,
            })
        })
        .map_err(|e| e.to_string())?
        .filter_map(|r| r.ok())
        .collect();

    Ok(rows)
}
