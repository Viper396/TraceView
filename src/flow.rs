use crate::{
    engine::{Event, Source, continuation, line},
    parse::{Parsed, parse},
};
use serde_json::Value;
use std::{
    collections::HashMap,
    io::Read,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
};

#[derive(Default)]
pub struct Flow {
    pub open: bool,
    pub timeline: bool,
    pub failed_only: bool,
    pub graph: Option<Graph>,
    pub selected: usize,
    pub query: String,
    pub catalog: Vec<(String, usize)>,
    pub limited: bool,
    pub error: String,
    pending: Option<mpsc::Receiver<Result<Report, String>>>,
    cancel: Arc<AtomicBool>,
}
impl Drop for Flow {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Relaxed)
    }
}
struct Report {
    catalog: Vec<(String, usize)>,
    limited: bool,
    graph: Option<Graph>,
}
pub struct Graph {
    pub id: String,
    pub nodes: Vec<Node>,
    pub edges: Vec<(usize, usize)>,
    pub inferred: bool,
    pub events: Vec<Fact>,
    pub truncated: bool,
}
pub struct Node {
    pub name: String,
    pub counts: [usize; 5],
}
pub struct Fact {
    pub event: Event,
    pub component: String,
    pub message: String,
    pub detail: String,
    span: String,
    parent: String,
}
fn field(v: &Value, names: &[&str]) -> Option<String> {
    names.iter().find_map(|key| {
        v.get(*key)
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
            .map(|s| s.chars().take(150).collect())
    })
}
impl Fact {
    fn new(p: Parsed, event: Event, src: &Source) -> Self {
        let v = p.json.as_ref().unwrap_or(&Value::Null);
        let component = field(
            v,
            &[
                "service.name",
                "service",
                "component",
                "service_name",
                "app",
                "logger",
            ],
        )
        .or_else(|| field(&v["service"], &["name"]))
        .or_else(|| field(&v["resource"]["attributes"], &["service.name"]))
        .or_else(|| field(&v["resource"], &["service.name"]))
        .or_else(|| {
            p.message.split_whitespace().find_map(|x| {
                x.strip_prefix("service=")
                    .or_else(|| x.strip_prefix("component="))
                    .map(|v| v.chars().take(100).collect())
            })
        })
        .unwrap_or_else(|| src.name());
        let detail = [
            "exception",
            "error",
            "stack",
            "stacktrace",
            "exception.message",
            "error.message",
        ]
        .iter()
        .find_map(|k| v.get(k).filter(|v| !v.is_null()))
        .map(|v| {
            v.as_str()
                .map(str::to_owned)
                .unwrap_or_else(|| serde_json::to_string_pretty(v).unwrap_or_default())
        })
        .unwrap_or_default();
        Self {
            event,
            component,
            message: p.message.chars().take(450).collect(),
            detail: detail.chars().take(1200).collect(),
            span: field(v, &["span_id", "spanId", "spanID"]).unwrap_or_default(),
            parent: field(
                v,
                &[
                    "parent_span_id",
                    "parentSpanId",
                    "parentSpanID",
                    "parent_id",
                ],
            )
            .unwrap_or_default(),
        }
    }
}
impl Graph {
    pub fn bounds(&self) -> Option<(i64, i64)> {
        let mut times = self
            .events
            .iter()
            .filter(|f| f.event.dated)
            .map(|f| f.event.sort);
        let start = times.next()?;
        Some((start, times.next_back().unwrap_or(start)))
    }
    pub fn summary(&self) -> String {
        use std::fmt::Write;
        let mut out = format!(
            "Trace {}{}\n{} components, {} events\n",
            self.id,
            if self.truncated { " (partial)" } else { "" },
            self.nodes.len(),
            self.events.len()
        );
        if let Some((start, end)) = self.bounds() {
            let _ = writeln!(out, "Observed time range: {} ms", end - start);
        }
        let _ = writeln!(
            out,
            "Links: {}",
            if self.inferred {
                "first appearance only, calls unverified"
            } else {
                "parent spans"
            }
        );
        for node in &self.nodes {
            let _ = writeln!(
                out,
                "- {}: {} errors, {} warnings",
                node.name, node.counts[0], node.counts[1]
            );
        }
        let issues = self.events.iter().filter(|f| f.event.level <= 1);
        let total = issues.clone().count();
        if total > 0 {
            out.push_str("\nWarnings and errors\n");
        }
        for f in issues.take(25) {
            let _ = writeln!(
                out,
                "{} [{}] {}: {}",
                f.event.time(),
                crate::parse::LEVELS[f.event.level as usize],
                f.component,
                f.message.lines().next().unwrap_or("")
            );
        }
        if total > 25 {
            let _ = writeln!(out, "{} more issues omitted", total - 25);
        }
        out
    }

    fn build(id: String, mut events: Vec<Fact>, mut truncated: bool) -> Self {
        events.sort_by_key(|f| (f.event.sort, f.event.file, f.event.start));
        let mut nodes: Vec<Node> = vec![];
        let mut spans = HashMap::new();
        events.retain(|f| {
            let i = if let Some(i) = nodes.iter().position(|n| n.name == f.component) {
                i
            } else {
                if nodes.len() >= 64 {
                    truncated = true;
                    return false;
                }
                nodes.push(Node {
                    name: f.component.clone(),
                    counts: [0; 5],
                });
                nodes.len() - 1
            };
            nodes[i].counts[f.event.level as usize] += 1;
            if !f.span.is_empty() {
                spans.insert(f.span.clone(), i);
            }
            true
        });
        let mut edges = vec![];
        for f in &events {
            if let Some(&a) = spans.get(&f.parent)
                && let Some(b) = nodes.iter().position(|n| n.name == f.component)
                && a != b
                && !edges.contains(&(a, b))
            {
                edges.push((a, b))
            }
        }
        let inferred = edges.is_empty();
        if inferred {
            edges.extend((1..nodes.len()).map(|i| (i - 1, i)))
        }
        Self {
            id,
            nodes,
            edges,
            events,
            inferred,
            truncated,
        }
    }
}
impl Flow {
    pub fn busy(&self) -> bool {
        self.pending.is_some()
    }
    pub fn start(&mut self, src: Vec<Source>, id: Option<String>, ctx: eframe::egui::Context) {
        self.cancel.store(true, Ordering::Relaxed);
        self.cancel = Arc::default();
        let stop = self.cancel.clone();
        self.open = true;
        self.error.clear();
        self.graph = None;
        let (tx, rx) = mpsc::channel();
        self.pending = Some(rx);
        std::thread::spawn(move || {
            let result = collect(&src, id, || stop.load(Ordering::Relaxed));
            let _ = tx.send(result);
            ctx.request_repaint()
        });
    }
    pub fn poll(&mut self) {
        let Some(rx) = &self.pending else { return };
        match rx.try_recv() {
            Ok(Ok(report)) => {
                if !report.catalog.is_empty() {
                    self.catalog = report.catalog;
                    self.limited = report.limited
                }
                self.graph = report.graph;
                self.selected = self
                    .graph
                    .as_ref()
                    .and_then(|g| {
                        g.events
                            .iter()
                            .find(|f| f.event.level == 0)
                            .and_then(|f| g.nodes.iter().position(|n| n.name == f.component))
                    })
                    .unwrap_or(0);
            }
            Ok(Err(e)) => self.error = e,
            Err(mpsc::TryRecvError::Empty) => return,
            Err(_) => self.error = "Trace worker stopped. Reload to try again.".into(),
        }
        self.pending = None;
    }
}
fn collect(
    src: &[Source],
    target: Option<String>,
    stop: impl Fn() -> bool,
) -> Result<Report, String> {
    let mut catalog = Vec::<(String, usize)>::new();
    let mut lookup = HashMap::new();
    let mut limited = false;
    let mut events: Vec<Fact> = vec![];
    let mut truncated = false;
    let mut latest = std::collections::BinaryHeap::<((i64, usize, u64), usize)>::new();
    let mut wanted = target;
    let discover = wanted.is_some();
    for _ in 0..2 {
        for (i, s) in src.iter().enumerate() {
            let mut r = s.reader().map_err(|e| format!("{}: {e}", s.name()))?;
            let end = std::io::Seek::seek(&mut r, std::io::SeekFrom::End(0))
                .map_err(|e| e.to_string())?;
            std::io::Seek::rewind(&mut r).map_err(|e| e.to_string())?;
            let mut reader = r.take(end);
            let mut pos = 0;
            let mut buf = vec![];
            let mut time = i64::MIN;
            let mut linked = None::<usize>;
            loop {
                if stop() {
                    return Err("Cancelled".into());
                }
                let len = line(&mut reader, &mut buf, &stop).map_err(|e| e.to_string())?;
                if len == 0 {
                    break;
                }
                let start = pos;
                pos += len;
                let text = String::from_utf8_lossy(&buf);
                if start > 0 && continuation(&text) {
                    if let Some(slot) = linked {
                        let last = &mut events[slot];
                        let remaining = 1200usize.saturating_sub(last.detail.len());
                        if remaining > 1 {
                            last.detail.push('\n');
                            last.detail
                                .extend(text.trim_end().chars().take(remaining - 1));
                        }
                    }
                    continue;
                }
                linked = None::<usize>;
                let p = parse(&text);
                time = p.time.unwrap_or(time);
                let Some(id) = p.trace.clone().filter(|v| !v.is_empty() && v.len() <= 256) else {
                    continue;
                };
                if wanted.is_none() || discover {
                    if catalog.len() < 5000 || lookup.contains_key(&id) {
                        let n = *lookup.entry(id.clone()).or_insert_with(|| {
                            catalog.push((id.clone(), 0));
                            catalog.len() - 1
                        });
                        catalog[n].1 += usize::from(p.level == 0);
                    } else {
                        limited = true;
                    }
                }
                if let Some(key) = &wanted {
                    if &id != key {
                        continue;
                    }
                    // Keep the earliest records, even when a later source starts earlier.
                    let order = (time, i, start);
                    let slot = if events.len() == 4096 {
                        truncated = true;
                        if order >= latest.peek().unwrap().0 {
                            continue;
                        }
                        latest.pop().unwrap().1
                    } else {
                        events.len()
                    };
                    latest.push((order, slot));
                    let event = Event {
                        file: i as u16,
                        start,
                        size: len.min(u32::MAX as u64) as u32,
                        sort: time,
                        dated: p.time.is_some(),
                        level: p.level,
                    };
                    let fact = Fact::new(p, event, s);
                    if slot == events.len() {
                        events.push(fact)
                    } else {
                        events[slot] = fact
                    }
                    linked = Some(slot);
                }
            }
        }
        if wanted.is_some() {
            break;
        }
        catalog.sort_by_key(|(_, errors)| std::cmp::Reverse(*errors));
        wanted = catalog.first().map(|v| v.0.clone());
        if wanted.is_none() {
            break;
        }
    }
    if discover {
        catalog.sort_by_key(|(_, n)| std::cmp::Reverse(*n));
    }
    let graph = wanted
        .filter(|_| !events.is_empty())
        .map(|id| Graph::build(id, events, truncated));
    Ok(Report {
        catalog,
        limited,
        graph,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn exact_ids_and_parent_links() {
        let bytes=br#"{"trace_id":"a","span_id":"one","service":"shop","message":"buy"}
{"trace_id":"ab","span_id":"two","service":"noise","level":"error"}
{"trace_id":"a","parent_span_id":"one","span_id":"three","service":{"name":"bank"},"level":"error","message":"timeout"}
"#;
        let src = Source {
            path: "test".into(),
            sample: Some(bytes.as_slice().into()),
        };
        let g = collect(&[src], Some("a".into()), || false)
            .unwrap()
            .graph
            .unwrap();
        assert_eq!(g.nodes.len(), 2);
        assert_eq!(g.edges, vec![(0, 1)]);
        assert!(!g.inferred);
        assert_eq!(g.nodes[1].name, "bank");
        assert_eq!(g.nodes[1].counts[0], 1)
    }
    #[test]
    fn sample_and_cancel() {
        let sources = crate::demo::demo();
        let r = collect(&sources, None, || false).unwrap();
        let graph = r.graph.unwrap();
        assert_eq!(graph.events.len(), 16);
        assert!(graph.nodes.len() >= 3);
        assert!(collect(&sources, None, || true).is_err());
    }

    #[test]
    fn plain_text_stack_and_inferred_order() {
        let text=b"12:00:01 INFO service=frontend trace_id=xyz starting\n12:00:02 ERROR service=backend trace_id=xyz failed\n    at Checkout.run (cart.ts:5)\nINFO unrelated\n    at Other\n";
        let source = Source {
            path: "fixture".into(),
            sample: Some(text.as_slice().into()),
        };
        let report = collect(&[source], Some("xyz".into()), || false).unwrap();
        assert_eq!(report.catalog, vec![("xyz".into(), 1)]);
        let graph = report.graph.unwrap();
        assert!(graph.inferred);
        assert_eq!(graph.nodes.len(), 2);
        assert_eq!(graph.nodes[1].name, "backend");
        assert!(graph.events[1].detail.contains("Checkout.run"));
        assert!(!graph.events[1].detail.contains("Other"));
    }
    #[test]
    fn bounded_components_and_missing_ids() {
        let bytes = (0..70)
            .map(|i| format!("INFO service=svc{i} trace_id=sample\n"))
            .collect::<String>()
            .into_bytes();
        let src = Source {
            path: "fixture".into(),
            sample: Some(bytes.into()),
        };
        let graph = collect(std::slice::from_ref(&src), None, || false)
            .unwrap()
            .graph
            .unwrap();
        assert!(graph.truncated);
        assert_eq!(graph.nodes.len(), 64);
        assert!(
            collect(&[src], Some("missing".into()), || false)
                .unwrap()
                .graph
                .is_none()
        );
    }

    #[test]
    fn timing_and_report() {
        let g = collect(&crate::demo::demo(), None, || false)
            .unwrap()
            .graph
            .unwrap();
        let (start, end) = g.bounds().unwrap();
        assert_eq!(end - start, 6231);
        let summary = g.summary();
        assert!(summary.contains("Payment authorization timed out"));
        assert!(summary.contains("504 Gateway Timeout"));
        assert!(!summary.contains("order_id"));
        let src = Source {
            path: "test".into(),
            sample: Some(b"INFO trace_id=foo ok\n".as_slice().into()),
        };
        let g = collect(&[src], None, || false).unwrap().graph.unwrap();
        assert!(g.bounds().is_none());
        assert!(!g.summary().contains("time range"));
    }

    #[test]
    fn cap_across_files() {
        let source = |text: String| Source {
            path: "sample".into(),
            sample: Some(text.into_bytes().into()),
        };
        let late = source("12:00:00 INFO trace_id=t service=worker ok\n".repeat(4097));
        let early=source("11:00:00 ERROR trace_id=t service=gateway failed\n10:00:00 WARN trace_id=another other\n".into());
        let r = collect(&[late, early], Some("t".into()), || false).unwrap();
        let g = r.graph.unwrap();
        assert_eq!(g.events.len(), 4096);
        assert!(g.truncated);
        assert_eq!(g.events[0].event.file, 1);
        assert_eq!(r.catalog.len(), 2);
        assert_eq!(r.catalog[0].1, 1);
    }
}
