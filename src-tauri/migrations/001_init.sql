-- Cached product variants (flattened from products + variants)
CREATE TABLE IF NOT EXISTS cached_products (
    id TEXT PRIMARY KEY,                    -- variant ID
    product_id TEXT NOT NULL,
    store_id TEXT NOT NULL,
    sku TEXT NOT NULL,
    barcode TEXT,
    name TEXT NOT NULL,                     -- product name
    category_id TEXT,
    category_name TEXT,
    brand TEXT,
    image_url TEXT,
    selling_price REAL NOT NULL,
    cost_price REAL NOT NULL,
    min_price REAL,
    stock_quantity REAL NOT NULL DEFAULT 0,
    low_stock_threshold INTEGER NOT NULL DEFAULT 0,
    size TEXT,
    color TEXT,
    selling_unit TEXT,
    -- Pharmacy fields
    expiry_date TEXT,
    batch_number TEXT,
    pieces_per_strip INTEGER,
    strips_per_pack INTEGER,
    price_per_piece REAL,
    price_per_strip REAL,
    price_per_pack REAL,
    -- Auto parts
    part_number TEXT,
    -- Full JSON for passthrough
    product_json TEXT NOT NULL,
    cached_at TEXT NOT NULL DEFAULT (datetime('now'))
);

CREATE INDEX IF NOT EXISTS idx_cached_products_store ON cached_products(store_id);
CREATE INDEX IF NOT EXISTS idx_cached_products_category ON cached_products(category_id);
CREATE INDEX IF NOT EXISTS idx_cached_products_barcode ON cached_products(barcode);
CREATE INDEX IF NOT EXISTS idx_cached_products_sku ON cached_products(sku);

-- Pending offline transactions
CREATE TABLE IF NOT EXISTS pending_transactions (
    id TEXT PRIMARY KEY,                    -- local UUID
    store_id TEXT NOT NULL,
    cashier_id TEXT NOT NULL,
    customer_id TEXT,
    transaction_type TEXT NOT NULL DEFAULT 'SALE',
    items_json TEXT NOT NULL,               -- JSON array of transaction items
    payment_method TEXT NOT NULL,
    amount_paid REAL NOT NULL,
    tax REAL NOT NULL DEFAULT 0,
    discount REAL NOT NULL DEFAULT 0,
    subtotal REAL NOT NULL DEFAULT 0,
    total REAL NOT NULL DEFAULT 0,
    change_amount REAL NOT NULL DEFAULT 0,
    notes TEXT,
    sync_status TEXT NOT NULL DEFAULT 'pending',  -- pending | synced | failed
    sync_error TEXT,
    server_transaction_id TEXT,
    offline_receipt_no TEXT NOT NULL,
    created_at TEXT NOT NULL DEFAULT (datetime('now')),
    synced_at TEXT
);

CREATE INDEX IF NOT EXISTS idx_pending_sync_status ON pending_transactions(sync_status);

-- Cached active promotions
CREATE TABLE IF NOT EXISTS cached_promotions (
    variant_id TEXT NOT NULL,
    store_id TEXT,
    promotion_id TEXT NOT NULL,
    promotion_name TEXT NOT NULL,
    discount_type TEXT NOT NULL,            -- PERCENTAGE | FIXED
    discount_value REAL NOT NULL,
    original_price REAL NOT NULL,
    promotional_price REAL NOT NULL,
    valid_until TEXT NOT NULL,
    cached_at TEXT NOT NULL DEFAULT (datetime('now')),
    PRIMARY KEY (variant_id, promotion_id)
);

CREATE INDEX IF NOT EXISTS idx_cached_promotions_variant ON cached_promotions(variant_id);
