use chrono::{DateTime, NaiveDateTime, NaiveTime, Timelike};
use regex::Regex;
use serde_json::Value;
use std::sync::LazyLock;

pub const LEVELS: [&str; 5] = ["Error", "Warn", "Info", "Debug", "Other"];
pub const LIMIT: usize = 65536;
pub struct Parsed {
    pub time: Option<i64>,
    pub level: u8,
    pub message: String,
    pub json: Option<Value>,
    pub trace: Option<String>,
}
static PREFIX: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"^\[?((?:\d{4}-\d\d-\d\d[T ])?\d\d:\d\d:\d\d(?:[.,]\d{1,9})?(?:Z|[+-]\d\d:?\d\d)?)\]?",
    )
    .unwrap()
});
static LEVEL: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)\b(error|err|fatal|panic|critical|exception|warn(?:ing)?|info|debug|trace)\b")
        .unwrap()
});
static TRACE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)\b(?:trace_?id|request_?id|correlation_?id)[=: ]+([\w.-]+)").unwrap()
});
static HTTP: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"(?:HTTP/[\d.]+" |status=)([45])\d\d\b"#).unwrap());

fn timestamp(s: &str) -> Option<i64> {
    if let Ok(n) = s.parse::<i64>() {
        return match s.len() {
            10 => n.checked_mul(1000),
            13 => Some(n),
            _ => None,
        };
    }
    if let Ok(t) = DateTime::parse_from_rfc3339(s) {
        return Some(t.timestamp_millis());
    }
    let s = s.replace('T', " ").replace(',', ".");
    if let Ok(t) = NaiveDateTime::parse_from_str(&s, "%F %T%.f") {
        return Some(t.and_utc().timestamp_millis());
    }
    NaiveTime::parse_from_str(&s, "%T%.f")
        .ok()
        .map(|t| t.num_seconds_from_midnight() as i64 * 1000 + t.nanosecond() as i64 / 1000000)
}
pub fn clock(t: i64) -> String {
    if t == i64::MIN {
        return "—".into();
    }
    let t = t.rem_euclid(86400000);
    format!(
        "{:02}:{:02}:{:02}.{:03}",
        t / 3600000,
        t / 60000 % 60,
        t / 1000 % 60,
        t % 1000
    )
}
pub fn parse(raw: &str) -> Parsed {
    let line = raw.trim_start_matches('\u{feff}').trim();
    let json: Option<Value> = line
        .starts_with('{')
        .then(|| serde_json::from_str(line).ok())
        .flatten();
    let field = |keys: &[&str]| keys.iter().find_map(|k| json.as_ref()?.get(k)?.as_str());
    let trace = field(&[
        "trace_id",
        "traceId",
        "traceID",
        "trace.id",
        "request_id",
        "requestId",
        "correlation_id",
        "correlationId",
    ])
    .map(str::to_owned)
    .or_else(|| TRACE.captures(line).map(|c| c[1].to_owned()));
    let mut msg = field(&["message", "msg", "text", "log"]).unwrap_or(line);
    let mut time = field(&["timestamp", "time", "@timestamp", "ts"])
        .and_then(timestamp)
        .or_else(|| {
            ["time", "ts", "timestamp"]
                .iter()
                .find_map(|k| timestamp(&json.as_ref()?.get(k)?.as_i64()?.to_string()))
        });
    if json.is_none()
        && let Some(c) = PREFIX.captures(msg)
    {
        time = timestamp(&c[1]);
        msg = msg[c.get(0).unwrap().end()..].trim_start()
    }
    let sev = field(&["level", "severity", "log.level", "levelname"]);
    let numeric = json.as_ref().and_then(|v| v["level"].as_i64());
    let token = if numeric.is_some() {
        None
    } else {
        LEVEL.find(sev.unwrap_or(msg))
    };
    if json.is_none()
        && let Some(m) = token
        && m.start() <= 1
        && msg[..m.start()].trim_matches('[').is_empty()
    {
        msg = msg[m.end()..].trim_start_matches([']', ':', ' ', '-'])
    }
    let level = match token.map(|m| m.as_str().to_ascii_lowercase()).as_deref() {
        Some("info") => 2,
        Some("debug" | "trace") => 3,
        Some("warn" | "warning") => 1,
        Some(_) => 0,
        None => match numeric {
            Some(50..) => 0,
            Some(40..) => 1,
            Some(30..) => 2,
            Some(_) => 3,
            None if msg.contains("Exception:") || msg.contains("Error:") => 0,
            None => HTTP
                .captures(msg)
                .map_or(4, |c| if &c[1] == "5" { 0 } else { 1 }),
        },
    };
    Parsed {
        time,
        level,
        message: msg.to_owned(),
        json,
        trace,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn formats() {
        let p = parse(
            r#"{"timestamp":"2026-03-02T14:03:01.421+02:00","level":"WARN","message":"error budget","traceId":"abc"}"#,
        );
        assert_eq!(clock(p.time.unwrap()), "12:03:01.421");
        assert_eq!(p.level, 1);
        assert_eq!(p.trace.unwrap(), "abc");
        assert_eq!(
            parse("[2026-03-02 12:03:01,421] [ERROR] failed").message,
            "failed"
        );
        assert_eq!(parse("GET / HTTP/1.1\" 503 20").level, 0);
        assert_eq!(parse("{broken").level, 4);
    }
}
