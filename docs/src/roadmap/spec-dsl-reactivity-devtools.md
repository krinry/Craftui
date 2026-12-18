# Track E — `.cui` DSL Unification, Async Reactivity, LSP & DevTools Spec

> Covers **`GAP-DSL-01` through `GAP-DSL-05`** across `crates/craftui-dsl`, `crates/craftui-runtime`, `crates/craftui-reactive`, `crates/craftui-widgets/src/inspector.rs`, `tools/craftui-lsp`, and `tools/craftui-cli`.

---

## 1. `GAP-DSL-01`: Unify AOT Compiler & Hot-Reload Interpreter via Shared `craftui-ir`

### Current Root Cause
- `crates/craftui-dsl/src/codegen.rs` lowers `.cui` AST into Rust source code at build time, while `crates/craftui-runtime/src/interpreter.rs` independently walks AST nodes and evaluates expressions via `DynValue` at runtime.
- Both pipelines re-implement widget property mapping, Material 3 variants, `for`-loop keying, handler mutations, and expressions—leading to subtle edge-case divergence (`README.md`). Additionally, Rust logic changes require a full binary restart.

### Target Architecture

```mermaid
flowchart LR
    CUI[".cui Source"] --> PARSER["craftui-dsl (Lexer + Rowan CST + Validator)"]
    PARSER --> IR["New: craftui-ir (Typed Lowered IR + Bytecode Exprs)"]
    IR -->|"Release / AOT"| CODEGEN["craftui-dsl::codegen (Typed Rust Codegen)"]
    IR -->|"Dev Hot-Reload"| RT["craftui-runtime (Single-Source IR Interpreter)"]
    RUST["Rust App Logic"] -->|"cargo dev --fast-link"| DYLIB["Optional Hot-Patchable UI Crate (libloading / dylib)"]
```

### Exact Implementation Tasks
1. **Extract `crates/craftui-ir` (or `craftui-dsl::ir`):**
   - Lower Material 3 sugar (`ElevatedCard`, `FilledButton`, `ListTile`, `Chip`, `AppBar`), `animate` specs, `states`/`transitions`, and keyed `for` blocks **once** in a shared IR pass before either `codegen.rs` or `interpreter.rs` runs.
   - Replace ad-hoc AST string matching in `interpreter.rs` with execution over the validated typed IR so AOT and hot-reload share 100% identical widget expansion, default values, and state transitions.
2. **Sub-Second Rust + `.cui` Dev Loop (`craftui dev --fast-link`):**
   - Keep instant `< 50ms` `.cui` hot-reload via `HotReloadSession`.
   - Add an optional workspace split template where the UI shell compiles as a hot-swappable `cdylib` (`cargo watch` + `libloading`, `ISC` license—passes `deny.toml`) or fast `cranelift` dev profile (`RUSTFLAGS="-Zcodegen-backend=cranelift"` when nightly is detected in `craftui doctor`) for Rust-side iteration.

---

## 2. `GAP-DSL-02`: `.cui` Language Expressiveness (Tagged Enums, `match`, `style`, `pure fn`)

### Current Root Cause
In `crates/craftui-dsl/src/parser.rs`, `enum` only accepts unit variant identifiers (`variants: Vec<String>`), and there are no `match` expressions, reusable `style` blocks, or `pure fn` helpers.

### Proposed `.cui` Extensions
*(Shown as `text` spec blocks prior to implementation)*

```text
enum LoadState {
    Idle,
    Loading,
    Loaded(string),
    Failed(int, string),
}

style PrimaryCard {
    background: Theme.surface;
    radius: 12;
    padding: 16;
    shadow: Theme.shadow_md;
}

pure fn format_badge(count: int) -> string {
    return count > 99 ? "99+" : "" + count;
}

export component StatusBanner {
    in property <LoadState> state: LoadState.Idle;

    Card {
        use style PrimaryCard;
        match state {
            LoadState.Idle => Text { text: "Ready"; }
            LoadState.Loading => Spinner { size: 20; }
            LoadState.Loaded(msg) => Text { text: msg; color: Theme.success; }
            LoadState.Failed(code, err) => Text { text: "Error " + code + ": " + err; color: Theme.error; }
        }
    }
}
```

### Exact Implementation Tasks
1. **AST & Parser (`crates/craftui-dsl/src/ast.rs`, `parser.rs`):**
   - Upgrade `EnumVariant { name: String, fields: Vec<TypeExpr>, span: Span }`.
   - Add `StyleDecl { name, props, span }`, `PureFnDecl { name, params, return_ty, body, span }`, and `ChildItem::Match` / `Expr::Match` with exhaustive arm checking in `validator.rs`.
2. **Codegen & IR Lowering (`codegen.rs`, `interpreter.rs`):**
   - Emit idiomatic Rust `enum` variants with tuple payloads (`Loaded(String)`), `style` property-bag expansion before local overrides, and `fn` helpers in generated modules.

---

## 3. `GAP-DSL-03`: Async Futures, Streams & Thread-Safe Signal Channels

### Current Root Cause
`crates/craftui-reactive/src/scope.rs` stores all signals in a thread-local `ARENA` backed by `Rc<RefCell<Box<dyn Any>>>`. `Signal<T>` is `!Send + !Sync`, and `ResourceState<T>` (`resource.rs`) has no built-in future/stream runner.

### Target API (`crates/craftui-reactive/src/resource.rs` & `scope.rs`)
1. **First-Class `Scope::spawn_future` & `Scope::resource`:**
   ```rust
   // Runs on tokio (desktop/mobile) or wasm_bindgen_futures (web), auto-cancelled on Scope::dispose()
   let users: ReadSignal<ResourceState<Vec<User>>> = cx.resource(
       move || query.get(),
       |q, cancel| async move {
           api::search_users(&q, cancel).await
       },
   );
   ```
   - Tie cancellation directly to `TaskHandle` / `Scope::on_cleanup` so stale async responses from unmounted screens never mutate disposed scopes or cause race conditions.
   - Automatically dispatch completion back to the UI thread via `ui_dispatcher()` (`UiDispatcher::post`) so UI wakes immediately on desktop (`EventLoopProxy`), Android (`ALooper`), iOS (`DispatchQueue.main`), and Web (`requestAnimationFrame`).
2. **Thread-Safe `SignalSender<T>` (`Send + Sync`):**
   - Provide `sig.sender() -> SignalSender<T>` (lightweight `Send + Sync` handle wrapping `UiDispatcher` + `Weak`/generational key check) so background worker threads (`std::thread`, `tokio::spawn`, camera/audio threads) can push updates ergonomically without manual `Arc` + `UiDispatcher` plumbing.

---

## 4. `GAP-DSL-04`: Complete `craftui-lsp` & `craftui fmt` Formatter

### Current Root Cause
`tools/craftui-lsp/src/main.rs` advertises only `text_document_sync`, `hover_provider`, `completion_provider`, and `color_provider`.

### Target Architecture
1. **Lossless `rowan` CST Formatter (`crates/craftui-dsl/src/format.rs` + `craftui fmt` CLI + LSP `document_formatting`):**
   - Because `craftui-dsl` already parses into a lossless `rowan` CST (`cst.rs`), implement a deterministic Prettier/rustfmt-style formatter preserving comments and blank lines, configurable via `craftui.toml` (`[format] indent_width = 4`, `line_width = 100`).
   - Expose `craftui fmt [--check] [path]` in `tools/craftui-cli` and `formattingProvider: true` in `craftui-lsp`.
2. **Cross-File Workspace Index (`tools/craftui-lsp/src/index.rs`):**
   - Index all `.cui` files in workspace roots (`structs`, `enums`, `components`, `properties`, `callbacks`, `styles`, `imports`).
   - Implement:
     - `goto_definition` (jump to imported components, structs, enums, properties, or local variables—even across `.cui` files)
     - `references` & `rename` (safe project-wide rename of component/property/struct symbols)
     - `code_action` (quick-fixes: auto-insert missing `import { Foo } from "...";`, add missing semicolon `;`, convert unknown prop typo via Levenshtein suggestion)
     - `semantic_tokens` (rich syntax highlighting for components vs widgets vs reactive signals vs theme tokens).

---

## 5. `GAP-DSL-05`: Real `craftui devtools` (Tree Inspector, Live Editor & Profiler)

### Current Root Cause
`crates/craftui-widgets/src/inspector.rs` (`InspectorState`) is only an in-canvas `Ctrl+Shift+I` HUD drawing bounding boxes and FPS text.

### Target Architecture

```mermaid
flowchart LR
    APP["Running CraftUI App<br/>(Desktop / Android / Web / iOS)"] <-->|"WebSocket / Localhost RPC<br/>(craftui-core::remote)"| DT["craftui devtools<br/>(Native CraftUI Window or Browser UI)"]
    APP -->|"Snapshot + Metrics + Frame Spans"| DT
    DT -->|"Highlight Node / Mutate Signal / Set Theme / Layout Guides"| APP
```

### Exact Implementation Tasks
1. **Extend Remote Protocol (`crates/craftui-core/src/remote.rs`):**
   - Add RPC messages: `GetWidgetTreeSnapshot`, `SelectNode(NodeId)`, `HighlightBounds(Option<NodeId>)`, `InspectSignals`, `SetPropertyOverride(NodeId, prop, value)`, `StreamFrameMetrics { frame_ms, layout_ms, paint_ms, gpu_pass_ms, draw_calls, atlas_usage_pct }`.
2. **DevTools UI App (`tools/craftui-devtools` or `craftui devtools` subcommand in `craftui-cli`):**
   - Built in CraftUI itself (dogfooding!):
     - **Left Pane:** Expandable `TreeView` of live `WidgetNode`s with search, visibility toggles, and click-to-highlight overlay on the target app.
     - **Right Pane:** Live `BoxStyle` / `LayoutStyle` box-model diagram (margin/border/padding/size), reactive signal values, and A11y role/label audit warnings (e.g., button missing `aria_label`).
     - **Bottom Pane:** Rolling 120-frame timeline chart distinguishing idle frames (0ms), layout time, text shaping cache hits/misses, and GPU SDF draw-call counts.

---

## 6. Verification Checklist (Track E)
- [ ] Parity test suite runs every `.cui` file in `examples/` and `crates/craftui-dsl/tests/` through both AOT `codegen` and `craftui-ir` interpreter, asserting identical widget trees and signal outputs.
- [ ] `craftui fmt --check` is idempotent on all repository `.cui` files and preserves all comments.
- [ ] `craftui-lsp` integration tests verify `goto_definition`, `rename`, `code_action`, and `formatting` over JSON-RPC.
- [ ] `craftui-reactive` tests verify `Scope::resource` cancellation when parent `Scope` is disposed mid-flight, plus `SignalSender` cross-thread delivery.
- [ ] `craftui devtools` connects to a running `examples/notes` instance and highlights nodes live over WebSocket.
