import { tr, trErr } from '../tr';
import React, { useEffect, useState } from 'react';
import { invoke } from '@tauri-apps/api/core';
import {
  BookOpen,
  CheckCircle2,
  Cpu,
  Database,
  Download,
  ExternalLink,
  FolderOpen,
  HardDrive,
  RefreshCw,
  ShieldCheck,
  ShoppingBag,
  Sparkles,
  Upload,
  X,
} from 'lucide-react';
import type { DbStats } from '../types';

export interface DbPackExportResult {
  output_path: string;
  mode: string;
  raw_bytes: number;
  compressed_bytes: number;
  elapsed_ms: number;
}

export interface DbPackImportResult {
  stats: DbStats;
  backup_path: string | null;
  elapsed_ms: number;
}

export interface McpClientInfo {
  id: string;
  name: string;
  config_path: string;
  detected: boolean;
  configured: boolean;
  current_command: string | null;
}

export interface McpSetupStatus {
  mcp_binary_path: string;
  mcp_binary_exists: boolean;
  db_path: string;
  clients: McpClientInfo[];
}

function fmtMb(bytes: number): string {
  return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
}

export const SetupCenterModal: React.FC<{
  open: boolean;
  initialTab?: 'start' | 'backup' | 'mcp';
  stats: DbStats | null;
  isFirstRun?: boolean;
  onClose: () => void;
  onOpenStore?: () => void;
  onOpenCrbWizard: () => void;
  onSeedDemo: () => Promise<void>;
  onDbReplaced: () => Promise<void>;
  onNotify: (msg: string, isError?: boolean) => void;
}> = ({
  open,
  initialTab = 'start',
  stats,
  isFirstRun = false,
  onClose,
  onOpenStore,
  onOpenCrbWizard,
  onSeedDemo,
  onDbReplaced,
  onNotify,
}) => {
  const [tab, setTab] = useState<'start' | 'backup' | 'mcp'>(initialTab);
  const [busy, setBusy] = useState<string | null>(null);
  const [mcpStatus, setMcpStatus] = useState<McpSetupStatus | null>(null);
  const [lastExport, setLastExport] = useState<DbPackExportResult | null>(null);

  useEffect(() => {
    if (open) {
      setTab(initialTab);
      invoke<McpSetupStatus>('get_mcp_install_status')
        .then(setMcpStatus)
        .catch(() => {});
    }
  }, [open, initialTab]);

  if (!open) return null;

  const handleImportPack = async () => {
    try {
      const picked = await invoke<string | null>('pick_local_file', {
        prompt: tr('Scegli un pacchetto database Metrika (.metrikadb o .db)'),
        extensions: ['metrikadb', 'db', 'sqlite'],
      });
      if (!picked) return;
      setBusy('import');
      const res = await invoke<DbPackImportResult>('import_metrika_db_pack', {
        filePath: picked,
      });
      await onDbReplaced();
      onNotify(
        tr('Database installato in {0} ms ({1} cap. CPN · {2}k posizioni){3}', res.elapsed_ms, res.stats.cpn_chapters_installed, (res.stats.cpn_positions_indexed / 1000).toFixed(0), res.backup_path ? ' ' + tr('· backup precedente salvato') : '')
      );
      onClose();
    } catch (e) {
      onNotify(trErr(e), true);
    } finally {
      setBusy(null);
    }
  };

  const handleExportPack = async (mode: 'full' | 'catalog_only') => {
    setBusy(`export_${mode}`);
    try {
      const res = await invoke<DbPackExportResult>('export_metrika_db_pack', {
        mode,
        outputPath: null,
      });
      setLastExport(res);
      onNotify(
        tr('Pacchetto {0} esportato ({1}, {2} ms) → {3}', mode === 'catalog_only' ? tr('Solo Catalogo CPN') : tr('Completo'), fmtMb(res.compressed_bytes), res.elapsed_ms, res.output_path)
      );
    } catch (e) {
      onNotify(trErr(e), true);
    } finally {
      setBusy(null);
    }
  };

  const handleInstallMcp = async (targets: string[]) => {
    setBusy('mcp');
    try {
      const st = await invoke<McpSetupStatus>('install_mcp_clients', { targets });
      setMcpStatus(st);
      onNotify(tr('Server MCP Metrika (60 tool) configurato automaticamente!'));
    } catch (e) {
      onNotify(trErr(e), true);
    } finally {
      setBusy(null);
    }
  };

  const openWebshop = async () => {
    try {
      await invoke('open_external_url', { url: 'https://webshop.crb.ch/' });
    } catch (e) {
      onNotify(trErr(e), true);
    }
  };

  return (
    <div className="modal-backdrop" onClick={(e) => e.target === e.currentTarget && onClose()}>
      <div className="modal-card" style={{ maxWidth: 680 }}>
        <div className="modal-head">
          <span style={{ display: 'flex', alignItems: 'center', gap: 8 }}>
            <Database size={16} className="ic-blue" />
            {isFirstRun
              ? tr('Benvenuto in Metrika — Configurazione Zero-Friction')
              : tr('Centro Setup, Database (.metrikadb) & Agenti AI (MCP)')}
          </span>
          <button type="button" className="btn-icon" onClick={onClose}>
            <X size={15} />
          </button>
        </div>

        <div className="setup-tabs">
          <button
            type="button"
            className={`setup-tab ${tab === 'start' ? 'active' : ''}`}
            onClick={() => setTab('start')}
          >
            <Sparkles size={13} className="ic-amber" />{' '}{tr('Avvio Rapido & CRB')}
          </button>
          <button
            type="button"
            className={`setup-tab ${tab === 'backup' ? 'active' : ''}`}
            onClick={() => setTab('backup')}
          >
            <HardDrive size={13} className="ic-emerald" />{' '}{tr('Pacchetti DB (.metrikadb)')}
          </button>
          <button
            type="button"
            className={`setup-tab ${tab === 'mcp' ? 'active' : ''}`}
            onClick={() => setTab('mcp')}
          >
            <Cpu size={13} className="ic-purple" />{' '}{tr('Agenti AI & MCP (1-Clic)')}
          </button>
        </div>

        <div className="modal-body" style={{ gap: 12 }}>
          {/* Live DB status banner */}
          <div className="setup-status-strip">
            <div style={{ display: 'flex', alignItems: 'center', gap: 8, minWidth: 0 }}>
              <ShieldCheck size={16} className={stats && stats.cpn_positions_indexed > 0 ? 'ic-emerald' : 'ic-amber'} />
              <div style={{ minWidth: 0 }}>
                <div style={{ fontWeight: 700, fontSize: 12 }}>
                  {stats && stats.cpn_positions_indexed > 0
                    ? tr('Database pronto · {0} capitoli CPN ({1} posizioni FTS5) · {2} documenti', stats.cpn_chapters_installed, stats.cpn_positions_indexed.toLocaleString('de-CH'), stats.documents)
                    : tr('Nessun catalogo CPN installato — scegli come iniziare qui sotto')}
                </div>
                <div className="mono" style={{ fontSize: 10.5, color: 'var(--text-muted)', overflow: 'hidden', textOverflow: 'ellipsis', whiteSpace: 'nowrap' }}>
                  {stats?.db_path || mcpStatus?.db_path || '~/.local/share/metrika/metrika.db'}
                </div>
              </div>
            </div>
          </div>

          {tab === 'start' && (
            <div className="setup-cards">
              {onOpenStore && (
                <div className="setup-option-card" style={{ borderColor: 'var(--ok-green)' }}>
                  <div className="setup-option-icon" style={{ background: 'var(--ok-bg)' }}>
                    <ShoppingBag size={20} className="ic-emerald" />
                  </div>
                  <div style={{ flex: 1, minWidth: 0 }}>
                    <div style={{ fontWeight: 700, fontSize: 13 }}>
                      {tr('0. Store DB Metrika — OpenCatalog CH (Gratis & Pro in 1 clic)')}
                    </div>
                    <div style={{ fontSize: 11.8, color: 'var(--text-secondary)', marginTop: 2 }}>
                      {tr('Installa subito il catalogo svizzero 100% originale Exatoshi AG (IT/DE/FR/EN, fasce prezzi per cantone e Kalkulation automatica 4 elementi) o acquista i pack Pro con Stripe a 0 friction.')}
                    </div>
                    <div style={{ display: 'flex', gap: 8, marginTop: 8, flexWrap: 'wrap' }}>
                      <button
                        type="button"
                        className="btn btn-primary btn-sm"
                        onClick={() => {
                          onClose();
                          onOpenStore();
                        }}
                      >
                        <ShoppingBag size={12} />{' '}{tr('Apri Store DB Metrika')}
                      </button>
                    </div>
                  </div>
                </div>
              )}
              <div className="setup-option-card">
                <div className="setup-option-icon" style={{ background: 'var(--ic-blue-bg)' }}>
                  <BookOpen size={20} className="ic-blue" />
                </div>
                <div style={{ flex: 1, minWidth: 0 }}>
                  <div style={{ fontWeight: 700, fontSize: 13 }}>
                    {tr('1. Importa il tuo Catalogo Ufficiale CRB (.crbx / .e1s)')}
                  </div>
                  <div style={{ fontSize: 11.8, color: 'var(--text-secondary)', marginTop: 2 }}>
                    {tr('Acquista i capitoli annuali ufficiali su CRB Webshop e trascina o scegli il file')}{' '}<code>.crbx</code>{tr(': indicizzazione locale FTS5 immediata, 100% offline.')}
                  </div>
                  <div style={{ display: 'flex', gap: 8, marginTop: 8, flexWrap: 'wrap' }}>
                    <button
                      type="button"
                      className="btn btn-primary btn-sm"
                      onClick={() => {
                        onClose();
                        onOpenCrbWizard();
                      }}
                    >
                      <Upload size={12} />{' '}{tr('Importa Catalogo CRB (.crbx)')}
                    </button>
                    <button type="button" className="btn btn-sm" onClick={openWebshop}>
                      <ExternalLink size={12} />{' '}{tr('Apri webshop.crb.ch')}
                    </button>
                  </div>
                </div>
              </div>

              <div className="setup-option-card">
                <div className="setup-option-icon" style={{ background: 'var(--ic-emerald-bg)' }}>
                  <Database size={20} className="ic-emerald" />
                </div>
                <div style={{ flex: 1, minWidth: 0 }}>
                  <div style={{ fontWeight: 700, fontSize: 13 }}>
                    {tr('2. Installa un Pacchetto DB Metrika (.metrikadb o .db)')}
                  </div>
                  <div style={{ fontSize: 11.8, color: 'var(--text-secondary)', marginTop: 2 }}>
                    {tr('Hai già un backup')}{' '}<code>.metrikadb</code>{' '}{tr('esportato da un altro computer o dall\'ufficio? Un clic (o trascinalo sulla finestra) per installarlo con backup automatico di sicurezza.')}
                  </div>
                  <div style={{ display: 'flex', gap: 8, marginTop: 8 }}>
                    <button
                      type="button"
                      className="btn btn-sm"
                      disabled={busy !== null}
                      onClick={handleImportPack}
                    >
                      <FolderOpen size={12} className="ic-emerald" />{' '}
                      {busy === 'import' ? tr('Verifica & Installazione…') : tr('Scegli file .metrikadb / .db')}
                    </button>
                  </div>
                </div>
              </div>

              <div className="setup-option-card">
                <div className="setup-option-icon" style={{ background: 'var(--ic-amber-bg)' }}>
                  <Sparkles size={20} className="ic-amber" />
                </div>
                <div style={{ flex: 1, minWidth: 0 }}>
                  <div style={{ fontWeight: 700, fontSize: 13 }}>
                    {tr('3. Prova subito con Progetto Demo Open-Source Svizzero')}
                  </div>
                  <div style={{ fontSize: 11.8, color: 'var(--text-secondary)', marginTop: 2 }}>
                    {tr('Carica un progetto dimostrativo 100% open-source (offerta SIA 451, formule Ausmass, cascata SIA 118, QR-Bill SIX) per testare subito tutte le funzioni.')}
                  </div>
                  <div style={{ display: 'flex', gap: 8, marginTop: 8 }}>
                    <button
                      type="button"
                      className="btn btn-sm"
                      disabled={busy !== null}
                      onClick={async () => {
                        setBusy('demo');
                        try {
                          await onSeedDemo();
                          onClose();
                        } finally {
                          setBusy(null);
                        }
                      }}
                    >
                      <Sparkles size={12} className="ic-amber" />{' '}
                      {busy === 'demo' ? tr('Caricamento…') : tr('Carica Progetto Demo')}
                    </button>
                  </div>
                </div>
              </div>
            </div>
          )}

          {tab === 'backup' && (
            <div className="setup-cards">
              <div style={{ fontSize: 12, color: 'var(--text-secondary)', lineHeight: 1.45 }}>
                {tr('I pacchetti')}{' '}<strong className="mono">.metrikadb</strong>{' '}{tr('sono snapshot SQLite compressi (circa')}{' '}<strong>{tr('5× più piccoli')}</strong>{tr(') con controllo integrità automatico: perfetti per AirDrop, USB o trasferimento tra casa e ufficio.')}
              </div>

              <div className="grid-2">
                <div className="card card-pad" style={{ display: 'flex', flexDirection: 'column', gap: 8 }}>
                  <div style={{ fontWeight: 700, fontSize: 12.5 }}>{tr('Backup Completo (CPN + Progetti)')}</div>
                  <div style={{ fontSize: 11.5, color: 'var(--text-muted)', flex: 1 }}>
                    {tr('Include catalogo CPN, tutti i progetti, offerte, situazioni, anagrafiche e profilo aziendale.')}
                  </div>
                  <button
                    type="button"
                    className="btn btn-primary btn-sm"
                    disabled={busy !== null}
                    onClick={() => handleExportPack('full')}
                  >
                    <Download size={13} />{' '}
                    {busy === 'export_full' ? tr('Compressione in corso…') : tr('Esporta Backup Completo')}
                  </button>
                </div>

                <div className="card card-pad" style={{ display: 'flex', flexDirection: 'column', gap: 8 }}>
                  <div style={{ fontWeight: 700, fontSize: 12.5 }}>{tr('Solo Catalogo CPN/BKP (Pulito)')}</div>
                  <div style={{ fontSize: 11.5, color: 'var(--text-muted)', flex: 1 }}>
                    {tr('Esporta solo i cataloghi CPN e codici BKP, rimuovendo progetti privati, clienti e anagrafiche.')}
                  </div>
                  <button
                    type="button"
                    className="btn btn-sm"
                    disabled={busy !== null}
                    onClick={() => handleExportPack('catalog_only')}
                  >
                    <Download size={13} className="ic-blue" />{' '}
                    {busy === 'export_catalog_only' ? tr('Creazione pacchetto…') : tr('Esporta Solo Catalogo CPN')}
                  </button>
                </div>
              </div>

              {lastExport && (
                <div className="card card-pad" style={{ background: 'var(--ok-bg)', borderColor: 'var(--ok-green)', fontSize: 11.8 }}>
                  <strong>{tr('Ultimo export completato:')}</strong> {fmtMb(lastExport.raw_bytes)} →{' '}
                  <strong>{fmtMb(lastExport.compressed_bytes)}</strong> ({lastExport.elapsed_ms} ms)
                  <div className="mono" style={{ fontSize: 10.8, marginTop: 3, wordBreak: 'break-all' }}>
                    {lastExport.output_path}
                  </div>
                </div>
              )}

              <div className="card card-pad" style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', gap: 10, flexWrap: 'wrap' }}>
                <div>
                  <div style={{ fontWeight: 700, fontSize: 12.5 }}>{tr('Ripristina / Installa un .metrikadb o .db')}</div>
                  <div style={{ fontSize: 11.5, color: 'var(--text-muted)' }}>
                    {tr('Verifica integrità SQLite + crea prima un backup automatico in')}{' '}<code>~/.local/share/metrika/backups/</code>.
                  </div>
                </div>
                <button
                  type="button"
                  className="btn btn-sm"
                  disabled={busy !== null}
                  onClick={handleImportPack}
                >
                  <Upload size={13} className="ic-emerald" />{' '}
                  {busy === 'import' ? tr('Installazione…') : tr('Scegli & Installa')}
                </button>
              </div>
            </div>
          )}

          {tab === 'mcp' && (
            <div className="setup-cards">
              <div style={{ fontSize: 12, color: 'var(--text-secondary)', lineHeight: 1.45 }}>
                {tr('Collega con')}{' '}<strong>{tr('1 clic')}</strong>{' '}{tr('il server locale')}{' '}<strong>{tr('Metrika MCP (60 tool JSON-RPC 2.0)')}</strong> {tr('a#mcp')} <strong>{tr('Antigravity, ChatGPT Desktop & Codex, Claude Desktop, Claude Code e Cursor')}</strong>{' '}{tr('per creare offerte, cercare nel CPN 2026 e generare PDF + QR-Bill in autonomia.')}{' '}<em>{tr('(Dopo il collegamento, riavvia ChatGPT/Claude per attivare i 60 tool.)')}</em>
              </div>

              <div className="card card-pad" style={{ background: 'var(--bg-canvas)', fontSize: 11.5 }}>
                <div style={{ fontWeight: 700, marginBottom: 2 }}>{tr('Binario MCP integrato in Metrika.app')}</div>
                <div className="mono" style={{ fontSize: 11, color: mcpStatus?.mcp_binary_exists ? 'var(--ok-green)' : 'var(--reserve-red)', wordBreak: 'break-all' }}>
                  {mcpStatus?.mcp_binary_path || tr('Ricerca binario…')}{' '}
                  {mcpStatus ? (mcpStatus.mcp_binary_exists ? tr('✓ pronto') : tr('✗ non trovato')) : ''}
                </div>
              </div>

              <div style={{ display: 'flex', flexDirection: 'column', gap: 6 }}>
                {(mcpStatus?.clients || []).map((c) => (
                  <div
                    key={c.id}
                    className="card card-pad"
                    style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', gap: 10 }}
                  >
                    <div style={{ minWidth: 0 }}>
                      <div style={{ fontWeight: 700, fontSize: 12.5, display: 'flex', alignItems: 'center', gap: 6 }}>
                        {c.name}
                        {c.configured ? (
                          <span className="tag-ok">
                            <CheckCircle2 size={10} style={{ verticalAlign: -1, marginRight: 3 }} />
                            {tr('Connesso')}
                          </span>
                        ) : c.detected ? (
                          <span className="status-pill status-inviato">{tr('Rilevato')}</span>
                        ) : (
                          <span className="status-pill status-bozza">{tr('Non rilevato')}</span>
                        )}
                      </div>
                      <div className="mono" style={{ fontSize: 10.5, color: 'var(--text-muted)', marginTop: 2, wordBreak: 'break-all' }}>
                        {c.config_path}
                      </div>
                    </div>
                    <button
                      type="button"
                      className={`btn btn-sm ${c.configured ? '' : 'btn-primary'}`}
                      disabled={busy !== null || !mcpStatus?.mcp_binary_exists}
                      onClick={() => handleInstallMcp([c.id])}
                    >
                      {c.configured ? tr('Aggiorna') : tr('Collega 1-Clic')}
                    </button>
                  </div>
                ))}
              </div>

              <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', paddingTop: 4 }}>
                <button
                  type="button"
                  className="btn btn-sm"
                  onClick={() =>
                    invoke<McpSetupStatus>('get_mcp_install_status')
                      .then(setMcpStatus)
                      .catch(() => {})
                  }
                >
                  <RefreshCw size={12} />{' '}{tr('Ricontrolla')}
                </button>
                <button
                  type="button"
                  className="btn btn-primary btn-sm"
                  disabled={busy !== null || !mcpStatus?.mcp_binary_exists}
                  onClick={() =>
                    handleInstallMcp(
                      (mcpStatus?.clients || [])
                        .filter((c) => c.detected || c.id === 'antigravity')
                        .map((c) => c.id)
                    )
                  }
                >
                  <Cpu size={13} />{' '}{tr('Configura tutti i client rilevati')}
                </button>
              </div>
            </div>
          )}
        </div>

        <div className="modal-foot">
          <span style={{ marginRight: 'auto', fontSize: 11, color: 'var(--text-muted)' }}>
            {tr('Suggerimento: puoi anche')}{' '}<strong>{tr('trascinare')}</strong>{' '}{tr('file .crbx, .metrikadb o GAEB sulla finestra!')}
          </span>
          <button type="button" className="btn btn-primary" onClick={onClose}>
            {tr('Chiudi')}
          </button>
        </div>
      </div>
    </div>
  );
};
