# Architecture and operational limits

## Data path

- `main.rs` owns session state, paths, bookmarks, shortcuts and worker lifetimes. File dialogs use rfd. Folder discovery runs on a background thread.
- `engine.rs` uses buffered readers, byte offsets and compact event metadata. The scanner reads a snapshot up to the observed end of each file. Input is decoded as UTF-8 with replacement for malformed bytes. Recognized stack lines extend the previous event. Single-file order is preserved. Multi-file results sort by normalized time, source and offset. Undated events inherit the preceding sort key in their source. Time-only and timezone-free values use a common UTC convention. Syslog dates without a year use the current UTC year. Offset-aware times are normalized to UTC.
- The search worker checks a generation counter while reading. Typing invalidates older jobs and starts another after 180 ms of inactivity. Metadata filters can reuse a complete index. Single-file text searches can stream through cached event boundaries. Multi-file text search rebuilds matches in a fresh scan. A separate reader fetches visible event previews. The UI drops stale page results using an epoch.
- Follow polls about every 800 ms after the previous pass completes. Appends reparse the last event to complete partial lines or stack frames. Shrinkage triggers a full rescan. Publishing updated results copies the matching index and may sort it. Files replaced in place or rotated to an equal or larger size need a manual reload. Use F5 and reopen the flow for a fresh snapshot.
- `parse.rs` handles common JSON-line fields, timestamp prefixes, HTTP failures and severity tokens. This is a heuristic parser. Pretty-printed JSON documents, arbitrary multiline formats, compressed files and binary logs are outside its scope.
- `flow.rs` runs an independent cancellable scan across all sources. Discovery counts errors per ID, then reads the chosen trace. Direct ID requests collect matching events in one pass. The graph groups events by component and resolves span parents within that trace. A missing trace ID cannot be inferred reliably. Reused IDs, duplicate component names or ambiguous spans can merge unrelated records.
- `view.rs` virtualizes the event table. `view/diagram.rs` assigns diagram columns by graph distance, handles cycles, draws links and presents recorded evidence. The flow view is a snapshot independent of stream filters. `appearance.rs` serializes only visual preferences and replaces the settings file using a temporary file.

## Bounds

| Resource | Behavior |
| --- | --- |
| Line parsing and text matching | First 64 KiB of each physical line. Remaining bytes are consumed to preserve offsets. |
| Event preview and copy | First 64 KiB of a grouped event. Long previews show a truncation notice. |
| Event index | First 4 million matches in source scan order. A warning suggests narrowing the search. The full scan still counts events. |
| Preview cache | Cleared at 450 entries. |
| Trace catalog | First 5,000 distinct IDs of up to 256 bytes. The picker shows up to 150 matching candidates. Enter a full ID for a direct scan. |
| Diagram | Earliest 4,096 matching records across all sources and up to 64 components. A bounded max-heap retains the earliest keys by time, source and offset without ending the file scan. A partial-result warning appears when clipped. |
| Diagram text | Message and exception previews are shortened. Open the source event for more context. |

Memory varies with result count. The retained complete index, filtered index and an in-flight scan can coexist. Sorting is in memory and does not poll cancellation until it finishes. Progress and cache sizes are not process memory measurements.

## Release checks

Run `cargo fmt --check` and `./scripts/Build-Release.ps1 -Test` on Windows. For a GNU host toolchain, add `-Toolchain stable-x86_64-pc-windows-gnu` and provide MinGW binutils on PATH. The build uses LTO, a single codegen unit, symbol stripping and path remapping. The script rejects a missing manifest, mismatched version or embedded Windows user profile path. Smoke-test with the synthetic incident and a user-owned, append-only log. Check search focus, flow selection, context navigation, malformed JSON, opacity on the target compositor and settings persistence. Validate on a clean Windows machine before distribution.

## Trace timing and reports

Timeline markers refer to source IDs and byte offsets. Opening a marker follows the same reload and selection path as opening an event from the component inspector. A time axis requires timestamps on every event and a positive time range. Otherwise the view uses event order. Clock skew between services can affect the order.

The report uses the in-memory graph snapshot. It copies the first line of up to 25 warning and error previews and flags omitted issues. Messages may contain sensitive data. No automatic redaction is performed.

## Refreshing README images

Run `cargo run --release --features readme-shots -- --readme-shots` from the project root. This developer mode ignores external input and file paths, renders only the bundled fixture, writes three PNGs under `assets/screenshots` and closes. Build the release executable without the capture feature.

For a compact layout check, use `cargo run --features readme-shots -- --readme-shots --minimum`. It requests a 900×580 logical viewport at 1.5 pixels per point and writes to `target/minimum`. This does not change the desktop scaling setting. The headless UI tests exercise native pixel density, AccessKit labels, focus rings, keyboard activation, state transitions and compact control bounds.
