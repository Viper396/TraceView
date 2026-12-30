<img src="assets/traceview.png" width="96" alt="TraceView logo">

# TraceView

TraceView is a local desktop log viewer written in Rust. Open several files, find a failing request and follow its path through services. No account, server, telemetry or network connection is required to use the app.

## Try the sample

Start TraceView without arguments to open a synthetic checkout incident. The diagram selects **Payments** because it logged the first error. Select **PostgreSQL** to see its connection-pool warning, then choose **Open event** to return to the corresponding log entry. The warning alone doesn't establish why the payment timed out.

**Open files**, **Open folder** or drag logs into the window to replace the sample. Later imports add sources. Folder import checks immediate children with log, txt, out, json, jsonl or ndjson extensions. You can also pass files and directories as command-line arguments.

## Investigate a request

1. Use **Ctrl+K** to search raw lines across the current sources. Toggle **Aa** for case sensitivity or **.*** for regular expressions. Click a severity or source to narrow the results.
2. Press **F3** to inspect the next error. **Context** removes filters and returns to the selected event. **Raw** shows the original text for a JSON event.
3. Choose **Trace flow** on an event with a trace ID. Alternatively, **Ctrl+T** opens the trace explorer. The picker ranks traces by error count. Enter a full, case-sensitive ID and choose **Draw** to load a specific trace.
4. Select a component to inspect the first error or warning and the events recorded there. **Reload** refreshes the trace snapshot. Use **Follow** in the event stream to watch growing files.

### How to read the graph

TraceView matches IDs exactly. It understands common JSON names such as `trace_id`, `traceId`, `trace.id`, `request_id` and `correlation_id`, plus plain-text tags such as `trace_id=abc service=checkout`. Components use service or component fields, then the source filename when needed. For example, save these two lines as a JSONL file.

```jsonl
{"timestamp":"2026-12-18T14:00:01Z","trace_id":"r17","service":"gateway","span_id":"a","level":"INFO","message":"POST /checkout"}
{"timestamp":"2026-12-18T14:00:02Z","trace_id":"r17","service":"payments","span_id":"b","parent_span_id":"a","level":"ERROR","message":"Authorization timeout"}
```

Arrows show resolved parent span links. When no such links exist, TraceView labels the diagram as first appearance order. That order can suggest what to inspect next but cannot establish call relationships or root cause. With partial span data some nodes may be disconnected.

## Keyboard and appearance

| Shortcut | Action |
| --- | --- |
| Ctrl+O / Ctrl+Shift+O | Add files / folder |
| Ctrl+K or Ctrl+F | Focus search and select the current query |
| Ctrl+T | Open the trace explorer |
| Ctrl+, | Customize appearance |
| F3 / Shift+F3 | Next / previous error |
| Up / Down, Home / End | Navigate results |
| Ctrl+B / Ctrl+C | Bookmark / copy selected event preview |
| F5 | Rescan the event stream |
| Esc / F1 | Close the active view / show shortcuts |

Appearance includes light and dark themes, separate color choices per theme, a motion toggle and window opacity. Opacity depends on compositor support. **Save appearance** writes only display preferences to `%LOCALAPPDATA%\TraceView\appearance.json` on Windows. Bookmarks are session-only and reset on import.

## Build and test

The tested desktop target is Windows x64. Install stable Rust with the Visual Studio C++ build tools and Windows SDK, or a GNU Rust toolchain with matching MinGW binutils. The native renderer uses OpenGL.

```sh
cargo build --release --locked
cargo run --release --locked
cargo test --release --locked -- --include-ignored
```

The executable is `target/release/traceview.exe` on Windows. The full suite generates a temporary million-event log under `target`. See [architecture and limits](ARCHITECTURE.md) before using very large or rotating files.

[MIT license](LICENSE)
