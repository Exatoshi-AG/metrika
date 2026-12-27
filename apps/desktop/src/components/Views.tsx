import { tr, trErr } from '../tr';
import React, { useEffect, useState } from 'react';
import { invoke } from '@tauri-apps/api/core';
import {
  AlertTriangle,
  BookOpen,
  Building2,
  GitCompare,
  History,
  Plus,
  RefreshCw,
  RotateCcw,
  Search,
  TrendingUp,
  Upload,
} from 'lucide-react';
import {
  formatChf,
  type Address,
  type AncestorInsertResult,
  type CommandLogEntry,
  type CostControlBudget,
  type EcccSummaryReport,
  type CpnChapterSummary,
  type CpnPositionHit,
  type DocumentSummary,
  type OfferComparisonReport,
} from '../types';
import { I18N, type Lang } from '../i18n';
import { CompanyProfileCard } from './DocumentSubViews';
import { CrbDescription } from './CrbDescription';
import { cleanHeadingLabel, displayPosNumber, getCrbLevel } from '../utils/crbFormat';

/* ==================== 1. CPN 2026 CATALOG BROWSER ==================== */

export const CatalogView: React.FC<{
  lang: Lang;
  activeDocId: number | null;
  onInserted: () => Promise<void>;
  onOpenCrbWizard: () => void;
  onNotify: (msg: string, isError?: boolean) => void;
}> = ({ lang, activeDocId, onInserted, onOpenCrbWizard, onNotify }) => {
  const t = I18N[lang];
  const [chapters, setChapters] = useState<CpnChapterSummary[]>([]);
  const [chQuery, setChQuery] = useState('');
  const [selChapter, setSelChapter] = useState<CpnChapterSummary | null>(null);
  const [prefix, setPrefix] = useState('');
  const [positions, setPositions] = useState<CpnPositionHit[]>([]);

  useEffect(() => {
    invoke<CpnChapterSummary[]>('list_cpn_chapters', {
      lang: null,
      versionYear: 2026,
      installedOnly: true,
      query: chQuery.trim() || null,
    })
      .then((list) => {
        setChapters(list);
        if (!selChapter && list.length > 0) setSelChapter(list[0]);
      })
      .catch((e) => onNotify(trErr(e), true));
  }, [chQuery]);

  useEffect(() => {
    if (!selChapter) return;
    invoke<CpnPositionHit[]>('get_cpn_tree', {
      chapterCode: selChapter.code,
      prefix: prefix.trim() || null,
      lang: selChapter.language,
      versionYear: selChapter.version_year,
      limit: 180,
    })
      .then(setPositions)
      .catch((e) => onNotify(trErr(e), true));
  }, [selChapter, prefix]);

  const insertPos = async (hit: CpnPositionHit, asReserve: boolean) => {
    if (!activeDocId) {
      onNotify(t.noDocument, true);
      return;
    }
    try {
      const res = await invoke<AncestorInsertResult>('add_cpn_with_ancestors', {
        documentId: activeDocId,
        cpnPositionId: hit.id,
        asReserve: asReserve || hit.is_reserve,
        quantity: '0',
        unitPrice: '0',
        customText: null,
      });
      await onInserted();
      onNotify(
        tr('Inserita {0}.{1} (+{2} righe gerarchia CRB)', hit.chapter_code, hit.pos_formatted, res.inserted_positions.length)
      );
    } catch (e) {
      onNotify(trErr(e), true);
    }
  };

  return (
    <div className="catalog-split">
      <div style={{ borderRight: '1px solid var(--border-subtle)', display: 'flex', flexDirection: 'column', minHeight: 0, background: 'var(--bg-surface)' }}>
        <div style={{ padding: 10, borderBottom: '1px solid var(--border-subtle)' }}>
          <div style={{ display: 'flex', alignItems: 'center', gap: 6 }}>
            <Search size={14} />
            <input
              className="input"
              value={chQuery}
              onChange={(e) => setChQuery(e.target.value)}
              placeholder={tr('Filtra capitoli (es. 241, scavo)…')}
            />
          </div>
          <div style={{ marginTop: 6, fontSize: 11, color: 'var(--text-muted)' }}>
            {chapters.length}{' '}{tr('capitoli V\'2026 installati')}
          </div>
        </div>
        <div style={{ flex: 1, overflowY: 'auto', padding: 6 }}>
          {chapters.map((c) => (
            <button
              key={c.id}
              className={`list-card ${selChapter?.id === c.id ? 'selected' : ''}`}
              onClick={() => {
                setSelChapter(c);
                setPrefix('');
              }}
            >
              <div className="list-card-title">
                <span className="mono" style={{ color: 'var(--accent)', marginRight: 6 }}>{c.code}</span>
                {c.name}
              </div>
              <div className="list-card-sub mono">
                <span>{c.language.toUpperCase()}/{c.edition_year} · V&apos;{c.version_year}</span>
                <span>{c.position_count}{' '}{tr('pos.')}</span>
              </div>
            </button>
          ))}
        </div>
      </div>

      <div style={{ display: 'flex', flexDirection: 'column', minHeight: 0 }}>
        <div className="subbar">
          <div style={{ display: 'flex', alignItems: 'center', gap: 8 }}>
            <BookOpen size={15} />
            <strong>
              {selChapter ? `${selChapter.code} ${selChapter.language.toUpperCase()}/${selChapter.edition_year} — ${selChapter.name}` : t.catalog}
            </strong>
          </div>
          <div style={{ display: 'flex', alignItems: 'center', gap: 8 }}>
            <input
              className="input mono"
              style={{ width: 170 }}
              value={prefix}
              onChange={(e) => setPrefix(e.target.value)}
              placeholder={tr('Prefisso pos. (es. 211)')}
            />
            <button className="btn btn-primary btn-sm" onClick={onOpenCrbWizard}>
              <Upload size={13} />{' '}{tr('Importa Licenza CRB (.crbx)')}
            </button>
          </div>
        </div>
        <div className="grid-pane">
          <table className="cpn-table">
            <thead>
              <tr>
                <th style={{ width: 88 }}>{t.pos}</th>
                <th>{t.description}</th>
                <th style={{ width: 64 }}>{t.unit}</th>
                <th style={{ width: 150, textAlign: 'right' }}>{tr('Azione')}</th>
              </tr>
            </thead>
            <tbody>
              {positions.map((p) => {
                const level = getCrbLevel(p.pos_formatted, p.unit);
                const rowCls = [
                  level === 'zero' ? 'row-zero' : '',
                  level === 'zero_sub' ? 'row-zero-sub' : '',
                  level === 'hundred' ? 'row-hundred' : '',
                  level === 'ten' ? 'row-ten' : '',
                  p.is_reserve ? 'row-reserve' : '',
                ]
                  .filter(Boolean)
                  .join(' ');
                return (
                  <tr key={p.id} className={rowCls}>
                    <td className="mono pos-cell" style={{ whiteSpace: 'nowrap' }}>
                      {displayPosNumber(p.pos_formatted)}
                    </td>
                    <td className="desc-cell">
                      <CrbDescription
                        raw={p.text}
                        posNumber={p.pos_formatted}
                        unit={p.unit}
                        isReserve={p.is_reserve}
                      />
                    </td>
                    <td className="mono" style={{ textAlign: 'center' }}>{p.unit ?? ''}</td>
                    <td style={{ textAlign: 'right' }}>
                      <button
                        className="btn btn-sm"
                        disabled={!activeDocId}
                        onClick={() => insertPos(p, p.is_reserve)}
                      >
                        <Plus size={12} /> {p.is_reserve ? 'R' : tr('Inserisci')}
                      </button>
                    </td>
                  </tr>
                );
              })}
            </tbody>
          </table>
        </div>
      </div>
    </div>
  );
};

/* ==================== 2. OFFER COMPARISON (SPECCHIETTO) ==================== */

export const CompareView: React.FC<{
  lang: Lang;
  documents: DocumentSummary[];
  onNotify: (msg: string, isError?: boolean) => void;
}> = ({ lang, documents, onNotify }) => {
  const t = I18N[lang];
  const [selectedIds, setSelectedIds] = useState<number[]>([]);
  const [threshold, setThreshold] = useState('25');
  const [report, setReport] = useState<OfferComparisonReport | null>(null);

  const toggle = (id: number) => {
    setSelectedIds((prev) => (prev.includes(id) ? prev.filter((x) => x !== id) : [...prev, id]));
  };

  const run = async () => {
    try {
      const res = await invoke<OfferComparisonReport>('compare_documents_cmd', {
        documentIds: selectedIds,
        thresholdPct: threshold,
      });
      setReport(res);
    } catch (e) {
      onNotify(trErr(e), true);
    }
  };

  return (
    <div className="page-pad">
      <div className="card card-pad" style={{ display: 'flex', flexDirection: 'column', gap: 12 }}>
        <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', flexWrap: 'wrap', gap: 10 }}>
          <div style={{ display: 'flex', alignItems: 'center', gap: 8 }}>
            <GitCompare size={16} />
            <strong>{t.compare}{' '}{tr('(Specchietto / Preisvergleich)')}</strong>
          </div>
          <div style={{ display: 'flex', alignItems: 'center', gap: 8 }}>
            <span style={{ fontSize: 12, color: 'var(--text-muted)' }}>{tr('Soglia anomalia ±%')}</span>
            <input className="input mono" style={{ width: 64 }} value={threshold} onChange={(e) => setThreshold(e.target.value)} />
            <button className="btn btn-primary" disabled={selectedIds.length < 2} onClick={run}>
              {t.runCompare} ({selectedIds.length})
            </button>
          </div>
        </div>
        <div style={{ display: 'flex', flexWrap: 'wrap', gap: 8 }}>
          {documents.map((d) => {
            const checked = selectedIds.includes(d.id);
            return (
              <button
                key={d.id}
                onClick={() => toggle(d.id)}
                className={`pill ${checked ? 'active' : ''}`}
              >
                {d.doc_type} {d.number} · {d.title} (CHF {formatChf(d.net_total)})
              </button>
            );
          })}
        </div>
      </div>

      {report && (
        <>
          <div style={{ display: 'grid', gridTemplateColumns: 'repeat(auto-fit, minmax(220px, 1fr))', gap: 10 }}>
            {report.bidders.map((b) => {
              const isBest = report.lowest_bidder === b;
              return (
                <div key={b} className="card card-pad" style={{ borderColor: isBest ? 'var(--ok-green)' : undefined }}>
                  <div style={{ fontSize: 11.5, color: 'var(--text-muted)', display: 'flex', justifyContent: 'space-between' }}>
                    <span>{b}</span>
                    {isBest && <span className="tag-ok">{tr('Migliore')}</span>}
                  </div>
                  <div className="mono" style={{ fontSize: 18, fontWeight: 800, marginTop: 4 }}>
                    CHF {formatChf(report.bidder_totals[b])}
                  </div>
                </div>
              );
            })}
            <div className="card card-pad">
              <div style={{ fontSize: 11.5, color: 'var(--text-muted)' }}>{tr('Anomalie ±')}{threshold}%</div>
              <div className="mono" style={{ fontSize: 18, fontWeight: 800, marginTop: 4, color: report.anomaly_count > 0 ? 'var(--reserve-red)' : 'var(--ok-green)' }}>
                {report.anomaly_count}
              </div>
            </div>
          </div>

          <div className="card card-scroll">
            <table className="cpn-table">
              <thead>
                <tr>
                  <th style={{ width: 92 }}>{tr('Pos.')}</th>
                  <th>{tr('Descrizione')}</th>
                  <th style={{ width: 58 }}>Un.</th>
                  <th className="num" style={{ width: 76 }}>Q.tà</th>
                  {report.bidders.map((b) => (
                    <th key={b} className="num" style={{ width: 120 }}>{b}</th>
                  ))}
                  <th className="num" style={{ width: 95 }}>{tr('Media')}</th>
                  <th style={{ width: 180 }}>{tr('Anomalie')}</th>
                </tr>
              </thead>
              <tbody>
                {report.rows.map((r, i) => (
                  <tr key={i} className={r.anomalies.length > 0 ? 'row-reserve' : ''}>
                    <td className="mono">{r.chapter_code}.{r.pos_number}</td>
                    <td className="desc-cell">{cleanHeadingLabel(r.description, r.pos_number, 130)}</td>
                    <td className="mono">{r.unit ?? ''}</td>
                    <td className="num mono">{formatChf(r.quantity)}</td>
                    {report.bidders.map((b) => (
                      <td key={b} className="num mono" style={{ fontWeight: r.min_bidder === b ? 700 : 400, color: r.min_bidder === b ? 'var(--ok-green)' : undefined }}>
                        {r.bidder_prices[b] !== undefined ? formatChf(r.bidder_prices[b]) : '—'}
                      </td>
                    ))}
                    <td className="num mono">{formatChf(r.avg_unit_price)}</td>
                    <td style={{ fontSize: 11, color: 'var(--reserve-red)' }}>
                      {r.anomalies.length > 0 && <AlertTriangle size={12} style={{ marginRight: 4, verticalAlign: -2 }} />}
                      {r.anomalies.join('; ')}
                    </td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
        </>
      )}
    </div>
  );
};

/* ==================== 3. BKP COST CONTROL ==================== */

export const CostControlView: React.FC<{
  lang: Lang;
  projectId: number | null;
  onNotify: (msg: string, isError?: boolean) => void;
}> = ({ lang, projectId, onNotify }) => {
  const t = I18N[lang];
  const [costMode, setCostMode] = useState<'bkp' | 'eCCC-E' | 'eCCC-GC'>('bkp');
  const [rows, setRows] = useState<CostControlBudget[]>([]);
  const [ecccReport, setEcccReport] = useState<EcccSummaryReport | null>(null);
  const [bkpCode, setBkpCode] = useState('');
  const [desc, setDesc] = useState('');
  const [budget, setBudget] = useState('');

  const load = async () => {
    if (!projectId) {
      setRows([]);
      setEcccReport(null);
      return;
    }
    try {
      setRows(await invoke<CostControlBudget[]>('list_cost_control', { projectId }));
      if (costMode !== 'bkp') {
        const reqProj = projectId;
        const reqMode = costMode;
        const rep = await invoke<EcccSummaryReport>('project_eccc_summary', {
          projectId: reqProj,
          standard: reqMode,
          lang,
        });
        setEcccReport(rep);
      } else {
        setEcccReport(null);
      }
    } catch (e) {
      onNotify(trErr(e), true);
    }
  };

  useEffect(() => {
    setEcccReport(null);
    load();
  }, [projectId, costMode, lang]);

  const syncDocs = async () => {
    if (!projectId) return;
    try {
      const updated = await invoke<CostControlBudget[]>('sync_cost_control', { projectId });
      setRows(updated);
      onNotify(tr('Sincronizzati {0} conti BKP dai documenti di progetto', updated.length));
    } catch (e) {
      onNotify(trErr(e), true);
    }
  };

  const addBudget = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!projectId || !bkpCode.trim()) return;
    try {
      await invoke('upsert_cost_control', {
        projectId,
        bkpCode,
        description: desc.trim() || tr('BKP {0}', bkpCode),
        budgetChf: budget || '0',
        awardedChf: '0',
        variationsChf: '0',
        billedChf: '0',
        forecastChf: null,
      });
      setBkpCode('');
      setDesc('');
      setBudget('');
      await load();
      onNotify(tr('Budget BKP salvato'));
    } catch (e) {
      onNotify(trErr(e), true);
    }
  };

  const totBudget = rows.reduce((s, r) => s + parseFloat(r.budget_chf || '0'), 0);
  const totForecast = rows.reduce((s, r) => s + parseFloat(r.forecast_chf || '0'), 0);
  const totVar = totBudget - totForecast;

  return (
    <div className="page-pad">
      <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', flexWrap: 'wrap', gap: 10 }}>
        <div style={{ display: 'flex', alignItems: 'center', gap: 8, flexWrap: 'wrap' }}>
          <TrendingUp size={16} />
          <strong>{t.costControl}</strong>
          <div style={{ display: 'flex', gap: 4 }}>
            {(
              [
                ['bkp', tr('CCC / BKP')],
                ['eCCC-E', tr('eCCC-E / eBKP-H (Edilizia)')],
                ['eCCC-GC', tr('eCCC-GC / eBKP-T (Genio civile)')],
              ] as const
            ).map(([k, lbl]) => (
              <button
                key={k}
                type="button"
                className={`pill ${costMode === k ? 'active' : ''}`}
                onClick={() => setCostMode(k)}
              >
                {lbl}
              </button>
            ))}
          </div>
        </div>
        <button className="btn btn-primary" disabled={!projectId} onClick={costMode === 'bkp' ? syncDocs : load}>
          <RefreshCw size={13} /> {costMode === 'bkp' ? t.syncFromDocs : tr('Aggiorna')}
        </button>
      </div>

      {costMode !== 'bkp' ? (
        <>
          <div className="kpi-grid">
            <div className="card card-pad">
              <div className="metric-label">{tr('Standard elemento')}</div>
              <div className="mono metric-val">{costMode === 'eCCC-E' ? 'SN 506 511 · eCCC-E' : 'SN 506 512 · eCCC-GC'}</div>
            </div>
            <div className="card card-pad">
              <div className="metric-label">{tr('Totale lordo per elementi (escl. IVA)')}</div>
              <div className="mono metric-val">CHF {formatChf(ecccReport?.total_chf || '0')}</div>
            </div>
            <div className="card card-pad">
              <div className="metric-label">{tr('Posizioni classificate')}</div>
              <div className="mono metric-val">{ecccReport?.total_positions ?? 0}</div>
            </div>
          </div>

          <div className="card card-scroll">
            <table className="cpn-table">
              <thead>
                <tr>
                  <th style={{ width: 90 }}>{tr('Codice')}</th>
                  <th>{tr('Gruppo / Elemento')}</th>
                  <th style={{ width: 70 }}>{tr('Un. rif.')}</th>
                  <th className="num" style={{ width: 90 }}>{tr('Posizioni')}</th>
                  <th className="num" style={{ width: 135 }}>{tr('Totale CHF')}</th>
                  <th className="num" style={{ width: 90 }}>{tr('Quota %')}</th>
                </tr>
              </thead>
              <tbody>
                {(ecccReport?.groups || []).map((g) => (
                  <React.Fragment key={`grp-${g.code}`}>
                    <tr style={{ background: 'var(--bg-subtle, rgba(29,78,216,0.06))', fontWeight: 700 }}>
                      <td className="mono">{g.code}</td>
                      <td>{g.name}</td>
                      <td className="mono">{g.ref_unit || '—'}</td>
                      <td className="num mono">{g.position_count}</td>
                      <td className="num mono">{formatChf(g.total_chf)}</td>
                      <td className="num mono">{g.share_pct}%</td>
                    </tr>
                    {(ecccReport?.elements || [])
                      .filter((el) => el.main_group === g.code && el.code !== g.code)
                      .map((el) => (
                        <tr key={`el-${el.code}`}>
                          <td className="mono" style={{ paddingLeft: 20 }}>{el.code}</td>
                          <td>
                            {el.name}{' '}
                            {el.mapped_count > 0 && (
                              <span style={{ fontSize: 10.5, color: 'var(--text-muted)' }}>
                                ({tr('auto da BKP')}: {el.mapped_count})
                              </span>
                            )}
                          </td>
                          <td className="mono">{el.ref_unit || '—'}</td>
                          <td className="num mono">{el.position_count}</td>
                          <td className="num mono">{formatChf(el.total_chf)}</td>
                          <td className="num mono">{el.share_pct}%</td>
                        </tr>
                      ))}
                  </React.Fragment>
                ))}
                {(!ecccReport || ecccReport.groups.length === 0) && (
                  <tr>
                    <td colSpan={6} style={{ textAlign: 'center', color: 'var(--text-muted)', padding: 20 }}>
                      {tr('Nessuna posizione trovata nei documenti del progetto per la classificazione eCCC.')}
                    </td>
                  </tr>
                )}
              </tbody>
            </table>
          </div>
        </>
      ) : (
        <>

      <div className="kpi-grid">
        <div className="card card-pad">
          <div className="metric-label">{tr('Preventivo / Budget')}</div>
          <div className="mono metric-val">CHF {formatChf(totBudget)}</div>
        </div>
        <div className="card card-pad">
          <div className="metric-label">{tr('Previsione Finale')}</div>
          <div className="mono metric-val">CHF {formatChf(totForecast)}</div>
        </div>
        <div className="card card-pad">
          <div className="metric-label">{tr('Scostamento')}</div>
          <div className="mono metric-val" style={{ color: totVar >= 0 ? 'var(--ok-green)' : 'var(--reserve-red)' }}>
            {totVar >= 0 ? '+' : ''}CHF {formatChf(totVar)}
          </div>
        </div>
      </div>

      <form onSubmit={addBudget} className="card card-pad form-row-fluid">
        <div className="field">
          <label>{tr('Codice BKP')}</label>
          <input className="input mono" value={bkpCode} onChange={(e) => setBkpCode(e.target.value)} placeholder="211" />
        </div>
        <div className="field">
          <label>{tr('Descrizione opera')}</label>
          <input className="input" value={desc} onChange={(e) => setDesc(e.target.value)} placeholder={tr('Opere da impresario costruttore')} />
        </div>
        <div className="field">
          <label>{tr('Budget CHF')}</label>
          <input className="input mono" value={budget} onChange={(e) => setBudget(e.target.value)} placeholder="250000" />
        </div>
        <button type="submit" className="btn btn-primary" disabled={!projectId}>
          <Plus size={14} />{' '}{tr('Aggiungi BKP')}
        </button>
      </form>

      <div className="card card-scroll">
        <table className="cpn-table">
          <thead>
            <tr>
              <th style={{ width: 85 }}>{tr('BKP')}</th>
              <th>{tr('Descrizione')}</th>
              <th className="num" style={{ width: 120 }}>{tr('Budget')}</th>
              <th className="num" style={{ width: 120 }}>{tr('Appaltato')}</th>
              <th className="num" style={{ width: 110 }}>{tr('Varianti')}</th>
              <th className="num" style={{ width: 120 }}>{tr('Fatturato')}</th>
              <th className="num" style={{ width: 120 }}>{tr('Previsione')}</th>
              <th className="num" style={{ width: 120 }}>{tr('Scostamento')}</th>
            </tr>
          </thead>
          <tbody>
            {rows.map((r) => {
              const v = parseFloat(r.variance_chf || '0');
              return (
                <tr key={r.id}>
                  <td className="mono" style={{ fontWeight: 700 }}>{r.bkp_code}</td>
                  <td>{r.description}</td>
                  <td className="num mono">{formatChf(r.budget_chf)}</td>
                  <td className="num mono">{formatChf(r.awarded_chf)}</td>
                  <td className="num mono">{formatChf(r.variations_chf)}</td>
                  <td className="num mono">{formatChf(r.billed_chf)}</td>
                  <td className="num mono">{formatChf(r.forecast_chf)}</td>
                  <td className="num mono" style={{ fontWeight: 700, color: v >= 0 ? 'var(--ok-green)' : 'var(--reserve-red)' }}>
                    {v >= 0 ? '+' : ''}{formatChf(v)}
                  </td>
                </tr>
              );
            })}
            {rows.length === 0 && (
              <tr>
                <td colSpan={8} style={{ textAlign: 'center', color: 'var(--text-muted)', padding: 20 }}>
                  {tr('Premi "')}{t.syncFromDocs}{tr('" o inserisci un preventivo BKP.')}
                </td>
              </tr>
            )}
          </tbody>
        </table>
      </div>
        </>
      )}
    </div>
  );
};

/* ==================== 4. ADDRESS BOOK (ANAGRAFICHE) ==================== */

export const AddressesView: React.FC<{
  lang: Lang;
  onNotify: (msg: string, isError?: boolean) => void;
}> = ({ lang, onNotify }) => {
  const t = I18N[lang];
  const [list, setList] = useState<Address[]>([]);
  const [name, setName] = useState('');
  const [addrType, setAddrType] = useState('contractor');
  const [place, setPlace] = useState('');
  const [postCode, setPostCode] = useState('');
  const [email, setEmail] = useState('');
  const [vatNum, setVatNum] = useState('');

  const load = () => {
    invoke<Address[]>('list_addresses', { addressType: null, query: null })
      .then(setList)
      .catch((e) => onNotify(trErr(e), true));
  };

  useEffect(load, []);

  const create = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!name.trim()) return;
    try {
      await invoke('create_address', {
        name,
        addressType: addrType,
        contactPerson: null,
        street: null,
        postCode: postCode || null,
        place: place || null,
        email: email || null,
        phone: null,
        iban: null,
        vatNumber: vatNum || null,
      });
      setName('');
      setPlace('');
      setPostCode('');
      setEmail('');
      setVatNum('');
      load();
      onNotify(tr('Anagrafica salvata'));
    } catch (e) {
      onNotify(trErr(e), true);
    }
  };

  return (
    <div className="page-pad">
      <CompanyProfileCard onNotify={onNotify} />

      <div style={{ display: 'flex', alignItems: 'center', gap: 8, marginTop: 4 }}>
        <Building2 size={16} />
        <strong>{t.addresses}{' '}{tr('(Clienti · Imprese · Architetti · Fornitori)')}</strong>
      </div>

      <form onSubmit={create} className="card card-pad form-row-fluid">
        <div className="field">
          <label>{tr('Ragione sociale / Nome')}</label>
          <input className="input" value={name} onChange={(e) => setName(e.target.value)} placeholder={tr('Impresa Costruzioni SA')} />
        </div>
        <div className="field">
          <label>{tr('Ruolo')}</label>
          <select className="select" value={addrType} onChange={(e) => setAddrType(e.target.value)}>
            <option value="client">{tr('Committente')}</option>
            <option value="contractor">{tr('Impresa')}</option>
            <option value="architect">{tr('Architetto / DL')}</option>
            <option value="supplier">{tr('Fornitore')}</option>
          </select>
        </div>
        <div className="field">
          <label>{tr('NPA')}</label>
          <input className="input mono" value={postCode} onChange={(e) => setPostCode(e.target.value)} placeholder="6900" />
        </div>
        <div className="field">
          <label>{tr('Località')}</label>
          <input className="input" value={place} onChange={(e) => setPlace(e.target.value)} placeholder={tr('Lugano')} />
        </div>
        <div className="field">
          <label>{tr('Email')}</label>
          <input className="input" value={email} onChange={(e) => setEmail(e.target.value)} placeholder={tr('info@impresa.ch')} />
        </div>
        <div className="field">
          <label>{tr('IDI / IVA CH')}</label>
          <input className="input mono" value={vatNum} onChange={(e) => setVatNum(e.target.value)} placeholder="CHE-123.456.789" />
        </div>
        <button type="submit" className="btn btn-primary">
          <Plus size={14} /> {t.newAddress}
        </button>
      </form>

      <div className="card card-scroll">
        <table className="cpn-table">
          <thead>
            <tr>
              <th>{tr('Nome')}</th>
              <th style={{ width: 120 }}>{tr('Ruolo')}</th>
              <th style={{ width: 180 }}>{tr('Località')}</th>
              <th style={{ width: 200 }}>{tr('Email')}</th>
              <th style={{ width: 160 }}>{tr('IDI / IVA')}</th>
            </tr>
          </thead>
          <tbody>
            {list.map((a) => (
              <tr key={a.id}>
                <td style={{ fontWeight: 600 }}>{a.name}</td>
                <td><span className="doc-badge">{a.address_type}</span></td>
                <td>{[a.post_code, a.place].filter(Boolean).join(' ')}</td>
                <td>{a.email ?? '—'}</td>
                <td className="mono">{a.vat_number ?? '—'}</td>
              </tr>
            ))}
            {list.length === 0 && (
              <tr>
                <td colSpan={5} style={{ textAlign: 'center', color: 'var(--text-muted)', padding: 20 }}>
                  {tr('Nessuna anagrafica inserita.')}
                </td>
              </tr>
            )}
          </tbody>
        </table>
      </div>
    </div>
  );
};

/* ==================== 5. AGENT AUDIT LOG & UNDO ==================== */

export const AgentLogView: React.FC<{
  lang: Lang;
  onUndone: () => Promise<void>;
  onNotify: (msg: string, isError?: boolean) => void;
}> = ({ lang, onUndone, onNotify }) => {
  const t = I18N[lang];
  const [entries, setEntries] = useState<CommandLogEntry[]>([]);

  const load = () => {
    invoke<CommandLogEntry[]>('list_command_log', { limit: 80 })
      .then(setEntries)
      .catch((e) => onNotify(trErr(e), true));
  };

  useEffect(load, []);

  const undo = async () => {
    try {
      const msg = await invoke<string | null>('undo_last');
      load();
      await onUndone();
      onNotify(msg || tr('Nessuna operazione annullabile'));
    } catch (e) {
      onNotify(trErr(e), true);
    }
  };

  return (
    <div className="page-pad">
      <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center' }}>
        <div style={{ display: 'flex', alignItems: 'center', gap: 8 }}>
          <History size={16} />
          <strong>{t.agentLog}{' '}{tr('(Transactional Command Log · Agent Diff Review)')}</strong>
        </div>
        <button className="btn btn-primary" onClick={undo}>
          <RotateCcw size={13} /> {t.undo}
        </button>
      </div>

      <div className="card card-scroll">
        <table className="cpn-table">
          <thead>
            <tr>
              <th style={{ width: 62 }}>ID</th>
              <th style={{ width: 82 }}>{tr('Attore')}</th>
              <th style={{ width: 155 }}>{tr('Azione')}</th>
              <th>{tr('Riepilogo')}</th>
              <th style={{ width: 100 }}>{tr('Stato')}</th>
              <th style={{ width: 165 }}>{tr('Timestamp')}</th>
            </tr>
          </thead>
          <tbody>
            {entries.map((e) => (
              <tr key={e.id} style={{ opacity: e.undone ? 0.5 : 1 }}>
                <td className="mono">#{e.id}</td>
                <td>
                  <span className={e.actor === 'mcp' ? 'tag-ok' : 'doc-badge'}>
                    {e.actor.toUpperCase()}
                  </span>
                </td>
                <td className="mono">{e.action}</td>
                <td>{e.summary}</td>
                <td>{e.undone ? <span className="tag-warn">{tr('Annullato')}</span> : <span className="tag-ok">{tr('Attivo')}</span>}</td>
                <td className="mono" style={{ fontSize: 11, color: 'var(--text-muted)' }}>
                  {e.timestamp.replace('T', ' ').slice(0, 19)}
                </td>
              </tr>
            ))}
          </tbody>
        </table>
      </div>
    </div>
  );
};
