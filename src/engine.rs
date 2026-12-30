use crate::parse::*;
use regex::RegexBuilder;
use std::{
    collections::HashSet,
    fs::File,
    io::{self, BufRead, BufReader, Cursor, Read, Seek, SeekFrom},
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
        mpsc,
    },
    thread,
};
#[derive(Clone)]
pub struct Source {
    pub path: PathBuf,
    pub sample: Option<Arc<[u8]>>,
}
impl Source {
    pub fn name(&self) -> String {
        self.path
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned()
    }
    pub(crate) fn reader(&self) -> io::Result<BufReader<Box<dyn Input>>> {
        let file: Box<dyn Input> = match &self.sample {
            Some(bytes) => Box::new(Cursor::new(bytes.clone())),
            None => Box::new(File::open(&self.path)?),
        };
        Ok(BufReader::with_capacity(128 * 1024, file))
    }
}
pub(crate) trait Input: Read + Seek {}
impl<T: Read + Seek> Input for T {}
pub type Id = (u16, u64);
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Event {
    pub sort: i64,
    pub start: u64,
    pub size: u32,
    pub file: u16,
    pub level: u8,
    pub dated: bool,
}
impl Event {
    pub fn id(self) -> Id {
        (self.file, self.start)
    }
    pub fn time(self) -> String {
        clock(if self.dated { self.sort } else { i64::MIN })
    }
}
#[derive(Clone, Default, PartialEq)]
pub struct Filter {
    pub text: String,
    pub regex: bool,
    pub case: bool,
    pub level: Option<u8>,
    pub file: Option<u16>,
    pub marks: Option<HashSet<Id>>,
}
#[derive(Default, Clone)]
pub struct Index {
    pub events: Vec<Event>,
    pub bins: Vec<[usize; 5]>,
    pub counts: [usize; 5],
    pub files: Vec<usize>,
    pub errors: Vec<String>,
    tails: Vec<(u64, Option<Event>)>,
}
const MAX_EVENTS: usize = 4_000_000;
pub struct Job {
    pub cached: Option<Arc<Index>>,
    pub sources: Vec<Source>,
    pub filter: Filter,
    pub base: Option<Arc<Index>>,
}
pub struct Engine {
    pub tx: mpsc::Sender<(usize, Job)>,
    pub rx: mpsc::Receiver<(usize, Option<Index>)>,
    pub generation: Arc<AtomicUsize>,
    pub progress: Arc<AtomicUsize>,
}
impl Engine {
    pub fn new(ctx: eframe::egui::Context) -> Self {
        let (tx, jobs) = mpsc::channel::<(usize, Job)>();
        let (out, rx) = mpsc::sync_channel(1);
        let generation = Arc::new(AtomicUsize::new(0));
        let progress = Arc::new(AtomicUsize::new(0));
        let (g, p) = (generation.clone(), progress.clone());
        thread::spawn(move || {
            while let Ok((id, job)) = jobs.recv() {
                let cancel = || g.load(Ordering::Relaxed) != id;
                if cancel() {
                    continue;
                }
                p.store(0, Ordering::Relaxed);
                let index = scan(job, cancel, &p);
                if !cancel() {
                    if out.send((id, index)).is_err() {
                        break;
                    }
                    ctx.request_repaint()
                }
            }
        });
        Self {
            tx,
            rx,
            generation,
            progress,
        }
    }
}
// Consume even very long records without growing the scratch buffer beyond LIMIT.
pub(crate) fn line(
    r: &mut impl BufRead,
    buf: &mut Vec<u8>,
    cancel: &impl Fn() -> bool,
) -> io::Result<u64> {
    buf.clear();
    let mut n = 0;
    loop {
        let b = r.fill_buf()?;
        if b.is_empty() || cancel() {
            break;
        }
        let len = b.iter().position(|&x| x == 10).map_or(b.len(), |i| i + 1);
        let done = b[len - 1] == 10;
        buf.extend_from_slice(&b[..len.min(LIMIT - buf.len())]);
        n += len as u64;
        r.consume(len);
        if done {
            break;
        }
    }
    Ok(n)
}
pub(crate) fn continuation(s: &str) -> bool {
    let t = s.trim_start();
    t.starts_with("at ")
        || t.starts_with("Caused by:")
        || t.starts_with("Suppressed:")
        || t.starts_with("... ")
        || t.starts_with("File \"")
        || t.starts_with("Traceback (")
        || s.starts_with('\t')
        || s.starts_with("    ")
            && !t.starts_with('{')
            && !t.starts_with(|c: char| c.is_ascii_digit())
}
pub fn scan(job: Job, cancel: impl Fn() -> bool, progress: &AtomicUsize) -> Option<Index> {
    let Job {
        cached,
        sources,
        filter: f,
        base,
    } = job;
    let base = base.filter(|b| b.tails.len() == sources.len() && b.errors.is_empty());
    let mut idx = Index {
        files: vec![0; sources.len()],
        tails: vec![(0, None); sources.len()],
        ..Default::default()
    };
    let pattern = if f.regex {
        f.text.clone()
    } else {
        regex::escape(&f.text)
    };
    let re = match RegexBuilder::new(&pattern)
        .case_insensitive(!f.case)
        .build()
    {
        Ok(r) => r,
        Err(e) => {
            idx.errors.push(e.to_string());
            return Some(idx);
        }
    };
    if let Some(full) = cached
        && (sources.len() == 1 || f.text.is_empty())
    {
        return filter_index(&sources, &full, &f, &re, cancel, progress);
    }
    let mut changes = Vec::new();
    let mut reset = false;
    for (i, source) in sources.iter().enumerate() {
        if cancel() {
            return None;
        }
        let result = (|| -> io::Result<()> {
            let mut reader = source.reader()?;
            let end = reader.seek(SeekFrom::End(0))?;
            let (old, last) = base
                .as_ref()
                .and_then(|b| b.tails.get(i).copied())
                .unwrap_or((0, None));
            if base.is_some() && end == old {
                return Ok(());
            }
            if end < old {
                reset = true;
                return Ok(());
            }
            let resume = last;
            let mut pos = resume.map_or(0, |e| e.start);
            reader.seek(SeekFrom::Start(pos))?;
            changes.push((i, pos, resume));
            let mut reader = reader.take(end - pos);
            let mut buf = Vec::with_capacity(1024);
            let mut prev = None::<Event>;
            let mut matched = false;
            let mut time = resume.map_or(i64::MIN, |e| e.sort);
            let mut overflow = false;
            let mut finish = |e: Event, hit: bool| {
                idx.counts[e.level as usize] += 1;
                idx.files[i] += 1;
                if hit && f.accepts(e) {
                    if idx.events.len() < MAX_EVENTS {
                        idx.events.push(e)
                    } else {
                        overflow = true
                    }
                }
            };
            loop {
                let len = line(&mut reader, &mut buf, &cancel)?;
                if len == 0 {
                    break;
                }
                let text = String::from_utf8_lossy(&buf);
                let hit = f.text.is_empty() || re.is_match(text.trim_end_matches(['\n', '\r']));
                if let Some(e) = prev.as_mut()
                    && continuation(&text)
                {
                    e.size = e.size.saturating_add(len.min(u32::MAX as u64) as u32);
                    matched |= hit;
                } else {
                    if let Some(e) = prev.take() {
                        finish(e, matched)
                    }
                    let p = parse(&text);
                    time = p.time.unwrap_or(time);
                    prev = Some(Event {
                        sort: time,
                        start: pos,
                        size: len.min(u32::MAX as u64) as u32,
                        file: i as u16,
                        level: p.level,
                        dated: p.time.is_some(),
                    });
                    matched = hit;
                }
                pos += len;
                progress.fetch_add(1, Ordering::Relaxed);
            }
            if let Some(e) = prev {
                finish(e, matched)
            }
            if overflow {
                idx.errors.push("Showing the first 4 million matches in file order. Narrow the search to see later events.".into())
            }
            idx.tails[i] = (end, prev);
            Ok(())
        })();
        if let Err(e) = result {
            idx.errors.push(format!("{} • {e}", source.name()))
        }
    }
    if cancel() {
        return None;
    }
    if let Some(b) = base {
        if !reset && changes.is_empty() && idx.errors.is_empty() {
            return None;
        }
        if reset || b.events.len() + idx.events.len() > MAX_EVENTS {
            return scan(
                Job {
                    cached: None,
                    sources,
                    filter: f,
                    base: None,
                },
                cancel,
                progress,
            );
        }
        let mut cuts = vec![u64::MAX; sources.len()];
        for (a, c) in idx.counts.iter_mut().zip(b.counts) {
            *a += c
        }
        for (i, pos, last) in changes {
            cuts[i] = pos;
            if let Some(e) = last {
                idx.counts[e.level as usize] -= 1;
                idx.files[i] += b.files[i] - 1
            }
        }
        for (i, &cut) in cuts.iter().enumerate() {
            if cut == u64::MAX {
                idx.files[i] = b.files[i];
                idx.tails[i] = b.tails[i]
            }
        }
        let mut all = Vec::with_capacity(b.events.len() + idx.events.len());
        all.extend(
            b.events
                .iter()
                .copied()
                .filter(|e| e.start < cuts[e.file as usize]),
        );
        all.append(&mut idx.events);
        idx.events = all;
    }
    if sources.len() > 1 {
        idx.events
            .sort_unstable_by_key(|e| (e.sort, e.file, e.start))
    }
    histogram(&mut idx);
    Some(idx)
}
fn filter_index(
    sources: &[Source],
    full: &Index,
    f: &Filter,
    re: &regex::Regex,
    cancel: impl Fn() -> bool,
    progress: &AtomicUsize,
) -> Option<Index> {
    let mut idx = Index {
        counts: full.counts,
        files: full.files.clone(),
        tails: full.tails.clone(),
        ..Default::default()
    };
    // A single source stays in byte order, so search it in one sequential pass.
    let mut file = if f.text.is_empty() {
        None
    } else {
        match sources[0].reader() {
            Ok(r) => Some(r),
            Err(e) => {
                idx.errors.push(e.to_string());
                return Some(idx);
            }
        }
    };
    let mut buf = Vec::new();
    let mut offset = 0;
    for &e in &full.events {
        if cancel() {
            return None;
        }
        let mut hit = file.is_none();
        if let Some(r) = file.as_mut() {
            let end = e.start + e.size as u64;
            while offset < end {
                match line(r, &mut buf, &cancel) {
                    Ok(0) | Err(_) => {
                        idx.errors
                            .push("File changed or unavailable. Press F5 to reload.".into());
                        return Some(idx);
                    }
                    Ok(n) => offset += n,
                }
                hit |= re.is_match(String::from_utf8_lossy(&buf).trim_end_matches(['\r', '\n']));
            }
        }
        if hit && f.accepts(e) {
            idx.events.push(e)
        }
        progress.fetch_add(1, Ordering::Relaxed);
    }
    histogram(&mut idx);
    Some(idx)
}
impl Filter {
    fn accepts(&self, e: Event) -> bool {
        self.file.is_none_or(|i| i == e.file)
            && self.level.is_none_or(|l| l == e.level)
            && self.marks.as_ref().is_none_or(|m| m.contains(&e.id()))
    }
}
fn histogram(idx: &mut Index) {
    if let (Some(a), Some(b)) = (idx.events.first(), idx.events.last()) {
        idx.bins = vec![[0; 5]; 120];
        let range = (b.sort as i128 - a.sort as i128 + 1).max(1);
        for (n, e) in idx.events.iter().enumerate() {
            let bin = if a.dated && b.sort > a.sort {
                ((e.sort as i128 - a.sort as i128) * 120 / range).clamp(0, 119) as usize
            } else {
                n * 120 / idx.events.len()
            };
            idx.bins[bin][e.level as usize] += 1
        }
    }
}
pub struct Page {
    pub epoch: usize,
    pub source: Source,
    pub event: Event,
}
pub fn pages(
    ctx: eframe::egui::Context,
) -> (
    mpsc::Sender<Vec<Page>>,
    mpsc::Receiver<(usize, Event, String)>,
) {
    let (tx, rx) = mpsc::channel::<Vec<Page>>();
    let (send, out) = mpsc::channel();
    thread::spawn(move || {
        while let Ok(batch) = rx.recv() {
            let mut readers = std::collections::HashMap::new();
            for Page {
                epoch,
                source,
                event: e,
            } in rx.try_iter().last().unwrap_or(batch)
            {
                let read = (|| -> io::Result<String> {
                    let file = readers.entry(e.file).or_insert_with(|| source.reader());
                    let r = file
                        .as_mut()
                        .map_err(|err| io::Error::other(err.to_string()))?;
                    r.seek(SeekFrom::Start(e.start))?;
                    let mut bytes = vec![0; LIMIT.min(e.size as usize)];
                    r.read_exact(&mut bytes)?;
                    let mut text = String::from_utf8_lossy(&bytes)
                        .trim_end_matches(['\n', '\r'])
                        .to_string();
                    if e.size as usize > LIMIT {
                        text.push_str("\n… Preview truncated at 64 KiB")
                    }
                    Ok(text)
                })();
                if send
                    .send((
                        epoch,
                        e,
                        read.unwrap_or_else(|err| format!("Read failed • {err}")),
                    ))
                    .is_err()
                {
                    return;
                }
            }
            ctx.request_repaint()
        }
    });
    (tx, out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{fs::OpenOptions, io::Write, time::Instant};
    fn source(s: &[u8]) -> Source {
        Source {
            path: "fixture.log".into(),
            sample: Some(s.into()),
        }
    }
    fn run(sources: Vec<Source>, filter: Filter, base: Option<Arc<Index>>) -> Index {
        scan(
            Job {
                cached: None,
                sources,
                filter,
                base,
            },
            || false,
            &AtomicUsize::default(),
        )
        .unwrap()
    }
    #[test]
    fn stack_and_search() {
        let s=source(b"10:42:00 INFO ready\r\n10:42:01 ERROR failed\r\n    at foo.Bar:22\r\nCaused by: unavailable\r\n10:42:02 INFO ok");
        let idx = run(
            vec![s.clone()],
            Filter {
                text: "foo\\.bar:\\d+".into(),
                regex: true,
                ..Default::default()
            },
            None,
        );
        assert_eq!(idx.events.len(), 1);
        assert_eq!(idx.events[0].start, 21);
        assert_eq!(idx.counts, [1, 0, 2, 0, 0]);
        let invalid = run(
            vec![s],
            Filter {
                text: "[".into(),
                regex: true,
                ..Default::default()
            },
            None,
        );
        assert!(!invalid.errors.is_empty())
    }
    #[test]
    fn malformed_and_huge() {
        let mut bytes = vec![0xff; 2_000_000];
        bytes.extend(b"\n{bad json\nWARN next");
        let idx = run(vec![source(&bytes)], Default::default(), None);
        assert_eq!(idx.events.len(), 3);
        assert_eq!(idx.events[1].start, 2_000_001);
        assert_eq!(idx.events[2].level, 1)
    }
    #[test]
    fn merge_filter_cancel() {
        let sources = vec![
            source(b"11:00:02 INFO done\n"),
            source(b"11:00:01 WARN retry\n"),
        ];
        let idx = run(sources.clone(), Default::default(), None);
        assert_eq!(idx.events[0].file, 1);
        let idx = run(
            sources.clone(),
            Filter {
                file: Some(1),
                level: Some(1),
                ..Default::default()
            },
            None,
        );
        assert_eq!(idx.events.len(), 1);
        assert!(
            scan(
                Job {
                    cached: None,
                    sources,
                    filter: Default::default(),
                    base: None
                },
                || true,
                &AtomicUsize::default()
            )
            .is_none()
        )
    }
    fn fixture(name: &str) -> (Source, File) {
        let path = PathBuf::from("target").join(format!(
            "{name}-{}-{}.log",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let file = OpenOptions::new()
            .create_new(true)
            .write(true)
            .open(&path)
            .unwrap();
        (Source { path, sample: None }, file)
    }
    #[test]
    fn follow_disk() {
        let (s, mut file) = fixture("tail");
        file.write_all(b"INFO started\nERR").unwrap();
        let a = run(vec![s.clone()], Default::default(), None);
        file.write_all(b"OR timed out\n    at server.rs:41\nWARN retry\n")
            .unwrap();
        let b = run(vec![s.clone()], Default::default(), Some(Arc::new(a)));
        assert_eq!(
            b.events,
            run(vec![s.clone()], Default::default(), None).events
        );
        assert_eq!(b.counts, [1, 1, 1, 0, 0]);
        file.set_len(0).unwrap();
        file.rewind().unwrap();
        file.write_all(b"INFO new").unwrap();
        let c = run(vec![s.clone()], Default::default(), Some(Arc::new(b)));
        assert_eq!(c.counts, [0, 0, 1, 0, 0]);
        drop(file);
        std::fs::remove_file(s.path).unwrap()
    }
    #[test]
    #[ignore = "generates a million events"]
    fn large_disk() {
        let (s, file) = fixture("large");
        let mut w = io::BufWriter::new(file);
        for i in 0..1_000_000 {
            writeln!(w,"2026-04-05T13:{:02}:{:02}.{:03}Z {} GET /v1/payments/{} status=200 duration_ms=34 trace_id=req_{i}",i/60000,i/1000%60,i%1000,if i%10000==0{"ERROR"}else{"INFO"},i%5000).unwrap();
        }
        drop(w);
        let size = std::fs::metadata(&s.path).unwrap().len();
        let now = Instant::now();
        let a = run(vec![s.clone()], Default::default(), None);
        assert_eq!(a.events.len(), 1_000_000);
        assert_eq!(a.counts[0], 100);
        println!(
            "{size} bytes, {:?} full scan, {} index capacity bytes",
            now.elapsed(),
            a.events.capacity() * size_of::<Event>()
        );
        let now = Instant::now();
        let b = run(
            vec![s.clone()],
            Filter {
                text: "req_999999".into(),
                ..Default::default()
            },
            None,
        );
        assert_eq!(b.events.len(), 1);
        assert_eq!(b.events[0], a.events[999999]);
        println!("literal search scan {:?}", now.elapsed());
        let now = Instant::now();
        let fast = scan(
            Job {
                sources: vec![s.clone()],
                filter: Filter {
                    text: "req_999999".into(),
                    ..Default::default()
                },
                base: None,
                cached: Some(Arc::new(a)),
            },
            || false,
            &AtomicUsize::default(),
        )
        .unwrap();
        assert_eq!(fast.events, b.events);
        println!("cached search {:?}", now.elapsed());
        std::fs::remove_file(s.path).unwrap()
    }
}
