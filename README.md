<div align="center">

# METRIKA

### The Next-Generation Open-Core Swiss Construction Administration & Tendering Suite
**Native Rust · SQLite FTS5 (`< 5 ms`) · Typst PDF + SIX Swiss QR-Bill · 2D PDF Takeoff · 56-Tool AI MCP Server**

[![Version](https://img.shields.io/badge/version-0.3.7-1d4ed8?style=flat-square)](https://github.com/Exatoshi-AG/metrika/releases)
[![Platforms](https://img.shields.io/badge/macOS-Apple%20Silicon%20%2B%20Intel%20(11%2B)-0f172a?style=flat-square)](#install-in-60-seconds-zero-friction)
[![Cross-Platform](https://img.shields.io/badge/Windows%20%7C%20Linux-Tauri%20v2%20%2B%20Rust-059669?style=flat-square)](#build-from-source-developers)
[![Standards](https://img.shields.io/badge/Swiss%20Standards-SIA%20451%20%C2%B7%20IfA18%20%C2%B7%20CRB%20CPN%20%C2%B7%20SIX%20QR--Bill%20%C2%B7%20GAEB-c81e1e?style=flat-square)](#swiss-standards--exchange)
[![AI Ready](https://img.shields.io/badge/AI%20Native-56%20MCP%20Tools%20(ChatGPT%20%C2%B7%20Claude%20%C2%B7%20Antigravity%20%C2%B7%20Cursor)-7c3aed?style=flat-square)](#ai-agents-in-1-click-56-mcp-tools)
[![License](https://img.shields.io/badge/License-AGPL--3.0%20%2B%20Exatoshi%20Commercial-d97706?style=flat-square)](COMMERCIAL_LICENSE.md)

**Italiano · Deutsch · Français · English** · Built in Switzerland by **[Exatoshi AG](https://exatoshi.com)**

</div>

---

## What Metrika is

Metrika is a desktop suite for Swiss architects, civil engineers, site managers and contractors: estimates, offers, progress claims, daywork and invoices, with SIA 451, IfA18, GAEB and SIX QR-bills.

It is written in **Rust, SQLite, Tauri v2, React 19 and Typst**, runs natively on macOS and Linux, measures 2D PDF plans offline and includes a 56-tool MCP server, so AI agents can work on an offer while every change stays logged and undoable.

> **Local-first, offline, open-core.** Your data stays in a SQLite database on your computer. You buy official CRB/NPK/CAN catalogues directly from **[webshop.crb.ch](https://webshop.crb.ch/)** and import them.

---

## Install in 60 Seconds (Zero-Friction)

No terminal. No manual file paths.

### Step 1 — Install the App (1 Double-Click)

| Platform | Recommended Installer | What It Does |
|---|---|---|
| **macOS · Apple Silicon (M1 / M2 / M3 / M4+)** | `Metrika_0.3.7_aarch64.pkg` *(or `.dmg`)* | Double-click → *Continue → Install*. Installs `/Applications/Metrika.app` with bundled **Typst PDF engine**, **CLI**, and **56-tool MCP server** (~29 MB). |
| **macOS · Intel Mac (macOS 11 Big Sur+)** | `Metrika_0.3.7_x86_64.pkg` *(or `.dmg`)* | Native `x86_64` build with bundled Intel **Typst 0.15.1** and **MCP server** (~32 MB). |
| **Linux · Debian / Ubuntu / Mint (`x86_64`)** | `Metrika_0.3.7_amd64.deb` (~35 MB) | `sudo apt install ./Metrika_0.3.7_amd64.deb` — installs `metrika-desktop`, `typst`, `metrika-mcp`, `metrika` CLI & desktop launcher. |
| **Linux · Universal (`x86_64`)** | `Metrika_0.3.7_amd64.AppImage` (~106 MB) | `chmod +x Metrika_0.3.7_amd64.AppImage && ./Metrika_0.3.7_amd64.AppImage` — zero-install portable binary for any distro. |
| **Windows (`x64`)** | Build via `npx tauri build` *(CI workflow ready in `docs/ci/release.yml`)* | Native `.msi` and NSIS `.exe` installers with `icon.ico` & bundled `typst.exe`. |

> **macOS First-Launch Note (until Apple Developer Notarization is active):** If macOS says the app is from an unidentified developer, **Right-Click → Open** (or *System Settings → Privacy & Security → Open Anyway*) once.

### Step 2 — Load Your Official CRB Catalog or Demo (Drag & Drop)

When you open Metrika for the first time, the **Zero-Friction Setup Center** opens automatically:

1. **Official CRB / CPN / NPK / CAN Catalog (`.crbx` / `.e1s` / `.01s`):**
   - Purchase your official annual chapters directly on **[webshop.crb.ch](https://webshop.crb.ch/)**.
   - **Drag & Drop** the `.crbx` file anywhere onto the Metrika window (or click **Browse…**). Metrika indexes every chapter and position into SQLite FTS5 (`< 5 ms` search) with automatic 5-level CRB hierarchy.
2. **Transfer / Restore a `.metrikadb` Backup (Team & Multi-Mac):**
   - Already set up Metrika on another Mac? Click **Setup & DB → Export `.metrikadb`** (*Full Backup* or *Catalog-Only without private projects* — ~5–7× smaller, compressed SQLite snapshot).
   - **Drag & Drop** the `.metrikadb` file onto any other Metrika installation: Metrika validates integrity (`PRAGMA quick_check`), automatically backs up any existing database, and swaps in cleanly in `< 2 seconds`.
3. **Try Instantly Without Any File:**
   - Click **"Load demo project"** to explore a complete Swiss open-source sample project (SIA 451 offer, Ausmass formulas, SIA 118 cascade, and SIX QR-Bill PDF) in 1 click.

### Step 3 — Connect Your AI Assistants in 1 Click (Optional)

Click **`Setup & DB → AI agents & MCP`** inside Metrika and click **Connect in 1 click**:

- **ChatGPT Desktop & OpenAI Codex** (`~/.codex/config.toml` — safe TOML upsert, preserves `0600` permissions)
- **Google Antigravity (IDE & CLI)** (`~/.gemini/config/mcp_config.json`)
- **Claude Desktop** (`~/Library/Application Support/Claude/claude_desktop_config.json`)
- **Claude Code CLI** (`~/.claude.json`)
- **Cursor** (`~/.cursor/mcp.json`)

Restart ChatGPT / Claude once, type `/mcp` — all **56 Metrika tools** are live and ready to draft tenders, compute measurements, convert `OF → CO → SI → FF`, and export SIX QR-Bill PDFs autonomously.

---

## Complete Feature Set (v0.3.7)

### 1. Modern Workspace
- **Top Quick-Context Bar + 7-Tab Multi-Color Ribbon:** `Elaborazione` · `Esecuzione & 2D` · `Cataloghi CPN` · `Controllo Costi` · `Anagrafiche` · `Stampe & Scambio` · `Log Agente`.
- **Resizable & Auto-Adaptive 3-Zone Layout:** Collapsible & draggable Left Panel (**Albero Übersicht** golden-folder tree · **Split CPN 2026** dual-pane browser · **Progetti** explorer), `[1] [2] [3] [4]` CRB depth levels, instant filter, and auto-overlay Right **Position Inspector Drawer** (Details · Ausmass Formulas · 4-Element Kalkulation).
- **Automatic 5-Level CRB Ancestor Insertion:** Double-click any CPN leaf (`241.511.111`) in Split CPN or `⌘K` Command Palette → Metrika automatically inserts missing parent hierarchy (`000 → 500 → 510 → 511 → 511.100 → 511.111`), prompts for CRB variable fill-ins (`......`), and keeps chapter sorting exact.
- **CRB Reserve `"R"` & Eventuality `"A"` Compliance:** Official CRB Reserve Red highlighting, automatic exclusion of eventuality/alternative positions (`QuantityType Q/R/S/U`) from gross totals, and non-destructive 1-click CRB text reflow.

### 2. Exact Swiss Engineering & Financial Engine (`rust_decimal`)
- **Zero floating-point errors:** 100% fixed-point decimal math (`rust_decimal`).
- **Full SIA 451 Semantics:** All `PriceType` codes (`A / F / G / I / K / N / P / R`) and `QuantityType` codes (`A..W`).
- **Recursive-Descent Ausmass Formula Engine:** Evaluates Swiss comma formulas like `(14,2*9,8*6,4)+(4,5*3,2*2,8)`, `+`/`-` operators, and `%` factors with full audit trails.
- **Swiss Tiered `Rappenrundung`:** Automatic CHF `0.05 / 0.10 / 0.50 / 1.00` unit rounding + `0.05 CHF` total & VAT rounding.
- **Full SIA 118 Condition Cascade:**
  `Importo Lordo → Ribasso % → Sconto % → Trattenuta di garanzia % (Garantierückbehalt) → Deduzione acconti CHF (ACO) → Imponibile → IVA CH (8.1% / 3.8% / 2.6% / 0%) → Totale Netto`.
- **4-Element Analytical Pricing (*Kalkulation*):** Manodopera (ore × tariffa + %), Materiali, Inventario/Macchine, Subappalti + Rischi & Utile → exact rounded CHF unit price.
- **Undoable Global Modifications:** Adjust unit prices `±%`, apply Rappenrundung, assign BKP codes or SIA 451 PriceType across an entire chapter or document — 100% reversible with 1-click Undo.

### 3. Full Construction Document Lifecycle & Site Accounting
- **1-Click Conversions:** `OF` (Offerta) → `CO` (Contratto) → `VC` (Verifica) → `SI #N` (Situazione progressiva) → `AC` (Acconto) → `FF` (Fattura Finale) + `FR` (Fattura a Regia).
- **Progressive Situations (*Stato Avanzamento*):** Tracks `Contratto`, `Precedente`, `Cumulato`, `Periodo`, `% avanzamento`, retention, previous ACO deductions, and generates official **27-digit Swiss Mod-10 QRR payment references**.
- **Regie / Daywork Reports (*Rapporti a Regia*):** Daily site entries (Manodopera / Macchine / Materiali / Terzi), sign-off workflow (`aperto → firmato → fatturato`), and 1-click aggregation into a `FR` invoice.
- **Multi-Bidder Offer Comparison (*Specchietto / Preisvergleich*):** Side-by-side bidder matrix with lowest-bidder ranking and configurable `±%` anomaly detection.
- **BKP / CCC Cost Control:** Budget vs Awarded vs Variations vs Billed vs Forecast tracking per BKP code.

### 4. Offline 2D PDF Plan Takeoff (`Planimetrie 2D PDF`)
- Open any local architectural PDF blueprint completely offline (`pdfjs-dist`).
- Calibrate real-world scale in 2 clicks (`px/m`).
- Measure **Segments (`m`)**, **Polylines (`m`)**, **Polygon Areas (`m²`)**, and **Counts (`pz`)**, persisted in SQLite and injected straight into any CPN position's Ausmass formulas in 1 click.

### 5. Swiss Standards & Exchange
- **Typst Swiss Modernist PDF + SIX Swiss QR-Bill (ISO 20022 v2.3):** Configurable Print Dialog (Executive Cover Sheet, Recapitulation, Conditions, Blank Tender mode, Short-Text mode, Situation Diff columns, Chapter filter, and A4 bottom `105 mm` SIX QR-Bill with `SPC 0200` payload & centered Swiss Cross SVG).
- **Bidirectional SIA 451 / IfA18 with Automatic CRB Hierarchy Hydration:** Import & export `.crbx`, `.e1s`, `.01s`, `.d451` with automatic reconstruction of all 5 upstream CRB chapter hierarchy levels (`000 → 100 → 110 → 111 → 111.100 → 111.110`), official CRB variable/option overlays (`VVLL`), Ausmass formulas, and 1-click **"Struttura CPN"** repair for already-imported documents.
- **Bidirectional GAEB DA XML 3.2:** Import & export `X81`, `X83`, `X84`, `X86`.
- **Swiss Accounting Connectors:** Direct export for **Banana Contabilità+** (`.tsv` UTF-8 BOM), **Abacus** (`AbaConnect .xml`), and **Bexio** (`.json` API v2).
- **Office Exports:** Native **Word (`.docx`)** and **Excel (`.xlsx`)** with live formulas.

---

## AI Agents in 1 Click (56 MCP Tools)

Metrika ships with a native, zero-dependency **`metrika-mcp`** server (JSON-RPC 2.0 over `stdio`) embedded right inside `Metrika.app/Contents/MacOS/metrika-mcp`.

Every AI action is logged in the transactional **`command_log`** table and can be inspected in the **Log Agente** tab or reversed immediately with **1-click Undo**.

Example prompts you can run straight from **ChatGPT Desktop, Claude Desktop, Antigravity, or Cursor**:
- *"Cerca nel CPN 2026 il capitolo 241 per acciaio d'armatura B500B diametro 12–16 e inseriscilo nell'offerta attiva con tutta la gerarchia CRB e quantità 4'500 kg a CHF 2.85/kg."*
- *"Applica uno sconto del 3%, trattenuta di garanzia 10% e IVA 8.1%, poi genera il PDF prezzato con frontespizio e polizza QR-Bill SIX."*
- *"Converti il contratto 001 nella Situazione #2, aggiorna le quantità eseguite al 60% e prepara l'export contabile per Banana+ e Abacus."*
- *"Confronta le 3 offerte ricevute per il progetto 002 ed evidenzia le posizioni anomale oltre ±25%."*

---

## Architecture

```mermaid
flowchart LR
    UI["Desktop App (Tauri v2 + React 19 + PDF.js)"] --> CORE
    CLI["Headless CLI (metrika)"] --> CORE
    MCP["AI MCP Server (56 JSON-RPC 2.0 Tools)"] --> CORE
    CORE["metrika-core (rust_decimal · SIA 451 · Formulas · Kalkulation)"] --> DB["metrika-db (Local SQLite WAL + FTS5)"]
    CORE --> IO["metrika-io (Typst PDF · SIX QR-Bill · CRBX · GAEB · Banana/Abacus/Bexio · DOCX/XLSX)"]
```

```text
metrika/
├── crates/
│   ├── metrika-core/   # Exact Decimal engine, SIA 451 PriceType/QtyType, formula parser, Rappenrundung, Kalkulation
│   ├── metrika-db/     # SQLite WAL + FTS5 schema V2, hierarchical CPN, lifecycle conversions, Situations, Regie, 2D Takeoff, Undo
│   ├── metrika-io/     # Typst PDF + SIX Swiss QR-Bill v2.3, SIA 451 / IfA18 CRBX, GAEB DA XML, Banana/Abacus/Bexio, DOCX, XLSX
│   ├── metrika-cli/    # Headless CLI (`metrika`)
│   └── metrika-mcp/    # JSON-RPC 2.0 MCP Server (56 tools for ChatGPT, Claude, Antigravity, Cursor)
├── apps/
│   └── desktop/        # Native Tauri v2 + React 19 + TypeScript desktop app (macOS arm64/x86_64, Windows, Linux)
├── scripts/
│   ├── package-macos.sh          # Public macOS .dmg & .pkg packager (aarch64 & x86_64)
│   └── package-linux-docker.sh   # Public Linux .deb & .AppImage builder via Docker/OrbStack
└── docs/
    └── ARCHITECTURE.md # Architecture overview
```

---

## CRB/CPN Data Boundary

- **Zero copyrighted CRB/CPN catalogs, zero proprietary vendor code, and zero private client data** exist in this repository or in any public release.
- Users purchase their official annual CRB/CPN/NPK/CAN licenses directly from **[webshop.crb.ch](https://webshop.crb.ch/)** and import `.crbx` files locally.
- All user databases remain strictly offline at `~/.local/share/metrika/metrika.db` (overridable via `METRIKA_DB_PATH`).

---

## Build From Source (Developers)

### Prerequisites
- **Rust** (`stable` + optionally `x86_64-apple-darwin` target for Intel macOS cross-compilation)
- **Node.js 20+**
- **Typst 0.15+** (for PDF compilation)

### 1. Test & Build Core + CLI + MCP Server
```bash
cargo test --workspace
cargo build --release --workspace
```

### 2. Run or Package the Desktop App
```bash
cd apps/desktop
npm install

# Live development mode
npm run tauri dev

# Apple Silicon macOS release (.app + .dmg + .pkg)
npx tauri build --bundles app
../../scripts/package-macos.sh --arch aarch64

# Intel Mac (x86_64, minOS 11.0) release (.app + .dmg + .pkg)
export MACOSX_DEPLOYMENT_TARGET=11.0
cargo build --release --target x86_64-apple-darwin -p metrika-cli -p metrika-mcp --manifest-path ../../Cargo.toml
npx tauri build --target x86_64-apple-darwin --bundles app
../../scripts/package-macos.sh --arch x86_64
```

### 3. Manual AI / MCP Configuration (if not using the in-app 1-click button)

**ChatGPT Desktop & OpenAI Codex (`~/.codex/config.toml`):**
```toml
[mcp_servers.metrika]
command = "/Applications/Metrika.app/Contents/MacOS/metrika-mcp"
args = []
```

**Antigravity / Claude Desktop / Claude Code / Cursor (JSON):**
```json
{
  "mcpServers": {
    "metrika": {
      "command": "/Applications/Metrika.app/Contents/MacOS/metrika-mcp",
      "args": []
    }
  }
}
```

---

## License

Dual-licensed under **AGPL-3.0-only** for open-source use, or an **Exatoshi AG Commercial License** for proprietary enterprise distribution and custom integrations. See [COMMERCIAL_LICENSE.md](COMMERCIAL_LICENSE.md).

<div align="center">
  <sub>Crafted with Swiss precision by <strong>Exatoshi AG</strong> · Switzerland</sub>
</div>
