import { initialLang, osText, setTrLang, tr, trErr, trStatus } from './tr';
import React, { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { invoke } from '@tauri-apps/api/core';
import { getCurrentWebview } from '@tauri-apps/api/webview';
import {
  ArrowDown,
  ArrowRightCircle,
  ArrowUp,
  BookOpen,
  Building2,
  Columns2,
  Copy,
  Cpu,
  Database,
  Download,
  FileCheck,
  FileCode2,
  FileSpreadsheet,
  FileText,
  Folder,
  FolderOpen,
  FolderPlus,
  FolderTree,
  GitCompare,
  HardDrive,
  Hash,
  History,
  Landmark,
  Layers,
  Lock,
  MapPin,
  Moon,
  PanelLeft,
  Pencil,
  Percent,
  Plus,
  Printer,
  RotateCcw,
  Ruler,
  Search,
  ShoppingBag,
  Sliders,
  Sun,
  Trash2,
  TrendingUp,
  Upload,
  Wrench,
  X,
} from 'lucide-react';
import {
  formatChf,
  type Address,
  type DbStats,
  type DocumentPosition,
  type DocumentSummary,
  type FullDocument,
  type Project,
} from './types';
import { DOC_TYPES, I18N, type Lang } from './i18n';
import { CommandPalette } from './components/CommandPalette';
import { CrbDescription } from './components/CrbDescription';
import { PositionDrawer } from './components/PositionDrawer';
import { SplitCpnPane } from './components/SplitCpnPane';
import { displayPosNumber, getCrbLevel, isEditablePosition } from './utils/crbFormat';
import { PdfTakeoffView } from './components/PdfTakeoffView';
import {
  DocumentTreePanel,
  ProjectDocExplorerPanel,
} from './components/UebersichtTree';
import {
  ConditionsTab,
  DocumentHeaderTab,
  RegieView,
  SituationProgressTab,
} from './components/DocumentSubViews';
import {
  CrbLicenseWizardModal,
  GaebImportModal,
  GlobalModifyModal,
  PrintDialogModal,
} from './components/DocumentDialogs';
import { SetupCenterModal, type DbPackImportResult } from './components/SetupCenterModal';
import { CatalogStoreModal } from './components/CatalogStoreModal';
import {
  AddressesView,
  AgentLogView,
  CatalogView,
  CompareView,
  CostControlView,
} from './components/Views';

type ModuleTab =
  | 'workspace'
  | 'catalog'
  | 'regie'
  | 'compare'
  | 'costControl'
  | 'addresses'
  | 'agentLog';

type RibbonTab = 'home' | 'execution' | 'catalog' | 'controlling' | 'addresses' | 'print' | 'agent';
type DocInnerTab = 'positions' | 'header' | 'situation' | 'conditions' | 'takeoff';
type LeftPanelTab = 'tree' | 'cpn' | 'explorer';

function positionDepth(posNumber: string): 1 | 2 | 3 | 4 {
  const clean = posNumber.endsWith('.000') ? posNumber.slice(0, -4) : posNumber;
  if (clean.length === 3 && clean.endsWith('00')) return 1; // 000, 100, 200, 500
  if (clean.length === 3 && clean.endsWith('0')) return 2; // 110, 210, 510
  if (clean.length === 3) return 3; // 111, 211, 511
  return 4; // 111.100, 111.111
}

export function App() {
  const [lang, setLang] = useState<Lang>(initialLang);
  const [theme, setTheme] = useState<'light' | 'dark'>(() =>
    localStorage.getItem('metrika_theme') === 'dark' ? 'dark' : 'light'
  );
  const [moduleTab, setModuleTab] = useState<ModuleTab>('workspace');
  const [ribbonTab, setRibbonTab] = useState<RibbonTab>('home');
  const [docInnerTab, setDocInnerTab] = useState<DocInnerTab>('positions');

  // Resizable & Auto-Adaptive Panels
  const [leftOpen, setLeftOpen] = useState<boolean>(() => window.innerWidth >= 1040);
  const [leftTab, setLeftTab] = useState<LeftPanelTab>('tree');
  const [leftWidth, setLeftWidth] = useState<number>(275);
  const [rightWidth, setRightWidth] = useState<number>(375);
  const draggingRef = useRef<'left' | 'right' | null>(null);

  // Level Expand (1..4), Text Mode (Integrale / Breve), Cond. 000 & Instant Filter
  const [depthLevel, setDepthLevel] = useState<1 | 2 | 3 | 4>(4);
  const [shortTextMode, setShortTextMode] = useState<boolean>(false);
  const [showZeroBlock, setShowZeroBlock] = useState<boolean>(true);
  const [expandedZeros, setExpandedZeros] = useState<Record<number, boolean>>({});
  const [gridFilter, setGridFilter] = useState<string>('');
  const [chapterFilter, setChapterFilter] = useState<string>('ALL');
  const [blockFilter, setBlockFilter] = useState<string>('ALL');

  const [stats, setStats] = useState<DbStats | null>(null);
  const [projects, setProjects] = useState<Project[]>([]);
  const [addresses, setAddresses] = useState<Address[]>([]);
  const [selectedProjId, setSelectedProjId] = useState<number | null>(null);
  const [documents, setDocuments] = useState<DocumentSummary[]>([]);
  const [selectedDocId, setSelectedDocId] = useState<number | null>(null);
  const [fullDoc, setFullDoc] = useState<FullDocument | null>(null);
  const [selectedPosId, setSelectedPosId] = useState<number | null>(null);
  const [inlineDrafts, setInlineDrafts] = useState<Record<string, string>>({});

  // Modals & Palette
  const [paletteOpen, setPaletteOpen] = useState(false);
  const [printDialogOpen, setPrintDialogOpen] = useState(false);
  const [globalModOpen, setGlobalModOpen] = useState(false);
  const [crbWizardOpen, setCrbWizardOpen] = useState(false);
  const [gaebImportOpen, setGaebImportOpen] = useState(false);
  const [copyDocOpen, setCopyDocOpen] = useState(false);
  const [renumberOpen, setRenumberOpen] = useState(false);
  const [newProjOpen, setNewProjOpen] = useState(false);
  const [newDocOpen, setNewDocOpen] = useState(false);
  const [newPosOpen, setNewPosOpen] = useState(false);
  const [importOpen, setImportOpen] = useState(false);
  const [renameDocTarget, setRenameDocTarget] = useState<DocumentSummary | null>(null);
  const [renameTitle, setRenameTitle] = useState('');
  const [renameNumber, setRenameNumber] = useState('');
  const [deleteDocTarget, setDeleteDocTarget] = useState<DocumentSummary | null>(null);
  const [deleteChapterTarget, setDeleteChapterTarget] = useState<{ code: string; name: string; count: number } | null>(null);
  const [setupOpen, setSetupOpen] = useState(false);
  const [storeOpen, setStoreOpen] = useState(false);
  const [catalogRev, setCatalogRev] = useState(0);
  const [setupInitialTab, setSetupInitialTab] = useState<'start' | 'backup' | 'mcp'>('start');
  const [isFirstRunWizard, setIsFirstRunWizard] = useState(false);
  const firstRunCheckedRef = useRef(false);

  // Global OS Drag & Drop state
  const [dragHover, setDragHover] = useState(false);
  const [droppedFile, setDroppedFile] = useState<{ path: string; kind: 'db' | 'crbx' } | null>(null);
  const [droppedCrbPath, setDroppedCrbPath] = useState<string>('');
  const [droppedGaebPath, setDroppedGaebPath] = useState<string>('');
  const [dropBusy, setDropBusy] = useState(false);

  // Modal fields
  const [pNum, setPNum] = useState('');
  const [pName, setPName] = useState('');
  const [pPlace, setPPlace] = useState('');
  const [pPostCode, setPPostCode] = useState('');

  const [dNum, setDNum] = useState('');
  const [dType, setDType] = useState('OF');
  const [dTitle, setDTitle] = useState('');
  const [dSubject, setDSubject] = useState('');
  const [dVat, setDVat] = useState('8.1');

  const [npChap, setNpChap] = useState('113');
  const [npPos, setNpPos] = useState('111.901');
  const [npDesc, setNpDesc] = useState('');
  const [npUnit, setNpUnit] = useState('up');
  const [npQty, setNpQty] = useState('1');
  const [npPrice, setNpPrice] = useState('0');
  const [npReserve, setNpReserve] = useState(true);

  const [copySrcId, setCopySrcId] = useState<string>('');
  const [copyChapFilter, setCopyChapFilter] = useState<string>('');
  const [renumChap, setRenumChap] = useState<string>('');
  const [renumStart, setRenumStart] = useState<string>('100');
  const [renumStep, setRenumStep] = useState<string>('10');
  const [crbxPath, setCrbxPath] = useState('');

  const [toast, setToast] = useState<{ msg: string; isError: boolean } | null>(null);
  setTrLang(lang); // must run before any tr() in this render
  const t = I18N[lang];
  useEffect(() => {
    localStorage.setItem('metrika_lang', lang);
    document.documentElement.lang = lang;
  }, [lang]);

  const notify = useCallback((msg: string, isError = false) => {
    setToast({ msg, isError });
  }, []);

  useEffect(() => {
    if (!toast) return;
    const id = setTimeout(() => setToast(null), 4500);
    return () => clearTimeout(id);
  }, [toast]);

  useEffect(() => {
    document.documentElement.setAttribute('data-theme', theme);
    localStorage.setItem('metrika_theme', theme);
  }, [theme]);

  // Auto-adapt panels smoothly when resizing window
  useEffect(() => {
    const onResize = () => {
      const w = window.innerWidth;
      if (w < 960) {
        setLeftOpen(false);
      } else {
        setLeftWidth((prev) => Math.min(prev, Math.max(200, Math.floor(w * 0.32))));
        setRightWidth((prev) => Math.min(prev, Math.max(290, Math.floor(w * 0.34))));
      }
    };
    window.addEventListener('resize', onResize);
    return () => window.removeEventListener('resize', onResize);
  }, []);

  // Drag-to-resize Left & Right splitters smoothly
  useEffect(() => {
    const onMove = (e: MouseEvent) => {
      if (!draggingRef.current) return;
      if (draggingRef.current === 'left') {
        const clamped = Math.max(195, Math.min(window.innerWidth * 0.45, e.clientX));
        setLeftWidth(Math.round(clamped));
      } else if (draggingRef.current === 'right') {
        const clamped = Math.max(280, Math.min(window.innerWidth * 0.45, window.innerWidth - e.clientX));
        setRightWidth(Math.round(clamped));
      }
    };
    const onUp = () => {
      if (draggingRef.current) {
        draggingRef.current = null;
        document.body.style.cursor = '';
        document.body.style.userSelect = '';
      }
    };
    window.addEventListener('mousemove', onMove);
    window.addEventListener('mouseup', onUp);
    return () => {
      window.removeEventListener('mousemove', onMove);
      window.removeEventListener('mouseup', onUp);
    };
  }, []);

  const startResize = (side: 'left' | 'right') => {
    draggingRef.current = side;
    document.body.style.cursor = 'col-resize';
    document.body.style.userSelect = 'none';
  };

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if ((e.metaKey || e.ctrlKey) && e.key.toLowerCase() === 'k') {
        e.preventDefault();
        setPaletteOpen((v) => !v);
      } else if ((e.metaKey || e.ctrlKey) && e.key.toLowerCase() === 'p') {
        if (fullDoc) {
          e.preventDefault();
          setPrintDialogOpen(true);
        }
      }
    };
    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
  }, [fullDoc]);

  const refreshCore = useCallback(async () => {
    try {
      const [st, projs, docs, addrs] = await Promise.all([
        invoke<DbStats>('get_status'),
        invoke<Project[]>('list_projects'),
        invoke<DocumentSummary[]>('list_documents', { projectId: null }),
        invoke<Address[]>('list_addresses', { addressType: null, query: null }),
      ]);
      setStats(st);
      setProjects(projs);
      setDocuments(docs);
      setAddresses(addrs);
      setSelectedProjId((prev) => (prev && projs.some((p) => p.id === prev) ? prev : projs[0]?.id ?? null));
      setSelectedDocId((prev) => (prev && docs.some((d) => d.id === prev) ? prev : docs[0]?.id ?? null));
      if (!firstRunCheckedRef.current) {
        firstRunCheckedRef.current = true;
        if (st.cpn_positions_indexed === 0 && projs.length === 0) {
          setIsFirstRunWizard(true);
          setSetupInitialTab('start');
          setSetupOpen(true);
        }
      }
    } catch (e) {
      notify(trErr(e), true);
    }
  }, [notify]);

  const refreshDocument = useCallback(
    async (docId: number | null) => {
      if (!docId) {
        setFullDoc(null);
        return;
      }
      try {
        const fd = await invoke<FullDocument>('get_document', { documentId: docId });
        setFullDoc(fd);
        setInlineDrafts({});
      } catch (e) {
        notify(trErr(e), true);
      }
    },
    [notify]
  );

  useEffect(() => {
    refreshCore();
  }, [refreshCore]);

  // Global OS Drag & Drop anywhere on the Metrika window (.metrikadb / .db / .crbx / .e1s / GAEB)
  useEffect(() => {
    let unlisten: (() => void) | null = null;
    getCurrentWebview()
      .onDragDropEvent((event) => {
        if (event.payload.type === 'over' || event.payload.type === 'enter') {
          setDragHover(true);
        } else if (event.payload.type === 'leave') {
          setDragHover(false);
        } else if (event.payload.type === 'drop') {
          setDragHover(false);
          const first = event.payload.paths?.[0];
          if (!first) return;
          const lower = first.toLowerCase();
          if (lower.endsWith('.metrikacat')) {
            invoke<{ pack: { name: string }; items_installed: number; signature_verified: boolean }>(
              'open_catalog_import_local_file',
              { filePath: first }
            )
              .then(async (rep) => {
                await refreshCore();
                notify(
                  tr('Catalogo "{0}" installato ({1} voci · firma {2})', rep.pack.name, rep.items_installed, rep.signature_verified ? tr('Ed25519 verificata') : 'locale')
                );
              })
              .catch((err) => notify(String(err), true));
          } else if (lower.endsWith('.metrikadb') || lower.endsWith('.db') || lower.endsWith('.sqlite') || lower.endsWith('.sqlite3')) {
            setDroppedFile({ path: first, kind: 'db' });
          } else if (lower.endsWith('.crbx') || lower.endsWith('.e1s') || lower.endsWith('.01s') || lower.endsWith('.d451') || lower.endsWith('.x451')) {
            setDroppedFile({ path: first, kind: 'crbx' });
          } else if (/\.(x81|x83|x84|x86|d81|d83|d84|d86|xml)$/i.test(lower)) {
            setDroppedGaebPath(first);
            setGaebImportOpen(true);
          } else {
            notify(tr('Formato non riconosciuto: trascina .metrikacat, .metrikadb, .db, .crbx, .e1s o GAEB (.x83/.x84).'), true);
          }
        }
      })
      .then((fn) => {
        unlisten = fn;
      })
      .catch(() => {});
    return () => {
      if (unlisten) unlisten();
    };
  }, [notify]);

  useEffect(() => {
    refreshDocument(selectedDocId);
    setChapterFilter('ALL');
    setBlockFilter('ALL');
    setSelectedPosId(null);
  }, [selectedDocId, refreshDocument]);

  useEffect(() => {
    if (moduleTab === 'workspace') {
      invoke<Address[]>('list_addresses', { addressType: null, query: null })
        .then(setAddresses)
        .catch(() => {});
    }
  }, [moduleTab]);

  const activeProject = useMemo(
    () => projects.find((p) => p.id === (fullDoc?.document.project_id ?? selectedProjId)) ?? null,
    [projects, fullDoc, selectedProjId]
  );

  const projectDocs = useMemo(
    () => (selectedProjId ? documents.filter((d) => d.project_id === selectedProjId) : documents),
    [documents, selectedProjId]
  );

  const activeChapters = useMemo(() => {
    if (!fullDoc) return [];
    const counts = new Map<string, number>();
    for (const p of fullDoc.positions) {
      counts.set(p.chapter_code, (counts.get(p.chapter_code) || 0) + 1);
    }
    const items = fullDoc.chapters
      .filter((c) => counts.has(c.code))
      .map((c) => ({ code: c.code, name: c.name, count: counts.get(c.code) || 0 }));
    for (const [code, count] of counts.entries()) {
      if (!items.some((x) => x.code === code)) {
        items.push({ code, name: `Cap. ${code}`, count });
      }
    }
    items.sort((a, b) => (parseInt(a.code, 10) || 9999) - (parseInt(b.code, 10) || 9999));
    return items;
  }, [fullDoc]);

  const chapterMap = useMemo(() => {
    const map = new Map<string, { name: string; total: number; count: number }>();
    if (!fullDoc) return map;
    for (const c of fullDoc.chapters) {
      map.set(c.code, { name: c.name, total: 0, count: 0 });
    }
    for (const p of fullDoc.positions) {
      const entry = map.get(p.chapter_code) ?? { name: tr('Capitolo {0}', p.chapter_code), total: 0, count: 0 };
      entry.count += 1;
      if (p.unit && !p.is_alternative) {
        entry.total += parseFloat(p.amount || '0') || 0;
      }
      map.set(p.chapter_code, entry);
    }
    return map;
  }, [fullDoc]);

  const visiblePositions = useMemo(() => {
    if (!fullDoc) return [];
    const fq = gridFilter.trim().toLowerCase();
    return fullDoc.positions.filter((p) => {
      if (chapterFilter !== 'ALL' && p.chapter_code !== chapterFilter) return false;
      const digits = p.pos_number.replace(/\D/g, '');
      const blk = digits.length >= 3 ? `${digits[0]}00` : '000';
      if (blockFilter !== 'ALL') {
        if (blk !== blockFilter) return false;
      } else if (!showZeroBlock && !fq && blk === '000' && !p.unit) {
        return false;
      }
      if (!fq && positionDepth(p.pos_number) > depthLevel) return false;
      if (fq) {
        const hay = `${p.chapter_code}.${p.pos_number} ${p.description} ${p.unit || ''} ${p.bkp_code || ''}`.toLowerCase();
        if (!hay.includes(fq)) return false;
      }
      return true;
    });
  }, [fullDoc, chapterFilter, blockFilter, showZeroBlock, depthLevel, gridFilter]);

  const selectedPos = useMemo(
    () => fullDoc?.positions.find((p) => p.id === selectedPosId) ?? null,
    [fullDoc, selectedPosId]
  );

  const editablePositions = useMemo(
    () => visiblePositions.filter((p) => isEditablePosition(p)),
    [visiblePositions]
  );

  const activeEditableIdx = useMemo(
    () => editablePositions.findIndex((p) => p.id === selectedPosId),
    [editablePositions, selectedPosId]
  );

  const jumpEditable = useCallback(
    (dir: -1 | 1, focusField?: 'qty' | 'price') => {
      if (editablePositions.length === 0) return;
      let target: DocumentPosition | undefined;
      if (activeEditableIdx >= 0) {
        const nextIdx = Math.max(0, Math.min(editablePositions.length - 1, activeEditableIdx + dir));
        target = editablePositions[nextIdx];
      } else if (selectedPosId !== null) {
        const curVisIdx = visiblePositions.findIndex((p) => p.id === selectedPosId);
        if (dir === 1) {
          target = visiblePositions.slice(curVisIdx + 1).find((p) => isEditablePosition(p)) ?? editablePositions[0];
        } else {
          const before = visiblePositions.slice(0, Math.max(0, curVisIdx)).filter((p) => isEditablePosition(p));
          target = before[before.length - 1] ?? editablePositions[editablePositions.length - 1];
        }
      } else {
        target = dir === 1 ? editablePositions[0] : editablePositions[editablePositions.length - 1];
      }
      if (!target) return;
      setSelectedPosId(target.id);
      requestAnimationFrame(() => {
        const rowEl = document.querySelector(`tr[data-pos-id="${target!.id}"]`);
        rowEl?.scrollIntoView({ block: 'center', behavior: 'smooth' });
        if (focusField) {
          const inp = document.querySelector<HTMLInputElement>(
            `input[data-${focusField}-input="${target!.id}"]`
          );
          if (inp) {
            inp.focus();
            inp.select();
          }
        }
      });
    },
    [editablePositions, activeEditableIdx, selectedPosId, visiblePositions]
  );

  useEffect(() => {
    const onAltArrow = (e: KeyboardEvent) => {
      if (!e.altKey || e.metaKey || e.ctrlKey) return;
      if (moduleTab !== 'workspace' || docInnerTab !== 'positions') return;
      if (e.key === 'ArrowDown') {
        e.preventDefault();
        jumpEditable(1);
      } else if (e.key === 'ArrowUp') {
        e.preventDefault();
        jumpEditable(-1);
      }
    };
    window.addEventListener('keydown', onAltArrow);
    return () => window.removeEventListener('keydown', onAltArrow);
  }, [moduleTab, docInnerTab, jumpEditable]);

  const selectedPosMeasurements = useMemo(
    () => fullDoc?.measurements.filter((m) => m.position_id === selectedPosId) ?? [],
    [fullDoc, selectedPosId]
  );

  const activeVatPct = useMemo(() => {
    const raw = fullDoc?.conditions.find((c) => c.category === 'vat')?.percentage ?? '8.1';
    const num = parseFloat(raw);
    return Number.isFinite(num) ? num.toFixed(1).replace(/\.0$/, '') : raw;
  }, [fullDoc]);

  const refreshAll = useCallback(async () => {
    await refreshDocument(selectedDocId);
    await refreshCore();
  }, [refreshDocument, refreshCore, selectedDocId]);

  const openLeftPane = (tab: LeftPanelTab) => {
    setModuleTab('workspace');
    setDocInnerTab('positions');
    setLeftTab(tab);
    setLeftOpen(true);
    if (tab === 'cpn' && leftWidth < 380) {
      setLeftWidth(Math.min(410, Math.round(window.innerWidth * 0.36)));
    }
  };

  const switchRibbon = (tab: RibbonTab) => {
    setRibbonTab(tab);
    if (tab === 'home' || tab === 'print') {
      setModuleTab('workspace');
    } else if (tab === 'execution') {
      if (moduleTab !== 'workspace' && moduleTab !== 'regie') setModuleTab('workspace');
    } else if (tab === 'catalog') {
      setModuleTab('catalog');
    } else if (tab === 'controlling') {
      if (moduleTab !== 'costControl' && moduleTab !== 'compare') setModuleTab('costControl');
    } else if (tab === 'addresses') {
      setModuleTab('addresses');
    } else if (tab === 'agent') {
      setModuleTab('agentLog');
    }
  };

  const commitInline = async (pos: DocumentPosition, field: 'qty' | 'price', rawVal: string) => {
    const key = `${pos.id}_${field}`;
    setInlineDrafts((prev) => {
      const next = { ...prev };
      delete next[key];
      return next;
    });
    const oldVal = field === 'qty' ? pos.quantity : pos.unit_price;
    if (rawVal.trim() === oldVal) return;
    try {
      await invoke('update_position', {
        positionId: pos.id,
        quantity: field === 'qty' ? rawVal : null,
        unitPrice: field === 'price' ? rawVal : null,
        description: null,
        isReserve: null,
        bkpCode: null,
      });
      await refreshAll();
    } catch (e) {
      notify(trErr(e), true);
    }
  };

  const handleExport = async (format: 'pdf' | 'docx' | 'xlsx' | 'crbx', blankTender = false) => {
    if (!selectedDocId) return;
    try {
      const res = await invoke<{ output_path: string; format: string; elapsed_ms: number }>('export_document_file', {
        documentId: selectedDocId,
        format,
        blankTender,
        includeMeasurements: true,
        openAfter: true,
      });
      notify(tr('Esportato {0} ({1} ms) → {2}', res.format.toUpperCase(), res.elapsed_ms, res.output_path));
    } catch (e) {
      notify(trErr(e), true);
    }
  };

  const handleAccountingExport = async (target: 'banana' | 'abacus' | 'bexio') => {
    if (!selectedDocId) return;
    try {
      const res = await invoke<{ output_path: string; format: string; elapsed_ms: number }>('export_accounting_cmd', {
        documentId: selectedDocId,
        target,
        openAfter: true,
      });
      notify(tr('Export contabile {0} pronto ({1} ms) → {2}', target.toUpperCase(), res.elapsed_ms, res.output_path));
    } catch (e) {
      notify(trErr(e), true);
    }
  };

  const handleGaebExport = async (phase: 'X83' | 'X84' | 'X86') => {
    if (!selectedDocId) return;
    try {
      const res = await invoke<{ output_path: string; format: string; elapsed_ms: number }>('export_gaeb_cmd', {
        documentId: selectedDocId,
        phase,
        openAfter: true,
      });
      notify(tr('Esportato {0} ({1} ms) → {2}', res.format, res.elapsed_ms, res.output_path));
    } catch (e) {
      notify(trErr(e), true);
    }
  };

  const handleUndo = async () => {
    try {
      const msg = await invoke<string | null>('undo_last');
      await refreshAll();
      notify(msg || tr('Nessuna operazione annullabile'));
    } catch (e) {
      notify(trErr(e), true);
    }
  };

  const handleCreateProject = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!pNum.trim() || !pName.trim()) return;
    try {
      const p = await invoke<Project>('create_project', {
        number: pNum,
        name: pName,
        description: null,
        street: null,
        postCode: pPostCode || null,
        place: pPlace || null,
      });
      setNewProjOpen(false);
      setPNum('');
      setPName('');
      setPPlace('');
      setPPostCode('');
      await refreshCore();
      setSelectedProjId(p.id);
      notify(tr('Creato progetto {0} — {1}', p.number, p.name));
    } catch (err) {
      notify(trErr(err), true);
    }
  };

  const handleCreateDocument = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!selectedProjId || !dNum.trim() || !dTitle.trim()) return;
    try {
      const doc = await invoke<DocumentSummary>('create_document', {
        projectId: selectedProjId,
        number: dNum,
        docType: dType,
        title: dTitle,
        subject: dSubject || null,
        language: lang,
        vatPct: dVat,
      });
      setNewDocOpen(false);
      setDNum('');
      setDTitle('');
      setDSubject('');
      await refreshCore();
      setSelectedDocId(doc.id);
      setModuleTab('workspace');
      setDocInnerTab('positions');
      notify(tr('Creato {0} {1} — {2}', doc.doc_type, doc.number, doc.title));
    } catch (err) {
      notify(trErr(err), true);
    }
  };

  const handleCreateFreePos = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!selectedDocId || !npDesc.trim()) return;
    try {
      await invoke('add_position', {
        documentId: selectedDocId,
        chapterCode: npChap,
        posNumber: npPos,
        lineType: npReserve ? 'reserve_r' : 'free',
        isReserve: npReserve,
        description: npDesc,
        unit: npUnit || null,
        quantity: npQty || '0',
        unitPrice: npPrice || '0',
        bkpCode: null,
      });
      setNewPosOpen(false);
      setNpDesc('');
      await refreshAll();
      notify(tr('Aggiunta posizione {0}.{1}', npChap, npPos));
    } catch (err) {
      notify(trErr(err), true);
    }
  };

  const handleCopyFromDoc = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!selectedDocId || !copySrcId) return;
    try {
      const count = await invoke<number>('copy_positions_between_docs', {
        srcDocumentId: Number(copySrcId),
        dstDocumentId: selectedDocId,
        chapterFilter: copyChapFilter.trim() || null,
      });
      setCopyDocOpen(false);
      setCopyChapFilter('');
      await refreshAll();
      notify(tr('Copiate {0} posizioni nel documento attivo', count));
    } catch (err) {
      notify(trErr(err), true);
    }
  };

  const handleRenumber = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!selectedDocId || !renumChap.trim()) return;
    try {
      const count = await invoke<number>('renumber_chapter', {
        documentId: selectedDocId,
        chapterCode: renumChap.trim(),
        startNum: parseInt(renumStart, 10) || 100,
        step: parseInt(renumStep, 10) || 10,
      });
      setRenumberOpen(false);
      await refreshAll();
      notify(tr('Rinumerate {0} posizioni nel capitolo {1}', count, renumChap));
    } catch (err) {
      notify(trErr(err), true);
    }
  };

  const handleImportCrbx = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!selectedProjId || !crbxPath.trim()) return;
    try {
      const res = await invoke<{
        document: DocumentSummary;
        positions_imported: number;
        ancestors_hydrated: number;
        descriptions_hydrated: number;
        total_positions: number;
      }>('import_crbx_path', {
        projectId: selectedProjId,
        filePath: crbxPath,
      });
      setImportOpen(false);
      setCrbxPath('');
      await refreshCore();
      setSelectedDocId(res.document.id);
      setModuleTab('workspace');
      setDocInnerTab('positions');
      const extra =
        res.ancestors_hydrated > 0
          ? ' ' + tr('(+{0} titoli struttura CRB → {1} righe)', res.ancestors_hydrated, res.total_positions)
          : ` (${res.total_positions} righe)`;
      notify(tr('Importato IfA18/SIA 451 → {0}{1}', res.document.title, extra));
    } catch (err) {
      notify(trErr(err), true);
    }
  };

  const handleHydrateStructure = async () => {
    if (!selectedDocId) return;
    try {
      const res = await invoke<{
        document_id: number;
        ancestors_added: number;
        descriptions_upgraded: number;
        units_fixed: number;
        total_positions: number;
      }>('hydrate_document_structure', { documentId: selectedDocId });
      await refreshAll();
      if (res.ancestors_added === 0 && res.descriptions_upgraded === 0 && res.units_fixed === 0) {
        notify(tr('Struttura CPN già completa ({0} posizioni)', res.total_positions));
      } else {
        const parts: string[] = [];
        if (res.ancestors_added > 0) parts.push(tr('+{0} titoli struttura CRB', res.ancestors_added));
        if (res.descriptions_upgraded > 0) parts.push(tr('{0} testi CPN completi', res.descriptions_upgraded));
        if (res.units_fixed > 0) parts.push(tr('{0} unità corrette', res.units_fixed));
        notify(tr('Struttura ricostruita: {0} (totale {1} righe)', parts.join(' · '), res.total_positions));
      }
    } catch (err) {
      notify(trErr(err), true);
    }
  };

  const handleSeedDemo = async () => {
    try {
      await invoke('seed_demo_data', { language: lang });
      await refreshCore();
      notify(tr('Dati dimostrativi open-source caricati'));
    } catch (err) {
      notify(trErr(err), true);
    }
  };

  const openRenameModal = (doc: DocumentSummary) => {
    setRenameDocTarget(doc);
    setRenameNumber(doc.number);
    setRenameTitle(doc.title);
  };

  const handleConfirmRenameDoc = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!renameDocTarget) return;
    if (!renameTitle.trim() && !renameNumber.trim()) return;
    try {
      const updated = await invoke<DocumentSummary>('rename_document', {
        documentId: renameDocTarget.id,
        title: renameTitle.trim() || null,
        number: renameNumber.trim() || null,
      });
      setRenameDocTarget(null);
      await refreshAll();
      notify(tr('Documento rinominato → {0} — {1} (annullabile con Undo)', updated.number, updated.title));
    } catch (err) {
      notify(trErr(err), true);
    }
  };

  const handleConfirmDeleteDoc = async () => {
    if (!deleteDocTarget) return;
    const victim = deleteDocTarget;
    try {
      const res = await invoke<{
        deleted_document_id: number;
        project_id: number;
        doc_type: string;
        number: string;
        title: string;
        positions_deleted: number;
        chapters_deleted: number;
        unlinked_children: number;
      }>('delete_document', { documentId: victim.id });
      setDeleteDocTarget(null);
      const remaining = documents.filter((d) => d.id !== victim.id);
      const nextSameProj = remaining.find((d) => d.project_id === victim.project_id);
      const nextId = nextSameProj?.id ?? remaining[0]?.id ?? null;
      if (selectedDocId === victim.id) {
        setSelectedDocId(nextId);
        setSelectedPosId(null);
      }
      await refreshCore();
      if (nextId && selectedDocId === victim.id) {
        await refreshDocument(nextId);
      } else if (!nextId) {
        setFullDoc(null);
      }
      notify(
        tr('Eliminato [{0}] {1} — {2} ({3} pos., {4} cap.)', res.doc_type, res.number, res.title, res.positions_deleted, res.chapters_deleted)
      );
    } catch (err) {
      notify(trErr(err), true);
    }
  };

  const handleConfirmDeleteChapter = async () => {
    if (!deleteChapterTarget || !selectedDocId) return;
    const ch = deleteChapterTarget;
    try {
      const res = await invoke<{
        document_id: number;
        chapter_code: string;
        positions_deleted: number;
      }>('delete_document_chapter', {
        documentId: selectedDocId,
        chapterCode: ch.code,
      });
      setDeleteChapterTarget(null);
      if (chapterFilter === ch.code) {
        setChapterFilter('ALL');
        setBlockFilter('ALL');
      }
      if (selectedPos && selectedPos.chapter_code === ch.code) {
        setSelectedPosId(null);
      }
      await refreshAll();
      notify(tr('Eliminato capitolo {0} ({1} pos. · annullabile con Undo)', res.chapter_code, res.positions_deleted));
    } catch (err) {
      notify(trErr(err), true);
    }
  };

  return (
    <div className="app-shell">
      {/* ==================== ROW 1: TOP QUICK-CONTEXT BAR ==================== */}
      <div className="context-bar">
        <div className="context-selectors">
          <div className="ctx-field">
            <span className="ctx-label">
              <Folder size={13} className="ic-amber" />{' '}{tr('Progetto')}
            </span>
            <select
              className="ctx-select"
              value={selectedProjId ?? ''}
              onChange={(e) => {
                const pid = Number(e.target.value);
                setSelectedProjId(pid);
                const firstDoc = documents.find((d) => d.project_id === pid);
                if (firstDoc) setSelectedDocId(firstDoc.id);
              }}
              aria-label={tr('Seleziona progetto')}
            >
              {projects.length === 0 && <option value="">{tr('Nessun progetto')}</option>}
              {projects.map((p) => (
                <option key={p.id} value={p.id}>
                  {p.number} — {p.name} {p.place ? `(${p.place})` : ''}
                </option>
              ))}
            </select>
            <button className="btn-icon" style={{ width: 22, height: 22 }} onClick={() => setNewProjOpen(true)} title={t.newProject}>
              <FolderPlus size={13} className="ic-amber" />
            </button>
          </div>

          <div className="ctx-field" style={{ maxWidth: 460 }}>
            <span className="ctx-label">
              <FileText size={13} className="ic-blue" />{' '}{tr('Documento')}
            </span>
            <select
              className="ctx-select"
              value={selectedDocId ?? ''}
              onChange={(e) => {
                setSelectedDocId(Number(e.target.value));
                setModuleTab('workspace');
              }}
              aria-label={tr('Seleziona documento')}
            >
              {projectDocs.length === 0 && <option value="">{tr('Nessun documento')}</option>}
              {projectDocs.map((d) => (
                <option key={d.id} value={d.id}>
                  [{d.doc_type}] {d.number} — {d.title} (CHF {formatChf(d.net_total)})
                </option>
              ))}
            </select>
            <button
              className="btn-icon"
              style={{ width: 22, height: 22 }}
              disabled={!selectedProjId}
              onClick={() => setNewDocOpen(true)}
              title={t.newDocument}
            >
              <Plus size={13} className="ic-blue" />
            </button>
            <button
              className="btn-icon"
              style={{ width: 22, height: 22 }}
              disabled={!fullDoc}
              onClick={() => fullDoc && openRenameModal(fullDoc.document)}
              title={tr('Rinomina documento attivo (numero / titolo)')}
              aria-label={tr('Rinomina documento attivo')}
            >
              <Pencil size={12} className="ic-blue" />
            </button>
            <button
              className="btn-icon row-action-trash"
              style={{ width: 22, height: 22 }}
              disabled={!fullDoc}
              onClick={() => fullDoc && setDeleteDocTarget(fullDoc.document)}
              title={tr('Elimina documento attivo')}
              aria-label={tr('Elimina documento attivo')}
            >
              <Trash2 size={12} />
            </button>
          </div>

          {fullDoc && (
            <span className={`status-pill status-${(fullDoc.document.status || 'bozza').toLowerCase()}`}>
              {fullDoc.document.doc_type} · {trStatus(fullDoc.document.status)}
            </span>
          )}
        </div>

        <div className="context-actions">
          <button
            className="btn btn-sm"
            style={{ borderColor: 'var(--ok-green)' }}
            onClick={() => setStoreOpen(true)}
            title={tr('Metrika Catalog Store — Installa gratis o acquista DB CH con Stripe a 0 friction')}
          >
            <ShoppingBag size={12} className="ic-emerald" />{' '}{tr('Store DB')}
          </button>
          <button
            className="btn btn-sm"
            onClick={() => {
              setIsFirstRunWizard(false);
              setSetupInitialTab('start');
              setSetupOpen(true);
            }}
            title={tr('Centro Setup: Database .metrikadb, Licenza CRB e Auto-MCP')}
          >
            <Database size={12} className="ic-emerald" />{' '}{tr('Setup & DB')}
          </button>
          <button className="btn btn-primary btn-sm" onClick={() => setPaletteOpen(true)}>
            <Search size={12} /> {osText(t.cmdKHint)}
          </button>
          <button className="btn btn-sm" onClick={handleUndo} title={tr('Annulla ultima operazione (Undo)')}>
            <RotateCcw size={12} className="ic-amber" />
          </button>
          <select
            className="select mono"
            style={{ width: 52, padding: '3px 4px', fontSize: 11 }}
            value={lang}
            onChange={(e) => setLang(e.target.value as Lang)}
            aria-label={tr('Language')}
          >
            <option value="it">IT</option>
            <option value="de">DE</option>
            <option value="fr">FR</option>
            <option value="en">EN</option>
          </select>
          <button
            className="btn-icon"
            onClick={() => setTheme((x) => (x === 'light' ? 'dark' : 'light'))}
            aria-label={tr('Toggle theme')}
            title={theme === 'light' ? tr('Tema scuro') : tr('Tema chiaro')}
          >
            {theme === 'light' ? <Moon size={14} /> : <Sun size={14} className="ic-amber" />}
          </button>
        </div>
      </div>

      {/* ==================== ROW 2: COLORFUL RIBBON ==================== */}
      <section className="ribbon-wrap" aria-label={tr('Metrika Ribbon')}>
        <div className="ribbon-tabs-row">
          <div className="ribbon-tabs">
            <button className="brand-tab" onClick={() => { setModuleTab('workspace'); setRibbonTab('home'); }}>
              METRIKA 0.4.1
            </button>
            <button className={`ribbon-tab ${ribbonTab === 'home' ? 'active' : ''}`} onClick={() => switchRibbon('home')}>
              {tr('Elaborazione')}
            </button>
            <button className={`ribbon-tab ${ribbonTab === 'execution' ? 'active' : ''}`} onClick={() => switchRibbon('execution')}>
              {tr('Esecuzione & 2D')}
            </button>
            <button className={`ribbon-tab ${ribbonTab === 'catalog' ? 'active' : ''}`} onClick={() => switchRibbon('catalog')}>
              {tr('Cataloghi CPN')}
            </button>
            <button className={`ribbon-tab ${ribbonTab === 'controlling' ? 'active' : ''}`} onClick={() => switchRibbon('controlling')}>
              {tr('Controllo Costi')}
            </button>
            <button className={`ribbon-tab ${ribbonTab === 'addresses' ? 'active' : ''}`} onClick={() => switchRibbon('addresses')}>
              {tr('Anagrafiche')}
            </button>
            <button className={`ribbon-tab ${ribbonTab === 'print' ? 'active' : ''}`} onClick={() => switchRibbon('print')}>
              {tr('Stampe & Scambio')}
            </button>
            <button className={`ribbon-tab ${ribbonTab === 'agent' ? 'active' : ''}`} onClick={() => switchRibbon('agent')}>
              {tr('Log Agente')}
            </button>
          </div>
          <span className="mono" style={{ fontSize: 10.5, color: 'var(--text-muted)', whiteSpace: 'nowrap' }}>
            {stats
              ? `${stats.cpn_chapters_installed} ${tr('cap. CPN')} · ${(stats.cpn_positions_indexed / 1000).toFixed(0)}k FTS5${
                  (stats.open_catalog_packs ?? 0) > 0
                    ? ` · ${stats.open_catalog_packs} OpenCatalog (${stats.open_catalog_items ?? 0})`
                    : ''
                }`
              : ''}
          </span>
        </div>

        <div className="ribbon-bar">
          {ribbonTab === 'home' && (
            <>
              <div className="ribbon-group">
                <div className="ribbon-group-body">
                  <button className="r-tile" onClick={() => openLeftPane('explorer')}>
                    <Folder size={20} className="ic-amber" />
                    <span>{tr('Esplora')}<br />{tr('Progetti#tile')}</span>
                  </button>
                  <div className="r-stack">
                    <button className="r-mini" onClick={() => setNewProjOpen(true)}>
                      <FolderPlus size={13} className="ic-amber" />{' '}{tr('Nuovo progetto')}
                    </button>
                    <button className="r-mini" disabled={!selectedProjId} onClick={() => setNewDocOpen(true)}>
                      <Plus size={13} className="ic-blue" />{' '}{tr('Nuovo documento')}
                    </button>
                  </div>
                </div>
                <div className="ribbon-group-label">{tr('Progetti & Doc.')}</div>
              </div>

              <div className="ribbon-group">
                <div className="ribbon-group-body">
                  <button
                    className={`r-tile ${leftOpen && leftTab === 'cpn' ? 'active' : ''}`}
                    disabled={!fullDoc}
                    onClick={() => openLeftPane('cpn')}
                  >
                    <Columns2 size={20} className="ic-blue" />
                    <span>{tr('Split CPN')}<br />2026</span>
                  </button>
                  <div className="r-stack">
                    <button className="r-mini" disabled={!fullDoc} onClick={() => setPaletteOpen(true)}>
                      <Search size={13} className="ic-blue" />{' '}{tr('Ricerca rapida CPN (⌘K)')}
                    </button>
                    <button className="r-mini" disabled={!fullDoc} onClick={() => setNewPosOpen(true)}>
                      <Plus size={13} className="ic-red" />{' '}{tr('Posizione Libera / Riserva R')}
                    </button>
                  </div>
                  <div className="r-stack">
                    <button
                      className="r-mini"
                      disabled={!fullDoc}
                      onClick={() => {
                        setCopySrcId(documents.find((d) => d.id !== selectedDocId)?.id?.toString() ?? '');
                        setCopyDocOpen(true);
                      }}
                    >
                      <Copy size={13} className="ic-purple" />{' '}{tr('Copia da documento')}
                    </button>
                    <button
                      className="r-mini"
                      disabled={!fullDoc}
                      onClick={() => {
                        setRenumChap(chapterFilter !== 'ALL' ? chapterFilter : activeChapters[0]?.code ?? '');
                        setRenumberOpen(true);
                      }}
                    >
                      <Hash size={13} className="ic-amber" />{' '}{tr('Rinumera capitolo')}
                    </button>
                  </div>
                  <button
                    className="r-tile"
                    disabled={!fullDoc}
                    onClick={handleHydrateStructure}
                    title={tr('Ricostruisce automaticamente tutta la struttura gerarchica CRB a monte (000 → 100 → 110 → 111 → 111.100) per il documento attivo')}
                  >
                    <FolderTree size={20} className="ic-emerald" />
                    <span>{tr('Struttura')}<br />{tr('CPN')}</span>
                  </button>
                </div>
                <div className="ribbon-group-label">{tr('Posizioni CPN')}</div>
              </div>

              <div className="ribbon-group">
                <div className="ribbon-group-body">
                  <button className="r-tile" disabled={!fullDoc} onClick={() => setGlobalModOpen(true)}>
                    <Sliders size={20} className="ic-emerald" />
                    <span>{tr('Modifiche')}<br />{tr('Globali')}</span>
                  </button>
                  <div className="r-stack">
                    <button className="r-mini" disabled={!fullDoc} onClick={() => { setModuleTab('workspace'); setDocInnerTab('conditions'); }}>
                      <Percent size={13} className="ic-emerald" />{' '}{tr('Condizioni & IVA SIA 118')}
                    </button>
                    <button className="r-mini" disabled={!fullDoc} onClick={() => { setModuleTab('workspace'); setDocInnerTab('header'); }}>
                      <ArrowRightCircle size={13} className="ic-blue" />{' '}{tr('Converti OF → CO → SI → FF')}
                    </button>
                  </div>
                </div>
                <div className="ribbon-group-label">{tr('Calcolo & Ciclo')}</div>
              </div>

              <div className="ribbon-group">
                <div className="ribbon-group-body">
                  <button className="r-tile" disabled={!fullDoc} onClick={() => setPrintDialogOpen(true)}>
                    <Printer size={20} className="ic-red" />
                    <span>{tr('Stampa PDF')}<br />{tr('& QR-Bill')}</span>
                  </button>
                  <div className="r-stack">
                    <button className="r-mini" disabled={!fullDoc} onClick={() => handleExport('xlsx', false)}>
                      <FileSpreadsheet size={13} className="ic-emerald" />{' '}{tr('Esporta Excel (.xlsx)')}
                    </button>
                    <button className="r-mini" disabled={!fullDoc} onClick={() => handleExport('crbx', false)}>
                      <Download size={13} className="ic-purple" />{' '}{tr('Esporta IfA18 (.crbx)')}
                    </button>
                  </div>
                </div>
                <div className="ribbon-group-label">{tr('Stampa & Export')}</div>
              </div>
            </>
          )}

          {ribbonTab === 'execution' && (
            <>
              <div className="ribbon-group">
                <div className="ribbon-group-body">
                  <button
                    className={`r-tile ${moduleTab === 'workspace' && docInnerTab === 'takeoff' ? 'active' : ''}`}
                    disabled={!fullDoc}
                    onClick={() => { setModuleTab('workspace'); setDocInnerTab('takeoff'); }}
                  >
                    <MapPin size={20} className="ic-cyan" />
                    <span>{tr('Planimetrie')}<br />{tr('2D PDF')}</span>
                  </button>
                  <button
                    className="r-tile"
                    disabled={!fullDoc}
                    onClick={() => {
                      setModuleTab('workspace');
                      setDocInnerTab('positions');
                      if (!selectedPosId && fullDoc && fullDoc.positions.length > 0) {
                        setSelectedPosId(fullDoc.positions.find((p) => p.unit)?.id ?? fullDoc.positions[0].id);
                      }
                    }}
                  >
                    <Ruler size={20} className="ic-emerald" />
                    <span>{tr('Formule')}<br />{tr('Ausmass')}</span>
                  </button>
                </div>
                <div className="ribbon-group-label">{tr('Computo 2D & Formule')}</div>
              </div>

              <div className="ribbon-group">
                <div className="ribbon-group-body">
                  <button
                    className={`r-tile ${moduleTab === 'workspace' && docInnerTab === 'situation' ? 'active' : ''}`}
                    disabled={!fullDoc}
                    onClick={() => { setModuleTab('workspace'); setDocInnerTab('situation'); }}
                  >
                    <FileCheck size={20} className="ic-blue" />
                    <span>{tr('Situazioni')}<br />{tr('Avanzamento')}</span>
                  </button>
                  <button
                    className={`r-tile ${moduleTab === 'regie' ? 'active' : ''}`}
                    onClick={() => setModuleTab('regie')}
                  >
                    <Wrench size={20} className="ic-amber" />
                    <span>{tr('Rapporti')}<br />{tr('a Regia')}</span>
                  </button>
                  <div className="r-stack">
                    <button className="r-mini" disabled={!fullDoc} onClick={() => { setModuleTab('workspace'); setDocInnerTab('header'); }}>
                      <ArrowRightCircle size={13} className="ic-blue" />{' '}{tr('Genera Nuova Situazione / FF')}
                    </button>
                    <button className="r-mini" disabled={!fullDoc} onClick={() => setPrintDialogOpen(true)}>
                      <Printer size={13} className="ic-red" />{' '}{tr('Stampa Situazione + QR-Bill SIX')}
                    </button>
                  </div>
                </div>
                <div className="ribbon-group-label">{tr('Contabilità Cantiere & Regie')}</div>
              </div>
            </>
          )}

          {ribbonTab === 'catalog' && (
            <>
              <div className="ribbon-group">
                <div className="ribbon-group-body">
                  <button className="r-tile" onClick={() => setStoreOpen(true)}>
                    <ShoppingBag size={20} className="ic-emerald" />
                    <span>{tr('Store DB')}<br />OpenCatalog</span>
                  </button>
                  <button className={`r-tile ${moduleTab === 'catalog' ? 'active' : ''}`} onClick={() => setModuleTab('catalog')}>
                    <BookOpen size={20} className="ic-blue" />
                    <span>{tr('Catalogo')}<br />{tr('CPN 2026')}</span>
                  </button>
                  <button className="r-tile" disabled={!fullDoc} onClick={() => openLeftPane('cpn')}>
                    <Columns2 size={20} className="ic-emerald" />
                    <span>{tr('Split CPN')}<br />{tr('Affiancato')}</span>
                  </button>
                  <button className="r-tile" onClick={() => setCrbWizardOpen(true)}>
                    <Upload size={20} className="ic-amber" />
                    <span>{tr('Licenza CRB')}<br />(.crbx)</span>
                  </button>
                  <button
                    className="r-tile"
                    onClick={() => {
                      setIsFirstRunWizard(false);
                      setSetupInitialTab('backup');
                      setSetupOpen(true);
                    }}
                  >
                    <HardDrive size={20} className="ic-emerald" />
                    <span>{tr('Pacchetto DB')}<br />(.metrikadb)</span>
                  </button>
                </div>
                <div className="ribbon-group-label">{tr('Cataloghi Normati CRB / IfA18 & DB')}</div>
              </div>
            </>
          )}

          {ribbonTab === 'controlling' && (
            <>
              <div className="ribbon-group">
                <div className="ribbon-group-body">
                  <button className={`r-tile ${moduleTab === 'costControl' ? 'active' : ''}`} onClick={() => setModuleTab('costControl')}>
                    <TrendingUp size={20} className="ic-emerald" />
                    <span>{tr('Controllo')}<br />{tr('Costi BKP')}</span>
                  </button>
                  <button className={`r-tile ${moduleTab === 'compare' ? 'active' : ''}`} onClick={() => setModuleTab('compare')}>
                    <GitCompare size={20} className="ic-purple" />
                    <span>{tr('Confronto')}<br />{tr('Offerte')}</span>
                  </button>
                </div>
                <div className="ribbon-group-label">{tr('Preventivi BKP & Specchietto Gare')}</div>
              </div>
            </>
          )}

          {ribbonTab === 'addresses' && (
            <>
              <div className="ribbon-group">
                <div className="ribbon-group-body">
                  <button className="r-tile active" onClick={() => setModuleTab('addresses')}>
                    <Building2 size={20} className="ic-blue" />
                    <span>{tr('Anagrafiche')}<br />{tr('& QR-IBAN')}</span>
                  </button>
                </div>
                <div className="ribbon-group-label">{tr('Profilo Aziendale & Partner CH')}</div>
              </div>
            </>
          )}

          {ribbonTab === 'print' && (
            <>
              <div className="ribbon-group">
                <div className="ribbon-group-body">
                  <button className="r-tile" disabled={!fullDoc} onClick={() => setPrintDialogOpen(true)}>
                    <Printer size={20} className="ic-red" />
                    <span>{tr('Opzioni PDF')}<br />{tr('& QR-Bill')}</span>
                  </button>
                  <div className="r-stack">
                    <button className="r-mini" disabled={!fullDoc} onClick={() => handleExport('pdf', false)}>
                      <Printer size={13} className="ic-red" />{' '}{tr('PDF Rapido Prezzato')}
                    </button>
                    <button className="r-mini" disabled={!fullDoc} onClick={() => handleExport('pdf', true)}>
                      <FileText size={13} className="ic-amber" />{' '}{tr('PDF Capitolato Vuoto (Devis)')}
                    </button>
                  </div>
                  <div className="r-stack">
                    <button className="r-mini" disabled={!fullDoc} onClick={() => handleExport('docx', false)}>
                      <FileText size={13} className="ic-blue" /> Word (.docx)
                    </button>
                    <button className="r-mini" disabled={!fullDoc} onClick={() => handleExport('xlsx', false)}>
                      <FileSpreadsheet size={13} className="ic-emerald" /> Excel (.xlsx)
                    </button>
                  </div>
                </div>
                <div className="ribbon-group-label">{tr('Stampe Typst & Office')}</div>
              </div>

              <div className="ribbon-group">
                <div className="ribbon-group-body">
                  <div className="r-stack">
                    <button className="r-mini" disabled={!selectedProjId} onClick={() => setImportOpen(true)}>
                      <Upload size={13} className="ic-blue" />{' '}{tr('Importa .crbx / .e1s')}
                    </button>
                    <button className="r-mini" disabled={!fullDoc} onClick={() => handleExport('crbx', false)}>
                      <Download size={13} className="ic-blue" />{' '}{tr('Esporta IfA18 .crbx')}
                    </button>
                  </div>
                  <button className="r-tile" onClick={() => setCrbWizardOpen(true)}>
                    <BookOpen size={20} className="ic-amber" />
                    <span>{tr('Licenza')}<br />{tr('CRB')}</span>
                  </button>
                </div>
                <div className="ribbon-group-label">SIA 451 / CRB</div>
              </div>

              <div className="ribbon-group">
                <div className="ribbon-group-body">
                  <button className="r-tile" disabled={!fullDoc} onClick={() => handleAccountingExport('banana')}>
                    <Landmark size={20} className="ic-emerald" />
                    <span>Banana+<br />(.tsv)</span>
                  </button>
                  <div className="r-stack">
                    <button className="r-mini" disabled={!fullDoc} onClick={() => handleAccountingExport('abacus')}>
                      <Landmark size={13} className="ic-purple" /> Abacus AbaConnect (.xml)
                    </button>
                    <button className="r-mini" disabled={!fullDoc} onClick={() => handleAccountingExport('bexio')}>
                      <Landmark size={13} className="ic-cyan" />{' '}{tr('Bexio Fattura (.json)')}
                    </button>
                  </div>
                </div>
                <div className="ribbon-group-label">{tr('Contabilità CH')}</div>
              </div>

              <div className="ribbon-group">
                <div className="ribbon-group-body">
                  <button className="r-tile" disabled={!fullDoc} onClick={() => handleGaebExport('X84')}>
                    <FileCode2 size={20} className="ic-purple" />
                    <span>GAEB<br />X84</span>
                  </button>
                  <div className="r-stack">
                    <button className="r-mini" disabled={!fullDoc} onClick={() => handleGaebExport('X83')}>
                      <Download size={13} className="ic-purple" />{' '}{tr('Esporta GAEB X83 (Vuoto)')}
                    </button>
                    <button className="r-mini" disabled={!selectedProjId} onClick={() => setGaebImportOpen(true)}>
                      <Upload size={13} className="ic-purple" />{' '}{tr('Importa GAEB (.x81–.x86)')}
                    </button>
                  </div>
                </div>
                <div className="ribbon-group-label">GAEB DA XML</div>
              </div>
            </>
          )}

          {ribbonTab === 'agent' && (
            <>
              <div className="ribbon-group">
                <div className="ribbon-group-body">
                  <button className="r-tile active" onClick={() => setModuleTab('agentLog')}>
                    <History size={20} className="ic-purple" />
                    <span>{tr('Log Agente')}<br />(60 MCP)</span>
                  </button>
                  <button className="r-tile" onClick={handleUndo}>
                    <RotateCcw size={20} className="ic-amber" />
                    <span>{tr('Annulla#undo')}{lang !== 'en' && <><br />Undo</>}</span>
                  </button>
                  <button
                    className="r-tile"
                    onClick={() => {
                      setIsFirstRunWizard(false);
                      setSetupInitialTab('mcp');
                      setSetupOpen(true);
                    }}
                  >
                    <Cpu size={20} className="ic-blue" />
                    <span>{tr('Collega AI')}<br />{tr('(MCP 1-Clic)')}</span>
                  </button>
                </div>
                <div className="ribbon-group-label">{tr('Sicurezza Agentica & Auto-MCP')}</div>
              </div>
            </>
          )}
        </div>
      </section>

      {/* ==================== MAIN WORKSPACE AREA ==================== */}
      <main className="main-area">
        {moduleTab === 'workspace' && (
          fullDoc ? (
            <>
              {/* ROW 3: DOCUMENT INNER TABS + [1][2][3][4] DEPTH & FILTER TOOLBAR */}
              <div className="doc-toolbar">
                <div className="doc-inner-tab-list">
                  <button
                    className={`doc-inner-tab ${docInnerTab === 'positions' ? 'active' : ''}`}
                    onClick={() => setDocInnerTab('positions')}
                  >
                    <Layers size={13} className="ic-blue" />{' '}{tr('Posizioni (')}{fullDoc.positions.length})
                  </button>
                  <button
                    className={`doc-inner-tab ${docInnerTab === 'header' ? 'active' : ''}`}
                    onClick={() => setDocInnerTab('header')}
                  >
                    <ArrowRightCircle size={13} className="ic-amber" />{' '}{tr('Intestazione & Ciclo')}
                  </button>
                  <button
                    className={`doc-inner-tab ${docInnerTab === 'situation' ? 'active' : ''}`}
                    onClick={() => setDocInnerTab('situation')}
                  >
                    <FileCheck size={13} className="ic-emerald" />{' '}{tr('Situazione')}
                  </button>
                  <button
                    className={`doc-inner-tab ${docInnerTab === 'conditions' ? 'active' : ''}`}
                    onClick={() => setDocInnerTab('conditions')}
                  >
                    <Percent size={13} className="ic-purple" />{' '}{tr('Condizioni & IVA (')}{activeVatPct}%)
                  </button>
                  <button
                    className={`doc-inner-tab ${docInnerTab === 'takeoff' ? 'active' : ''}`}
                    onClick={() => setDocInnerTab('takeoff')}
                  >
                    <MapPin size={13} className="ic-cyan" />{' '}{tr('Planimetrie 2D PDF')}
                  </button>
                </div>

                {docInnerTab === 'positions' && (
                  <div className="doc-toolbar-tools">
                    <button
                      className={`btn btn-sm ${leftOpen ? 'btn-primary' : ''}`}
                      onClick={() => setLeftOpen((v) => !v)}
                      title={tr('Mostra/nascondi pannello Albero · CPN · Progetti')}
                    >
                      <PanelLeft size={13} />{' '}{tr('Pannello')}
                    </button>

                    <div className="seg-group" title={tr('Formato descrizione CRB (Integrale reflow a tutta larghezza / Testo Breve Kurztext)')}>
                      <button
                        className={`seg-btn ${!shortTextMode ? 'active' : ''}`}
                        onClick={() => setShortTextMode(false)}
                      >
                        {tr('Integrale')}
                      </button>
                      <button
                        className={`seg-btn ${shortTextMode ? 'active' : ''}`}
                        onClick={() => setShortTextMode(true)}
                      >
                        {tr('Breve')}
                      </button>
                    </div>

                    <button
                      className={`btn btn-sm ${showZeroBlock ? '' : 'btn-primary'}`}
                      onClick={() => setShowZeroBlock((v) => !v)}
                      title={showZeroBlock ? tr('Nascondi blocchi condizioni preliminari 000..099') : tr('Mostra blocchi condizioni preliminari 000..099')}
                    >
                      {showZeroBlock ? tr('Cond. 000') : tr('Solo lavori')}
                    </button>

                    <div className="level-group" title={tr('Livello dettaglio gerarchia CRB (1 = Paragrafi 100 · 4 = Tutto)')}>
                      {([1, 2, 3, 4] as const).map((lvl) => (
                        <button
                          key={lvl}
                          className={`level-btn ${depthLevel === lvl ? 'active' : ''}`}
                          onClick={() => setDepthLevel(lvl)}
                        >
                          {lvl}
                        </button>
                      ))}
                    </div>

                    <div style={{ display: 'inline-flex', alignItems: 'center', gap: 4, position: 'relative' }}>
                      <input
                        className="input"
                        style={{ width: 165, padding: '3px 8px', fontSize: 11.5 }}
                        value={gridFilter}
                        onChange={(e) => setGridFilter(e.target.value)}
                        placeholder={tr('Filtra posizioni…')}
                      />
                      {gridFilter && (
                        <button
                          className="btn-icon"
                          style={{ width: 20, height: 20 }}
                          onClick={() => setGridFilter('')}
                          aria-label={tr('Clear filter')}
                        >
                          <X size={12} />
                        </button>
                      )}
                    </div>
                  </div>
                )}
              </div>

              {/* INNER TAB 1: 3-ZONE RESIZABLE WORKSPACE */}
              {docInnerTab === 'positions' && (
                <div className="workspace-split">
                  {leftOpen && (
                    <>
                      <aside className="left-panel" style={{ width: leftWidth }}>
                        <div className="left-panel-tabs">
                          <button
                            className={`left-panel-tab ${leftTab === 'tree' ? 'active' : ''}`}
                            onClick={() => setLeftTab('tree')}
                          >
                            <FolderTree size={12} className="ic-amber" />{' '}{tr('Albero')}
                          </button>
                          <button
                            className={`left-panel-tab ${leftTab === 'cpn' ? 'active' : ''}`}
                            onClick={() => {
                              setLeftTab('cpn');
                              if (leftWidth < 380) setLeftWidth(Math.min(410, Math.round(window.innerWidth * 0.36)));
                            }}
                          >
                            <BookOpen size={12} className="ic-blue" />{' '}{tr('CPN')}
                          </button>
                          <button
                            className={`left-panel-tab ${leftTab === 'explorer' ? 'active' : ''}`}
                            onClick={() => setLeftTab('explorer')}
                          >
                            <Folder size={12} className="ic-emerald" />{' '}{tr('Progetti')}
                          </button>
                        </div>

                        <div className="left-panel-body">
                          {leftTab === 'tree' && (
                            <DocumentTreePanel
                              fullDoc={fullDoc}
                              chapterFilter={chapterFilter}
                              blockFilter={blockFilter}
                              onSelectChapter={(code) => setChapterFilter(code)}
                              onSelectBlock={(ch, blk) => {
                                setChapterFilter(ch);
                                setBlockFilter(blk);
                              }}
                              onDeleteChapter={(code, name, count) =>
                                setDeleteChapterTarget({ code, name, count })
                              }
                            />
                          )}
                          {leftTab === 'cpn' && (
                            <SplitCpnPane
                              key={`split-${catalogRev}`}
                              documentId={fullDoc.document.id}
                              lang={lang}
                              onInserted={refreshAll}
                              onClose={() => setLeftTab('tree')}
                              onOpenStore={() => setStoreOpen(true)}
                              onNotify={notify}
                            />
                          )}
                          {leftTab === 'explorer' && (
                            <ProjectDocExplorerPanel
                              projects={projects}
                              documents={documents}
                              selectedProjId={selectedProjId}
                              selectedDocId={selectedDocId}
                              onSelectProject={(pid) => {
                                setSelectedProjId(pid);
                                const fd = documents.find((d) => d.project_id === pid);
                                if (fd) setSelectedDocId(fd.id);
                              }}
                              onSelectDocument={(did) => {
                                setSelectedDocId(did);
                                setModuleTab('workspace');
                              }}
                              onNewProject={() => setNewProjOpen(true)}
                              onNewDocument={() => setNewDocOpen(true)}
                              onSeedDemo={handleSeedDemo}
                              onRenameDocument={(doc) => openRenameModal(doc)}
                              onDeleteDocument={(doc) => setDeleteDocTarget(doc)}
                            />
                          )}
                        </div>
                      </aside>
                      <div
                        className="resizer-v resizer-left"
                        onMouseDown={() => startResize('left')}
                        title={tr('Trascina per ridimensionare pannello sinistro')}
                      />
                    </>
                  )}

                  {/* CENTER STAGE: CHAPTER PILLS + HIGH-DENSITY CPN GRID */}
                  <div className="center-stage">
                    <div className="subbar">
                      <div className="pills">
                        <button
                          className={`pill ${chapterFilter === 'ALL' ? 'active' : ''}`}
                          onClick={() => { setChapterFilter('ALL'); setBlockFilter('ALL'); }}
                        >
                          {t.allChapters} ({fullDoc.positions.length})
                        </button>
                        {activeChapters.map((ch) => (
                          <button
                            key={ch.code}
                            className={`pill ${chapterFilter === ch.code ? 'active' : ''}`}
                            title={`${ch.code} — ${ch.name} (${ch.count})`}
                            onClick={() => { setChapterFilter(ch.code); setBlockFilter('ALL'); }}
                          >
                            <span className="mono">{ch.code}</span>
                            <span className="pill-name">· {ch.name}</span>
                            <span className="mono" style={{ opacity: 0.85 }}>({ch.count})</span>
                          </button>
                        ))}
                      </div>
                      <div className="subbar-right">
                        <div className="edit-nav-group" title={tr('Salta direttamente tra le posizioni editabili (Alt+↑ / Alt+↓)')}>
                          <button
                            type="button"
                            className="edit-nav-btn"
                            disabled={editablePositions.length === 0 || activeEditableIdx === 0}
                            onClick={() => jumpEditable(-1, 'qty')}
                            aria-label={tr('Posizione editabile precedente')}
                          >
                            <ArrowUp size={12} />
                          </button>
                          <span className="edit-nav-count mono">
                            {editablePositions.length === 0
                              ? tr('0 edit.')
                              : activeEditableIdx >= 0
                              ? `${activeEditableIdx + 1}/${editablePositions.length} edit.`
                              : `${editablePositions.length} edit.`}
                          </span>
                          <button
                            type="button"
                            className="edit-nav-btn"
                            disabled={
                              editablePositions.length === 0 ||
                              (activeEditableIdx >= 0 && activeEditableIdx >= editablePositions.length - 1)
                            }
                            onClick={() => jumpEditable(1, 'qty')}
                            aria-label={tr('Posizione editabile successiva')}
                          >
                            <ArrowDown size={12} />
                          </button>
                        </div>
                        <span className="mono subbar-count">
                          {visiblePositions.length} / {fullDoc.positions.length} {t.positionsCount}
                        </span>
                      </div>
                    </div>

                    <div className="grid-pane">
                      <table className="cpn-table">
                        <thead>
                          <tr>
                            <th style={{ width: 96 }}>{t.pos}</th>
                            <th style={{ width: 48, textAlign: 'center' }}>{t.cd}</th>
                            <th>{t.description}</th>
                            <th style={{ width: 46, textAlign: 'center' }}>{t.unit}</th>
                            <th className="num" style={{ width: 88 }}>{t.qty}</th>
                            <th className="num" style={{ width: 94 }}>{t.price}</th>
                            <th className="num" style={{ width: 108 }}>{t.amount}</th>
                          </tr>
                        </thead>
                        <tbody>
                          {visiblePositions.map((p, idx) => {
                            const prevPos = idx > 0 ? visiblePositions[idx - 1] : null;
                            const showChapterBanner = !prevPos || prevPos.chapter_code !== p.chapter_code;
                            const chInfo = chapterMap.get(p.chapter_code);
                            const displayPos = displayPosNumber(p.pos_number);
                            const level = getCrbLevel(p.pos_number, p.unit);
                            const pMeas = fullDoc.measurements.filter((m) => m.position_id === p.id);
                            const isAlt = p.is_alternative || ['Q', 'R', 'S', 'U'].includes(p.quantity_type);
                            const editable = isEditablePosition(p);
                            const rowCls = [
                              level === 'zero' ? 'row-zero' : '',
                              level === 'zero_sub' ? 'row-zero-sub' : '',
                              level === 'hundred' ? 'row-hundred' : '',
                              level === 'ten' ? 'row-ten' : '',
                              level === 'leaf' ? 'row-leaf' : '',
                              !editable ? 'row-locked' : '',
                              p.is_reserve ? 'row-reserve' : '',
                              isAlt ? 'row-alt' : '',
                              selectedPosId === p.id ? 'selected' : '',
                            ]
                              .filter(Boolean)
                              .join(' ');
                            const qtyDraft = inlineDrafts[`${p.id}_qty`];
                            const priceDraft = inlineDrafts[`${p.id}_price`];
                            const specialPt = p.price_type && p.price_type !== 'A';

                            return (
                              <React.Fragment key={p.id}>
                                {showChapterBanner && (
                                  <tr
                                    className="row-chapter-banner"
                                    onClick={() => {
                                      setChapterFilter((cur) => (cur === p.chapter_code ? 'ALL' : p.chapter_code));
                                      setBlockFilter('ALL');
                                    }}
                                    title={tr('Clicca per filtrare o mostrare tutti i capitoli')}
                                  >
                                    <td colSpan={6}>
                                      <div className="chapter-banner-inner">
                                        <span className="chapter-banner-code mono">{p.chapter_code}</span>
                                        <span className="chapter-banner-title">
                                          {chInfo?.name || tr('Capitolo {0}', p.chapter_code)}
                                        </span>
                                        {chInfo && (
                                          <span className="chapter-banner-meta mono">
                                            ({chInfo.count}{' '}{tr('pos.)')}
                                          </span>
                                        )}
                                        <button
                                          type="button"
                                          className="btn-icon row-action-trash chapter-banner-del"
                                          title={tr('Elimina capitolo {0} ({1} pos., annullabile con Undo)', p.chapter_code, chInfo?.count ?? 0)}
                                          aria-label={tr('Elimina capitolo {0}', p.chapter_code)}
                                          onClick={(e) => {
                                            e.stopPropagation();
                                            setDeleteChapterTarget({
                                              code: p.chapter_code,
                                              name: chInfo?.name || tr('Capitolo {0}', p.chapter_code),
                                              count: chInfo?.count ?? 0,
                                            });
                                          }}
                                        >
                                          <Trash2 size={12} />
                                        </button>
                                      </div>
                                    </td>
                                    <td className="num mono" style={{ fontWeight: 700, color: 'var(--accent)', whiteSpace: 'nowrap' }}>
                                      {chInfo && chInfo.total > 0 ? `CHF ${formatChf(chInfo.total)}` : ''}
                                    </td>
                                  </tr>
                                )}
                                <tr className={rowCls} data-pos-id={p.id} onClick={() => setSelectedPosId(p.id)}>
                                  <td className="mono pos-cell" style={{ whiteSpace: 'nowrap' }}>
                                    <span style={{ color: 'var(--text-muted)', fontSize: 10.5 }}>{p.chapter_code}.</span>
                                    <strong>{displayPos}</strong>
                                  </td>
                                  <td style={{ textAlign: 'center', whiteSpace: 'nowrap' }}>
                                    <div style={{ display: 'inline-flex', gap: 3, alignItems: 'center' }}>
                                      {!editable && (
                                        <span className="lock-hint" title={tr('Voce di struttura CRB (sola lettura)')}>
                                          <Lock size={10} />
                                        </span>
                                      )}
                                      {p.is_reserve && <span className="badge-r">R</span>}
                                      {!p.is_reserve && isAlt && <span className="badge-a">A</span>}
                                      {pMeas.length > 0 && <span className="badge-m" title={tr('Ha formule computo')}>M</span>}
                                      {specialPt && (
                                        <span className="doc-badge mono" style={{ fontSize: 9.5, padding: '1px 4px' }}>
                                          {p.price_type}
                                        </span>
                                      )}
                                    </div>
                                  </td>
                                  <td className="desc-cell">
                                    <CrbDescription
                                      raw={p.description}
                                      posNumber={p.pos_number}
                                      unit={p.unit}
                                      isReserve={p.is_reserve}
                                      isAlternative={isAlt}
                                      shortMode={shortTextMode}
                                      collapsedZero={!(expandedZeros[p.id] ?? false)}
                                      onToggleZero={() =>
                                        setExpandedZeros((prev) => ({ ...prev, [p.id]: !prev[p.id] }))
                                      }
                                    />
                                    {p.remark && (
                                      <div style={{ fontSize: 11, color: 'var(--text-muted)', marginTop: 2, fontStyle: 'italic' }}>
                                        {tr('Nota:')}{' '}{p.remark}
                                      </div>
                                    )}
                                    {pMeas.length > 0 && (
                                      <div className="formula-pill mono">
                                        <Ruler size={11} />
                                        {pMeas.map((m) => `${m.operator}${m.formula}=${formatChf(m.quantity, 3)}`).join(' · ')}
                                      </div>
                                    )}
                                  </td>
                                  <td className="mono" style={{ textAlign: 'center', fontWeight: editable ? 600 : 400 }}>{p.unit ?? ''}</td>
                                  <td className="num" onClick={(e) => e.stopPropagation()}>
                                    {editable ? (
                                      <input
                                        className="inline-num"
                                        data-qty-input={p.id}
                                        value={qtyDraft !== undefined ? qtyDraft : p.quantity}
                                        onChange={(e) => setInlineDrafts((d) => ({ ...d, [`${p.id}_qty`]: e.target.value }))}
                                        onBlur={(e) => commitInline(p, 'qty', e.target.value)}
                                        onKeyDown={(e) => {
                                          if (e.key === 'Enter' || e.key === 'ArrowDown') {
                                            e.preventDefault();
                                            commitInline(p, 'qty', (e.target as HTMLInputElement).value);
                                            jumpEditable(1, 'qty');
                                          } else if (e.key === 'ArrowUp') {
                                            e.preventDefault();
                                            commitInline(p, 'qty', (e.target as HTMLInputElement).value);
                                            jumpEditable(-1, 'qty');
                                          }
                                        }}
                                      />
                                    ) : null}
                                  </td>
                                  <td className="num" onClick={(e) => e.stopPropagation()}>
                                    {editable ? (
                                      p.price_type === 'I' ? (
                                        <span style={{ fontSize: 11, color: 'var(--text-muted)' }}>{tr('Incluso')}</span>
                                      ) : p.price_type === 'K' ? (
                                        <span style={{ fontSize: 11, color: 'var(--text-muted)' }}>{tr('Gratuito')}</span>
                                      ) : p.price_type === 'N' ? (
                                        <span style={{ fontSize: 11, color: 'var(--text-muted)' }}>{tr('Non off.')}</span>
                                      ) : (
                                        <input
                                          className="inline-num"
                                          data-price-input={p.id}
                                          value={priceDraft !== undefined ? priceDraft : p.unit_price}
                                          onChange={(e) => setInlineDrafts((d) => ({ ...d, [`${p.id}_price`]: e.target.value }))}
                                          onBlur={(e) => commitInline(p, 'price', e.target.value)}
                                          onKeyDown={(e) => {
                                            if (e.key === 'Enter' || e.key === 'ArrowDown') {
                                              e.preventDefault();
                                              commitInline(p, 'price', (e.target as HTMLInputElement).value);
                                              jumpEditable(1, 'price');
                                            } else if (e.key === 'ArrowUp') {
                                              e.preventDefault();
                                              commitInline(p, 'price', (e.target as HTMLInputElement).value);
                                              jumpEditable(-1, 'price');
                                            }
                                          }}
                                        />
                                      )
                                    ) : null}
                                  </td>
                                  <td className="num mono" style={{ fontWeight: editable ? 700 : 400 }}>
                                    {editable ? formatChf(p.amount) : ''}
                                  </td>
                                </tr>
                              </React.Fragment>
                            );
                          })}
                        </tbody>
                      </table>
                    </div>
                  </div>

                  {/* RIGHT RESIZABLE INSPECTOR DRAWER */}
                  {selectedPos && (
                    <>
                      <div
                        className="resizer-v resizer-right"
                        onMouseDown={() => startResize('right')}
                        title={tr('Trascina per ridimensionare pannello dettagli')}
                      />
                      <PositionDrawer
                        position={selectedPos}
                        measurements={selectedPosMeasurements}
                        lang={lang}
                        width={rightWidth}
                        editable={isEditablePosition(selectedPos)}
                        editableIndex={activeEditableIdx}
                        editableTotal={editablePositions.length}
                        onJumpEditable={(dir) => jumpEditable(dir)}
                        onClose={() => setSelectedPosId(null)}
                        onUpdated={refreshAll}
                        onNotify={notify}
                      />
                    </>
                  )}
                </div>
              )}

              {docInnerTab === 'header' && (
                <DocumentHeaderTab
                  fullDoc={fullDoc}
                  project={activeProject}
                  addresses={addresses}
                  onRefresh={refreshAll}
                  onOpenDoc={(newId) => {
                    setSelectedDocId(newId);
                    setDocInnerTab('positions');
                  }}
                  onRequestDeleteDoc={() => setDeleteDocTarget(fullDoc.document)}
                  onNotify={notify}
                />
              )}

              {docInnerTab === 'situation' && (
                <SituationProgressTab
                  documentId={fullDoc.document.id}
                  onRefresh={refreshAll}
                  onPrintWithQr={() => setPrintDialogOpen(true)}
                  onNotify={notify}
                />
              )}

              {docInnerTab === 'conditions' && (
                <ConditionsTab fullDoc={fullDoc} onRefresh={refreshAll} onNotify={notify} />
              )}

              {docInnerTab === 'takeoff' && (
                <PdfTakeoffView
                  projectId={fullDoc.document.project_id}
                  positions={fullDoc.positions}
                  onMeasurementSent={refreshAll}
                  onNotify={notify}
                />
              )}

              {/* ROW 5: TOTALS FOOTER BAR */}
              <footer className="totals-bar">
                <div className="totals-metrics">
                  <div className="metric">
                    <span className="metric-label">{t.gross}</span>
                    <span className="metric-val mono">CHF {formatChf(fullDoc.document.gross_total)}</span>
                  </div>
                  {parseFloat(fullDoc.document.previous_billed_chf || '0') > 0 && (
                    <div className="metric">
                      <span className="metric-label">{tr('Acconti prec.')}</span>
                      <span className="metric-val mono" style={{ color: 'var(--reserve-red)' }}>
                        -CHF {formatChf(fullDoc.document.previous_billed_chf)}
                      </span>
                    </div>
                  )}
                  <div className="metric">
                    <span className="metric-label">{t.netExclVat}</span>
                    <span className="metric-val mono">CHF {formatChf(fullDoc.document.net_without_vat)}</span>
                  </div>
                  <div className="metric">
                    <span className="metric-label">{t.vat} ({activeVatPct}%)</span>
                    <span className="metric-val mono">CHF {formatChf(fullDoc.document.vat_total)}</span>
                  </div>
                  <div className="metric">
                    <span className="metric-label">{t.netTotal}</span>
                    <span className="metric-val net mono">CHF {formatChf(fullDoc.document.net_total)}</span>
                  </div>
                </div>
                <span className="mono" style={{ fontSize: 10.5, color: 'var(--text-muted)' }}>
                  SIA 451 / IfA18 · GAEB · SIX QR-Bill · Banana/Abacus/Bexio · Local-First
                </span>
              </footer>
            </>
          ) : (
            <div style={{ flex: 1, display: 'grid', placeItems: 'center', gap: 10, padding: 24, textAlign: 'center' }}>
              <div style={{ color: 'var(--text-muted)' }}>{t.noDocument}</div>
              {projects.length === 0 && (
                <button className="btn btn-primary" onClick={handleSeedDemo}>
                  {tr('Carica dati demo open-source')}
                </button>
              )}
            </div>
          )
        )}

        {moduleTab === 'catalog' && (
          <CatalogView
            lang={lang}
            activeDocId={selectedDocId}
            onInserted={refreshAll}
            onOpenCrbWizard={() => setCrbWizardOpen(true)}
            onNotify={notify}
          />
        )}

        {moduleTab === 'regie' && (
          <RegieView
            projectId={selectedProjId}
            onInvoiced={async (docId) => {
              await refreshCore();
              setSelectedDocId(docId);
              setModuleTab('workspace');
              setDocInnerTab('positions');
            }}
            onNotify={notify}
          />
        )}

        {moduleTab === 'compare' && (
          <CompareView lang={lang} documents={documents} onNotify={notify} />
        )}

        {moduleTab === 'costControl' && (
          <CostControlView lang={lang} projectId={selectedProjId} onNotify={notify} />
        )}

        {moduleTab === 'addresses' && <AddressesView lang={lang} onNotify={notify} />}

        {moduleTab === 'agentLog' && (
          <AgentLogView lang={lang} onUndone={refreshAll} onNotify={notify} />
        )}
      </main>

      {/* ==================== MODALS ==================== */}
      <CommandPalette
        open={paletteOpen}
        lang={lang}
        documentId={selectedDocId}
        onClose={() => setPaletteOpen(false)}
        onInserted={refreshAll}
        onNotify={notify}
      />

      {fullDoc && (
        <PrintDialogModal
          open={printDialogOpen}
          fullDoc={fullDoc}
          onClose={() => setPrintDialogOpen(false)}
          onNotify={notify}
        />
      )}

      {fullDoc && (
        <GlobalModifyModal
          open={globalModOpen}
          fullDoc={fullDoc}
          onClose={() => setGlobalModOpen(false)}
          onDone={refreshAll}
          onNotify={notify}
        />
      )}

      <CrbLicenseWizardModal
        open={crbWizardOpen}
        initialPath={droppedCrbPath}
        onClose={() => {
          setCrbWizardOpen(false);
          setDroppedCrbPath('');
        }}
        onImported={refreshCore}
        onNotify={notify}
      />

      <GaebImportModal
        open={gaebImportOpen}
        initialPath={droppedGaebPath}
        projectId={selectedProjId}
        onClose={() => {
          setGaebImportOpen(false);
          setDroppedGaebPath('');
        }}
        onImported={async (doc) => {
          await refreshCore();
          setSelectedDocId(doc.id);
          setModuleTab('workspace');
          setDocInnerTab('positions');
        }}
        onNotify={notify}
      />

      <SetupCenterModal
        open={setupOpen}
        initialTab={setupInitialTab}
        stats={stats}
        isFirstRun={isFirstRunWizard}
        onClose={() => setSetupOpen(false)}
        onOpenStore={() => setStoreOpen(true)}
        onOpenCrbWizard={() => setCrbWizardOpen(true)}
        onSeedDemo={handleSeedDemo}
        onDbReplaced={async () => {
          setSelectedProjId(null);
          setSelectedDocId(null);
          setSelectedPosId(null);
          await refreshCore();
        }}
        onNotify={notify}
      />

      <CatalogStoreModal
        open={storeOpen}
        lang={lang}
        onClose={() => setStoreOpen(false)}
        onCatalogChanged={async () => {
          setCatalogRev((r) => r + 1);
          await refreshCore();
        }}
        onNotify={notify}
      />

      {copyDocOpen && fullDoc && (
        <div className="modal-backdrop" onClick={(e) => e.target === e.currentTarget && setCopyDocOpen(false)}>
          <form className="modal-card" onSubmit={handleCopyFromDoc}>
            <div className="modal-head">
              <span>{tr('Copia posizioni da un altro documento')}</span>
              <button type="button" className="btn-icon" onClick={() => setCopyDocOpen(false)}><X size={16} /></button>
            </div>
            <div className="modal-body">
              <div className="field">
                <label>{tr('Documento sorgente *')}</label>
                <select className="select" required value={copySrcId} onChange={(e) => setCopySrcId(e.target.value)}>
                  <option value="">{tr('— Seleziona documento —')}</option>
                  {documents
                    .filter((d) => d.id !== fullDoc.document.id)
                    .map((d) => (
                      <option key={d.id} value={d.id}>
                        {d.doc_type} {d.number} · {d.title} (CHF {formatChf(d.net_total)})
                      </option>
                    ))}
                </select>
              </div>
              <div className="field">
                <label>{tr('Filtro capitolo opzionale (es. 241)')}</label>
                <input className="input mono" value={copyChapFilter} onChange={(e) => setCopyChapFilter(e.target.value)} placeholder="241" />
              </div>
            </div>
            <div className="modal-foot">
              <button type="button" className="btn" onClick={() => setCopyDocOpen(false)}>{t.cancel}</button>
              <button type="submit" className="btn btn-primary">{tr('Copia Posizioni')}</button>
            </div>
          </form>
        </div>
      )}

      {renumberOpen && fullDoc && (
        <div className="modal-backdrop" onClick={(e) => e.target === e.currentTarget && setRenumberOpen(false)}>
          <form className="modal-card" onSubmit={handleRenumber}>
            <div className="modal-head">
              <span>{tr('Rinumera posizioni capitolo')}</span>
              <button type="button" className="btn-icon" onClick={() => setRenumberOpen(false)}><X size={16} /></button>
            </div>
            <div className="modal-body">
              <div className="grid-3">
                <div className="field">
                  <label>{tr('Capitolo *')}</label>
                  <input className="input mono" required value={renumChap} onChange={(e) => setRenumChap(e.target.value)} />
                </div>
                <div className="field">
                  <label>{tr('Numero iniziale')}</label>
                  <input className="input mono" value={renumStart} onChange={(e) => setRenumStart(e.target.value)} />
                </div>
                <div className="field">
                  <label>{tr('Passo')}</label>
                  <input className="input mono" value={renumStep} onChange={(e) => setRenumStep(e.target.value)} />
                </div>
              </div>
            </div>
            <div className="modal-foot">
              <button type="button" className="btn" onClick={() => setRenumberOpen(false)}>{t.cancel}</button>
              <button type="submit" className="btn btn-primary">{tr('Rinumera')}</button>
            </div>
          </form>
        </div>
      )}

      {newProjOpen && (
        <div className="modal-backdrop" onClick={(e) => e.target === e.currentTarget && setNewProjOpen(false)}>
          <form className="modal-card" onSubmit={handleCreateProject}>
            <div className="modal-head">
              <span>{t.newProject}</span>
              <button type="button" className="btn-icon" onClick={() => setNewProjOpen(false)}><X size={16} /></button>
            </div>
            <div className="modal-body">
              <div className="grid-2">
                <div className="field">
                  <label>{tr('Numero progetto *')}</label>
                  <input className="input mono" required value={pNum} onChange={(e) => setPNum(e.target.value)} placeholder="003" />
                </div>
                <div className="field">
                  <label>{tr('Nome progetto *')}</label>
                  <input className="input" required value={pName} onChange={(e) => setPName(e.target.value)} placeholder={tr('Residenza al Parco')} />
                </div>
              </div>
              <div className="grid-2">
                <div className="field">
                  <label>{tr('NPA')}</label>
                  <input className="input mono" value={pPostCode} onChange={(e) => setPPostCode(e.target.value)} placeholder="6900" />
                </div>
                <div className="field">
                  <label>{tr('Località')}</label>
                  <input className="input" value={pPlace} onChange={(e) => setPPlace(e.target.value)} placeholder={tr('Lugano')} />
                </div>
              </div>
            </div>
            <div className="modal-foot">
              <button type="button" className="btn" onClick={() => setNewProjOpen(false)}>{t.cancel}</button>
              <button type="submit" className="btn btn-primary">{t.save}</button>
            </div>
          </form>
        </div>
      )}

      {newDocOpen && (
        <div className="modal-backdrop" onClick={(e) => e.target === e.currentTarget && setNewDocOpen(false)}>
          <form className="modal-card" onSubmit={handleCreateDocument}>
            <div className="modal-head">
              <span>{t.newDocument}</span>
              <button type="button" className="btn-icon" onClick={() => setNewDocOpen(false)}><X size={16} /></button>
            </div>
            <div className="modal-body">
              <div className="grid-2">
                <div className="field">
                  <label>{tr('Tipo documento svizzero')}</label>
                  <select className="select" value={dType} onChange={(e) => setDType(e.target.value)}>
                    {DOC_TYPES.map((dt) => (
                      <option key={dt.code} value={dt.code}>{dt.label[lang]}</option>
                    ))}
                  </select>
                </div>
                <div className="field">
                  <label>{tr('Numero *')}</label>
                  <input className="input mono" required value={dNum} onChange={(e) => setDNum(e.target.value)} placeholder="004.26" />
                </div>
              </div>
              <div className="field">
                <label>{tr('Titolo *')}</label>
                <input className="input" required value={dTitle} onChange={(e) => setDTitle(e.target.value)} placeholder={tr('Offerta opere da impresario')} />
              </div>
              <div className="grid-2">
                <div className="field">
                  <label>{tr('Oggetto / Opera')}</label>
                  <input className="input" value={dSubject} onChange={(e) => setDSubject(e.target.value)} placeholder={tr('Demolizioni e scavi')} />
                </div>
                <div className="field">
                  <label>{tr('IVA CH (%)')}</label>
                  <select className="select mono" value={dVat} onChange={(e) => setDVat(e.target.value)}>
                    <option value="8.1">{tr('8.1% (Normale 2024+)')}</option>
                    <option value="3.8">{tr('3.8% (Speciale)')}</option>
                    <option value="2.6">{tr('2.6% (Ridotta)')}</option>
                    <option value="0">{tr('0.0% (Esente)')}</option>
                  </select>
                </div>
              </div>
            </div>
            <div className="modal-foot">
              <button type="button" className="btn" onClick={() => setNewDocOpen(false)}>{t.cancel}</button>
              <button type="submit" className="btn btn-primary">{t.save}</button>
            </div>
          </form>
        </div>
      )}

      {newPosOpen && (
        <div className="modal-backdrop" onClick={(e) => e.target === e.currentTarget && setNewPosOpen(false)}>
          <form className="modal-card" onSubmit={handleCreateFreePos}>
            <div className="modal-head">
              <span>{tr('Nuova posizione libera / Finestra di riserva R')}</span>
              <button type="button" className="btn-icon" onClick={() => setNewPosOpen(false)}><X size={16} /></button>
            </div>
            <div className="modal-body">
              <div className="grid-3">
                <div className="field">
                  <label>{tr('Capitolo')}</label>
                  <input className="input mono" value={npChap} onChange={(e) => setNpChap(e.target.value)} />
                </div>
                <div className="field">
                  <label>{tr('Posizione')}</label>
                  <input className="input mono" value={npPos} onChange={(e) => setNpPos(e.target.value)} />
                </div>
                <div className="field">
                  <label>{tr('Unità')}</label>
                  <input className="input mono" value={npUnit} onChange={(e) => setNpUnit(e.target.value)} />
                </div>
              </div>
              <div className="field">
                <label>{tr('Descrizione *')}</label>
                <textarea className="textarea" required value={npDesc} onChange={(e) => setNpDesc(e.target.value)} placeholder={tr('Descrizione prestazione…')} />
              </div>
              <div className="grid-2">
                <div className="field">
                  <label>{tr('Quantità')}</label>
                  <input className="input mono" value={npQty} onChange={(e) => setNpQty(e.target.value)} />
                </div>
                <div className="field">
                  <label>{tr('Prezzo unitario CHF')}</label>
                  <input className="input mono" value={npPrice} onChange={(e) => setNpPrice(e.target.value)} />
                </div>
              </div>
              <label style={{ display: 'flex', alignItems: 'center', gap: 8, color: 'var(--reserve-red)', fontWeight: 600 }}>
                <input type="checkbox" checked={npReserve} onChange={(e) => setNpReserve(e.target.checked)} />
                {t.reserveLabel}
              </label>
            </div>
            <div className="modal-foot">
              <button type="button" className="btn" onClick={() => setNewPosOpen(false)}>{t.cancel}</button>
              <button type="submit" className="btn btn-primary">{t.save}</button>
            </div>
          </form>
        </div>
      )}

      {importOpen && (
        <div className="modal-backdrop" onClick={(e) => e.target === e.currentTarget && setImportOpen(false)}>
          <form className="modal-card" onSubmit={handleImportCrbx}>
            <div className="modal-head">
              <span>{t.importCrbx} (IfA18 .crbx / SIA 451 .e1s / .01s)</span>
              <button type="button" className="btn-icon" onClick={() => setImportOpen(false)}><X size={16} /></button>
            </div>
            <div className="modal-body">
              <div className="field">
                <label>{tr('File locale (.crbx / .e1s / .01s)')}</label>
                <div style={{ display: 'flex', gap: 6 }}>
                  <input
                    className="input mono"
                    required
                    value={crbxPath}
                    onChange={(e) => setCrbxPath(e.target.value)}
                    placeholder={tr('Clicca Sfoglia… o trascina qui un file .crbx')}
                  />
                  <button
                    type="button"
                    className="btn btn-sm"
                    onClick={async () => {
                      try {
                        const picked = await invoke<string | null>('pick_local_file', {
                          prompt: tr('Scegli file IfA18 / SIA 451 (.crbx, .e1s, .01s)'),
                          extensions: ['crbx', 'e1s', '01s'],
                        });
                        if (picked) setCrbxPath(picked);
                      } catch (err) {
                        notify(trErr(err), true);
                      }
                    }}
                  >
                    <FolderOpen size={13} className="ic-amber" />{' '}{tr('Sfoglia…')}
                  </button>
                </div>
              </div>
            </div>
            <div className="modal-foot">
              <button type="button" className="btn" onClick={() => setImportOpen(false)}>{t.cancel}</button>
              <button type="submit" className="btn btn-primary">{t.importCrbx}</button>
            </div>
          </form>
        </div>
      )}

      {/* ==================== DRAG & DROP CONFIRMATION MODAL ==================== */}
      {droppedFile && (
        <div className="modal-backdrop" onClick={(e) => !dropBusy && e.target === e.currentTarget && setDroppedFile(null)}>
          <div className="modal-card" style={{ maxWidth: 540 }}>
            <div className="modal-head">
              <span style={{ display: 'flex', alignItems: 'center', gap: 7 }}>
                <Database size={16} className="ic-blue" />
                {droppedFile.kind === 'db'
                  ? tr('Installa Pacchetto Database Metrika')
                  : tr('File CRB / IfA18 rilevato — scegli azione')}
              </span>
              <button type="button" className="btn-icon" disabled={dropBusy} onClick={() => setDroppedFile(null)}>
                <X size={15} />
              </button>
            </div>
            <div className="modal-body">
              <div className="card card-pad mono" style={{ background: 'var(--bg-canvas)', fontSize: 11.5, wordBreak: 'break-all' }}>
                {droppedFile.path}
              </div>
              {droppedFile.kind === 'db' ? (
                <div style={{ fontSize: 12.2, color: 'var(--text-secondary)', lineHeight: 1.45 }}>
                  {tr('Metrika verificherà l\'integrità del database, salverà automaticamente un')}{' '}<strong>{tr('backup di sicurezza')}</strong>{' '}{tr('del tuo database attuale in')}{' '}<code>~/.local/share/metrika/backups/</code>{' '}{tr('e ricaricherà subito tutti i capitoli e progetti.')}
                </div>
              ) : (
                <div style={{ fontSize: 12.2, color: 'var(--text-secondary)', lineHeight: 1.45 }}>
                  {tr('Vuoi indicizzare questo file nel')}{' '}<strong>{tr('Catalogo CPN locale')}</strong>{' '}{tr('oppure importarlo come')}{' '}<strong>{tr('nuovo Documento')}</strong>{' '}{tr('nel progetto attivo?')}
                </div>
              )}
            </div>
            <div className="modal-foot">
              <button type="button" className="btn" disabled={dropBusy} onClick={() => setDroppedFile(null)}>
                {tr('Annulla')}
              </button>
              {droppedFile.kind === 'db' ? (
                <button
                  type="button"
                  className="btn btn-primary"
                  disabled={dropBusy}
                  onClick={async () => {
                    setDropBusy(true);
                    try {
                      const res = await invoke<DbPackImportResult>('import_metrika_db_pack', {
                        filePath: droppedFile.path,
                      });
                      setDroppedFile(null);
                      setSelectedProjId(null);
                      setSelectedDocId(null);
                      setSelectedPosId(null);
                      await refreshCore();
                      notify(
                        tr('Database installato ({0} cap. CPN · {1}k posizioni · {2} ms)', res.stats.cpn_chapters_installed, (res.stats.cpn_positions_indexed / 1000).toFixed(0), res.elapsed_ms)
                      );
                    } catch (err) {
                      notify(trErr(err), true);
                    } finally {
                      setDropBusy(false);
                    }
                  }}
                >
                  <Upload size={13} /> {dropBusy ? tr('Installazione…') : tr('Installa Database (con backup)')}
                </button>
              ) : (
                <>
                  <button
                    type="button"
                    className="btn"
                    onClick={() => {
                      setDroppedCrbPath(droppedFile.path);
                      setDroppedFile(null);
                      setCrbWizardOpen(true);
                    }}
                  >
                    <BookOpen size={13} className="ic-blue" />{' '}{tr('Catalogo CPN')}
                  </button>
                  <button
                    type="button"
                    className="btn btn-primary"
                    disabled={!selectedProjId}
                    onClick={() => {
                      setCrbxPath(droppedFile.path);
                      setDroppedFile(null);
                      setImportOpen(true);
                    }}
                  >
                    <FileText size={13} />{' '}{tr('Documento nel Progetto')}
                  </button>
                </>
              )}
            </div>
          </div>
        </div>
      )}

      {/* ==================== GLOBAL DRAG & DROP OVERLAY ==================== */}
      {dragHover && (
        <div className="drop-overlay" aria-live="polite">
          <div className="drop-overlay-card">
            <Upload size={34} className="ic-blue" />
            <div style={{ fontSize: 16, fontWeight: 800 }}>{tr('Rilascia qui per importare in Metrika')}</div>
            <div style={{ fontSize: 12.5, color: 'var(--text-secondary)' }}>
              {tr('Supporta pacchetti')}{' '}<strong className="mono">.metrikadb / .db</strong>{tr(', cataloghi e capitolati')}{' '}
              <strong className="mono">.crbx / .e1s / .01s</strong>{' '}{tr('e file')}{' '}
              <strong className="mono">GAEB (.x81–.x86)</strong>
            </div>
          </div>
        </div>
      )}

      {renameDocTarget && (
        <div className="modal-backdrop" onClick={(e) => e.target === e.currentTarget && setRenameDocTarget(null)}>
          <form className="modal-card" style={{ maxWidth: 460 }} onSubmit={handleConfirmRenameDoc}>
            <div className="modal-head">
              <span style={{ display: 'flex', alignItems: 'center', gap: 6 }}>
                <Pencil size={15} className="ic-blue" />{' '}{tr('Rinomina documento [')}{renameDocTarget.doc_type}]
              </span>
              <button type="button" className="btn-icon" onClick={() => setRenameDocTarget(null)}><X size={16} /></button>
            </div>
            <div className="modal-body">
              <div className="field">
                <label>{tr('Numero documento')}</label>
                <input className="input mono" required value={renameNumber} onChange={(e) => setRenameNumber(e.target.value)} />
              </div>
              <div className="field">
                <label>{tr('Titolo documento')}</label>
                <input className="input" required autoFocus value={renameTitle} onChange={(e) => setRenameTitle(e.target.value)} />
              </div>
            </div>
            <div className="modal-foot">
              <button type="button" className="btn" onClick={() => setRenameDocTarget(null)}>{t.cancel}</button>
              <button type="submit" className="btn btn-primary">{tr('Rinomina')}</button>
            </div>
          </form>
        </div>
      )}

      {deleteDocTarget && (
        <div className="modal-backdrop" onClick={(e) => e.target === e.currentTarget && setDeleteDocTarget(null)}>
          <div className="modal-card" style={{ maxWidth: 480 }}>
            <div className="modal-head">
              <span style={{ display: 'flex', alignItems: 'center', gap: 6, color: 'var(--reserve-red)' }}>
                <Trash2 size={15} />{' '}{tr('Elimina documento')}
              </span>
              <button type="button" className="btn-icon" onClick={() => setDeleteDocTarget(null)}><X size={16} /></button>
            </div>
            <div className="modal-body" style={{ display: 'flex', flexDirection: 'column', gap: 8 }}>
              <div className="card card-pad mono" style={{ background: 'var(--bg-canvas)', fontSize: 12 }}>
                [{deleteDocTarget.doc_type}] {deleteDocTarget.number} — {deleteDocTarget.title}
              </div>
              <div style={{ fontSize: 12.2, color: 'var(--text-secondary)', lineHeight: 1.45 }}>
                {tr('Verranno rimossi definitivamente il documento e tutte le sue posizioni, capitoli, formule di computo e condizioni (eventuali documenti derivati collegati saranno mantenuti e scollegati).')}
              </div>
            </div>
            <div className="modal-foot">
              <button type="button" className="btn" onClick={() => setDeleteDocTarget(null)}>{t.cancel}</button>
              <button type="button" className="btn btn-danger" onClick={handleConfirmDeleteDoc}>
                <Trash2 size={13} />{' '}{tr('Elimina definitivamente')}
              </button>
            </div>
          </div>
        </div>
      )}

      {deleteChapterTarget && fullDoc && (
        <div className="modal-backdrop" onClick={(e) => e.target === e.currentTarget && setDeleteChapterTarget(null)}>
          <div className="modal-card" style={{ maxWidth: 480 }}>
            <div className="modal-head">
              <span style={{ display: 'flex', alignItems: 'center', gap: 6, color: 'var(--reserve-red)' }}>
                <Trash2 size={15} />{' '}{tr('Elimina capitolo / capitolato')}
              </span>
              <button type="button" className="btn-icon" onClick={() => setDeleteChapterTarget(null)}><X size={16} /></button>
            </div>
            <div className="modal-body" style={{ display: 'flex', flexDirection: 'column', gap: 8 }}>
              <div className="card card-pad mono" style={{ background: 'var(--bg-canvas)', fontSize: 12 }}>
                {tr('Cap.')}{' '}{deleteChapterTarget.code} — {deleteChapterTarget.name} ({deleteChapterTarget.count}{' '}{tr('posizioni)')}
              </div>
              <div style={{ fontSize: 12.2, color: 'var(--text-secondary)', lineHeight: 1.45 }}>
                {tr('Il capitolo e tutte le sue posizioni e formule verranno rimossi dal documento')}{' '}<strong>{fullDoc.document.number}</strong>{' '}{tr('e i totali saranno ricalcolati. Potrai ripristinarlo in qualsiasi momento con')}{' '}<strong>{tr('Undo (Annulla)')}</strong>.
              </div>
            </div>
            <div className="modal-foot">
              <button type="button" className="btn" onClick={() => setDeleteChapterTarget(null)}>{t.cancel}</button>
              <button type="button" className="btn btn-danger" onClick={handleConfirmDeleteChapter}>
                <Trash2 size={13} />{' '}{tr('Elimina capitolo')}
              </button>
            </div>
          </div>
        </div>
      )}

      {toast && (
        <div className={`toast ${toast.isError ? 'error' : ''}`} role="status" aria-live="polite">
          <span>{toast.msg}</span>
        </div>
      )}
    </div>
  );
}

export default App;
