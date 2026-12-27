import { tr, trErr } from '../tr';
import React, { useEffect, useState } from 'react';
import { invoke } from '@tauri-apps/api/core';
import { ArrowRight, BookOpen, Search, ShoppingBag, Sparkles, X } from 'lucide-react';
import type {
  AncestorInsertResult,
  CpnChapterSummary,
  CpnPositionHit,
  OpenCatalogInsertResult,
  OpenCatalogItem,
  OpenCatalogPack,
  OpenCatalogTradeGroup,
} from '../types';
import { reflowCrbText, getCrbLevel, displayPosNumber } from '../utils/crbFormat';
import { SWISS_26_CANTONS, DE_16_BUNDESLAENDER, IT_20_REGIONI } from '../utils/swissCantons';
import { CrbDescription } from './CrbDescription';

interface Props {
  documentId: number;
  lang?: string;
  onInserted: () => Promise<void>;
  onClose: () => void;
  onOpenStore?: () => void;
  onNotify: (msg: string, isError?: boolean) => void;
}

/**
 * Dual-pane Catalog <-> Document editor:
 * browse 173 V'2026 CRB chapters or run instant FTS5 search, double-click (or click ->)
 * to insert a CPN position TOGETHER with its entire 5-level ancestor hierarchy
 * (000 -> 500 -> 510 -> 511 -> 511.100 -> 511.111) automatically!
 */
export const SplitCpnPane: React.FC<Props> = ({
  documentId,
  lang = 'it',
  onInserted,
  onClose,
  onOpenStore,
  onNotify,
}) => {
  const [source, setSource] = useState<'cpn' | 'open'>('cpn');
  const [mode, setMode] = useState<'tree' | 'search'>('tree');
  const [chapters, setChapters] = useState<CpnChapterSummary[]>([]);
  const [selChapter, setSelChapter] = useState<string>('241');
  const [prefix, setPrefix] = useState('');
  const [searchQ, setSearchQ] = useState('');
  const [hits, setHits] = useState<CpnPositionHit[]>([]);
  const [varTarget, setVarTarget] = useState<CpnPositionHit | null>(null);
  const [varText, setVarText] = useState('');
  const [varQty, setVarQty] = useState('0');
  const [varPrice, setVarPrice] = useState('0');
  const [varReserve, setVarReserve] = useState(false);
  const [expandedZeros, setExpandedZeros] = useState<Record<number, boolean>>({});

  // OpenCatalog CH state
  const [openPacks, setOpenPacks] = useState<OpenCatalogPack[]>([]);
  const [selPack, setSelPack] = useState<string>('');
  const [openTrades, setOpenTrades] = useState<OpenCatalogTradeGroup[]>([]);
  const [selTrade, setSelTrade] = useState<string>('');
  const [openQuery, setOpenQuery] = useState('');
  const [openRegion, setOpenRegion] = useState<string>('');
  const [openTier, setOpenTier] = useState<'min' | 'median' | 'max'>('median');
  const [openItems, setOpenItems] = useState<OpenCatalogItem[]>([]);

  useEffect(() => {
    invoke<CpnChapterSummary[]>('list_cpn_chapters', {
      lang: null,
      versionYear: 2026,
      installedOnly: true,
      query: null,
    })
      .then((list) => {
        setChapters(list);
        if (list.length > 0 && !list.some((c) => c.code === selChapter)) {
          setSelChapter(list[0].code);
        }
        if (list.length === 0) {
          setSource('open');
        }
      })
      .catch((e) => onNotify(trErr(e), true));

    invoke<OpenCatalogPack[]>('open_catalog_list_packs')
      .then((packs) => {
        setOpenPacks(packs);
      })
      .catch(() => {});
  }, []);

  useEffect(() => {
    if (source !== 'open') return;
    invoke<OpenCatalogTradeGroup[]>('open_catalog_list_trade_groups', {
      packSlug: selPack || null,
    })
      .then(setOpenTrades)
      .catch(() => {});
  }, [source, selPack, openPacks]);

  useEffect(() => {
    if (source !== 'open') return;
    const timer = setTimeout(() => {
      invoke<OpenCatalogItem[]>('open_catalog_search', {
        query: openQuery.trim() || null,
        packSlug: selPack || null,
        tradeGroup: selTrade || null,
        limit: 120,
      })
        .then(setOpenItems)
        .catch((e) => onNotify(String(e), true));
    }, 80);
    return () => clearTimeout(timer);
  }, [source, openQuery, selPack, selTrade, openPacks]);

  const insertOpenItem = async (item: OpenCatalogItem) => {
    try {
      const res = await invoke<OpenCatalogInsertResult>('open_catalog_add_to_document', {
        documentId,
        itemId: item.id,
        lang,
        priceTier: openTier,
        regionCode: openRegion || null,
        quantity: '1',
        customUnitPrice: null,
      });
      await onInserted();
      const cur = openPacks.find((p) => p.slug === item.pack_slug)?.currency || 'CHF';
      onNotify(
        `+${item.mtk_code} (${cur} ${res.computed_unit_price}/${item.unit}${res.kalkulation_saved ? ' · Kalkulation 4 elem. auto' : ''})`
      );
    } catch (e) {
      onNotify(String(e), true);
    }
  };

  useEffect(() => {
    if (mode === 'tree') {
      if (!selChapter) return;
      const ch = chapters.find((c) => c.code === selChapter);
      invoke<CpnPositionHit[]>('get_cpn_tree', {
        chapterCode: selChapter,
        prefix: prefix.trim() || null,
        lang: ch?.language || 'it',
        versionYear: ch?.version_year || 2026,
        limit: 180,
      })
        .then(setHits)
        .catch((e) => onNotify(trErr(e), true));
    } else {
      if (searchQ.trim().length < 2) {
        setHits([]);
        return;
      }
      const timer = setTimeout(() => {
        invoke<CpnPositionHit[]>('search_cpn', {
          query: searchQ.trim(),
          chapterCode: null,
          lang: null,
          limit: 50,
        })
          .then(setHits)
          .catch((e) => onNotify(trErr(e), true));
      }, 90);
      return () => clearTimeout(timer);
    }
  }, [mode, selChapter, prefix, searchQ, chapters]);

  const insertWithAncestors = async (
    hit: CpnPositionHit,
    asReserve = false,
    qty = '0',
    price = '0',
    customText?: string
  ) => {
    try {
      const res = await invoke<AncestorInsertResult>('add_cpn_with_ancestors', {
        documentId,
        cpnPositionId: hit.id,
        asReserve: asReserve || hit.is_reserve,
        quantity: qty,
        unitPrice: price,
        customText: customText || null,
      });
      await onInserted();
      const extra = Math.max(0, res.inserted_positions.length - 1);
      onNotify(
        `+${hit.chapter_code}.${hit.pos_formatted}${extra > 0 ? ' ' + tr('(+{0} titoli padri CRB)', extra) : ''}`
      );
    } catch (e) {
      onNotify(trErr(e), true);
    }
  };

  const handleClickInsert = (hit: CpnPositionHit) => {
    // If position contains CRB variable placeholders (`......`) or is reserve, offer quick fill-in dialog
    if (hit.text.includes('....') || hit.is_reserve) {
      setVarTarget(hit);
      setVarText(reflowCrbText(hit.text));
      setVarQty('0');
      setVarPrice('0');
      setVarReserve(true);
    } else {
      insertWithAncestors(hit);
    }
  };

  return (
    <aside className="split-catalog-pane" aria-label={tr('Catalogo CPN 2026 Split')}>
      <div className="drawer-head">
        <div style={{ display: 'flex', alignItems: 'center', gap: 4 }}>
          <button
            className={`btn btn-sm ${source === 'cpn' ? 'btn-primary' : ''}`}
            onClick={() => setSource('cpn')}
            title={tr("Catalogo CPN V'2026")}
          >
            <BookOpen size={11} />{' '}{tr('CPN')}
          </button>
          <button
            className={`btn btn-sm ${source === 'open' ? 'btn-primary' : ''}`}
            onClick={() => setSource('open')}
            title={tr('Metrika OpenCatalog CH (Prezzi & Kalkulation)')}
          >
            <Sparkles size={11} /> OpenCatalog
          </button>
        </div>
        <div style={{ display: 'flex', gap: 4 }}>
          {source === 'cpn' && (
            <>
              <button
                className={`btn btn-sm ${mode === 'tree' ? 'btn-primary' : ''}`}
                onClick={() => setMode('tree')}
              >
                {tr('Albero')}
              </button>
              <button
                className={`btn btn-sm ${mode === 'search' ? 'btn-primary' : ''}`}
                onClick={() => setMode('search')}
              >
                <Search size={11} /> FTS5
              </button>
            </>
          )}
          {onOpenStore && (
            <button className="btn-icon" onClick={onOpenStore} title={tr('Store DB Metrika')}>
              <ShoppingBag size={13} className="ic-emerald" />
            </button>
          )}
          <button className="btn-icon" onClick={onClose} title={tr('Chiudi pannello catalogo')}>
            <X size={14} />
          </button>
        </div>
      </div>

      {source === 'open' ? (
        <>
          <div style={{ padding: 8, borderBottom: '1px solid var(--border-subtle)', display: 'flex', flexDirection: 'column', gap: 6 }}>
            <input
              className="input"
              value={openQuery}
              onChange={(e) => setOpenQuery(e.target.value)}
              placeholder={tr('Cerca IT/DE/FR/EN (es. cappotto, PV, pompa di calore)…')}
            />
            {openPacks.length > 0 && (
              <>
                <select className="select" value={selPack} onChange={(e) => { setSelPack(e.target.value); setSelTrade(''); }}>
                  <option value="">{tr('Tutti i pack (')}{openPacks.length})</option>
                  {openPacks.map((p) => (
                    <option key={p.slug} value={p.slug}>
                      {p.name} ({p.item_count})
                    </option>
                  ))}
                </select>
                <select className="select" value={selTrade} onChange={(e) => setSelTrade(e.target.value)}>
                  <option value="">{tr('Tutti i mestieri (')}{openTrades.length})</option>
                  {openTrades.map((tg) => (
                    <option key={tg.trade_group} value={tg.trade_group}>
                      {tg.trade_group} ({tg.item_count})
                    </option>
                  ))}
                </select>
                <div style={{ display: 'flex', gap: 4 }}>
                  <select
                    className="select mono"
                    style={{ flex: 1, fontSize: 11 }}
                    value={openRegion}
                    onChange={(e) => setOpenRegion(e.target.value)}
                    title={tr('Fattore regionale — 26 Cantoni CH, 16 Bundesländer DE, 20 Regioni IT')}
                  >
                    <option value="">{tr('Mediana base (1.00×)')}</option>
                    <optgroup label={tr('CH · 26 Cantoni (CHF)')}>
                      {SWISS_26_CANTONS.map((c) => (
                        <option key={c.code} value={c.code}>
                          {c.code} {c.name} ({c.factor.toFixed(2)}×)
                        </option>
                      ))}
                    </optgroup>
                    <optgroup label={tr('DE · 16 Bundesländer (EUR)')}>
                      {DE_16_BUNDESLAENDER.map((c) => (
                        <option key={c.code} value={c.code}>
                          {c.code} {c.name} ({c.factor.toFixed(2)}×)
                        </option>
                      ))}
                    </optgroup>
                    <optgroup label={tr('IT · 20 Regioni (EUR)')}>
                      {IT_20_REGIONI.map((c) => (
                        <option key={c.code} value={c.code}>
                          {c.code} {c.name} ({c.factor.toFixed(2)}×)
                        </option>
                      ))}
                    </optgroup>
                  </select>
                  <select
                    className="select mono"
                    style={{ width: 92, fontSize: 11 }}
                    value={openTier}
                    onChange={(e) => setOpenTier(e.target.value as 'min' | 'median' | 'max')}
                    title={tr('Fascia prezzo indicativo')}
                  >
                    <option value="min">Min</option>
                    <option value="median">{tr('Mediana')}</option>
                    <option value="max">Max</option>
                  </select>
                </div>
              </>
            )}
          </div>

          <div style={{ flex: 1, overflowY: 'auto' }}>
            {openPacks.length === 0 ? (
              <div style={{ padding: 16, textAlign: 'center', display: 'flex', flexDirection: 'column', gap: 10, alignItems: 'center' }}>
                <ShoppingBag size={26} className="ic-emerald" />
                <div style={{ fontWeight: 700, fontSize: 12.5 }}>{tr('Nessun pack OpenCatalog installato')}</div>
                <div style={{ fontSize: 11.5, color: 'var(--text-secondary)' }}>
                  {tr('Installa gratis')}{' '}<strong>Metrika OpenCatalog CH Starter</strong>{' '}{tr('o attiva')}{' '}<strong>{tr('OpenCatalog CH 2027 Unlimited')}</strong>{' '}{tr('in 1 clic dallo Store!')}
                </div>
                {onOpenStore && (
                  <button className="btn btn-primary btn-sm" onClick={onOpenStore}>
                    <ShoppingBag size={12} />{' '}{tr('Apri Store DB (1-Clic)')}
                  </button>
                )}
              </div>
            ) : (
              openItems.map((it) => {
                const title =
                  lang === 'de'
                    ? it.title_de || it.title_it
                    : lang === 'fr'
                    ? it.title_fr || it.title_it
                    : lang === 'en'
                    ? it.title_en || it.title_it
                    : it.title_it;
                const factor = openRegion && it.region_factors[openRegion] ? it.region_factors[openRegion] : 1;
                const rawP =
                  openTier === 'min'
                    ? parseFloat(it.price_min_chf)
                    : openTier === 'max'
                    ? parseFloat(it.price_max_chf)
                    : parseFloat(it.price_median_chf);
                const dispPrice = (rawP * factor).toFixed(2);
                const cur = openPacks.find((p) => p.slug === it.pack_slug)?.currency || 'CHF';
                return (
                  <div
                    key={it.id}
                    onDoubleClick={() => insertOpenItem(it)}
                    className="split-cpn-item"
                  >
                    <div style={{ flex: 1, minWidth: 0 }}>
                      <div style={{ display: 'flex', alignItems: 'center', gap: 5, marginBottom: 2, flexWrap: 'wrap' }}>
                        <span className="mono" style={{ fontWeight: 700, fontSize: 11, color: 'var(--ok-green)' }}>
                          {it.mtk_code}
                        </span>
                        <span className="mono split-cpn-unit">{it.unit}</span>
                        <span className="mono" style={{ fontSize: 11, fontWeight: 700, marginLeft: 'auto' }}>
                          {cur} {dispPrice}
                        </span>
                      </div>
                      <div style={{ fontSize: 11.8, fontWeight: 600, lineHeight: 1.3 }}>{title}</div>
                      <div style={{ fontSize: 10.5, color: 'var(--text-muted)', marginTop: 2 }}>
                        {it.trade_group} · min {it.price_min_chf} / max {it.price_max_chf}
                      </div>
                    </div>
                    <button
                      className="btn btn-sm"
                      style={{ flexShrink: 0, alignSelf: 'flex-start' }}
                      title={tr('Inserisci con Kalkulation automatica 4 elementi')}
                      onClick={(e) => {
                        e.stopPropagation();
                        insertOpenItem(it);
                      }}
                    >
                      <ArrowRight size={12} />
                    </button>
                  </div>
                );
              })
            )}
          </div>
        </>
      ) : (
        <>
          <div style={{ padding: 8, borderBottom: '1px solid var(--border-subtle)', display: 'flex', flexDirection: 'column', gap: 6 }}>
            {mode === 'tree' ? (
              <>
                <select
                  className="select"
                  value={selChapter}
                  onChange={(e) => {
                    setSelChapter(e.target.value);
                    setPrefix('');
                  }}
                >
                  {chapters.map((c) => (
                    <option key={c.id} value={c.code}>
                      {c.code} {c.language.toUpperCase()}/{c.edition_year} — {c.name}
                    </option>
                  ))}
                </select>
                <input
                  className="input mono"
                  value={prefix}
                  onChange={(e) => setPrefix(e.target.value)}
                  placeholder={tr('Prefisso paragrafo (es. 511 o 211.1)…')}
                />
              </>
            ) : (
              <input
                className="input"
                value={searchQ}
                onChange={(e) => setSearchQ(e.target.value)}
                placeholder={tr('Cerca in tutte le posizioni (es. acciaio B500B, scavo)…')}
              />
            )}
            <div style={{ fontSize: 10.5, color: 'var(--text-muted)' }}>
              {tr('Doppio clic o → inserisce automaticamente l\'intera gerarchia padre CRB (000→100→110→111).')}
            </div>
          </div>

          <div style={{ flex: 1, overflowY: 'auto' }}>
        {hits.map((h) => {
          const disp = displayPosNumber(h.pos_formatted);
          const lvl = getCrbLevel(h.pos_formatted, h.unit);
          const bg = h.is_reserve
            ? 'var(--reserve-bg)'
            : lvl === 'hundred'
            ? 'var(--row-hundred-bg)'
            : lvl === 'ten' || lvl === 'zero' || lvl === 'zero_sub'
            ? 'var(--row-ten-bg)'
            : undefined;
          return (
            <div
              key={`${h.chapter_code}-${h.id}-${h.pos_formatted}`}
              onDoubleClick={() => handleClickInsert(h)}
              className="split-cpn-item"
              style={{ background: bg }}
            >
              <div style={{ flex: 1, minWidth: 0 }}>
                <div style={{ display: 'flex', alignItems: 'center', gap: 5, marginBottom: 3 }}>
                  <span
                    className="mono"
                    style={{
                      fontWeight: 700,
                      fontSize: 11.5,
                      color: h.is_reserve ? 'var(--reserve-red)' : 'var(--accent)',
                    }}
                  >
                    {mode === 'search' ? `${h.chapter_code}.` : ''}
                    {disp}
                  </span>
                  {h.is_reserve && <span className="badge-r">R</span>}
                  {h.unit && (
                    <span className="mono split-cpn-unit">{h.unit}</span>
                  )}
                </div>
                <CrbDescription
                  raw={h.text}
                  posNumber={h.pos_formatted}
                  unit={h.unit}
                  isReserve={h.is_reserve}
                  collapsedZero={!(expandedZeros[h.id] ?? false)}
                  onToggleZero={() =>
                    setExpandedZeros((prev) => ({ ...prev, [h.id]: !prev[h.id] }))
                  }
                  compact
                />
              </div>
              <button
                className="btn btn-sm"
                style={{ flexShrink: 0, alignSelf: 'flex-start' }}
                title={tr('Inserisci nel documento con padri CRB')}
                onClick={(e) => {
                  e.stopPropagation();
                  handleClickInsert(h);
                }}
              >
                <ArrowRight size={12} />
              </button>
            </div>
          );
        })}
          </div>
        </>
      )}

      {/* Quick CRB Variable / Reserve "R" editor modal */}
      {varTarget && (
        <div className="modal-backdrop" onClick={(e) => e.target === e.currentTarget && setVarTarget(null)}>
          <form
            className="modal-card"
            onSubmit={async (e) => {
              e.preventDefault();
              await insertWithAncestors(varTarget, varReserve, varQty, varPrice, varText);
              setVarTarget(null);
            }}
          >
            <div className="modal-head">
              <span>
                {tr('Compila Variabile / Riserva R —')}{' '}{varTarget.chapter_code}.{varTarget.pos_formatted}
              </span>
              <button type="button" className="btn-icon" onClick={() => setVarTarget(null)}>
                <X size={15} />
              </button>
            </div>
            <div className="modal-body">
              <div className="field">
                <label>{tr('Testo posizione (sostituisci i puntini `......` con la specifica di progetto)')}</label>
                <textarea
                  className="textarea"
                  style={{ minHeight: 120, color: varReserve ? 'var(--reserve-red)' : undefined }}
                  value={varText}
                  onChange={(e) => setVarText(e.target.value)}
                />
              </div>
              {varTarget.unit && (
                <div className="grid-2">
                  <div className="field">
                    <label>{tr('Quantità (')}{varTarget.unit})</label>
                    <input className="input mono" value={varQty} onChange={(e) => setVarQty(e.target.value)} />
                  </div>
                  <div className="field">
                    <label>{tr('Prezzo unitario CHF')}</label>
                    <input className="input mono" value={varPrice} onChange={(e) => setVarPrice(e.target.value)} />
                  </div>
                </div>
              )}
              <label style={{ display: 'flex', alignItems: 'center', gap: 8, color: 'var(--reserve-red)', fontWeight: 600 }}>
                <input type="checkbox" checked={varReserve} onChange={(e) => setVarReserve(e.target.checked)} />
                {tr('Contrassegna in rosso CRB ("R" — campo variabile/riserva modificato)')}
              </label>
            </div>
            <div className="modal-foot">
              <button type="button" className="btn" onClick={() => setVarTarget(null)}>
                {tr('Annulla')}
              </button>
              <button type="submit" className="btn btn-primary">
                {tr('Inserisci con gerarchia CRB')}
              </button>
            </div>
          </form>
        </div>
      )}
    </aside>
  );
};
