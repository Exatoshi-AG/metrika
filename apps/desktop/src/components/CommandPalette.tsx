import { tr, trErr } from '../tr';
import React, { useEffect, useRef, useState } from 'react';
import { invoke } from '@tauri-apps/api/core';
import { Plus, Search, Sparkles, X, AlertTriangle } from 'lucide-react';
import type {
  AncestorInsertResult,
  CpnPositionHit,
  OpenCatalogInsertResult,
  OpenCatalogItem,
} from '../types';
import { I18N, type Lang } from '../i18n';
import { cleanHeadingLabel } from '../utils/crbFormat';
import { SWISS_26_CANTONS, DE_16_BUNDESLAENDER, IT_20_REGIONI } from '../utils/swissCantons';
import { CrbDescription } from './CrbDescription';

interface Props {
  open: boolean;
  lang: Lang;
  documentId: number | null;
  onClose: () => void;
  onInserted: () => Promise<void>;
  onNotify: (msg: string, isError?: boolean) => void;
}

export const CommandPalette: React.FC<Props> = ({
  open,
  lang,
  documentId,
  onClose,
  onInserted,
  onNotify,
}) => {
  const t = I18N[lang];
  const [catalogMode, setCatalogMode] = useState<'cpn' | 'open'>('cpn');
  const [query, setQuery] = useState('');
  const [chapterFilter, setChapterFilter] = useState('');
  const [hits, setHits] = useState<CpnPositionHit[]>([]);
  const [openHits, setOpenHits] = useState<OpenCatalogItem[]>([]);
  const [elapsedMs, setElapsedMs] = useState<number | null>(null);
  const [loading, setLoading] = useState(false);
  const [selected, setSelected] = useState<CpnPositionHit | null>(null);
  const [selectedOpen, setSelectedOpen] = useState<OpenCatalogItem | null>(null);
  const [openCanton, setOpenCanton] = useState<string>('');
  const inputRef = useRef<HTMLInputElement>(null);

  useEffect(() => {
    if (open) {
      setTimeout(() => inputRef.current?.focus(), 40);
    }
  }, [open]);

  useEffect(() => {
    if (!open) return;
    const trimmed = query.trim();
    if (catalogMode === 'cpn') {
      if (trimmed.length < 2) {
        setHits([]);
        setElapsedMs(null);
        return;
      }
      const timer = setTimeout(async () => {
        setLoading(true);
        const t0 = performance.now();
        try {
          const res = await invoke<CpnPositionHit[]>('search_cpn', {
            query: trimmed,
            chapterCode: chapterFilter.trim() || null,
            lang: null,
            limit: 40,
          });
          setHits(res);
          setElapsedMs(Math.round((performance.now() - t0) * 10) / 10);
          if (res.length > 0) setSelected(res[0]);
        } catch (e) {
          onNotify(String(e), true);
        } finally {
          setLoading(false);
        }
      }, 90);
      return () => clearTimeout(timer);
    } else {
      const timer = setTimeout(async () => {
        setLoading(true);
        const t0 = performance.now();
        try {
          const res = await invoke<OpenCatalogItem[]>('open_catalog_search', {
            query: trimmed || null,
            packSlug: null,
            tradeGroup: null,
            limit: 50,
          });
          setOpenHits(res);
          setElapsedMs(Math.round((performance.now() - t0) * 10) / 10);
          if (res.length > 0) setSelectedOpen(res[0]);
        } catch (e) {
          onNotify(String(e), true);
        } finally {
          setLoading(false);
        }
      }, 80);
      return () => clearTimeout(timer);
    }
  }, [query, chapterFilter, open, catalogMode]);

  if (!open) return null;

  const insertOpenHit = async (item: OpenCatalogItem, tier: 'min' | 'median' | 'max') => {
    if (!documentId) {
      onNotify(t.noDocument, true);
      return;
    }
    try {
      const res = await invoke<OpenCatalogInsertResult>('open_catalog_add_to_document', {
        documentId,
        itemId: item.id,
        lang,
        priceTier: tier,
        regionCode: openCanton || null,
        quantity: '1',
        customUnitPrice: null,
      });
      await onInserted();
      onNotify(
        `+${item.mtk_code} (${res.currency || item.currency || 'CHF'} ${res.computed_unit_price}/${item.unit}${openCanton ? ` · ${openCanton}` : ''} · Kalkulation auto)`
      );
    } catch (e) {
      onNotify(String(e), true);
    }
  };

  const insertHit = async (hit: CpnPositionHit, asReserve: boolean) => {
    if (!documentId) {
      onNotify(t.noDocument, true);
      return;
    }
    try {
      const res = await invoke<AncestorInsertResult>('add_cpn_with_ancestors', {
        documentId,
        cpnPositionId: hit.id,
        asReserve: asReserve || hit.is_reserve,
        quantity: '0',
        unitPrice: '0',
        customText: null,
      });
      await onInserted();
      onNotify(
        tr('+{0}.{1}{2} (+{3} righe con gerarchia CRB)', hit.chapter_code, hit.pos_formatted, asReserve ? ' [R]' : '', res.inserted_positions.length)
      );
    } catch (e) {
      onNotify(trErr(e), true);
    }
  };

  return (
    <div
      className="modal-backdrop"
      onClick={(e) => {
        if (e.target === e.currentTarget) onClose();
      }}
      onKeyDown={(e) => {
        if (e.key === 'Escape') onClose();
      }}
    >
      <div className="modal-card palette-card" role="dialog" aria-label={t.catalog}>
        <div className="modal-head" style={{ gap: 10 }}>
          <div style={{ display: 'flex', alignItems: 'center', gap: 8, flex: 1 }}>
            <Search size={16} />
            <input
              ref={inputRef}
              className="input"
              style={{ border: 'none', background: 'transparent', fontSize: 13.5, padding: '2px 0' }}
              value={query}
              onChange={(e) => setQuery(e.target.value)}
              placeholder={t.searchCpn}
            />
          </div>
          <div className="seg-group" style={{ flexShrink: 0 }}>
            <button
              type="button"
              className={`seg-btn ${catalogMode === 'cpn' ? 'active' : ''}`}
              onClick={() => setCatalogMode('cpn')}
            >
              {tr('CPN CRB')}
            </button>
            <button
              type="button"
              className={`seg-btn ${catalogMode === 'open' ? 'active' : ''}`}
              onClick={() => setCatalogMode('open')}
            >
              <Sparkles size={11} /> OpenCatalog
            </button>
          </div>
          {catalogMode === 'cpn' ? (
            <input
              className="input mono"
              style={{ width: 92, padding: '4px 7px', fontSize: 12 }}
              value={chapterFilter}
              onChange={(e) => setChapterFilter(e.target.value)}
              placeholder={tr('Cap. (241)')}
              aria-label={tr('Chapter filter')}
            />
          ) : (
            <select
              className="select mono"
              style={{ width: 148, padding: '4px 6px', fontSize: 11.5 }}
              value={openCanton}
              onChange={(e) => setOpenCanton(e.target.value)}
              aria-label={tr('Fattore regionale — 26 Cantoni CH, 16 Bundesländer DE, 20 Regioni IT')}
            >
              <option value="">Base (1.00×)</option>
              <optgroup label={tr('CH · 26 Cantoni')}>
                {SWISS_26_CANTONS.map((c) => (
                  <option key={c.code} value={c.code}>
                    {c.code} ({c.factor.toFixed(2)}×)
                  </option>
                ))}
              </optgroup>
              <optgroup label={tr('DE · 16 Bundesländer')}>
                {DE_16_BUNDESLAENDER.map((c) => (
                  <option key={c.code} value={c.code}>
                    {c.code} ({c.factor.toFixed(2)}×)
                  </option>
                ))}
              </optgroup>
              <optgroup label={tr('IT · 20 Regioni')}>
                {IT_20_REGIONI.map((c) => (
                  <option key={c.code} value={c.code}>
                    {c.code} ({c.factor.toFixed(2)}×)
                  </option>
                ))}
              </optgroup>
            </select>
          )}
          <button className="btn-icon" onClick={onClose} aria-label={t.close}>
            <X size={16} />
          </button>
        </div>

        <div
          style={{
            padding: '6px 14px',
            borderBottom: '1px solid var(--border-subtle)',
            fontSize: 11,
            color: 'var(--text-muted)',
            display: 'flex',
            justifyContent: 'space-between',
          }}
        >
          <span>
            {loading
              ? tr('Ricerca FTS5…')
              : catalogMode === 'open'
              ? `${openHits.length} OpenCatalog CH${elapsedMs !== null ? ` · ${elapsedMs} ms` : ''}`
              : hits.length > 0
              ? `${hits.length} ${tr(hits.length === 1 ? tr('risultato') : tr('risultati'))}${elapsedMs !== null ? ` · ${elapsedMs} ms` : ''}`
              : tr('Digita almeno 2 caratteri (es. "acciaio B500B", "scavo fosse 5,00", "casserature")')}
          </span>
          <span className="mono">
            {catalogMode === 'open' ? 'FTS5 · OpenCatalog CH (Exatoshi AG)' : tr("FTS5 · CPN/NPK V'2026")}
          </span>
        </div>

        <div style={{ flex: 1, display: 'grid', gridTemplateColumns: '1.15fr 1fr', minHeight: 0 }}>
          {catalogMode === 'open' ? (
            <>
              <div style={{ overflowY: 'auto', borderRight: '1px solid var(--border-subtle)' }}>
                {openHits.map((it) => {
                  const active = selectedOpen?.id === it.id;
                  const title =
                    lang === 'de'
                      ? it.title_de || it.title_it
                      : lang === 'fr'
                      ? it.title_fr || it.title_it
                      : lang === 'en'
                      ? it.title_en || it.title_it
                      : it.title_it;
                  return (
                    <button
                      key={it.id}
                      onClick={() => setSelectedOpen(it)}
                      onDoubleClick={() => insertOpenHit(it, 'median')}
                      className={`list-card ${active ? 'selected' : ''}`}
                      style={{ borderRadius: 0, borderBottom: '1px solid var(--border-subtle)', padding: '9px 12px' }}
                    >
                      <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', gap: 6 }}>
                        <span className="mono" style={{ fontWeight: 700, fontSize: 12, color: 'var(--ok-green)' }}>
                          {it.mtk_code}
                        </span>
                        <span className="mono" style={{ fontSize: 11, fontWeight: 700 }}>
                          {it.currency || 'CHF'} {it.price_median_chf} / {it.unit}
                        </span>
                      </div>
                      <div style={{ fontSize: 12, color: 'var(--text-primary)', marginTop: 2 }}>{title}</div>
                    </button>
                  );
                })}
              </div>
              <div style={{ padding: 14, overflowY: 'auto', display: 'flex', flexDirection: 'column', gap: 10 }}>
                {selectedOpen ? (
                  <>
                    <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between' }}>
                      <span className="tag-ok mono">{selectedOpen.mtk_code}</span>
                      <span className="mono" style={{ fontWeight: 700 }}>
                        {selectedOpen.currency || 'CHF'} {selectedOpen.price_min_chf} – {selectedOpen.price_median_chf} – {selectedOpen.price_max_chf} / {selectedOpen.unit}
                      </span>
                    </div>
                    <div style={{ fontWeight: 700, fontSize: 13 }}>{selectedOpen.title_it}</div>
                    <div style={{ fontSize: 12, color: 'var(--text-secondary)', lineHeight: 1.45 }}>
                      {selectedOpen.description_it}
                    </div>
                    <div className="card card-pad mono" style={{ fontSize: 11, background: 'var(--bg-canvas)' }}>
                      {tr('Kalkulation 4 elem.:')}{' '}{selectedOpen.labor_hours}h × {selectedOpen.currency || 'CHF'} {selectedOpen.labor_rate_chf}{' '}· Mat. {selectedOpen.currency || 'CHF'}{' '}{selectedOpen.material_cost_chf}{' '}· Macch. {selectedOpen.currency || 'CHF'}{' '}{selectedOpen.equipment_cost_chf}{' '}{tr('· Utile')}{' '}{selectedOpen.risk_profit_pct}%
                    </div>
                    <div style={{ marginTop: 'auto', display: 'flex', gap: 6 }}>
                      <button className="btn btn-sm" disabled={!documentId} onClick={() => insertOpenHit(selectedOpen, 'min')}>
                        Min ({selectedOpen.price_min_chf})
                      </button>
                      <button className="btn btn-primary btn-sm" style={{ flex: 1, justifyContent: 'center' }} disabled={!documentId} onClick={() => insertOpenHit(selectedOpen, 'median')}>
                        <Plus size={13} />{' '}{tr('Mediana')} ({selectedOpen.currency || 'CHF'} {selectedOpen.price_median_chf})
                      </button>
                      <button className="btn btn-sm" disabled={!documentId} onClick={() => insertOpenHit(selectedOpen, 'max')}>
                        Max ({selectedOpen.price_max_chf})
                      </button>
                    </div>
                  </>
                ) : (
                  <div style={{ color: 'var(--text-muted)', marginTop: 24, textAlign: 'center' }}>
                    {tr('Installa un pack dallo Store DB per cercare voci OpenCatalog CH in IT/DE/FR/EN.')}
                  </div>
                )}
              </div>
            </>
          ) : (
            <>
              <div style={{ overflowY: 'auto', borderRight: '1px solid var(--border-subtle)' }}>
            {hits.map((h) => {
              const active = selected?.id === h.id;
              return (
                <button
                  key={h.id}
                  onClick={() => setSelected(h)}
                  onDoubleClick={() => insertHit(h, h.is_reserve)}
                  className={`list-card ${active ? 'selected' : ''}`}
                  style={{ borderRadius: 0, borderBottom: '1px solid var(--border-subtle)', padding: '9px 12px' }}
                >
                  <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', gap: 6 }}>
                    <span className="mono" style={{ fontWeight: 700, fontSize: 12, color: h.is_reserve ? 'var(--reserve-red)' : 'var(--accent)' }}>
                      {h.chapter_code} · {h.pos_formatted}
                      {h.is_reserve && <span className="badge-r" style={{ marginLeft: 6 }}>R</span>}
                    </span>
                    <span className="mono" style={{ fontSize: 11, color: 'var(--text-muted)' }}>
                      {h.unit || '—'} · {h.language.toUpperCase()}/{h.edition_year}
                    </span>
                  </div>
                  <div style={{ fontSize: 12, color: 'var(--text-primary)', marginTop: 2, overflow: 'hidden', display: '-webkit-box', WebkitLineClamp: 2, WebkitBoxOrient: 'vertical' }}>
                    {cleanHeadingLabel(h.text, h.pos_formatted, 140)}
                  </div>
                </button>
              );
            })}
          </div>

          <div style={{ padding: 14, overflowY: 'auto', display: 'flex', flexDirection: 'column', gap: 10 }}>
            {selected ? (
              <>
                <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between' }}>
                  <span className="doc-badge mono">
                    {selected.chapter_code} {selected.language.toUpperCase()}/{selected.edition_year}
                  </span>
                  <span className="mono" style={{ fontWeight: 700 }}>
                    {selected.pos_formatted} {selected.unit ? `(${selected.unit})` : ''}
                  </span>
                </div>
                <div style={{ fontWeight: 600, fontSize: 12.5, color: 'var(--text-secondary)' }}>
                  {selected.chapter_name}
                </div>
                <div
                  style={{
                    background: 'var(--bg-canvas)',
                    padding: 11,
                    borderRadius: 6,
                    border: '1px solid var(--border-subtle)',
                  }}
                >
                  <CrbDescription
                    raw={selected.text}
                    posNumber={selected.pos_formatted}
                    unit={selected.unit}
                    isReserve={selected.is_reserve}
                  />
                </div>
                <div style={{ marginTop: 'auto', display: 'flex', gap: 8 }}>
                  <button
                    className="btn btn-primary"
                    style={{ flex: 1, justifyContent: 'center' }}
                    disabled={!documentId}
                    onClick={() => insertHit(selected, false)}
                  >
                    <Plus size={14} /> {t.insertNormal}
                  </button>
                  <button
                    className="btn btn-danger"
                    disabled={!documentId}
                    onClick={() => insertHit(selected, true)}
                  >
                    <AlertTriangle size={14} /> {t.insertReserve}
                  </button>
                </div>
              </>
            ) : (
              <div style={{ color: 'var(--text-muted)', marginTop: 24, textAlign: 'center' }}>
                {tr('Seleziona una posizione per vedere il testo integrale CRB e inserirla con 1 clic.')}
              </div>
            )}
          </div>
            </>
          )}
        </div>
      </div>
    </div>
  );
};
