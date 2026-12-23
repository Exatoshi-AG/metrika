import { tr, trErr } from '../tr';
import React, { useEffect, useState } from 'react';
import { invoke } from '@tauri-apps/api/core';
import { ArrowRight, BookOpen, Search, X } from 'lucide-react';
import type { AncestorInsertResult, CpnChapterSummary, CpnPositionHit } from '../types';
import { reflowCrbText, getCrbLevel, displayPosNumber } from '../utils/crbFormat';
import { CrbDescription } from './CrbDescription';

interface Props {
  documentId: number;
  onInserted: () => Promise<void>;
  onClose: () => void;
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
  onInserted,
  onClose,
  onNotify,
}) => {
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
      })
      .catch((e) => onNotify(trErr(e), true));
  }, []);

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
        <div style={{ display: 'flex', alignItems: 'center', gap: 6, fontWeight: 700, fontSize: 12.5 }}>
          <BookOpen size={14} />{' '}{tr('Catalogo CPN V\'2026')}
        </div>
        <div style={{ display: 'flex', gap: 4 }}>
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
          <button className="btn-icon" onClick={onClose} title={tr('Chiudi pannello catalogo')}>
            <X size={14} />
          </button>
        </div>
      </div>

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
