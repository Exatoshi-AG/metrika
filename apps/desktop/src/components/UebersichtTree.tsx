import { tr, trStatus } from '../tr';
import React, { useMemo, useState } from 'react';
import {
  ChevronDown,
  ChevronRight,
  FileText,
  Folder,
  FolderOpen,
  FolderPlus,
  Layers,
  Pencil,
  Plus,
  Search,
  Trash2,
} from 'lucide-react';
import {
  formatChf,
  type DocumentSummary,
  type FullDocument,
  type Project,
} from '../types';
import { cleanHeadingLabel } from '../utils/crbFormat';

/* ==================== 1. ÜBERSICHT — BAUMSTRUKTUR (GOLDEN FOLDER TREE) ==================== */

export const DocumentTreePanel: React.FC<{
  fullDoc: FullDocument;
  chapterFilter: string;
  blockFilter: string;
  onSelectChapter: (code: string) => void;
  onSelectBlock: (chapterCode: string, blockCode: string) => void;
  onDeleteChapter?: (code: string, name: string, count: number) => void;
}> = ({ fullDoc, chapterFilter, blockFilter, onSelectChapter, onSelectBlock, onDeleteChapter }) => {
  const [expanded, setExpanded] = useState<Record<string, boolean>>({});

  const tree = useMemo(() => {
    const chMap = new Map<
      string,
      {
        code: string;
        name: string;
        count: number;
        total: number;
        blocks: { code: string; title: string; count: number; total: number }[];
      }
    >();

    for (const ch of fullDoc.chapters) {
      chMap.set(ch.code, { code: ch.code, name: ch.name, count: 0, total: 0, blocks: [] });
    }

    for (const p of fullDoc.positions) {
      if (!chMap.has(p.chapter_code)) {
        chMap.set(p.chapter_code, {
          code: p.chapter_code,
          name: tr('Capitolo {0}', p.chapter_code),
          count: 0,
          total: 0,
          blocks: [],
        });
      }
      const entry = chMap.get(p.chapter_code)!;
      entry.count += 1;
      const amt = p.unit && !p.is_alternative ? parseFloat(p.amount || '0') || 0 : 0;
      entry.total += amt;

      const digits = p.pos_number.replace(/\D/g, '');
      const blkCode = digits.length >= 3 ? `${digits[0]}00` : '000';
      let blk = entry.blocks.find((b) => b.code === blkCode);
      if (!blk) {
        const cleanTitle = cleanHeadingLabel(p.description, p.pos_number, 180) || tr('Blocco {0}', blkCode);
        blk = { code: blkCode, title: cleanTitle, count: 0, total: 0 };
        entry.blocks.push(blk);
      }
      blk.count += 1;
      blk.total += amt;
    }

    return Array.from(chMap.values())
      .filter((c) => c.count > 0)
      .sort((a, b) => (parseInt(a.code, 10) || 9999) - (parseInt(b.code, 10) || 9999));
  }, [fullDoc]);

  const isExpanded = (code: string) => expanded[code] ?? true;

  return (
    <div className="tree-list">
      <button
        className={`tree-row ${chapterFilter === 'ALL' && blockFilter === 'ALL' ? 'active' : ''}`}
        onClick={() => {
          onSelectChapter('ALL');
          onSelectBlock('ALL', 'ALL');
        }}
      >
        <Layers size={14} className="ic-blue" style={{ flexShrink: 0 }} />
        <span className="tree-label">{tr('Tutto il documento')}</span>
        <span className="tree-count mono">{fullDoc.positions.length}</span>
      </button>

      {tree.map((ch) => {
        const open = isExpanded(ch.code);
        const chActive = chapterFilter === ch.code && blockFilter === 'ALL';
        return (
          <div key={ch.code}>
            <div style={{ display: 'flex', alignItems: 'flex-start' }}>
              <button
                className="btn-icon"
                style={{ width: 20, height: 22, marginTop: 2 }}
                onClick={() => setExpanded((prev) => ({ ...prev, [ch.code]: !open }))}
                aria-label={tr('Toggle chapter')}
              >
                {open ? <ChevronDown size={12} /> : <ChevronRight size={12} />}
              </button>
              <button
                className={`tree-row ${chActive ? 'active' : ''}`}
                style={{ paddingLeft: 3 }}
                title={`${ch.code} — ${ch.name} (${ch.count} ${tr('pos.')})`}
                onClick={() => {
                  onSelectChapter(ch.code);
                  onSelectBlock(ch.code, 'ALL');
                }}
              >
                {open ? (
                  <FolderOpen size={14} className="ic-amber" style={{ flexShrink: 0, marginTop: 1 }} />
                ) : (
                  <Folder size={14} className="ic-amber" style={{ flexShrink: 0, marginTop: 1 }} />
                )}
                <span className="tree-label">
                  <strong className="mono">{ch.code}</strong> {ch.name}
                </span>
                <span className="tree-count mono">{ch.count}</span>
              </button>
              {onDeleteChapter && (
                <button
                  type="button"
                  className="btn-icon row-action-trash"
                  style={{ width: 20, height: 22, marginTop: 2, flexShrink: 0 }}
                  title={tr('Elimina capitolo {0} ({1} pos., annullabile con Undo)', ch.code, ch.count)}
                  aria-label={tr('Elimina capitolo {0}', ch.code)}
                  onClick={(e) => {
                    e.stopPropagation();
                    onDeleteChapter(ch.code, ch.name, ch.count);
                  }}
                >
                  <Trash2 size={11} />
                </button>
              )}
            </div>

            {open &&
              ch.blocks.map((blk) => {
                const blkActive = chapterFilter === ch.code && blockFilter === blk.code;
                return (
                  <button
                    key={`${ch.code}-${blk.code}`}
                    className={`tree-row tree-row-sub ${blkActive ? 'active' : ''}`}
                    title={`${ch.code}.${blk.code} — ${blk.title}`}
                    onClick={() => onSelectBlock(ch.code, blk.code)}
                  >
                    <Folder size={12} className="ic-amber" style={{ flexShrink: 0, opacity: 0.85, marginTop: 2 }} />
                    <span className="tree-label">
                      <span className="mono" style={{ fontWeight: 700 }}>{blk.code}</span> — {blk.title}
                    </span>
                    <span className="tree-count mono">
                      {blk.total > 0 ? formatChf(blk.total, 0) : blk.count}
                    </span>
                  </button>
                );
              })}
          </div>
        );
      })}
    </div>
  );
};

/* ==================== 2. COLOR-CODED PROJECTS & DOCUMENTS EXPLORER ==================== */

export const ProjectDocExplorerPanel: React.FC<{
  projects: Project[];
  documents: DocumentSummary[];
  selectedProjId: number | null;
  selectedDocId: number | null;
  onSelectProject: (pid: number) => void;
  onSelectDocument: (did: number) => void;
  onNewProject: () => void;
  onNewDocument: () => void;
  onSeedDemo: () => void;
  onRenameDocument?: (doc: DocumentSummary) => void;
  onDeleteDocument?: (doc: DocumentSummary) => void;
}> = ({
  projects,
  documents,
  selectedProjId,
  selectedDocId,
  onSelectProject,
  onSelectDocument,
  onNewProject,
  onNewDocument,
  onSeedDemo,
  onRenameDocument,
  onDeleteDocument,
}) => {
  const [q, setQ] = useState('');
  const ql = q.trim().toLowerCase();

  const filteredProjs = useMemo(
    () =>
      ql
        ? projects.filter(
            (p) =>
              p.name.toLowerCase().includes(ql) ||
              p.number.toLowerCase().includes(ql) ||
              (p.place || '').toLowerCase().includes(ql)
          )
        : projects,
    [projects, ql]
  );

  const projDocs = useMemo(() => {
    const base = selectedProjId ? documents.filter((d) => d.project_id === selectedProjId) : documents;
    return ql
      ? base.filter(
          (d) =>
            d.title.toLowerCase().includes(ql) ||
            d.number.toLowerCase().includes(ql) ||
            d.doc_type.toLowerCase().includes(ql)
        )
      : base;
  }, [documents, selectedProjId, ql]);

  return (
    <div style={{ display: 'flex', flexDirection: 'column', gap: 8, padding: 8 }}>
      <div style={{ display: 'flex', alignItems: 'center', gap: 5 }}>
        <Search size={13} color="var(--text-muted)" />
        <input
          className="input"
          style={{ padding: '4px 7px', fontSize: 11.5 }}
          value={q}
          onChange={(e) => setQ(e.target.value)}
          placeholder={tr('Filtra progetti o documenti…')}
        />
      </div>

      <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', padding: '2px 2px 0' }}>
        <span style={{ fontSize: 10, fontWeight: 800, textTransform: 'uppercase', letterSpacing: '0.06em', color: 'var(--text-muted)' }}>
          {tr('Progetti (')}{filteredProjs.length})
        </span>
        <button className="btn-icon" onClick={onNewProject} title={tr('Nuovo progetto')}>
          <FolderPlus size={13} className="ic-amber" />
        </button>
      </div>

      <div style={{ display: 'flex', flexDirection: 'column', gap: 2 }}>
        {filteredProjs.map((p) => (
          <button
            key={p.id}
            className={`list-card ${selectedProjId === p.id ? 'selected' : ''}`}
            title={`${p.number} — ${p.name}`}
            onClick={() => onSelectProject(p.id)}
          >
            <div className="list-card-title" style={{ display: 'flex', alignItems: 'flex-start', gap: 5 }}>
              <Folder size={13} className="ic-amber" style={{ flexShrink: 0, marginTop: 1 }} />
              <span className="mono" style={{ color: 'var(--accent)', flexShrink: 0 }}>{p.number}</span>
              <span style={{ whiteSpace: 'normal', wordBreak: 'break-word' }}>{p.name}</span>
            </div>
            <div className="list-card-sub">
              <span>{[p.post_code, p.place].filter(Boolean).join(' ') || 'CH'}</span>
              <span className={`status-pill status-${(p.status || 'attivo').toLowerCase()}`}>
                {trStatus(p.status || 'attivo')}
              </span>
            </div>
          </button>
        ))}

        {projects.length === 0 && (
          <button className="btn btn-primary btn-sm" style={{ justifyContent: 'center' }} onClick={onSeedDemo}>
            {tr('Carica dati demo open-source')}
          </button>
        )}
      </div>

      <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', padding: '6px 2px 0', borderTop: '1px solid var(--border-subtle)' }}>
        <span style={{ fontSize: 10, fontWeight: 800, textTransform: 'uppercase', letterSpacing: '0.06em', color: 'var(--text-muted)' }}>
          {tr('Documenti (')}{projDocs.length})
        </span>
        <button className="btn-icon" disabled={!selectedProjId} onClick={onNewDocument} title={tr('Nuovo documento')}>
          <Plus size={13} className="ic-blue" />
        </button>
      </div>

      <div style={{ display: 'flex', flexDirection: 'column', gap: 2 }}>
        {projDocs.map((d) => (
          <div
            key={d.id}
            role="button"
            tabIndex={0}
            className={`list-card ${selectedDocId === d.id ? 'selected' : ''}`}
            title={`[${d.doc_type}] ${d.number} · ${d.title}`}
            onClick={() => onSelectDocument(d.id)}
            onKeyDown={(e) => {
              if (e.key === 'Enter' || e.key === ' ') {
                e.preventDefault();
                onSelectDocument(d.id);
              }
            }}
          >
            <div className="list-card-title" style={{ display: 'flex', alignItems: 'flex-start', gap: 5 }}>
              <FileText size={12} className="ic-blue" style={{ flexShrink: 0, marginTop: 2 }} />
              <span className="doc-badge mono" style={{ flexShrink: 0 }}>{d.doc_type}</span>
              <span style={{ whiteSpace: 'normal', wordBreak: 'break-word', flex: 1 }}>{d.number} · {d.title}</span>
              {(onRenameDocument || onDeleteDocument) && (
                <span style={{ display: 'inline-flex', gap: 2, flexShrink: 0 }} onClick={(e) => e.stopPropagation()}>
                  {onRenameDocument && (
                    <button
                      type="button"
                      className="btn-icon"
                      style={{ width: 20, height: 20 }}
                      title={tr('Rinomina documento')}
                      aria-label={tr('Rinomina {0}', d.number)}
                      onClick={() => onRenameDocument(d)}
                    >
                      <Pencil size={11} className="ic-blue" />
                    </button>
                  )}
                  {onDeleteDocument && (
                    <button
                      type="button"
                      className="btn-icon row-action-trash"
                      style={{ width: 20, height: 20 }}
                      title={tr('Elimina documento')}
                      aria-label={tr('Elimina {0}', d.number)}
                      onClick={() => onDeleteDocument(d)}
                    >
                      <Trash2 size={11} />
                    </button>
                  )}
                </span>
              )}
            </div>
            <div className="list-card-sub mono">
              <span className={`status-pill status-${(d.status || 'bozza').toLowerCase()}`}>
                {trStatus(d.status)}
              </span>
              <span style={{ fontWeight: 700, color: 'var(--text-primary)' }}>CHF {formatChf(d.net_total)}</span>
            </div>
          </div>
        ))}
      </div>
    </div>
  );
};
