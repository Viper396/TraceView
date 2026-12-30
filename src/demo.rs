use crate::engine::Source;
use serde_json::json;
pub fn demo() -> Vec<Source> {
    let mut files = [String::new(), String::new(), String::new()];
    let flow = [
        (0, "INFO", "POST /v1/checkout  •  Request received"),
        (0, "DEBUG", "Session validated for user_8421"),
        (1, "INFO", "Loading cart and delivery preferences"),
        (2, "DEBUG", "SELECT * FROM cart_items WHERE cart_id = $1"),
        (1, "INFO", "Reserved 3 items in warehouse eu-west-1"),
        (0, "INFO", "GET /health  •  200 OK  •  3 ms"),
        (1, "INFO", "Authorizing payment of USD 84.50"),
        (2, "WARN", "Connection pool near capacity (18/20)"),
        (1, "WARN", "Payment gateway response delayed  •  1,500 ms"),
        (1, "ERROR", "Payment authorization timed out after 3,000 ms"),
        (0, "ERROR", "POST /v1/checkout  •  504 Gateway Timeout"),
        (2, "INFO", "ROLLBACK  •  Transaction released"),
        (1, "INFO", "Retry scheduled with exponential backoff"),
        (0, "INFO", "GET /v1/orders  •  200 OK  •  42 ms"),
        (1, "DEBUG", "Reusing payment idempotency key"),
        (1, "INFO", "Payment authorized successfully"),
        (
            2,
            "DEBUG",
            "INSERT INTO orders (id, amount, currency) VALUES (…)",
        ),
        (1, "INFO", "Order confirmed and receipt queued"),
    ];
    let mut t = 0;
    for n in 0..48 {
        for (i, &(file, level, msg)) in flow.iter().enumerate() {
            if n % 7 != 0 && (8..=14).contains(&i) {
                continue;
            }
            if i == 7 && n % 3 != 0 {
                continue;
            }
            t += if i == 8 || i == 9 {
                1500
            } else {
                17 + (n * 113 + i * 51) % 360
            };
            let ts = format!("2026-12-18T14:{}Z", &crate::parse::clock(t as i64)[3..]);
            let id = format!(
                "req_7f{:04x}",
                n * 121 + 321 + if i == 5 || i == 13 { 30000 } else { 0 }
            );
            let mut v = json!({"timestamp":ts,"level":level,"message":msg,"trace_id":id,"region":"eu-west-1","order_id":format!("ord_{}",4102+n)});
            let (name, span, parent) = match (file, i) {
                (0, _) => ("API gateway", "root", ""),
                (2, _) => ("PostgreSQL", "db", "cart"),
                (1, 6 | 8 | 9 | 14 | 15) => ("Payments", "pay", "cart"),
                _ => ("Checkout", "cart", "root"),
            };
            v["service"] = json!(name);
            v["span_id"] = json!(span);
            v["parent_span_id"] = json!(parent);
            if i == 9 {
                v["exception"] = json!({"type":"TimeoutError","stack":["PaymentClient.authorize (client.ts:142:9)","Checkout.submit (checkout.ts:76:15)"],"timeout_ms":3000})
            }
            files[file].push_str(&format!("{v}\n"));
        }
        t += n * n % 4600;
    }
    ["gateway.log", "checkout.jsonl", "postgres.log"]
        .into_iter()
        .zip(files)
        .map(|(name, s)| Source {
            path: name.into(),
            sample: Some(s.into_bytes().into()),
        })
        .collect()
}
