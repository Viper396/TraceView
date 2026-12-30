<img src="assets/traceview.png" width="96" alt="TraceView logo">

# TraceView

TraceView is a local desktop log viewer written in Rust. Open several files, find a failing request and follow its path through services. No account, server, telemetry or network connection is required to use the app.

[Windows releases](https://github.com/Viper396/TraceView/releases) · [Keyboard shortcuts](#keyboard-and-appearance) · [Build from source](#build-and-test)

![TraceView’s dark trace diagram links API gateway to Checkout, PostgreSQL and Payments. The selected Payments node shows a timeout and its stack.](assets/screenshots/trace-flow.png)

## Follow a failure across services

Launch TraceView without arguments to try the sample checkout incident shown above. **Payments** recorded a timeout. **API gateway** returned a 504. Select **PostgreSQL** to inspect its earlier connection-pool warning. The warning alone doesn't establish the cause of the timeout.

To investigate your own logs, drag files into the window or choose **Open files** or **Open folder**. The first import replaces the sample. Later imports add sources. You can also pass paths on the command line. Folder import checks immediate children with log, txt, out, json, jsonl or ndjson extensions.

### Compare timing

Press **Ctrl+T** to open the trace explorer. **Errors only** narrows the picker to traces with at least one error. You can also enter a full, case-sensitive ID and choose **Draw**.

![TraceView’s light timeline plots 16 checkout events across four component rows over 6,231 milliseconds.](assets/screenshots/trace-timeline.png)

Choose **Timeline** to see when each component logged an event. Hover over a dot to preview its message, click it to open the source event, or select the row to inspect the component. The line connects the first and last logged events. It doesn't measure how long the service was busy. When timestamps are missing or all equal, the horizontal axis shows event order.

Use **Copy report** to put the trace ID, observed time range, component counts and up to 25 warning and error messages on the clipboard. Review messages for sensitive content before sharing. **Reload** refreshes the trace snapshot.

### Inspect surrounding events

![The event stream combines three files and shows the selected payment timeout, the 504 response, a rollback and a retry, with JSON details below.](assets/screenshots/event-stream.png)

1. Press **Ctrl+K** to search raw lines across sources. Toggle **Aa** for case sensitivity or `.*` for regular expressions. Click a severity or source to narrow results.
2. Press **F3** for the next error. Select **Context** to clear filters while keeping that event in view. Use **Raw** to see the original JSON text.
3. Select **Trace flow** on an event with a trace ID to draw its diagram. Choose **Follow** in the event stream to watch growing files. The open trace and its catalog stay in place while new events arrive. Use **Reload** in Trace flow to refresh that snapshot.

Drag a divider in the event header to resize a column. Double-click it to reset the width. Hover over a source to see its full path. A hollow star previews a bookmark and a filled star means the event is saved. **Close all** asks for confirmation before clearing the session.

### How to read the graph

TraceView matches IDs exactly. It understands common JSON names such as `trace_id`, `traceId`, `trace.id`, `request_id` and `correlation_id`, plus plain-text tags such as `trace_id=abc service=checkout`. Header-style `X-Request-ID` and W3C `traceparent` are also supported. For `traceparent`, TraceView extracts the 32-character trace ID. Components use service or component fields, then the source filename when needed. For example, save these two lines as a JSONL file.

```jsonl
{"timestamp":"2026-12-18T14:00:01Z","trace_id":"r17","service":"gateway","span_id":"a","level":"INFO","message":"POST /checkout"}
{"timestamp":"2026-12-18T14:00:02Z","trace_id":"r17","service":"payments","span_id":"b","parent_span_id":"a","level":"ERROR","message":"Authorization timeout"}
```

Arrows show resolved parent span links. When no such links exist, TraceView labels the diagram as first appearance order. That order can suggest what to inspect next but cannot establish call relationships or root cause. With partial span data some nodes may be disconnected.

## Parsing conventions

Severity comes from structured level fields and recognized prefixes. CRIT and SEVERE are errors. NOTICE is informational. Time parsing accepts offsets such as `+0530`, quoted logfmt times and yearless syslog dates. TraceView assumes the current UTC year for syslog timestamps without a year. For logs crossing New Year, supply full dates to ensure correct ordering.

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
| Tab / Shift+Tab | Move focus forward / back |
| Enter | Activate a focused control, event or component |
| Esc / F1 | Close the top layer / show shortcuts |

Appearance includes light and dark themes, separate color choices per theme, a motion toggle and window opacity. The app adjusts text contrast for custom backgrounds and can raise effective opacity to keep primary text readable. Opacity depends on compositor support. The status bar’s **F1 Shortcuts** opens the keyboard guide. **Save appearance** writes only display preferences to `%LOCALAPPDATA%\TraceView\appearance.json` on Windows. Bookmarks are session-only and reset on import.

## Build and test

The tested desktop target is Windows x64. Install stable Rust with the Visual Studio C++ build tools and Windows SDK, or a GNU Rust toolchain with matching MinGW binutils. The native renderer uses OpenGL.

```sh
cargo run --locked
cargo test --locked
```

For a distributable Windows build, run `./scripts/Build-Release.ps1 -Test` in PowerShell. This produces `target/release/traceview.exe`, remaps build paths, runs the full suite and checks the Windows manifest, version metadata and embedded user-profile paths. CI uses the same script. The executable is unsigned. The full suite generates a temporary million-event log under `target`. See [architecture and limits](ARCHITECTURE.md) before using very large or rotating files.

[MIT license](LICENSE)
