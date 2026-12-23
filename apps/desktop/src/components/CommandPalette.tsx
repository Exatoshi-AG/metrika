import { tr, trErr } from '../tr';
import React, { useEffect, useRef, useState } from 'react';
import { invoke } from '@tauri-apps/api/core';
import { Plus, Search, X, AlertTriangle } from 'lucide-react';
import type { AncestorInsertResult, CpnPositionHit } from '../types';
import { I18N, type Lang } from '../i18n';
import { cleanHeadingLabel } from '../utils/crbFormat';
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
  const [query, setQuery] = useState('');
  const [chapterFilter, setChapterFilter] = useState('');
  const [hits, setHits] = useState<CpnPositionHit[]>([]);
  const [elapsedMs, setElapsedMs] = useState<number | null>(null);
  const [loading, setLoading] = useState(false);
  const [selected, setSelected] = useState<CpnPositionHit | null>(null);
  const inputRef = useRef<HTMLInputElement>(null);

  useEffect(() => {
    if (open) {
      setTimeout(() => inputRef.current?.focus(), 40);
    }
  }, [open]);

  useEffect(() => {
    if (!open) return;
    const trimmed = query.trim();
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
        onNotify(trErr(e), true);
      } finally {
        setLoading(false);
      }
    }, 90);
    return () => clearTimeout(timer);
  }, [query, chapterFilter, open]);

  if (!open) return null;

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
          <input
            className="input mono"
            style={{ width: 92, padding: '4px 7px', fontSize: 12 }}
            value={chapterFilter}
            onChange={(e) => setChapterFilter(e.target.value)}
            placeholder={tr('Cap. (241)')}
            aria-label={tr('Chapter filter')}
          />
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
              : hits.length > 0
              ? `${hits.length} ${tr(hits.length === 1 ? 'risultato' : 'risultati')}${elapsedMs !== null ? ` · ${elapsedMs} ms` : ''}`
              : tr('Digita almeno 2 caratteri (es. "acciaio B500B", "scavo fosse 5,00", "casserature")')}
          </span>
          <span className="mono">{tr('FTS5 · CPN/NPK V\'2026')}</span>
        </div>

        <div style={{ flex: 1, display: 'grid', gridTemplateColumns: '1.15fr 1fr', minHeight: 0 }}>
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
        </div>
      </div>
    </div>
  );
};
