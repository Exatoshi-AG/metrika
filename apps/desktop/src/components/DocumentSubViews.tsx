import { tr, trErr } from '../tr';
import React, { useEffect, useState } from 'react';
import { invoke } from '@tauri-apps/api/core';
import {
  ArrowRightCircle,
  CheckCircle2,
  ClipboardList,
  CreditCard,
  FileCheck,
  Plus,
  Printer,
  Save,
  Trash2,
  Wrench,
} from 'lucide-react';
import {
  formatChf,
  type Address,
  type CompanyProfile,
  type DocumentSummary,
  type FullDocument,
  type Project,
  type RegieReport,
  type SituationSummary,
} from '../types';
import { CrbDescription } from './CrbDescription';

/* ==================== 1. DOCUMENT HEADER & LIFECYCLE CONVERSION TAB ==================== */

export const DocumentHeaderTab: React.FC<{
  fullDoc: FullDocument;
  project: Project | null;
  addresses: Address[];
  onRefresh: () => Promise<void>;
  onOpenDoc: (docId: number) => void;
  onRequestDeleteDoc?: () => void;
  onNotify: (msg: string, isError?: boolean) => void;
}> = ({ fullDoc, project, addresses, onRefresh, onOpenDoc, onRequestDeleteDoc, onNotify }) => {
  const d = fullDoc.document;
  const [title, setTitle] = useState(d.title);
  const [number, setNumber] = useState(d.number);
  const [subject, setSubject] = useState(d.subject ?? '');
  const [status, setStatus] = useState(d.status);
  const [payDays, setPayDays] = useState(String(d.payment_days || 30));
  const [startText, setStartText] = useState(d.start_text ?? '');
  const [endText, setEndText] = useState(d.end_text ?? '');
  const [notes, setNotes] = useState(d.notes ?? '');

  // Project partner links
  const [clientId, setClientId] = useState<string>(project?.client_address_id ? String(project.client_address_id) : '');
  const [archId, setArchId] = useState<string>(project?.architect_address_id ? String(project.architect_address_id) : '');
  const [engId, setEngId] = useState<string>(project?.engineer_address_id ? String(project.engineer_address_id) : '');
  const [deadline, setDeadline] = useState(project?.deadline_offer ?? '');
  const [workStart, setWorkStart] = useState(project?.work_start ?? '');

  // Quick conversion
  const [convType, setConvType] = useState(d.doc_type === 'OF' ? 'CO' : d.doc_type === 'CO' ? 'SI' : 'SI');
  const [convNum, setConvNum] = useState(`${d.number}-N`);
  const [convRet, setConvRet] = useState('10');

  useEffect(() => {
    setTitle(d.title);
    setNumber(d.number);
    setSubject(d.subject ?? '');
    setStatus(d.status);
    setPayDays(String(d.payment_days || 30));
    setStartText(d.start_text ?? '');
    setEndText(d.end_text ?? '');
    setNotes(d.notes ?? '');
    const nextType = d.doc_type === 'OF' ? 'CO' : d.doc_type === 'CO' ? 'SI' : d.doc_type === 'SI' ? 'SI' : 'FF';
    setConvType(nextType);
    setConvNum(`${nextType}-${d.number.replace(/^[A-Z]+-/, '')}${nextType === 'SI' ? `-${d.situation_number + 1}` : ''}`);
  }, [d.id]);

  useEffect(() => {
    setClientId(project?.client_address_id ? String(project.client_address_id) : '');
    setArchId(project?.architect_address_id ? String(project.architect_address_id) : '');
    setEngId(project?.engineer_address_id ? String(project.engineer_address_id) : '');
    setDeadline(project?.deadline_offer ?? '');
    setWorkStart(project?.work_start ?? '');
  }, [project?.id]);

  const saveHeader = async () => {
    try {
      await invoke('update_document_header', {
        documentId: d.id,
        title,
        number,
        subject,
        status,
        paymentDays: parseInt(payDays, 10) || 30,
        dueDate: null,
        startText,
        endText,
        notes,
      });
      if (project) {
        await invoke('update_project_details', {
          projectId: project.id,
          name: null,
          description: null,
          street: null,
          postCode: null,
          place: null,
          clientAddressId: clientId ? Number(clientId) : null,
          architectAddressId: archId ? Number(archId) : null,
          engineerAddressId: engId ? Number(engId) : null,
          deadlineOffer: deadline || null,
          workStart: workStart || null,
          status: null,
        });
      }
      await onRefresh();
      onNotify(tr('Intestazione documento e partner di progetto salvati'));
    } catch (e) {
      onNotify(trErr(e), true);
    }
  };

  const runConvert = async () => {
    try {
      const created = await invoke<DocumentSummary>('convert_document', {
        sourceDocumentId: d.id,
        targetDocType: convType,
        newNumber: convNum,
        newTitle: null,
        retentionPct: convType === 'SI' ? convRet : '0',
      });
      await onRefresh();
      onOpenDoc(created.id);
      onNotify(tr('Creato {0} {1} (collegato a {2} {3})', created.doc_type, created.number, d.doc_type, d.number));
    } catch (e) {
      onNotify(trErr(e), true);
    }
  };

  return (
    <div className="page-pad">
      {/* Lifecycle Conversion Strip (OF -> CO -> VC -> SI -> FF) */}
      <div className="card card-pad" style={{ display: 'flex', flexDirection: 'column', gap: 10, borderColor: 'var(--accent)' }}>
        <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', flexWrap: 'wrap', gap: 8 }}>
          <div style={{ display: 'flex', alignItems: 'center', gap: 7 }}>
            <ArrowRightCircle size={16} color="var(--accent)" />
            <strong>{tr('Ciclo di Vita Documento (Conversione 1-Clic)')}</strong>
          </div>
          <span className="mono" style={{ fontSize: 11, color: 'var(--text-muted)' }}>
            {tr('OF Offerta → CO Conferma → VC Computo → SI Situazione → FF Fattura Finale')}
          </span>
        </div>
        <div className="form-row-fluid">
          <div className="field">
            <label>{tr('Converti in fase successiva')}</label>
            <select className="select" value={convType} onChange={(e) => setConvType(e.target.value)}>
              <option value="CO">{tr('CO — Conferma ordinazione / Contratto')}</option>
              <option value="VC">{tr('VC — Verbale di computo (Ausmass)')}</option>
              <option value="SI">{tr('SI — Situazione progressiva #')}{d.situation_number + 1}</option>
              <option value="AC">{tr('AC — Fattura d\'acconto')}</option>
              <option value="FF">{tr('FF — Fattura finale cumulata')}</option>
            </select>
          </div>
          <div className="field">
            <label>{tr('Nuovo numero doc.')}</label>
            <input className="input mono" value={convNum} onChange={(e) => setConvNum(e.target.value)} />
          </div>
          <div className="field">
            <label>{tr('Garanzia SIA 118 %')}</label>
            <input className="input mono" value={convRet} onChange={(e) => setConvRet(e.target.value)} disabled={convType !== 'SI'} />
          </div>
          <button className="btn btn-primary" onClick={runConvert}>
            <FileCheck size={14} />{' '}{tr('Converti documento')}
          </button>
        </div>
      </div>

      <div className="grid-2">
        <div className="card card-pad" style={{ display: 'flex', flexDirection: 'column', gap: 10 }}>
          <strong>{tr('Dati Documento (')}{d.doc_type} {d.number})</strong>
          <div className="grid-2">
            <div className="field">
              <label>{tr('Numero documento')}</label>
              <input className="input mono" value={number} onChange={(e) => setNumber(e.target.value)} />
            </div>
            <div className="field">
              <label>{tr('Titolo documento')}</label>
              <input className="input" value={title} onChange={(e) => setTitle(e.target.value)} />
            </div>
          </div>
          <div className="field">
            <label>{tr('Oggetto / Opera')}</label>
            <input className="input" value={subject} onChange={(e) => setSubject(e.target.value)} />
          </div>
          <div className="grid-2">
            <div className="field">
              <label>{tr('Stato')}</label>
              <select className="select" value={status} onChange={(e) => setStatus(e.target.value)}>
                <option value="bozza">{tr('Bozza')}</option>
                <option value="inviato">{tr('Inviato')}</option>
                <option value="deliberato">{tr('Deliberato')}</option>
                <option value="fatturato">{tr('Fatturato')}</option>
                <option value="pagato">{tr('Pagato')}</option>
              </select>
            </div>
            <div className="field">
              <label>{tr('Condizioni pagamento (giorni)')}</label>
              <input className="input mono" value={payDays} onChange={(e) => setPayDays(e.target.value)} />
            </div>
          </div>
          {d.qr_reference && (
            <div className="field">
              <label>{tr('Riferimento QR-Bill Svizzera (QRR Mod-10)')}</label>
              <input className="input mono" readOnly value={d.qr_reference} />
            </div>
          )}
          <div className="field">
            <label>{tr('Testo iniziale (Frontespizio)')}</label>
            <textarea className="textarea" style={{ minHeight: 62 }} value={startText} onChange={(e) => setStartText(e.target.value)} />
          </div>
          <div className="field">
            <label>{tr('Testo finale / Condizioni pagamento')}</label>
            <textarea className="textarea" style={{ minHeight: 62 }} value={endText} onChange={(e) => setEndText(e.target.value)} />
          </div>
        </div>

        <div className="card card-pad" style={{ display: 'flex', flexDirection: 'column', gap: 10 }}>
          <strong>{tr('Partner di Progetto (stampati su Frontespizio & QR-Bill)')}</strong>
          <div className="field">
            <label>{tr('Committente (Debitore QR-Bill)')}</label>
            <select className="select" value={clientId} onChange={(e) => setClientId(e.target.value)}>
              <option value="">{tr('— Seleziona da Anagrafiche —')}</option>
              {addresses.map((a) => (
                <option key={a.id} value={a.id}>{a.name} ({a.place || a.address_type})</option>
              ))}
            </select>
          </div>
          <div className="field">
            <label>{tr('Architetto / Direzione Lavori (DL)')}</label>
            <select className="select" value={archId} onChange={(e) => setArchId(e.target.value)}>
              <option value="">{tr('— Seleziona da Anagrafiche —')}</option>
              {addresses.map((a) => (
                <option key={a.id} value={a.id}>{a.name} ({a.place || a.address_type})</option>
              ))}
            </select>
          </div>
          <div className="field">
            <label>{tr('Ingegnere Civile')}</label>
            <select className="select" value={engId} onChange={(e) => setEngId(e.target.value)}>
              <option value="">{tr('— Seleziona da Anagrafiche —')}</option>
              {addresses.map((a) => (
                <option key={a.id} value={a.id}>{a.name} ({a.place || a.address_type})</option>
              ))}
            </select>
          </div>
          <div className="grid-2">
            <div className="field">
              <label>{tr('Termine inoltro offerta')}</label>
              <input className="input" value={deadline} onChange={(e) => setDeadline(e.target.value)} placeholder={tr('entro il 30 maggio 2026')} />
            </div>
            <div className="field">
              <label>{tr('Inizio lavori previsto')}</label>
              <input className="input" value={workStart} onChange={(e) => setWorkStart(e.target.value)} placeholder={tr('fine giugno 2026')} />
            </div>
          </div>
          <div className="field">
            <label>{tr('Note interne')}</label>
            <textarea className="textarea" style={{ minHeight: 70 }} value={notes} onChange={(e) => setNotes(e.target.value)} />
          </div>
          <div style={{ marginTop: 'auto', display: 'flex', justifyContent: 'space-between', alignItems: 'center', gap: 8 }}>
            {onRequestDeleteDoc ? (
              <button type="button" className="btn btn-danger btn-sm" onClick={onRequestDeleteDoc}>
                <Trash2 size={13} />{' '}{tr('Elimina documento')}
              </button>
            ) : <span />}
            <button className="btn btn-primary" onClick={saveHeader}>
              <Save size={14} />{' '}{tr('Salva Intestazione e Partner')}
            </button>
          </div>
        </div>
      </div>
    </div>
  );
};

/* ==================== 2. PROGRESSIVE SITUATION / FINAL INVOICE TAB ==================== */

export const SituationProgressTab: React.FC<{
  documentId: number;
  onRefresh: () => Promise<void>;
  onPrintWithQr: () => void;
  onNotify: (msg: string, isError?: boolean) => void;
}> = ({ documentId, onRefresh, onPrintWithQr, onNotify }) => {
  const [summary, setSummary] = useState<SituationSummary | null>(null);
  const [drafts, setDrafts] = useState<Record<number, string>>({});

  const load = async () => {
    try {
      setSummary(await invoke<SituationSummary>('get_situation_progress', { documentId }));
      setDrafts({});
    } catch (e) {
      onNotify(trErr(e), true);
    }
  };

  useEffect(() => {
    load();
  }, [documentId]);

  const commitQty = async (posId: number, val: string) => {
    try {
      await invoke('update_position', {
        positionId: posId,
        quantity: val,
        unitPrice: null,
        description: null,
        isReserve: null,
        bkpCode: null,
      });
      await onRefresh();
      await load();
    } catch (e) {
      onNotify(trErr(e), true);
    }
  };

  if (!summary) return <div className="page-pad">{tr('Caricamento stato avanzamento…')}</div>;
  const pctNum = Math.min(100, Math.max(0, parseFloat(summary.overall_progress_pct || '0')));

  return (
    <div className="page-pad">
      <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', flexWrap: 'wrap', gap: 10 }}>
        <div>
          <strong style={{ fontSize: 14 }}>
            {tr('Stato Avanzamento Lavori / Situazione')}{' '}{summary.situation_number > 0 ? `#${summary.situation_number}` : ''}
          </strong>
          <div style={{ fontSize: 11.5, color: 'var(--text-muted)' }}>
            {tr('Inserisci la quantità cumulata eseguita su ogni posizione: Metrika calcola incremento del periodo, trattenuta di garanzia SIA 118, deduzione acconti e netto da pagare su QR-Bill.')}
          </div>
        </div>
        <button className="btn btn-primary" onClick={onPrintWithQr}>
          <Printer size={14} />{' '}{tr('Stampa Situazione + QR-Bill SIX')}
        </button>
      </div>

      <div className="kpi-grid">
        <div className="card card-pad">
          <div className="metric-label">{tr('Contratto (Lordo)')}</div>
          <div className="mono metric-val">CHF {formatChf(summary.contract_gross_total)}</div>
        </div>
        <div className="card card-pad">
          <div className="metric-label">{tr('Eseguito Cumulato (')}{summary.overall_progress_pct}%)</div>
          <div className="mono metric-val">CHF {formatChf(summary.cumulative_gross_total)}</div>
          <div className="progress-track" style={{ marginTop: 6 }}>
            <div className="progress-fill" style={{ width: `${pctNum}%` }} />
          </div>
        </div>
        <div className="card card-pad">
          <div className="metric-label">{tr('Garanzia (')}{summary.retention_pct}%)</div>
          <div className="mono metric-val" style={{ color: 'var(--alt-amber)' }}>
            CHF {formatChf(summary.retention_chf)}
          </div>
        </div>
        <div className="card card-pad">
          <div className="metric-label">{tr('Deduzione Prec. (ACO)')}</div>
          <div className="mono metric-val" style={{ color: 'var(--reserve-red)' }}>
            -CHF {formatChf(summary.previous_billed_chf)}
          </div>
        </div>
        <div className="card card-pad" style={{ borderColor: 'var(--accent)' }}>
          <div className="metric-label">{tr('Netto da Pagare (IVA incl.)')}</div>
          <div className="mono metric-val net">CHF {formatChf(summary.net_payable_chf)}</div>
        </div>
      </div>

      <div className="card card-scroll">
        <table className="cpn-table">
          <thead>
            <tr>
              <th style={{ width: 92 }}>{tr('Pos.')}</th>
              <th>{tr('Descrizione')}</th>
              <th style={{ width: 52 }}>{tr('Un.')}</th>
              <th className="num" style={{ width: 90 }}>{tr('Contratto')}</th>
              <th className="num" style={{ width: 88 }}>{tr('Precedente')}</th>
              <th className="num" style={{ width: 98 }}>{tr('Cumulato (Edit)')}</th>
              <th className="num" style={{ width: 85 }}>{tr('Periodo')}</th>
              <th className="num" style={{ width: 64 }}>%</th>
              <th className="num" style={{ width: 90 }}>{tr('PU CHF')}</th>
              <th className="num" style={{ width: 112 }}>{tr('Imp. Cumulato')}</th>
            </tr>
          </thead>
          <tbody>
            {summary.lines.map((l) => (
              <tr key={l.position_id}>
                <td className="mono">{l.chapter_code}.{l.pos_number}</td>
                <td className="desc-cell">
                  <CrbDescription
                    raw={l.description}
                    posNumber={l.pos_number}
                    unit={l.unit}
                    shortMode
                    compact
                  />
                </td>
                <td className="mono">{l.unit ?? ''}</td>
                <td className="num mono">{formatChf(l.qty_contract)}</td>
                <td className="num mono" style={{ color: 'var(--text-muted)' }}>{formatChf(l.qty_previous)}</td>
                <td className="num">
                  <input
                    className="inline-num"
                    value={drafts[l.position_id] !== undefined ? drafts[l.position_id] : l.qty_cumulative}
                    onChange={(e) => setDrafts((p) => ({ ...p, [l.position_id]: e.target.value }))}
                    onBlur={(e) => commitQty(l.position_id, e.target.value)}
                    onKeyDown={(e) => {
                      if (e.key === 'Enter') (e.target as HTMLInputElement).blur();
                    }}
                  />
                </td>
                <td className="num mono" style={{ color: parseFloat(l.qty_period) >= 0 ? 'var(--ok-green)' : 'var(--reserve-red)' }}>
                  {parseFloat(l.qty_period) > 0 ? '+' : ''}{formatChf(l.qty_period)}
                </td>
                <td className="num mono" style={{ fontWeight: 700 }}>{l.progress_pct}%</td>
                <td className="num mono">{formatChf(l.unit_price)}</td>
                <td className="num mono" style={{ fontWeight: 700 }}>{formatChf(l.amount_cumulative)}</td>
              </tr>
            ))}
          </tbody>
        </table>
      </div>
    </div>
  );
};

/* ==================== 3. FULL SWISS CONDITIONS CASCADE TAB ==================== */

export const ConditionsTab: React.FC<{
  fullDoc: FullDocument;
  onRefresh: () => Promise<void>;
  onNotify: (msg: string, isError?: boolean) => void;
}> = ({ fullDoc, onRefresh, onNotify }) => {
  const findPct = (cat: string, fallback = '0') =>
    fullDoc.conditions.find((c) => c.category === cat)?.percentage ?? fallback;
  const findFix = (cat: string) =>
    fullDoc.conditions.find((c) => c.category === cat)?.fixed_amount ?? '0';

  const [disc, setDisc] = useState(findPct('discount'));
  const [cash, setCash] = useState(findPct('cash_discount'));
  const [ret, setRet] = useState(findPct('retention', fullDoc.document.retention_pct));
  const [adv, setAdv] = useState(findFix('advance_deduction'));
  const [vat, setVat] = useState(findPct('vat', '8.1'));

  useEffect(() => {
    setDisc(findPct('discount'));
    setCash(findPct('cash_discount'));
    setRet(findPct('retention', fullDoc.document.retention_pct));
    setAdv(findFix('advance_deduction'));
    setVat(findPct('vat', '8.1'));
  }, [fullDoc.document.id, fullDoc.document.updated_at]);

  const apply = async (e: React.FormEvent) => {
    e.preventDefault();
    try {
      await invoke('set_conditions', {
        documentId: fullDoc.document.id,
        discountPct: disc,
        cashDiscountPct: cash,
        retentionPct: ret,
        advanceDeductionChf: adv,
        vatPct: vat,
      });
      await onRefresh();
      onNotify(tr('Cascata condizioni Svizzera SIA 118 ricalcolata (Rappenrundung 0.05 CHF)'));
    } catch (err) {
      onNotify(trErr(err), true);
    }
  };

  return (
    <div className="page-pad">
      <form onSubmit={apply} className="card card-pad" style={{ display: 'flex', flexDirection: 'column', gap: 12 }}>
        <strong>{tr('Condizioni Commerciali Svizzere (Ribasso · Sconto · Garanzia SIA 118 · Deduzione Acconti · IVA)')}</strong>
        <div className="form-row-fluid">
          <div className="field">
            <label>{tr('Ribasso (%)')}</label>
            <input className="input mono" value={disc} onChange={(e) => setDisc(e.target.value)} />
          </div>
          <div className="field">
            <label>{tr('Sconto (%)')}</label>
            <input className="input mono" value={cash} onChange={(e) => setCash(e.target.value)} />
          </div>
          <div className="field">
            <label>{tr('Trattenuta Garanzia (%)')}</label>
            <input className="input mono" value={ret} onChange={(e) => setRet(e.target.value)} />
          </div>
          <div className="field">
            <label>{tr('Deduzione Acconti (CHF)')}</label>
            <input className="input mono" value={adv} onChange={(e) => setAdv(e.target.value)} />
          </div>
          <div className="field">
            <label>{tr('Aliquota IVA (%)')}</label>
            <input className="input mono" value={vat} onChange={(e) => setVat(e.target.value)} />
          </div>
        </div>
        <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center' }}>
          <div style={{ display: 'flex', gap: 6 }}>
            {['8.1', '3.8', '2.6', '0'].map((r) => (
              <button key={r} type="button" className="btn btn-sm mono" onClick={() => setVat(r)}>
                {tr('IVA')}{' '}{r}%
              </button>
            ))}
          </div>
          <button type="submit" className="btn btn-primary">
            <Save size={14} />{' '}{tr('Applica e Ricalcola CHF')}
          </button>
        </div>
      </form>

      <div className="card card-scroll">
        <table className="cpn-table">
          <thead>
            <tr>
              <th style={{ width: 65 }}>{tr('Liv.')}</th>
              <th>{tr('Condizione')}</th>
              <th style={{ width: 80 }}>{tr('Segno')}</th>
              <th className="num" style={{ width: 100 }}>{tr('% / Fisso')}</th>
              <th className="num" style={{ width: 140 }}>{tr('Importo CHF')}</th>
              <th className="num" style={{ width: 150 }}>{tr('Subtotale CHF')}</th>
            </tr>
          </thead>
          <tbody>
            {fullDoc.conditions.map((c) => (
              <tr key={c.id} style={{ fontWeight: c.category === 'subtotal' || c.category === 'vat' || c.category === 'gross' ? 700 : 400 }}>
                <td className="mono">{c.level}</td>
                <td>{tr(c.name)}</td>
                <td className="mono">{c.operand}</td>
                <td className="num mono">{c.is_percentage ? `${c.percentage}%` : formatChf(c.fixed_amount)}</td>
                <td className="num mono">{formatChf(c.computed_amount)}</td>
                <td className="num mono">{formatChf(c.subtotal_after)}</td>
              </tr>
            ))}
          </tbody>
        </table>
      </div>
    </div>
  );
};

/* ==================== 4. REGIE REPORTS MODULE ==================== */

export const RegieView: React.FC<{
  projectId: number | null;
  onInvoiced: (docId: number) => Promise<void>;
  onNotify: (msg: string, isError?: boolean) => void;
}> = ({ projectId, onInvoiced, onNotify }) => {
  const [reports, setReports] = useState<RegieReport[]>([]);
  const [selectedIds, setSelectedIds] = useState<number[]>([]);
  const [activeRepId, setActiveRepId] = useState<number | null>(null);

  // Create report form
  const [rNum, setRNum] = useState('REG-001');
  const [rDate, setRDate] = useState(() => new Date().toISOString().slice(0, 10));
  const [rTitle, setRTitle] = useState('');
  const [rBkp, setRBkp] = useState('211');

  // Add line form
  const [lCat, setLCat] = useState('lohn');
  const [lDesc, setLDesc] = useState('');
  const [lWorker, setLWorker] = useState('');
  const [lUnit, setLUnit] = useState('h');
  const [lQty, setLQty] = useState('8.0');
  const [lRate, setLRate] = useState('94.00');
  const [lSup, setLSup] = useState('0');
  const [invNum, setInvNum] = useState('FR-001.26');

  const load = async () => {
    try {
      const list = await invoke<RegieReport[]>('list_regie_reports', { projectId });
      setReports(list);
      setRNum(`REG-${String(list.length + 1).padStart(3, '0')}`);
      if (!activeRepId && list.length > 0) setActiveRepId(list[0].id);
    } catch (e) {
      onNotify(trErr(e), true);
    }
  };

  useEffect(() => {
    load();
  }, [projectId]);

  const activeRep = reports.find((r) => r.id === activeRepId) ?? null;

  const createRep = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!projectId || !rTitle.trim()) return;
    try {
      const created = await invoke<RegieReport>('create_regie_report', {
        projectId,
        reportNumber: rNum,
        workDate: rDate,
        title: rTitle,
        description: null,
        bkpCode: rBkp || null,
      });
      setRTitle('');
      await load();
      setActiveRepId(created.id);
      onNotify(tr('Creato rapporto a regia {0}', created.report_number));
    } catch (err) {
      onNotify(trErr(err), true);
    }
  };

  const addLine = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!activeRep || !lDesc.trim()) return;
    try {
      await invoke('add_regie_line', {
        reportId: activeRep.id,
        category: lCat,
        description: lDesc,
        workerOrItem: lWorker || null,
        unit: lUnit,
        quantity: lQty,
        unitRateChf: lRate,
        supplementPct: lSup,
      });
      setLDesc('');
      setLWorker('');
      await load();
    } catch (err) {
      onNotify(trErr(err), true);
    }
  };

  const toggleSelect = (id: number) => {
    setSelectedIds((prev) => (prev.includes(id) ? prev.filter((x) => x !== id) : [...prev, id]));
  };

  const invoiceSelected = async () => {
    if (!projectId || selectedIds.length === 0) return;
    try {
      const doc = await invoke<DocumentSummary>('invoice_regie_to_fr', {
        projectId,
        reportIds: selectedIds,
        invoiceNumber: invNum,
        title: null,
        vatPct: '8.1',
      });
      setSelectedIds([]);
      await load();
      await onInvoiced(doc.id);
      onNotify(tr('Creata Fattura a Regia {0} (CHF {1}) con QRR svizzero!', doc.number, formatChf(doc.net_total)));
    } catch (err) {
      onNotify(trErr(err), true);
    }
  };

  return (
    <div className="page-pad">
      <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', flexWrap: 'wrap', gap: 10 }}>
        <div style={{ display: 'flex', alignItems: 'center', gap: 8 }}>
          <Wrench size={16} />
          <strong>{tr('Rapporti Giornalieri a Regia (Manodopera · Macchine · Materiali → Fattura FR)')}</strong>
        </div>
        <div style={{ display: 'flex', alignItems: 'center', gap: 6 }}>
          <input className="input mono" style={{ width: 120 }} value={invNum} onChange={(e) => setInvNum(e.target.value)} />
          <button className="btn btn-primary" disabled={selectedIds.length === 0 || !projectId} onClick={invoiceSelected}>
            <ClipboardList size={14} />{' '}{tr('Fattura')}{' '}{selectedIds.length}{' '}{tr('rapporti in FR')}
          </button>
        </div>
      </div>

      <form onSubmit={createRep} className="card card-pad form-row-fluid">
        <div className="field">
          <label>{tr('Nr. Rapporto')}</label>
          <input className="input mono" value={rNum} onChange={(e) => setRNum(e.target.value)} />
        </div>
        <div className="field">
          <label>{tr('Data lavori')}</label>
          <input className="input mono" type="date" value={rDate} onChange={(e) => setRDate(e.target.value)} />
        </div>
        <div className="field">
          <label>{tr('Oggetto lavori a regia *')}</label>
          <input className="input" required value={rTitle} onChange={(e) => setRTitle(e.target.value)} placeholder={tr('es. Puntellamento scarpata d\'urgenza')} />
        </div>
        <div className="field">
          <label>{tr('BKP')}</label>
          <input className="input mono" value={rBkp} onChange={(e) => setRBkp(e.target.value)} />
        </div>
        <button type="submit" className="btn btn-primary" disabled={!projectId}>
          <Plus size={14} />{' '}{tr('Nuovo rapporto')}
        </button>
      </form>

      <div className="split-2col">
        <div className="card" style={{ overflowY: 'auto' }}>
          {reports.map((r) => (
            <div
              key={r.id}
              onClick={() => setActiveRepId(r.id)}
              style={{
                padding: '9px 11px',
                borderBottom: '1px solid var(--border-subtle)',
                cursor: 'pointer',
                background: activeRepId === r.id ? 'var(--bg-active)' : undefined,
                display: 'flex',
                gap: 8,
                alignItems: 'flex-start',
              }}
            >
              <input
                type="checkbox"
                checked={selectedIds.includes(r.id)}
                onClick={(e) => e.stopPropagation()}
                onChange={() => toggleSelect(r.id)}
                disabled={r.status === 'fatturato'}
              />
              <div style={{ flex: 1 }}>
                <div style={{ display: 'flex', justifyContent: 'space-between', fontWeight: 700, fontSize: 12.5 }}>
                  <span className="mono">{r.report_number} · {r.work_date}</span>
                  <span className="mono">CHF {formatChf(r.total_chf)}</span>
                </div>
                <div style={{ fontSize: 12 }}>{r.title}</div>
                <div style={{ marginTop: 3 }}>
                  <span className={r.status === 'fatturato' ? 'tag-ok' : 'doc-badge'}>{r.status.toUpperCase()}</span>
                </div>
              </div>
            </div>
          ))}
          {reports.length === 0 && (
            <div style={{ padding: 20, color: 'var(--text-muted)', textAlign: 'center' }}>
              {tr('Nessun rapporto a regia per questo progetto.')}
            </div>
          )}
        </div>

        <div className="card card-pad" style={{ display: 'flex', flexDirection: 'column', gap: 12 }}>
          {activeRep ? (
            <>
              <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center' }}>
                <strong>
                  {activeRep.report_number} — {activeRep.title} ({activeRep.work_date})
                </strong>
                <div style={{ display: 'flex', gap: 6 }}>
                  {activeRep.status === 'aperto' && (
                    <button
                      className="btn btn-sm"
                      onClick={async () => {
                        await invoke('update_regie_status', { reportId: activeRep.id, status: 'firmato' });
                        load();
                      }}
                    >
                      <CheckCircle2 size={12} />{' '}{tr('Segna Firmato DL')}
                    </button>
                  )}
                  <span className="mono" style={{ fontWeight: 800, fontSize: 15, color: 'var(--accent)' }}>
                    CHF {formatChf(activeRep.total_chf)}
                  </span>
                </div>
              </div>

              <form onSubmit={addLine} className="form-row-fluid">
                <div className="field">
                  <label>{tr('Categoria')}</label>
                  <select className="select" value={lCat} onChange={(e) => setLCat(e.target.value)}>
                    <option value="lohn">{tr('Manodopera')}</option>
                    <option value="maschine">{tr('Macchina')}</option>
                    <option value="material">{tr('Materiale')}</option>
                    <option value="fremd">{tr('Terzi')}</option>
                  </select>
                </div>
                <div className="field">
                  <label>{tr('Descrizione *')}</label>
                  <input className="input" required value={lDesc} onChange={(e) => setLDesc(e.target.value)} placeholder={tr('Caposquadra muratore')} />
                </div>
                <div className="field">
                  <label>{tr('Operaio/Mezzo')}</label>
                  <input className="input" value={lWorker} onChange={(e) => setLWorker(e.target.value)} placeholder="M. Rossi" />
                </div>
                <div className="field">
                  <label>{tr('Un.')}</label>
                  <input className="input mono" value={lUnit} onChange={(e) => setLUnit(e.target.value)} />
                </div>
                <div className="field">
                  <label>Q.tà</label>
                  <input className="input mono" value={lQty} onChange={(e) => setLQty(e.target.value)} />
                </div>
                <div className="field">
                  <label>{tr('Tariffa CHF')}</label>
                  <input className="input mono" value={lRate} onChange={(e) => setLRate(e.target.value)} />
                </div>
                <div className="field">
                  <label>{tr('Suppl.%')}</label>
                  <input className="input mono" value={lSup} onChange={(e) => setLSup(e.target.value)} />
                </div>
                <button type="submit" className="btn btn-primary btn-sm"><Plus size={13} /></button>
              </form>

              <div className="card-scroll">
              <table className="cpn-table">
                <thead>
                  <tr>
                    <th style={{ width: 95 }}>{tr('Cat.')}</th>
                    <th>{tr('Descrizione')}</th>
                    <th style={{ width: 110 }}>{tr('Risorsa')}</th>
                    <th style={{ width: 48 }}>{tr('Un.')}</th>
                    <th className="num" style={{ width: 70 }}>Q.tà</th>
                    <th className="num" style={{ width: 85 }}>{tr('Tariffa')}</th>
                    <th className="num" style={{ width: 100 }}>{tr('Importo')}</th>
                    <th style={{ width: 38 }} />
                  </tr>
                </thead>
                <tbody>
                  {activeRep.lines.map((l) => (
                    <tr key={l.id}>
                      <td><span className="doc-badge">{l.category.toUpperCase()}</span></td>
                      <td>{l.description}</td>
                      <td>{l.worker_or_item ?? '—'}</td>
                      <td className="mono">{l.unit}</td>
                      <td className="num mono">{formatChf(l.quantity)}</td>
                      <td className="num mono">{formatChf(l.unit_rate_chf)}</td>
                      <td className="num mono" style={{ fontWeight: 700 }}>{formatChf(l.amount_chf)}</td>
                      <td>
                        <button
                          className="btn-icon"
                          onClick={async () => {
                            await invoke('delete_regie_line', { lineId: l.id });
                            load();
                          }}
                        >
                          <Trash2 size={12} />
                        </button>
                      </td>
                    </tr>
                  ))}
                </tbody>
              </table>
              </div>
            </>
          ) : (
            <div style={{ color: 'var(--text-muted)', textAlign: 'center', marginTop: 40 }}>
              {tr('Seleziona o crea un rapporto a regia a sinistra.')}
            </div>
          )}
        </div>
      </div>
    </div>
  );
};

/* ==================== 5. SWISS COMPANY PROFILE & QR-IBAN CARD ==================== */

export const CompanyProfileCard: React.FC<{
  onNotify: (msg: string, isError?: boolean) => void;
}> = ({ onNotify }) => {
  const [prof, setProf] = useState<CompanyProfile | null>(null);

  useEffect(() => {
    invoke<CompanyProfile>('get_company_profile')
      .then(setProf)
      .catch((e) => onNotify(trErr(e), true));
  }, []);

  if (!prof) return null;

  const save = async (e: React.FormEvent) => {
    e.preventDefault();
    try {
      const saved = await invoke<CompanyProfile>('save_company_profile', { profile: prof });
      setProf(saved);
      onNotify(tr('Profilo aziendale e QR-IBAN salvati (attivi su Frontespizi e Polizze QR-Bill SIX)'));
    } catch (err) {
      onNotify(trErr(err), true);
    }
  };

  return (
    <form onSubmit={save} className="card card-pad" style={{ display: 'flex', flexDirection: 'column', gap: 10 }}>
      <div style={{ display: 'flex', alignItems: 'center', gap: 8 }}>
        <CreditCard size={16} color="var(--accent)" />
        <strong>{tr('Profilo Aziendale / Mittente & Coordinate QR-Bill Svizzera SIX')}</strong>
      </div>
      <div className="grid-3">
        <div className="field">
          <label>{tr('Ragione sociale *')}</label>
          <input className="input" value={prof.name} onChange={(e) => setProf({ ...prof, name: e.target.value })} />
        </div>
        <div className="field">
          <label>{tr('Via')}</label>
          <input className="input" value={prof.street} onChange={(e) => setProf({ ...prof, street: e.target.value })} />
        </div>
        <div className="field">
          <label>{tr('Nr. civico')}</label>
          <input className="input mono" value={prof.house_number} onChange={(e) => setProf({ ...prof, house_number: e.target.value })} />
        </div>
      </div>
      <div className="grid-3">
        <div className="field">
          <label>{tr('NPA')}</label>
          <input className="input mono" value={prof.post_code} onChange={(e) => setProf({ ...prof, post_code: e.target.value })} />
        </div>
        <div className="field">
          <label>{tr('Località')}</label>
          <input className="input" value={prof.place} onChange={(e) => setProf({ ...prof, place: e.target.value })} />
        </div>
        <div className="field">
          <label>{tr('IDI / IVA Svizzera')}</label>
          <input className="input mono" value={prof.vat_number} onChange={(e) => setProf({ ...prof, vat_number: e.target.value })} placeholder={tr('CHE-123.456.789 IVA')} />
        </div>
      </div>
      <div className="grid-3">
        <div className="field">
          <label>{tr('QR-IBAN Svizzero (per QRR 27 cifre)')}</label>
          <input className="input mono" value={prof.qr_iban} onChange={(e) => setProf({ ...prof, qr_iban: e.target.value })} placeholder="CH44 3199 9123 0008 8901 2" />
        </div>
        <div className="field">
          <label>{tr('IBAN Standard (fallback)')}</label>
          <input className="input mono" value={prof.iban} onChange={(e) => setProf({ ...prof, iban: e.target.value })} placeholder="CH93 0076 2011 6238 5295 7" />
        </div>
        <div className="field">
          <label>{tr('Footer PDF personalizzato')}</label>
          <input className="input" value={prof.footer_text} onChange={(e) => setProf({ ...prof, footer_text: e.target.value })} />
        </div>
      </div>
      <div style={{ display: 'flex', justifyContent: 'flex-end' }}>
        <button type="submit" className="btn btn-primary">
          <Save size={14} />{' '}{tr('Salva Profilo Aziendale')}
        </button>
      </div>
    </form>
  );
};
