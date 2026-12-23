/**
 * Official CRB / SIA 451 Swiss Description Reflow & Structural Parser
 *
 * CRB files store position descriptions hard-wrapped at 30–32 characters
 * with soft hyphens (`mo-\ndificare`, `all'im-\npianto`), ASCII dashed dividers (`------`),
 * leading `. ` bullets, and `*` reserve-window prefixes.
 *
 * This module transforms raw CRB text for display (non-destructively) into full-width,
 * magazine-grade Swiss typography matching our Typst PDF engine, while preserving exact
 * SIA 451 hierarchical semantics (000 / 100 / 110 / 111 / 111.100 / 111.111).
 */

export type CrbLevel =
  | 'zero'      // 000 (Condizioni header + boilerplate)
  | 'zero_sub'  // 010, 011, 011.100 (Condizioni / Regole preliminari)
  | 'hundred'   // 100, 200, 300, 500 (Paragrafo principale)
  | 'ten'       // 110, 120, 210, 510 (Sottoparagrafo)
  | 'main'      // 111, 211, 511 (Posizione principale)
  | 'closed'    // 111.100, 111.110 (Sottoposizione chiusa, senza unità)
  | 'leaf';     // 111.111, 111.002 (Posizione prezzata / foglia con unità)

export interface CrbParagraph {
  kind: 'text' | 'bullet' | 'variable' | 'reserve' | 'computo';
  text: string;
}

export interface ParsedCrbDescription {
  level: CrbLevel;
  title: string;
  paragraphs: CrbParagraph[];
  isDotPlaceholder: boolean;
  hasVariableSlots: boolean;
  /** Compact 1-line summary suitable for Albero tree, Kurztext, or collapsed 000 cards */
  shortSummary: string;
}

export function displayPosNumber(posNumber: string): string {
  return posNumber.endsWith('.000') ? posNumber.slice(0, -4) : posNumber;
}

export function getCrbLevel(posNumber: string, unit?: string | null): CrbLevel {
  const disp = displayPosNumber(posNumber.trim());
  const hasUnit = Boolean(unit && unit.trim().length > 0);
  if (hasUnit) return 'leaf';
  if (disp === '000') return 'zero';
  if (disp.startsWith('0')) return 'zero_sub';
  if (disp.length === 3 && disp.endsWith('00')) return 'hundred';
  if (disp.length === 3 && disp.endsWith('0')) return 'ten';
  if (disp.length === 3) return 'main';
  return 'closed';
}

const RULE_LINE_RE = /^[-=_—–]{4,}$/;
const ALPHA_HYPHEN_END_RE = /[A-Za-zÀ-ÖØ-öø-ÿ]-$/;
const LOWER_START_RE = /^[a-zà-öø-ÿ]/;
const UPPER_START_RE = /^[A-ZÀ-ÖØ-Þ]/;
const VAR_DOTS_RE = /\.{4,}|……/;

function isNewParagraphMarker(trimmed: string): boolean {
  return (
    trimmed.startsWith('. ') ||
    trimmed.startsWith('• ') ||
    trimmed.startsWith('- ') ||
    trimmed.startsWith('– ') ||
    VAR_DOTS_RE.test(trimmed) ||
    trimmed.startsWith('Marca,') ||
    trimmed.startsWith('Tipo,') ||
    trimmed.startsWith('Prodotto') ||
    trimmed.startsWith('Marke,') ||
    trimmed.startsWith('Marque,') ||
    trimmed.startsWith('Computo:') ||
    trimmed.startsWith('Ausmass:') ||
    trimmed.startsWith('Métré:') ||
    trimmed.startsWith('Requisito ') ||
    trimmed.startsWith('Protezione ') ||
    trimmed.startsWith('Portata:') ||
    trimmed.startsWith('Isolamento ')
  );
}

interface ReflowedBlock {
  text: string;
  isBullet: boolean;
  isStarReserve: boolean;
}

/**
 * Core reflow engine: joins legacy 30-char CRB soft-wrapped lines and soft hyphens
 * into clean full-width paragraphs while preserving intentional author line breaks,
 * bullets, variable slots (`......`), and user `*` reserve blocks.
 */
function reflowToBlocks(raw: string): ReflowedBlock[] {
  const normalized = raw
    .replace(/\r\n/g, '\n')
    .replace(/\r/g, '\n')
    // Repair occasional missing space/break before key spec labels (`kg/mq.Isolamento`)
    .replace(/([a-z0-9])\.(?=(?:Isolamento|Protezione|Portata|Requisito)\b)/g, '$1.\n');

  const rawLines = normalized.split('\n');

  // Pre-pass: stitch CRB split hyphenation when a variable placeholder (`Marca, tipo ......`)
  // was interleaved between `word-` and its lowercase continuation (`sa.`).
  for (let i = 0; i + 2 < rawLines.length; ) {
    const l0 = rawLines[i].trim();
    const l1 = rawLines[i + 1].trim();
    const l2 = rawLines[i + 2].trim();
    const l0Hyph = ALPHA_HYPHEN_END_RE.test(l0) && !l0.endsWith(' -');
    const l1Var = VAR_DOTS_RE.test(l1);
    const l2Cont = LOWER_START_RE.test(l2) && l2.length <= 18;
    if (l0Hyph && l1Var && l2Cont) {
      rawLines[i] = l0.slice(0, -1) + l2;
      rawLines.splice(i + 2, 1);
      continue;
    }
    i += 1;
  }

  const blocks: ReflowedBlock[] = [];
  let cur = '';
  let curBullet = false;
  let curStar = false;
  let prevRawLen = 0;
  let prevRawText = '';

  const flush = () => {
    const cleaned = cur.replace(/\s{2,}/g, ' ').trim();
    if (cleaned) {
      blocks.push({ text: cleaned, isBullet: curBullet, isStarReserve: curStar });
    }
    cur = '';
    curBullet = false;
    curStar = false;
    prevRawLen = 0;
    prevRawText = '';
  };

  for (const rawLine of rawLines) {
    const trimmed = rawLine.trim();
    if (!trimmed || RULE_LINE_RE.test(trimmed)) {
      flush();
      continue;
    }

    const isStarLine = trimmed.startsWith('*') && trimmed.length > 1;
    const withoutStar = isStarLine ? trimmed.replace(/^\*+\s*/, '') : trimmed;
    const isBulletLine = withoutStar.startsWith('. ') || withoutStar.startsWith('• ');
    const cleanContent = withoutStar.startsWith('. ')
      ? withoutStar.slice(2).trim()
      : withoutStar.startsWith('• ')
      ? withoutStar.slice(2).trim()
      : withoutStar;

    const firstWordLen = (cleanContent.split(/\s+/)[0] || '').length;
    const prevWasShortIntentionalBreak =
      cur.length > 0 &&
      prevRawLen > 0 &&
      prevRawLen + 1 + firstWordLen <= 25 &&
      UPPER_START_RE.test(cleanContent) &&
      !/[,;:\-(/]$/.test(prevRawText);

    const startsNew =
      cur.length === 0 ||
      isBulletLine ||
      isNewParagraphMarker(withoutStar) ||
      isStarLine !== curStar ||
      prevWasShortIntentionalBreak ||
      VAR_DOTS_RE.test(cur);

    if (startsNew) {
      flush();
      cur = cleanContent;
      curBullet = isBulletLine;
      curStar = isStarLine;
      prevRawLen = withoutStar.length;
      prevRawText = withoutStar;
      continue;
    }

    // Rejoin legacy CRB hard hyphenation (`mo-` + `dificare` -> `modificare`, `all'im-` + `pianto` -> `all'impianto`)
    const isSoftHyphen =
      ALPHA_HYPHEN_END_RE.test(cur) &&
      !cur.endsWith(' -') &&
      LOWER_START_RE.test(cleanContent);

    if (isSoftHyphen) {
      cur = cur.slice(0, -1) + cleanContent;
    } else {
      cur = `${cur} ${cleanContent}`;
    }
    prevRawLen = withoutStar.length;
    prevRawText = withoutStar;
  }

  flush();
  return blocks;
}

/**
 * Plain-text full-width CRB reflow (useful for editors, copy/paste, and clean 1-click formatting).
 */
export function reflowCrbText(raw: string): string {
  return reflowToBlocks(raw)
    .map((b) => (b.isBullet ? `• ${b.text}` : b.text))
    .join('\n');
}

function classifyParagraph(block: ReflowedBlock): CrbParagraph {
  if (block.isBullet) return { kind: 'bullet', text: block.text };
  if (VAR_DOTS_RE.test(block.text)) return { kind: 'variable', text: block.text };
  if (/^(Computo|Ausmass|Métré):/i.test(block.text)) {
    return { kind: 'computo', text: block.text };
  }
  if (block.isStarReserve) return { kind: 'reserve', text: block.text };
  return { kind: 'text', text: block.text };
}

const REMARK_STARTERS = [
  '. ',
  '• ',
  'Per quanto concerne',
  'Für die Vergütungsregeln',
  'Pour les règles',
  'In merito alle',
  'Estensione delle prestazioni',
  'Leistungsumfang',
  'Étendue des prestations',
];

/**
 * Parse a CRB description into a structured heading + typed body paragraphs
 * ready for clean hierarchical rendering in the Grid, Albero tree, Catalog, and Palette.
 */
export function parseCrbDescription(
  raw: string,
  posNumber: string,
  unit?: string | null
): ParsedCrbDescription {
  const level = getCrbLevel(posNumber, unit);
  const trimmedAll = (raw || '').trim();

  // Official CRB single-dot leaf placeholder (`.`) -> inherits specification from parent closed position
  if (trimmedAll === '.' || trimmedAll === '-') {
    return {
      level,
      title: '',
      paragraphs: [],
      isDotPlaceholder: true,
      hasVariableSlots: false,
      shortSummary: '(come pos. superiore)',
    };
  }

  const rawLines = trimmedAll.replace(/\r\n/g, '\n').split('\n');
  const isHeadingLevel =
    level === 'zero' || level === 'hundred' || level === 'ten' ||
    (level === 'zero_sub' && rawLines.some((l) => RULE_LINE_RE.test(l.trim())));

  // 1. Explicit CRB ASCII rule divider (`------------------------------`)
  const sepIdx = rawLines.findIndex((l) => RULE_LINE_RE.test(l.trim()));
  if (sepIdx >= 0) {
    const headRaw = rawLines.slice(0, sepIdx).join('\n');
    const bodyRaw = rawLines.slice(sepIdx + 1).join('\n');
    const headText = reflowCrbText(headRaw).replace(/\n/g, ' ').trim();
    const paragraphs = reflowToBlocks(bodyRaw).map(classifyParagraph);
    const shortSummary =
      headText ||
      paragraphs[0]?.text ||
      trimmedAll.slice(0, 80);
    return {
      level,
      title: headText,
      paragraphs,
      isDotPlaceholder: false,
      hasVariableSlots: VAR_DOTS_RE.test(trimmedAll),
      shortSummary,
    };
  }

  // 2. Zero block without explicit rule -> first non-empty line is title, rest are paragraphs
  if (level === 'zero') {
    const nonEmpty = rawLines.map((l) => l.trim()).filter(Boolean);
    const title = nonEmpty[0] || 'Condizioni';
    const paragraphs = reflowToBlocks(nonEmpty.slice(1).join('\n')).map(classifyParagraph);
    return {
      level,
      title,
      paragraphs,
      isDotPlaceholder: false,
      hasVariableSlots: VAR_DOTS_RE.test(trimmedAll),
      shortSummary: title,
    };
  }

  // 3. Heading level with known remark starters
  if (isHeadingLevel) {
    const remIdx = rawLines.findIndex((l) => {
      const t = l.trim();
      return REMARK_STARTERS.some((p) => t.startsWith(p));
    });
    if (remIdx > 0) {
      const headText = reflowCrbText(rawLines.slice(0, remIdx).join('\n')).replace(/\n/g, ' ').trim();
      const paragraphs = reflowToBlocks(rawLines.slice(remIdx).join('\n')).map(classifyParagraph);
      return {
        level,
        title: headText,
        paragraphs,
        isDotPlaceholder: false,
        hasVariableSlots: VAR_DOTS_RE.test(trimmedAll),
        shortSummary: headText,
      };
    }
    const headText = reflowCrbText(trimmedAll).replace(/\n/g, ' ').trim();
    return {
      level,
      title: headText,
      paragraphs: [],
      isDotPlaceholder: false,
      hasVariableSlots: VAR_DOTS_RE.test(trimmedAll),
      shortSummary: headText,
    };
  }

  // 4. Standard positions (main / closed / leaf / zero_sub)
  const blocks = reflowToBlocks(trimmedAll);
  const paragraphs = blocks.map(classifyParagraph);
  const shortSummary = paragraphs[0]?.text || trimmedAll.replace(/\s+/g, ' ').trim();

  return {
    level,
    title: '',
    paragraphs,
    isDotPlaceholder: false,
    hasVariableSlots: VAR_DOTS_RE.test(trimmedAll),
    shortSummary,
  };
}

/**
 * Single source of truth: determines whether a document position is an editable
 * measurable/priced leaf row (vs. a locked upstream CRB hierarchy/condition heading).
 */
export function isEditablePosition(pos: {
  unit?: string | null;
  quantity?: string | null;
  unit_price?: string | null;
}): boolean {
  if ((pos.unit ?? '').trim().length > 0) return true;
  const qty = Number.parseFloat(String(pos.quantity ?? '0').replace(',', '.'));
  const price = Number.parseFloat(String(pos.unit_price ?? '0').replace(',', '.'));
  if ((Number.isFinite(qty) && qty !== 0) || (Number.isFinite(price) && price !== 0)) {
    return true;
  }
  return false;
}

/**
 * Clean single-line heading label for Albero tree, chapter pills, and compact lists.
 */
export function cleanHeadingLabel(raw: string, posNumber = '100', maxLen = 64): string {
  const parsed = parseCrbDescription(raw, posNumber, null);
  const base = (parsed.title || parsed.shortSummary || raw)
    .replace(/\s+/g, ' ')
    .replace(/[,;:\s]+$/, '')
    .trim();
  if (base.length <= maxLen) return base;
  return `${base.slice(0, maxLen - 1).trimEnd()}…`;
}
