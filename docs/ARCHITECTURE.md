# Metrika architecture

Metrika is a local-first desktop suite for Swiss construction estimates, offers, progress claims and invoices.

## Layout

| Part | Role |
|---|---|
| `crates/metrika-core` | Domain model, exact decimal maths, measurement formulas, price analysis, SIA 118 conditions, Swiss rounding |
| `crates/metrika-db` | SQLite (WAL + FTS5) storage, schema, document life cycle, progress claims, daywork, command log and undo |
| `crates/metrika-io` | SIA 451 / IfA18, GAEB DA XML, PDF (Typst) with SIX QR-bill, Word, Excel, accounting exports |
| `crates/metrika-cli` | Command line (`metrika`) |
| `crates/metrika-mcp` | MCP server for AI agents (JSON-RPC 2.0 over stdio) |
| `apps/desktop` | Desktop app (Tauri v2, React 19, TypeScript) |

The desktop app, the command line and the MCP server share the same Rust crates, so a rule is written once.

## Data

- The database lives on the user's computer: `~/.local/share/metrika/metrika.db` (override with `METRIKA_DB_PATH`).
- Every write is recorded in `command_log`, so changes made by a person or by an AI agent can be reviewed and undone.
- The repository contains no CRB/NPK/CAN catalogue and no customer data. Users import the `.crbx` files they bought at [webshop.crb.ch](https://webshop.crb.ch/). Tests use invented data.

## Languages

The interface is available in Italian, German, French and English (`apps/desktop/src/tr.ts`, `apps/desktop/src/i18n.ts`). Export labels follow the language of the document (`crates/metrika-io/src/l10n.rs`).

## Checks

```bash
cargo test --workspace
cd apps/desktop && npm ci && npm run build
```
