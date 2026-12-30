use chrono::{DateTime, Datelike, NaiveDateTime, NaiveTime, Timelike, Utc};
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
static SYSLOG: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^([A-Za-z]{3} +\d{1,2} \d\d:\d\d:\d\d)(?:\s|$)").unwrap());
static LOGFMT: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"(?i)(?:^|\s)([\w.]+)=(?:"((?:\\.|[^"\\])*)"|([^\s"]+))"#).unwrap()
});
fn logfmt(line: &str) -> (Option<i64>, Option<&str>) {
    let mut time = None;
    let mut level = None;
    for c in LOGFMT.captures_iter(line) {
        let Some(value) = c.get(2).or_else(|| c.get(3)).map(|v| v.as_str()) else {
            continue;
        };
        match &c[1] {
            "level" | "severity" => level = Some(value),
            "time" | "timestamp" | "ts" => time = timestamp(value),
            _ => {}
        }
    }
    (time, level)
}
static LEVEL: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)^\[?(error|err|fatal|panic|crit(?:ical)?|severe|exception|warn(?:ing)?|notice|info|debug|trace)(?:\]|:|\s|$)").unwrap()
});
static EXCEPTION: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^[\w.]+(?:Exception|Error):").unwrap());
static TRACE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"(?i)\b(?:trace[._]?id|x-request-id|request_?id|correlation_?id)"?(?:\s*[=:]\s*|\s+)"?([\w.-]+)"#).unwrap()
});
static PARENT: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"(?i)\btraceparent"?\s*[:=]\s*"?([0-9a-f]{2})-([0-9a-f]{32})-([0-9a-f]{16})-[0-9a-f]{2}(?:[\s",}]|$)"#).unwrap()
});
fn parent_id(line: &str) -> Option<String> {
    let c = PARENT.captures(line)?;
    if c[1].eq_ignore_ascii_case("ff")
        || c[2].trim_matches('0').is_empty()
        || c[3].trim_matches('0').is_empty()
    {
        return None;
    }
    Some(c[2].to_ascii_lowercase())
}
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
    if let Ok(t) = DateTime::parse_from_str(&s, "%F %T%.f%z") {
        return Some(t.timestamp_millis());
    }
    if let Ok(t) = NaiveDateTime::parse_from_str(&s, "%F %T%.f") {
        return Some(t.and_utc().timestamp_millis());
    }
    if s.get(2..3) == Some(":")
        && s.get(8..)
            .is_some_and(|tail| tail.contains(['+', '-', 'Z']))
    {
        let dated = format!("1970-01-01 {s}");
        return DateTime::parse_from_str(&dated, "%F %T%.f%z")
            .or_else(|_| DateTime::parse_from_rfc3339(&dated))
            .ok()
            .map(|t| t.timestamp_millis().rem_euclid(86_400_000));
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
    let trace = field(&["trace_id", "traceId", "traceID", "trace.id"])
        .map(str::to_owned)
        .or_else(|| parent_id(line))
        .or_else(|| {
            field(&[
                "X-Request-ID",
                "x-request-id",
                "request_id",
                "requestId",
                "correlation_id",
                "correlationId",
            ])
            .map(str::to_owned)
        })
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
    if json.is_none() && time.is_none() {
        if let Some(c) = SYSLOG.captures(msg) {
            let year = DateTime::<Utc>::from(std::time::SystemTime::now()).year();
            if let Ok(dt) =
                NaiveDateTime::parse_from_str(&format!("{year} {}", &c[1]), "%Y %b %e %T")
            {
                time = Some(dt.and_utc().timestamp_millis());
                msg = msg[c.get(0).unwrap().end()..].trim_start();
            }
        }
    }
    let (log_time, log_level) = if json.is_none() && msg.contains('=') {
        logfmt(msg)
    } else {
        (None, None)
    };
    time = time.or(log_time);
    let sev = field(&["level", "severity", "log.level", "levelname"]).or(log_level);
    let numeric = json.as_ref().and_then(|v| v["level"].as_i64());
    let prefix = if json.is_none()
        && sev.is_none()
        && !msg
            .get(..8)
            .is_some_and(|v| v.eq_ignore_ascii_case("trace id"))
    {
        LEVEL.captures(msg)
    } else {
        None
    };
    let token = sev.or_else(|| prefix.as_ref()?.get(1).map(|m| m.as_str()));
    if let Some(c) = prefix {
        msg = msg[c.get(0).unwrap().end()..].trim_start_matches([':', ' ', '-']);
    }
    let level = match token.map(str::to_ascii_lowercase).as_deref() {
        Some("info" | "notice") => 2,
        Some("debug" | "trace") => 3,
        Some("warn" | "warning") => 1,
        Some(
            "crit" | "critical" | "severe" | "panic" | "exception" | "error" | "err" | "fatal",
        ) => 0,
        Some(_) => 4,
        None => match numeric {
            Some(50..) => 0,
            Some(40..) => 1,
            Some(30..) => 2,
            Some(_) => 3,
            None if json.is_none() && EXCEPTION.is_match(msg) => 0,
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

    #[test]
    fn prefix_severity() {
        for x in [
            "trace id missing",
            "no error found",
            "saw Error: again",
            "user requested debug logs",
            r#"{"message":"ERROR budget"}"#,
        ] {
            assert_eq!(parse(x).level, 4, "{x}")
        }
        for (s, n) in [
            ("CRIT", 0),
            ("[SEVERE]", 0),
            ("NOTICE", 2),
            ("TRACE start", 3),
            ("level=warn msg=test", 1),
            ("12:00:00 [INFO] error", 2),
            ("ValueError: bad", 0),
        ] {
            assert_eq!(parse(s).level, n, "{s}")
        }
    }

    #[test]
    fn timestamp_formats() {
        for s in [
            "2026-12-30T15:30:00+0530 INFO ok",
            "2026-12-30 15:30:00+0530 INFO ok",
            r#"service=api time="2026-12-30T15:30:00+05:30" level=info"#,
            "Dec 30 10:00:00 host svc: ready",
            "Dec  3 10:00:00 host svc: ready",
        ] {
            assert_eq!(
                parse(s).time.map(clock).as_deref(),
                Some("10:00:00.000"),
                "{s}"
            )
        }
    }

    #[test]
    fn trace_headers() {
        for (s, id) in [
            ("GET / X-Request-ID: my-r1", "my-r1"),
            (r#"INFO body {"trace_id":"x"}"#, "x"),
            (r#"{"X-Request-ID":"abcdef"}"#, "abcdef"),
            (
                "traceparent: 00-4bf92f3577b34da6a3ce929d0e0e4736-00f067aa0ba902b7-01",
                "4bf92f3577b34da6a3ce929d0e0e4736",
            ),
            (
                r#"{"traceparent":"00-4bf92f3577b34da6a3ce929d0e0e4736-00f067aa0ba902b7-01"}"#,
                "4bf92f3577b34da6a3ce929d0e0e4736",
            ),
        ] {
            assert_eq!(parse(s).trace.as_deref(), Some(id), "{s}")
        }
        assert!(
            parse("traceparent: 00-00000000000000000000000000000000-00f067aa0ba902b7-01")
                .trace
                .is_none()
        );
    }

    #[test]
    fn logfmt_literals() {
        assert_eq!(
            parse(r#"time="2026-12-30T15:30:00+0530" msg="retry level=error later""#).level,
            4
        );
        assert_eq!(parse(r#"level=notice msg="test""#).level, 2);
        assert_eq!(
            parse("15:30:00+0530 INFO ok").time.map(clock).as_deref(),
            Some("10:00:00.000")
        );
    }
}
