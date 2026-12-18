# SEO, GitHub Discoverability & Distribution Playbook

Search ranking on **GitHub**, **Google**, **crates.io**, and **AI search engines** depends on two halves:
1. **On-repo technical metadata** (already configured in `README.md`, `Cargo.toml` manifests, `docs/book.toml`, `docs/theme/head.hbs`, `llms.txt`, and `editors/vscode/package.json`).
2. **Off-repo / GitHub Web UI signals** (GitHub Topics, About description, Social Preview image, `crates.io` publish, `docs.craftui.dev` hosting, and authoritative backlinks).

---

## 1. GitHub Repository Settings (Apply in GitHub Web UI)

Go to **Repository -> About (Gear Icon)** on `https://github.com/krinry/Craftui`:

- **Description (160 chars max):**
  ```text
  Cross-platform declarative Rust GUI framework for Desktop, Android, iOS & WebAssembly — .cui DSL, fine-grained signals, Taffy layout & wgpu SDF renderer.
  ```
- **Website:** `https://docs.craftui.dev` (once mdBook is deployed via GitHub Pages) or `https://crates.io/crates/craftui`
- **Topics (20 GitHub Topics max — exact recommended set):**
  ```text
  rust
  gui
  ui-framework
  cross-platform
  declarative-ui
  wgpu
  webassembly
  wasm
  android
  ios
  desktop
  reactive
  signals
  dsl
  taffy
  gpu-rendering
  sdf
  hot-reload
  mcp
  mit-license
  ```
- **Social Preview Image:** Upload a `1280x640` PNG banner under **Settings -> General -> Social preview** showing the CraftUI logo, tagline (`Rust GUI for Desktop, Android, iOS & Web`), and a screenshot of `examples/notes` or `examples/showcase` so links shared on X, Reddit, Hacker News, Discord, and LinkedIn show a rich preview card.

---

## 2. Publish Crates & Docs (`crates.io` + `docs.rs` + GitHub Pages)

High-intent developers search directly on `crates.io`, `lib.rs`, and `docs.rs`:

1. **Publish to `crates.io`** (all 17 crates now have `keywords`, `categories`, `homepage`, `documentation`, and `description`):
   ```bash
   CARGO_REGISTRY_TOKEN=<your-token> ./scripts/publish-crates.sh --publish
   ```
2. **Deploy The CraftUI Book (`mdbook`) to `docs.craftui.dev`:**
   - `docs/book.toml` (`description`, `cname = "docs.craftui.dev"`), `docs/theme/head.hbs` (Open Graph + Twitter Cards + `SoftwareApplication` JSON-LD), and `docs/src/robots.txt` are already configured.
   - Add a GitHub Actions workflow deploying `mdbook build docs` to GitHub Pages and verify `sitemap.xml` / Google Search Console indexing.
3. **Publish VS Code Extension:**
   - `.github/workflows/vscode-extension.yml` packages `editors/vscode` (configured with 15 Marketplace keywords). Publishing to Visual Studio Marketplace & Open VSX captures IDE searches (`rust ui`, `cui`, `craftui`).

---

## 3. Authoritative Rust & Developer Backlinks

Search engines and GitHub Trending rank repositories using real engagement and credible backlinks rather than keyword repetition:

- **Live Web Demo:** Host `dist/notes-web` or `examples/craftpad` on GitHub Pages (`demo.craftui.dev` or `krinry.github.io/Craftui/`) and link it prominently at the top of `README.md` (interactive WASM demos dramatically increase star conversion).
- **Curated Rust Directories:** Submit PRs once `0.1.0` is live on `crates.io`:
  - `rust-unofficial/awesome-rust` (GUI section)
  - `areweguiyet.com` (`areweguiyet/areweguiyet`)
  - *This Week in Rust* (`rust-lang/this-week-in-rust`) release announcement + Show HN / `r/rust` post with honest benchmarks and screenshots.
