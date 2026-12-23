import { tr, trErr } from '../tr';
import React, { useEffect, useState } from 'react';
import { invoke } from '@tauri-apps/api/core';
import { BookOpen, CheckCircle2, ExternalLink, FileCode2, FolderOpen, Printer, Sliders, Upload, X } from 'lucide-react';
import {
  PRICE_TYPES,
  type DocumentSummary,
  type ExportResult,
  type FullDocument,
  type PdfPrintOptions,
} from '../types';

/* ==================== 1. PRINT DIALOG ==================== */

export const PrintDialogModal: React.FC<{
  open: boolean;
  fullDoc: FullDocument;
  onClose: () => void;
  onNotify: (msg: string, isError?: boolean) => void;
}> = ({ open, fullDoc, onClose, onNotify }) => {
  const isInvoice = ['SI', 'AC', 'FS', 'FA', 'FF', 'FR'].includes(fullDoc.document.doc_type);
  const isSit = ['SI', 'FF', 'VC'].includes(fullDoc.document.doc_type);

  const [opts, setOpts] = useState<PdfPrintOptions>({
    include_cover_sheet: true,
    include_recapitulation: true,
    include_positions: true,
    blank_tender_mode: false,
    include_measurements: true,
    include_diff_columns: isSit,
    short_text_mode: false,
    include_qr_bill: isInvoice,
    chapter_filter: [],
  });
  const [busy, setBusy] = useState(false);

  useEffect(() => {
    if (open) {
      setOpts((prev) => ({
        ...prev,
        include_diff_columns: isSit,
        include_qr_bill: isInvoice,
        chapter_filter: [],
      }));
    }
  }, [open, fullDoc.document.id, isInvoice, isSit]);

  if (!open) return null;

  const activeChs = Array.from(new Set(fullDoc.positions.map((p) => p.chapter_code))).sort(
    (a, b) => (parseInt(a, 10) || 9999) - (parseInt(b, 10) || 9999)
  );

  const toggleCh = (code: string) => {
    setOpts((prev) => ({
      ...prev,
      chapter_filter: prev.chapter_filter.includes(code)
        ? prev.chapter_filter.filter((c) => c !== code)
        : [...prev.chapter_filter, code],
    }));
  };

  const runPrint = async () => {
    setBusy(true);
    try {
      const res = await invoke<ExportResult>('export_pdf_advanced_cmd', {
        documentId: fullDoc.document.id,
        options: opts,
        openAfter: true,
      });
      onClose();
      onNotify(tr('PDF generato in {0} ms → {1}', res.elapsed_ms, res.output_path));
    } catch (e) {
      onNotify(trErr(e), true);
    } finally {
      setBusy(false);
    }
  };

  return (
    <div className="modal-backdrop" onClick={(e) => e.target === e.currentTarget && onClose()}>
      <div className="modal-card" style={{ maxWidth: 580 }}>
        <div className="modal-head">
          <span style={{ display: 'flex', alignItems: 'center', gap: 7 }}>
            <Printer size={16} />{' '}{tr('Opzioni di Stampa PDF —')}{' '}{fullDoc.document.doc_type} {fullDoc.document.number}
          </span>
          <button className="btn-icon" onClick={onClose}><X size={15} /></button>
        </div>

        <div className="modal-body">
          <div style={{ display: 'grid', gridTemplateColumns: '1fr 1fr', gap: 10 }}>
            <label style={{ display: 'flex', alignItems: 'center', gap: 8 }}>
              <input
                type="checkbox"
                checked={opts.include_cover_sheet}
                onChange={(e) => setOpts({ ...opts, include_cover_sheet: e.target.checked })}
              />
              {tr('Con Frontespizio (Committente / DL / Firma)')}
            </label>
            <label style={{ display: 'flex', alignItems: 'center', gap: 8 }}>
              <input
                type="checkbox"
                checked={opts.include_recapitulation}
                onChange={(e) => setOpts({ ...opts, include_recapitulation: e.target.checked })}
              />
              {tr('Con Ricapitolazione & Condizioni')}
            </label>
            <label style={{ display: 'flex', alignItems: 'center', gap: 8 }}>
              <input
                type="checkbox"
                checked={opts.include_positions}
                onChange={(e) => setOpts({ ...opts, include_positions: e.target.checked })}
              />
              {tr('Con Elenco Posizioni CPN')}
            </label>
            <label style={{ display: 'flex', alignItems: 'center', gap: 8 }}>
              <input
                type="checkbox"
                checked={opts.blank_tender_mode}
                onChange={(e) => setOpts({ ...opts, blank_tender_mode: e.target.checked })}
              />
              {tr('Stampa come Capitolato Vuoto (puntini)')}
            </label>
            <label style={{ display: 'flex', alignItems: 'center', gap: 8 }}>
              <input
                type="checkbox"
                checked={opts.include_measurements}
                onChange={(e) => setOpts({ ...opts, include_measurements: e.target.checked })}
              />
              {tr('Con Formule di Computo (Ausmass)')}
            </label>
            <label style={{ display: 'flex', alignItems: 'center', gap: 8 }}>
              <input
                type="checkbox"
                checked={opts.include_diff_columns}
                onChange={(e) => setOpts({ ...opts, include_diff_columns: e.target.checked })}
              />
              {tr('Con Colonne Differenze (Contratto / Eseguito)')}
            </label>
            <label style={{ display: 'flex', alignItems: 'center', gap: 8 }}>
              <input
                type="checkbox"
                checked={opts.short_text_mode}
                onChange={(e) => setOpts({ ...opts, short_text_mode: e.target.checked })}
              />
              {tr('Testo abbreviato CRB (prime 2 righe titoli)')}
            </label>
            <label style={{ display: 'flex', alignItems: 'center', gap: 8, fontWeight: 700, color: 'var(--accent)' }}>
              <input
                type="checkbox"
                checked={opts.include_qr_bill}
                onChange={(e) => setOpts({ ...opts, include_qr_bill: e.target.checked })}
              />
              {tr('Polizza QR-Bill Svizzera SIX (ISO 20022)')}
            </label>
          </div>

          {activeChs.length > 1 && (
            <div style={{ borderTop: '1px solid var(--border-subtle)', paddingTop: 10 }}>
              <div style={{ fontSize: 11.5, fontWeight: 600, marginBottom: 6 }}>
                {tr('Filtro capitoli (lascia tutti deselezionati per stampare tutto):')}
              </div>
              <div style={{ display: 'flex', flexWrap: 'wrap', gap: 6 }}>
                {activeChs.map((c) => (
                  <button
                    key={c}
                    type="button"
                    className={`pill mono ${opts.chapter_filter.includes(c) ? 'active' : ''}`}
                    onClick={() => toggleCh(c)}
                  >
                    {tr('Cap.')}{' '}{c}
                  </button>
                ))}
              </div>
            </div>
          )}
        </div>

        <div className="modal-foot">
          <button className="btn" onClick={onClose}>{tr('Annulla')}</button>
          <button className="btn btn-primary" disabled={busy} onClick={runPrint}>
            <Printer size={14} /> {busy ? tr('Compilazione Typst…') : tr('Genera e Apri PDF')}
          </button>
        </div>
      </div>
    </div>
  );
};

/* ==================== 2. GLOBAL MODIFICATIONS MODAL ==================== */

export const GlobalModifyModal: React.FC<{
  open: boolean;
  fullDoc: FullDocument;
  onClose: () => void;
  onDone: () => Promise<void>;
  onNotify: (msg: string, isError?: boolean) => void;
}> = ({ open, fullDoc, onClose, onDone, onNotify }) => {
  const [chapterFilter, setChapterFilter] = useState('');
  const [deltaPct, setDeltaPct] = useState('');
  const [roundSwiss, setRoundSwiss] = useState(true);
  const [setBkp, setSetBkp] = useState('');
  const [setPt, setSetPt] = useState('');

  if (!open) return null;

  const activeChs = Array.from(new Set(fullDoc.positions.map((p) => p.chapter_code))).sort();

  const apply = async (e: React.FormEvent) => {
    e.preventDefault();
    try {
      const res = await invoke<{ affected_count: number }>('global_modify_document', {
        documentId: fullDoc.document.id,
        chapterFilter: chapterFilter || null,
        priceDeltaPct: deltaPct.trim() || null,
        applySwissRounding: roundSwiss,
        setBkp: setBkp.trim() || null,
        setPriceType: setPt || null,
      });
      await onDone();
      onClose();
      onNotify(tr('Modifiche globali applicate a {0} posizioni (annullabile con 1 clic Undo)', res.affected_count));
    } catch (err) {
      onNotify(trErr(err), true);
    }
  };

  return (
    <div className="modal-backdrop" onClick={(e) => e.target === e.currentTarget && onClose()}>
      <form className="modal-card" onSubmit={apply}>
        <div className="modal-head">
          <span style={{ display: 'flex', alignItems: 'center', gap: 7 }}>
            <Sliders size={16} />{' '}{tr('Modifiche Globali Documento')}
          </span>
          <button type="button" className="btn-icon" onClick={onClose}><X size={15} /></button>
        </div>
        <div className="modal-body">
          <div className="field">
            <label>{tr('Ambito applicazione')}</label>
            <select className="select" value={chapterFilter} onChange={(e) => setChapterFilter(e.target.value)}>
              <option value="">{tr('Tutto il documento')}</option>
              {activeChs.map((c) => (
                <option key={c} value={c}>{tr('Solo Capitolo')}{' '}{c}</option>
              ))}
            </select>
          </div>
          <div className="grid-2">
            <div className="field">
              <label>{tr('Variazione Prezzi Unitari (%)')}</label>
              <input className="input mono" value={deltaPct} onChange={(e) => setDeltaPct(e.target.value)} placeholder={tr('es. +5 oppure -3.5')} />
            </div>
            <div className="field">
              <label>{tr('Assegna codice BKP/CCC')}</label>
              <input className="input mono" value={setBkp} onChange={(e) => setSetBkp(e.target.value)} placeholder={tr('es. 211')} />
            </div>
          </div>
          <div className="field">
            <label>{tr('Assegna Tipo Prezzo SIA 451 (opzionale)')}</label>
            <select className="select" value={setPt} onChange={(e) => setSetPt(e.target.value)}>
              <option value="">{tr('— Mantieni invariato —')}</option>
              {PRICE_TYPES.map((pt) => (
                <option key={pt.code} value={pt.code}>{tr(pt.label)}</option>
              ))}
            </select>
          </div>
          <label style={{ display: 'flex', alignItems: 'center', gap: 8 }}>
            <input type="checkbox" checked={roundSwiss} onChange={(e) => setRoundSwiss(e.target.checked)} />
            {tr('Applica arrotondamento svizzero a scaglioni (Rappenrundung)')}
          </label>
        </div>
        <div className="modal-foot">
          <button type="button" className="btn" onClick={onClose}>{tr('Annulla')}</button>
          <button type="submit" className="btn btn-primary">{tr('Applica Modifiche Globali')}</button>
        </div>
      </form>
    </div>
  );
};

/* ==================== 3. GUIDED OFFICIAL CRB / IfA18 CATALOG IMPORT WIZARD ==================== */

export const CrbLicenseWizardModal: React.FC<{
  open: boolean;
  initialPath?: string;
  onClose: () => void;
  onImported: () => Promise<void>;
  onNotify: (msg: string, isError?: boolean) => void;
}> = ({ open, initialPath, onClose, onImported, onNotify }) => {
  const [filePath, setFilePath] = useState(initialPath || '');
  const [language, setLanguage] = useState('it');
  const [versionYear, setVersionYear] = useState('2026');
  const [busy, setBusy] = useState(false);

  useEffect(() => {
    if (open && initialPath) {
      setFilePath(initialPath);
    }
  }, [open, initialPath]);

  if (!open) return null;

  const browseFile = async () => {
    try {
      const picked = await invoke<string | null>('pick_local_file', {
        prompt: tr('Scegli catalogo CRB / IfA18 (.crbx, .e1s, .01s)'),
        extensions: ['crbx', 'e1s', '01s'],
      });
      if (picked) setFilePath(picked);
    } catch (e) {
      onNotify(trErr(e), true);
    }
  };

  const runImport = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!filePath.trim()) return;
    setBusy(true);
    try {
      const rep = await invoke<{
        chapters_added: number;
        chapters_updated: number;
        positions_indexed: number;
        positions_skipped: number;
      }>('import_crbx_catalog_cmd', {
        filePath: filePath.trim(),
        language,
        versionYear: parseInt(versionYear, 10) || 2026,
      });
      await onImported();
      onClose();
      onNotify(
        tr('Catalogo CRB aggiornato: +{0} cap. nuovi ({1} agg.), +{2} posizioni indicizzate FTS5', rep.chapters_added, rep.chapters_updated, rep.positions_indexed)
      );
    } catch (err) {
      onNotify(trErr(err), true);
    } finally {
      setBusy(false);
    }
  };

  return (
    <div className="modal-backdrop" onClick={(e) => e.target === e.currentTarget && onClose()}>
      <form className="modal-card" style={{ maxWidth: 600 }} onSubmit={runImport}>
        <div className="modal-head">
          <span style={{ display: 'flex', alignItems: 'center', gap: 7 }}>
            <BookOpen size={16} />{' '}{tr('Importazione Guidata Catalogo / Licenza CRB (.crbx)')}
          </span>
          <button type="button" className="btn-icon" onClick={onClose}><X size={15} /></button>
        </div>

        <div className="modal-body">
          <div className="card card-pad" style={{ background: 'var(--bg-canvas)', fontSize: 12, lineHeight: 1.5 }}>
            <div style={{ fontWeight: 700, marginBottom: 4, display: 'flex', alignItems: 'center', gap: 6 }}>
              <CheckCircle2 size={14} color="var(--ok-green)" />{' '}{tr('Licenze ufficiali CRB/CPN')}
            </div>
            <div>
              {tr('1. Acquista i tuoi capitoli annuali CPN/NPK/CAN ufficiali sul portale')}{' '}
              <button
                type="button"
                className="btn btn-sm"
                style={{ padding: '1px 6px', fontSize: 11, verticalAlign: 'baseline' }}
                onClick={() => invoke('open_external_url', { url: 'https://webshop.crb.ch/' }).catch(() => {})}
              >
                webshop.crb.ch <ExternalLink size={10} />
              </button>{' '}
              {tr('(formato IfA18')}{' '}<code className="mono">.crbx</code>{' '}{tr('o SIA 451')}{' '}<code className="mono">.e1s/.01s</code>).<br />
              {tr('2. Scegli il file con')}{' '}<strong>{tr('Sfoglia…')}</strong>{' '}{tr('oppure trascinalo direttamente sulla finestra di Metrika: indicizzazione locale SQLite FTS5 (< 5 ms) automatica.')}<br />
              {tr('3. I tuoi cataloghi CRB restano')}{' '}<strong>{tr('100% privati e offline')}</strong>{' '}{tr('sul tuo computer (')}<code className="mono">~/.local/share/metrika/metrika.db</code>).
            </div>
          </div>

          <div className="field">
            <label>{tr('File CRB / IfA18 locale (.crbx, .e1s, .01s) *')}</label>
            <div style={{ display: 'flex', gap: 6 }}>
              <input
                className="input mono"
                required
                value={filePath}
                onChange={(e) => setFilePath(e.target.value)}
                placeholder={tr('Clicca Sfoglia… o trascina qui un file .crbx')}
              />
              <button type="button" className="btn btn-sm" onClick={browseFile}>
                <FolderOpen size={13} className="ic-amber" />{' '}{tr('Sfoglia…')}
              </button>
            </div>
          </div>

          <div className="grid-2">
            <div className="field">
              <label>{tr('Lingua catalogo CRB')}</label>
              <select className="select" value={language} onChange={(e) => setLanguage(e.target.value)}>
                <option value="it">Italiano (CPN — I)</option>
                <option value="de">Deutsch (NPK — D)</option>
                <option value="fr">Français (CAN — F)</option>
              </select>
            </div>
            <div className="field">
              <label>{tr('Anno versione CRB')}</label>
              <input className="input mono" value={versionYear} onChange={(e) => setVersionYear(e.target.value)} />
            </div>
          </div>
        </div>

        <div className="modal-foot">
          <button type="button" className="btn" onClick={onClose}>{tr('Annulla')}</button>
          <button type="submit" className="btn btn-primary" disabled={busy}>
            <Upload size={14} /> {busy ? tr('Indicizzazione FTS5…') : tr('Importa nel Catalogo Locale')}
          </button>
        </div>
      </form>
    </div>
  );
};

/* ==================== 4. GAEB DA XML IMPORT MODAL (X81 / X83 / X84 / X86) ==================== */

export const GaebImportModal: React.FC<{
  open: boolean;
  initialPath?: string;
  projectId: number | null;
  onClose: () => void;
  onImported: (doc: DocumentSummary) => Promise<void>;
  onNotify: (msg: string, isError?: boolean) => void;
}> = ({ open, initialPath, projectId, onClose, onImported, onNotify }) => {
  const [filePath, setFilePath] = useState(initialPath || '');
  const [busy, setBusy] = useState(false);

  useEffect(() => {
    if (open && initialPath) {
      setFilePath(initialPath);
    }
  }, [open, initialPath]);

  if (!open) return null;

  const browseGaeb = async () => {
    try {
      const picked = await invoke<string | null>('pick_local_file', {
        prompt: tr('Scegli file GAEB DA XML (.x81, .x83, .x84, .x86, .xml)'),
        extensions: ['x81', 'x83', 'x84', 'x86', 'xml'],
      });
      if (picked) setFilePath(picked);
    } catch (e) {
      onNotify(trErr(e), true);
    }
  };

  const run = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!projectId || !filePath.trim()) return;
    setBusy(true);
    try {
      const doc = await invoke<DocumentSummary>('import_gaeb_path', {
        projectId,
        filePath: filePath.trim(),
      });
      await onImported(doc);
      setFilePath('');
      onClose();
      onNotify(tr('Importato GAEB DA XML → {0} {1} ({2})', doc.doc_type, doc.number, doc.title));
    } catch (err) {
      onNotify(trErr(err), true);
    } finally {
      setBusy(false);
    }
  };

  return (
    <div className="modal-backdrop" onClick={(e) => e.target === e.currentTarget && onClose()}>
      <form className="modal-card" onSubmit={run}>
        <div className="modal-head">
          <span style={{ display: 'flex', alignItems: 'center', gap: 7 }}>
            <FileCode2 size={16} />{' '}{tr('Importa GAEB DA XML (X81 · X83 · X84 · X86)')}
          </span>
          <button type="button" className="btn-icon" onClick={onClose}><X size={15} /></button>
        </div>
        <div className="modal-body">
          <div className="field">
            <label>{tr('File GAEB XML locale (.x81, .x83, .x84, .x86, .xml) *')}</label>
            <div style={{ display: 'flex', gap: 6 }}>
              <input
                className="input mono"
                required
                value={filePath}
                onChange={(e) => setFilePath(e.target.value)}
                placeholder={tr('Clicca Sfoglia… o trascina qui un file .x83')}
              />
              <button type="button" className="btn btn-sm" onClick={browseGaeb}>
                <FolderOpen size={13} className="ic-purple" />{' '}{tr('Sfoglia…')}
              </button>
            </div>
          </div>
        </div>
        <div className="modal-foot">
          <button type="button" className="btn" onClick={onClose}>{tr('Annulla')}</button>
          <button type="submit" className="btn btn-primary" disabled={busy || !projectId}>
            <Upload size={14} /> {busy ? tr('Importazione…') : tr('Importa GAEB')}
          </button>
        </div>
      </form>
    </div>
  );
};
