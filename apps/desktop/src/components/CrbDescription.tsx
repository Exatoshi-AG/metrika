import { tr } from '../tr';
import React from 'react';
import { ChevronDown, ChevronRight } from 'lucide-react';
import {
  parseCrbDescription,
  type CrbLevel,
  type CrbParagraph,
} from '../utils/crbFormat';

interface CrbDescriptionProps {
  raw: string;
  posNumber: string;
  unit?: string | null;
  isReserve?: boolean;
  isAlternative?: boolean;
  /** Kurztext (abbreviated) vs Volltext (full reflowed Swiss prose) */
  shortMode?: boolean;
  /** Whether a 000 Condizioni block is currently collapsed */
  collapsedZero?: boolean;
  onToggleZero?: () => void;
  /** Compact variant for Catalog / SplitPane / CommandPalette */
  compact?: boolean;
}

const LEAD_LABEL_RE =
  /^((?:Computo|Ausmass|Métré|Portata|Isolamento acustico|Protezione antincendio|Requisito SIA [0-9]+|Marca,\s*tipo|Tipo,\s*marca|Prodotto|Descrizione):?)\s+(.*)$/i;

const VAR_SPLIT_RE = /(\.{4,}|……)/g;

function renderRichInline(text: string): React.ReactNode {
  // Highlight CRB variable dot-slots (`......`) as clean subtle fill markers
  const renderVarAware = (segment: string, keyPrefix: string) => {
    if (!VAR_SPLIT_RE.test(segment)) return segment;
    VAR_SPLIT_RE.lastIndex = 0;
    const parts = segment.split(VAR_SPLIT_RE);
    return parts.map((part, i) =>
      /^\.{4,}$|^……$/.test(part) ? (
        <span key={`${keyPrefix}-v-${i}`} className="crb-var-slot" title={tr('Campo variabile CRB da compilare')}>
          ………………
        </span>
      ) : (
        <React.Fragment key={`${keyPrefix}-t-${i}`}>{part}</React.Fragment>
      )
    );
  };

  // Highlight technical lead labels (`Computo:`, `Portata:`, `Protezione antincendio:`, etc.)
  const lead = text.match(LEAD_LABEL_RE);
  if (lead) {
    return (
      <>
        <span className="crb-spec-label">{lead[1]}</span>{' '}
        {renderVarAware(lead[2], 'lead')}
      </>
    );
  }
  return renderVarAware(text, 'plain');
}

function renderParagraph(
  p: CrbParagraph,
  idx: number,
  shortMode: boolean,
  level: CrbLevel
): React.ReactNode {
  if (p.kind === 'bullet') {
    return (
      <div key={idx} className={`crb-p crb-p-bullet ${shortMode ? 'crb-clamp-2' : ''}`}>
        <span className="crb-bullet-dot" aria-hidden="true">•</span>
        <span className="crb-bullet-body">{renderRichInline(p.text)}</span>
      </div>
    );
  }
  if (p.kind === 'variable') {
    return (
      <div key={idx} className="crb-p crb-p-var">
        {renderRichInline(p.text)}
      </div>
    );
  }
  if (p.kind === 'computo') {
    return (
      <div key={idx} className="crb-p crb-p-computo">
        {renderRichInline(p.text)}
      </div>
    );
  }
  if (p.kind === 'reserve') {
    return (
      <div key={idx} className={`crb-p crb-p-reserve ${shortMode ? 'crb-clamp-2' : ''}`}>
        {renderRichInline(p.text)}
      </div>
    );
  }
  const shouldClamp = shortMode && level !== 'leaf';
  return (
    <div key={idx} className={`crb-p ${shouldClamp ? 'crb-clamp-2' : ''}`}>
      {renderRichInline(p.text)}
    </div>
  );
}

export const CrbDescription: React.FC<CrbDescriptionProps> = ({
  raw,
  posNumber,
  unit,
  isReserve = false,
  isAlternative = false,
  shortMode = false,
  collapsedZero = false,
  onToggleZero,
  compact = false,
}) => {
  const parsed = parseCrbDescription(raw, posNumber, unit);
  const { level, title, paragraphs, isDotPlaceholder } = parsed;

  // 1. Official CRB single-dot leaf placeholder (`.`)
  if (isDotPlaceholder) {
    return (
      <div className="crb-desc crb-lvl-leaf">
        <span className="crb-dot-placeholder">
          · <span className="crb-dot-hint">{tr('(vedi specifica posizione superiore)')}</span>
        </span>
      </div>
    );
  }

  // 2. `000` Condizioni header + collapsible boilerplate
  if (level === 'zero') {
    const hasNotes = paragraphs.length > 0;
    const isCollapsed = hasNotes && (collapsedZero || shortMode);
    const preview = paragraphs[0]?.text || '';
    return (
      <div className={`crb-desc crb-lvl-zero ${compact ? 'crb-compact' : ''}`}>
        <div className="crb-zero-head">
          <span className="crb-zero-badge">{title || tr('Condizioni')}</span>
          {hasNotes && isCollapsed && (
            <span className="crb-zero-preview">{preview}</span>
          )}
          {hasNotes && onToggleZero && !shortMode && (
            <button
              type="button"
              className="crb-zero-toggle"
              onClick={(e) => {
                e.stopPropagation();
                onToggleZero();
              }}
            >
              {collapsedZero ? (
                <>
                  <ChevronRight size={11} />{' '}{tr('Mostra')}{' '}{paragraphs.length}{' '}{tr('note')}
                </>
              ) : (
                <>
                  <ChevronDown size={11} />{' '}{tr('Comprimi')}
                </>
              )}
            </button>
          )}
        </div>
        {hasNotes && !isCollapsed && (
          <div className="crb-zero-notes">
            {paragraphs.map((p, i) => renderParagraph(p, i, false, level))}
          </div>
        )}
      </div>
    );
  }

  // 3. `010 / 011 / 011.100` Condizioni preliminari sub-items
  if (level === 'zero_sub') {
    if (title) {
      return (
        <div className={`crb-desc crb-lvl-zero-subhead ${compact ? 'crb-compact' : ''}`}>
          <div className="crb-zero-sub-title">{title}</div>
          {paragraphs.length > 0 && !shortMode && (
            <div className="crb-remarks">
              {paragraphs.map((p, i) => renderParagraph(p, i, false, level))}
            </div>
          )}
        </div>
      );
    }
    return (
      <div className={`crb-desc crb-lvl-zero-prose ${compact ? 'crb-compact' : ''}`}>
        {(shortMode ? paragraphs.slice(0, 1) : paragraphs).map((p, i) =>
          renderParagraph(p, i, shortMode, level)
        )}
      </div>
    );
  }

  // 4. `100 / 200 / 300 / 500` Paragrafi principali
  if (level === 'hundred') {
    return (
      <div className={`crb-desc crb-lvl-hundred ${compact ? 'crb-compact' : ''}`}>
        <div className="crb-h100-title">{title || parsed.shortSummary}</div>
        {paragraphs.length > 0 && (
          <div className={`crb-remarks ${shortMode ? 'crb-clamp-1' : ''}`}>
            {shortMode
              ? paragraphs.map((p) => p.text).join(' · ')
              : paragraphs.map((p, i) => renderParagraph(p, i, false, level))}
          </div>
        )}
      </div>
    );
  }

  // 5. `110 / 120 / 210 / 510` Sottoparagrafi
  if (level === 'ten') {
    return (
      <div className={`crb-desc crb-lvl-ten ${compact ? 'crb-compact' : ''}`}>
        <div className="crb-h110-title">{title || parsed.shortSummary}</div>
        {paragraphs.length > 0 && !shortMode && (
          <div className="crb-remarks">
            {paragraphs.map((p, i) => renderParagraph(p, i, false, level))}
          </div>
        )}
      </div>
    );
  }

  // 6. `111` Posizione principale, `111.100` Sottoposizione chiusa, `111.111` Foglia prezzata
  const lvlClass =
    level === 'main'
      ? 'crb-lvl-main'
      : level === 'closed'
      ? 'crb-lvl-closed'
      : 'crb-lvl-leaf';

  const toneClass = isReserve
    ? 'crb-tone-reserve'
    : isAlternative
    ? 'crb-tone-alt'
    : '';

  const shownParagraphs =
    shortMode && level !== 'leaf' ? paragraphs.slice(0, 1) : paragraphs;

  return (
    <div className={`crb-desc ${lvlClass} ${toneClass} ${compact ? 'crb-compact' : ''}`}>
      {title && <div className="crb-inline-title">{title}</div>}
      {shownParagraphs.map((p, i) => renderParagraph(p, i, shortMode, level))}
    </div>
  );
};
