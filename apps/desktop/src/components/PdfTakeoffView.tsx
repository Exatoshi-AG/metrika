import { tr, trErr } from '../tr';
import React, { useCallback, useEffect, useRef, useState } from 'react';
import { invoke } from '@tauri-apps/api/core';
import * as pdfjsLib from 'pdfjs-dist';
import pdfWorkerUrl from 'pdfjs-dist/build/pdf.worker.min.mjs?url';
import {
  Check,
  ChevronLeft,
  ChevronRight,
  Compass,
  FolderOpen,
  Hash,
  Minus,
  Pentagon,
  Plus,
  Ruler,
  Send,
  Spline,
  Trash2,
  ZoomIn,
  ZoomOut,
} from 'lucide-react';
import {
  formatChf,
  type DocumentPosition,
  type PdfTakeoffMeasurement,
  type PdfTakeoffPlan,
} from '../types';

pdfjsLib.GlobalWorkerOptions.workerSrc = pdfWorkerUrl;

type ToolMode = 'calibrate' | 'line' | 'polyline' | 'area' | 'count';

interface Pt {
  x: number;
  y: number;
}

interface Props {
  projectId: number;
  positions: DocumentPosition[];
  onMeasurementSent: () => Promise<void>;
  onNotify: (msg: string, isError?: boolean) => void;
}

const COLORS = ['#2563eb', '#dc2626', '#059669', '#d97706', '#7c3aed', '#0891b2'];

function distPx(a: Pt, b: Pt): number {
  return Math.hypot(b.x - a.x, b.y - a.y);
}

function polygonAreaPx(pts: Pt[]): number {
  let sum = 0;
  for (let i = 0; i < pts.length; i++) {
    const j = (i + 1) % pts.length;
    sum += pts[i].x * pts[j].y - pts[j].x * pts[i].y;
  }
  return Math.abs(sum) / 2;
}

/**
 * Native 2D PDF Architectural Plan Takeoff:
 * Opens local PDF blueprints offline, calibrates real-world scale in 2 clicks,
 * measures segments (m), polylines (m), polygon areas (m²), and counts (pz),
 * and pushes exact geometric formulas directly into CPN DocumentPosition measurements!
 */
export const PdfTakeoffView: React.FC<Props> = ({
  projectId,
  positions,
  onMeasurementSent,
  onNotify,
}) => {
  const [plans, setPlans] = useState<PdfTakeoffPlan[]>([]);
  const [activePlan, setActivePlan] = useState<PdfTakeoffPlan | null>(null);
  const [pdfPathInput, setPdfPathInput] = useState('');
  const [pdfNameInput, setPdfNameInput] = useState('');

  const [pdfDoc, setPdfDoc] = useState<pdfjsLib.PDFDocumentProxy | null>(null);
  const [pageNum, setPageNum] = useState(1);
  const [numPages, setNumPages] = useState(0);
  const [zoom, setZoom] = useState(1.25);
  const [canvasDims, setCanvasDims] = useState({ w: 0, h: 0 });

  const [tool, setTool] = useState<ToolMode>('line');
  const [pxPerMeter, setPxPerMeter] = useState<number>(50);
  const [calibratingKnownMeters, setCalibratingKnownMeters] = useState('5.00');
  const [draftPts, setDraftPts] = useState<Pt[]>([]);
  const [mousePt, setMousePt] = useState<Pt | null>(null);
  const [labelInput, setLabelInput] = useState(tr('Misura piano'));
  const [targetPosId, setTargetPosId] = useState<string>('');
  const [measurements, setMeasurements] = useState<PdfTakeoffMeasurement[]>([]);

  const pdfCanvasRef = useRef<HTMLCanvasElement>(null);
  const overlayCanvasRef = useRef<HTMLCanvasElement>(null);

  const pricedPositions = positions.filter((p) => Boolean(p.unit));

  const loadPlans = useCallback(async () => {
    try {
      const list = await invoke<PdfTakeoffPlan[]>('list_pdf_plans', { projectId });
      setPlans(list);
      if (list.length > 0 && !activePlan) {
        setActivePlan(list[0]);
        setPxPerMeter(list[0].px_per_meter || 50);
      }
    } catch (e) {
      onNotify(trErr(e), true);
    }
  }, [projectId]);

  useEffect(() => {
    loadPlans();
  }, [loadPlans]);

  const loadPlanPdf = useCallback(
    async (plan: PdfTakeoffPlan) => {
      try {
        const bytes = await invoke<number[]>('read_local_pdf_bytes', { filePath: plan.file_path });
        const loadingTask = pdfjsLib.getDocument({ data: new Uint8Array(bytes) });
        const doc = await loadingTask.promise;
        setPdfDoc(doc);
        setNumPages(doc.numPages);
        setPageNum(Math.min(plan.page_number || 1, doc.numPages));
        setPxPerMeter(plan.px_per_meter || 50);
        const meas = await invoke<PdfTakeoffMeasurement[]>('list_takeoff_measurements', { planId: plan.id });
        setMeasurements(meas);
      } catch (e) {
        onNotify(tr('Impossibile aprire il PDF: {0}', trErr(e)), true);
      }
    },
    [onNotify]
  );

  useEffect(() => {
    if (activePlan) {
      loadPlanPdf(activePlan);
    }
  }, [activePlan?.id]);

  // Render PDF page onto base canvas
  useEffect(() => {
    if (!pdfDoc || !pdfCanvasRef.current) return;
    let cancelled = false;
    (async () => {
      const page = await pdfDoc.getPage(pageNum);
      if (cancelled) return;
      const viewport = page.getViewport({ scale: zoom });
      const canvas = pdfCanvasRef.current!;
      const ctx = canvas.getContext('2d')!;
      canvas.width = viewport.width;
      canvas.height = viewport.height;
      setCanvasDims({ w: viewport.width, h: viewport.height });
      await page.render({ canvasContext: ctx, viewport }).promise;
    })();
    return () => {
      cancelled = true;
    };
  }, [pdfDoc, pageNum, zoom]);

  // Render vector takeoff overlays (saved measurements + live rubberband)
  useEffect(() => {
    const ov = overlayCanvasRef.current;
    if (!ov || canvasDims.w === 0) return;
    ov.width = canvasDims.w;
    ov.height = canvasDims.h;
    const ctx = ov.getContext('2d')!;
    ctx.clearRect(0, 0, ov.width, ov.height);

    const drawShape = (pts: Pt[], kind: string, color: string, caption: string, closedLive = false) => {
      if (pts.length === 0) return;
      ctx.save();
      ctx.strokeStyle = color;
      ctx.fillStyle = color;
      ctx.lineWidth = 2.2;

      if (kind === 'count') {
        pts.forEach((p, idx) => {
          const sx = p.x * zoom;
          const sy = p.y * zoom;
          ctx.beginPath();
          ctx.arc(sx, sy, 9, 0, Math.PI * 2);
          ctx.fill();
          ctx.fillStyle = '#ffffff';
          ctx.font = 'bold 10px -apple-system, sans-serif';
          ctx.textAlign = 'center';
          ctx.textBaseline = 'middle';
          ctx.fillText(String(idx + 1), sx, sy);
          ctx.fillStyle = color;
        });
        ctx.restore();
        return;
      }

      ctx.beginPath();
      pts.forEach((p, i) => {
        const sx = p.x * zoom;
        const sy = p.y * zoom;
        if (i === 0) ctx.moveTo(sx, sy);
        else ctx.lineTo(sx, sy);
      });
      if (kind === 'area' && (pts.length >= 3 || closedLive)) {
        ctx.closePath();
        ctx.fillStyle = color + '2e';
        ctx.fill();
      }
      ctx.stroke();

      // Vertex dots
      pts.forEach((p) => {
        ctx.beginPath();
        ctx.arc(p.x * zoom, p.y * zoom, 3.5, 0, Math.PI * 2);
        ctx.fillStyle = color;
        ctx.fill();
      });

      // Label tag at centroid / midpoint
      if (caption) {
        const cx = (pts.reduce((a, b) => a + b.x, 0) / pts.length) * zoom;
        const cy = (pts.reduce((a, b) => a + b.y, 0) / pts.length) * zoom;
        ctx.font = 'bold 11.5px ui-monospace, SF Mono, monospace';
        const tw = ctx.measureText(caption).width + 10;
        ctx.fillStyle = '#0f172add';
        ctx.fillRect(cx - tw / 2, cy - 11, tw, 20);
        ctx.fillStyle = '#ffffff';
        ctx.textAlign = 'center';
        ctx.textBaseline = 'middle';
        ctx.fillText(caption, cx, cy - 1);
      }
      ctx.restore();
    };

    // Draw persisted measurements
    for (const m of measurements) {
      try {
        const pts: Pt[] = JSON.parse(m.points_json);
        drawShape(pts, m.kind, m.color, `${m.label}: ${formatChf(m.value, 2)} ${m.unit}`);
      } catch {
        // ignore invalid points
      }
    }

    // Draw live draft
    if (draftPts.length > 0) {
      const livePts = mousePt && tool !== 'count' ? [...draftPts, mousePt] : draftPts;
      let preview = '';
      if (tool === 'calibrate' && livePts.length === 2) {
        preview = `${distPx(livePts[0], livePts[1]).toFixed(1)} px`;
      } else if ((tool === 'line' || tool === 'polyline') && livePts.length >= 2) {
        let totPx = 0;
        for (let i = 1; i < livePts.length; i++) totPx += distPx(livePts[i - 1], livePts[i]);
        preview = `${(totPx / pxPerMeter).toFixed(2)} m`;
      } else if (tool === 'area' && livePts.length >= 3) {
        const areaM2 = polygonAreaPx(livePts) / (pxPerMeter * pxPerMeter);
        preview = `${areaM2.toFixed(2)} m²`;
      } else if (tool === 'count') {
        preview = `${livePts.length} pz`;
      }
      drawShape(livePts, tool, tool === 'calibrate' ? '#f59e0b' : '#2563eb', preview, tool === 'area');
    }
  }, [measurements, draftPts, mousePt, zoom, canvasDims, tool, pxPerMeter]);

  const toUnscaledPt = (e: React.MouseEvent<HTMLCanvasElement>): Pt => {
    const rect = e.currentTarget.getBoundingClientRect();
    return {
      x: (e.clientX - rect.left) / zoom,
      y: (e.clientY - rect.top) / zoom,
    };
  };

  const commitMeasurement = async (pts: Pt[], kind: ToolMode) => {
    if (!activePlan || pts.length === 0) return;
    if (kind === 'calibrate') {
      if (pts.length < 2) return;
      const known = parseFloat(calibratingKnownMeters.replace(',', '.'));
      const d = distPx(pts[0], pts[1]);
      if (!Number.isFinite(known) || known <= 0 || d < 2) {
        onNotify(tr('Inserisci una lunghezza reale valida (> 0 m) e clicca 2 punti distinti.'), true);
        return;
      }
      const newScale = d / known;
      setPxPerMeter(newScale);
      await invoke('update_pdf_plan_scale', { planId: activePlan.id, pxPerMeter: newScale });
      setDraftPts([]);
      setTool('line');
      onNotify(tr('Scala calibrata: {0} px/m (riferimento {1} m)', newScale.toFixed(2), known.toFixed(2)));
      return;
    }

    let value = 0;
    let unit = 'm';
    let formula = '';
    if (kind === 'line' || kind === 'polyline') {
      const segs: string[] = [];
      for (let i = 1; i < pts.length; i++) {
        const mLen = distPx(pts[i - 1], pts[i]) / pxPerMeter;
        value += mLen;
        segs.push(mLen.toFixed(2));
      }
      unit = 'm';
      formula = segs.join('+');
    } else if (kind === 'area') {
      value = polygonAreaPx(pts) / (pxPerMeter * pxPerMeter);
      unit = 'm2';
      formula = value.toFixed(3);
    } else if (kind === 'count') {
      value = pts.length;
      unit = 'pz';
      formula = String(pts.length);
    }

    const color = COLORS[measurements.length % COLORS.length];
    const saved = await invoke<PdfTakeoffMeasurement>('add_takeoff_measurement', {
      planId: activePlan.id,
      positionId: targetPosId ? Number(targetPosId) : null,
      kind,
      label: labelInput.trim() || `Misura #${measurements.length + 1}`,
      color,
      pointsJson: JSON.stringify(pts),
      value: value.toFixed(3),
      unit,
      formula,
    });
    setMeasurements((prev) => [...prev, saved]);
    setDraftPts([]);
    onNotify(tr('Salvata misura {0}: {1} {2}', saved.label, formatChf(saved.value, 2), saved.unit));
  };

  const handleCanvasClick = (e: React.MouseEvent<HTMLCanvasElement>) => {
    const pt = toUnscaledPt(e);
    if (tool === 'calibrate' || tool === 'line') {
      if (draftPts.length === 0) {
        setDraftPts([pt]);
      } else {
        commitMeasurement([draftPts[0], pt], tool);
      }
    } else {
      setDraftPts((prev) => [...prev, pt]);
    }
  };

  const handleCanvasDoubleClick = () => {
    if (tool === 'polyline' && draftPts.length >= 2) {
      commitMeasurement(draftPts, 'polyline');
    } else if (tool === 'area' && draftPts.length >= 3) {
      commitMeasurement(draftPts, 'area');
    } else if (tool === 'count' && draftPts.length >= 1) {
      commitMeasurement(draftPts, 'count');
    }
  };

  const handleAddPlan = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!pdfPathInput.trim()) return;
    const baseName = pdfNameInput.trim() || pdfPathInput.split('/').pop() || tr('Planimetria PDF');
    try {
      const plan = await invoke<PdfTakeoffPlan>('save_pdf_plan', {
        projectId,
        name: baseName,
        filePath: pdfPathInput.trim(),
        pageNumber: 1,
        pxPerMeter: 50.0,
      });
      setPdfPathInput('');
      setPdfNameInput('');
      setPlans((prev) => [plan, ...prev]);
      setActivePlan(plan);
      onNotify(tr('Planimetria caricata: {0}', plan.name));
    } catch (err) {
      onNotify(trErr(err), true);
    }
  };

  const sendToPosition = async (m: PdfTakeoffMeasurement) => {
    const posId = Number(targetPosId || m.position_id);
    if (!posId) {
      onNotify(tr('Seleziona prima la posizione CPN di destinazione nel menu a tendina a destra.'), true);
      return;
    }
    try {
      await invoke('add_measurement', {
        positionId: posId,
        formula: m.formula || m.value,
        operator: '+',
        factorPct: '100',
        remark: `2D PDF: ${m.label} (${m.kind})`,
        planNumber: activePlan?.name || 'PDF',
      });
      await onMeasurementSent();
      onNotify(tr('Inviato {0} ({1} {2}) al computo della posizione!', m.formula, formatChf(m.value, 2), m.unit));
    } catch (err) {
      onNotify(trErr(err), true);
    }
  };

  const removeMeas = async (id: number) => {
    await invoke('delete_takeoff_measurement', { id });
    setMeasurements((prev) => prev.filter((x) => x.id !== id));
  };

  return (
    <div style={{ flex: 1, display: 'flex', flexDirection: 'column', minHeight: 0 }}>
      {/* Top Takeoff Toolbar */}
      <div className="subbar" style={{ gap: 8 }}>
        <div style={{ display: 'flex', alignItems: 'center', gap: 5, flexWrap: 'wrap' }}>
          <button className={`btn btn-sm ${tool === 'calibrate' ? 'btn-primary' : ''}`} onClick={() => { setTool('calibrate'); setDraftPts([]); }}>
            <Compass size={13} />{' '}{tr('Calibra Scala')}
          </button>
          {tool === 'calibrate' && (
            <span style={{ display: 'inline-flex', alignItems: 'center', gap: 4, fontSize: 11.5 }}>
              {tr('Rif. (m):')}
              <input
                className="input mono"
                style={{ width: 62, padding: '2px 5px' }}
                value={calibratingKnownMeters}
                onChange={(e) => setCalibratingKnownMeters(e.target.value)}
              />
            </span>
          )}
          <button className={`btn btn-sm ${tool === 'line' ? 'btn-primary' : ''}`} onClick={() => { setTool('line'); setDraftPts([]); }}>
            <Ruler size={13} />{' '}{tr('Segmento (m)')}
          </button>
          <button className={`btn btn-sm ${tool === 'polyline' ? 'btn-primary' : ''}`} onClick={() => { setTool('polyline'); setDraftPts([]); }}>
            <Spline size={13} />{' '}{tr('Perimetro (m)')}
          </button>
          <button className={`btn btn-sm ${tool === 'area' ? 'btn-primary' : ''}`} onClick={() => { setTool('area'); setDraftPts([]); }}>
            <Pentagon size={13} />{' '}{tr('Area (m²)')}
          </button>
          <button className={`btn btn-sm ${tool === 'count' ? 'btn-primary' : ''}`} onClick={() => { setTool('count'); setDraftPts([]); }}>
            <Hash size={13} />{' '}{tr('Conteggio (pz)')}
          </button>
          {draftPts.length > 0 && (
            <>
              <button className="btn btn-sm btn-primary" onClick={handleCanvasDoubleClick}>
                <Check size={12} />{' '}{tr('Chiudi (')}{draftPts.length} pt)
              </button>
              <button className="btn btn-sm btn-danger" onClick={() => setDraftPts([])}>
                <Minus size={12} />{' '}{tr('Annulla')}
              </button>
            </>
          )}
        </div>

        <div style={{ display: 'flex', alignItems: 'center', gap: 6 }}>
          <span className="mono" style={{ fontSize: 11, color: 'var(--text-muted)' }}>
            {tr('Scala:')}{' '}{pxPerMeter.toFixed(1)} px/m
          </span>
          {numPages > 0 && (
            <>
              <button className="btn btn-sm" disabled={pageNum <= 1} onClick={() => setPageNum((p) => p - 1)}>
                <ChevronLeft size={12} />
              </button>
              <span className="mono" style={{ fontSize: 11.5 }}>{pageNum}/{numPages}</span>
              <button className="btn btn-sm" disabled={pageNum >= numPages} onClick={() => setPageNum((p) => p + 1)}>
                <ChevronRight size={12} />
              </button>
            </>
          )}
          <button className="btn btn-sm" onClick={() => setZoom((z) => Math.max(0.5, z - 0.25))}><ZoomOut size={12} /></button>
          <span className="mono" style={{ fontSize: 11.5 }}>{Math.round(zoom * 100)}%</span>
          <button className="btn btn-sm" onClick={() => setZoom((z) => Math.min(3.0, z + 0.25))}><ZoomIn size={12} /></button>
        </div>
      </div>

      {/* Main Split: Canvas Stage + Right Panel */}
      <div className="takeoff-layout">
        <div className="takeoff-stage">
          {pdfDoc ? (
            <div className="takeoff-canvas-wrap" style={{ width: canvasDims.w, height: canvasDims.h }}>
              <canvas ref={pdfCanvasRef} style={{ display: 'block' }} />
              <canvas
                ref={overlayCanvasRef}
                onClick={handleCanvasClick}
                onDoubleClick={handleCanvasDoubleClick}
                onMouseMove={(e) => setMousePt(toUnscaledPt(e))}
                onMouseLeave={() => setMousePt(null)}
                style={{
                  position: 'absolute',
                  inset: 0,
                  cursor: 'crosshair',
                }}
              />
            </div>
          ) : (
            <div style={{ color: '#cbd5e1', textAlign: 'center', maxWidth: 460, marginTop: 80 }}>
              <FolderOpen size={40} style={{ opacity: 0.65, marginBottom: 12 }} />
              <div style={{ fontSize: 15, fontWeight: 700, marginBottom: 6 }}>
                {tr('2D PDF Plan Takeoff (Computo su Planimetrie)')}
              </div>
              <div style={{ fontSize: 12.5, opacity: 0.85 }}>
                {tr('Inserisci il percorso di una planimetria PDF nel pannello a destra (es. una pianta o sezione di progetto), calibra la scala con 2 clic e misura lunghezze, perimetri, aree m² e conteggi inviando la formula direttamente nelle posizioni CPN.')}
              </div>
            </div>
          )}
        </div>

        <aside style={{ borderLeft: '1px solid var(--border-strong)', background: 'var(--bg-surface)', display: 'flex', flexDirection: 'column', minHeight: 0, overflowY: 'auto', padding: 12, gap: 12 }}>
          <form onSubmit={handleAddPlan} style={{ display: 'flex', flexDirection: 'column', gap: 6, paddingBottom: 10, borderBottom: '1px solid var(--border-subtle)' }}>
            <strong style={{ fontSize: 12 }}>{tr('Carica Planimetria PDF')}</strong>
            <div style={{ display: 'flex', gap: 5 }}>
              <input
                className="input mono"
                value={pdfPathInput}
                onChange={(e) => setPdfPathInput(e.target.value)}
                placeholder={tr('Clicca Sfoglia… per scegliere un PDF')}
              />
              <button
                type="button"
                className="btn btn-sm"
                title={tr('Scegli una planimetria PDF dal computer')}
                onClick={async () => {
                  try {
                    const picked = await invoke<string | null>('pick_local_file', {
                      prompt: tr('Scegli una planimetria PDF'),
                      extensions: ['pdf'],
                    });
                    if (picked) {
                      setPdfPathInput(picked);
                      if (!pdfNameInput.trim()) {
                        const base = picked.split('/').pop()?.replace(/\.pdf$/i, '') || tr('Tavola PDF');
                        setPdfNameInput(base);
                      }
                    }
                  } catch (e) {
                    onNotify(trErr(e), true);
                  }
                }}
              >
                <FolderOpen size={12} className="ic-amber" />
              </button>
            </div>
            <div style={{ display: 'flex', gap: 6 }}>
              <input
                className="input"
                value={pdfNameInput}
                onChange={(e) => setPdfNameInput(e.target.value)}
                placeholder={tr('Nome tavola (es. Pianta PT)')}
              />
              <button type="submit" className="btn btn-primary btn-sm">
                <Plus size={12} />{' '}{tr('Apri')}
              </button>
            </div>
          </form>

          {plans.length > 0 && (
            <div className="field">
              <label>{tr('Tavole del progetto (')}{plans.length})</label>
              <select
                className="select"
                value={activePlan?.id ?? ''}
                onChange={(e) => {
                  const found = plans.find((p) => p.id === Number(e.target.value)) || null;
                  setActivePlan(found);
                }}
              >
                {plans.map((p) => (
                  <option key={p.id} value={p.id}>
                    {p.name} ({p.px_per_meter.toFixed(1)} px/m)
                  </option>
                ))}
              </select>
            </div>
          )}

          <div className="field">
            <label>{tr('Etichetta prossima misura')}</label>
            <input className="input" value={labelInput} onChange={(e) => setLabelInput(e.target.value)} />
          </div>

          <div className="field">
            <label>{tr('Posizione CPN di destinazione')}</label>
            <select className="select" value={targetPosId} onChange={(e) => setTargetPosId(e.target.value)}>
              <option value="">{tr('— Seleziona posizione del documento —')}</option>
              {pricedPositions.map((p) => (
                <option key={p.id} value={p.id}>
                  {p.chapter_code}.{p.pos_number} ({p.unit}) — {p.description.slice(0, 38)}
                </option>
              ))}
            </select>
          </div>

          <div style={{ borderTop: '1px solid var(--border-subtle)', paddingTop: 8, display: 'flex', flexDirection: 'column', gap: 6 }}>
            <strong style={{ fontSize: 12 }}>{tr('Misurazioni rilevate (')}{measurements.length})</strong>
            {measurements.map((m) => (
              <div
                key={m.id}
                style={{
                  padding: '7px 9px',
                  borderRadius: 6,
                  border: '1px solid var(--border-subtle)',
                  background: 'var(--bg-canvas)',
                  display: 'flex',
                  flexDirection: 'column',
                  gap: 4,
                }}
              >
                <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center' }}>
                  <span style={{ fontWeight: 700, fontSize: 12, display: 'flex', alignItems: 'center', gap: 5 }}>
                    <span style={{ width: 9, height: 9, borderRadius: 2, background: m.color, display: 'inline-block' }} />
                    {m.label}
                  </span>
                  <span className="mono" style={{ fontWeight: 800, color: 'var(--accent)' }}>
                    {formatChf(m.value, 2)} {m.unit}
                  </span>
                </div>
                <div className="mono" style={{ fontSize: 10.5, color: 'var(--text-muted)' }}>
                  {tr('Formula:')}{' '}{m.formula}
                </div>
                <div style={{ display: 'flex', justifyContent: 'space-between', marginTop: 2 }}>
                  <button className="btn btn-sm btn-primary" onClick={() => sendToPosition(m)}>
                    <Send size={11} />{' '}{tr('Invia al Computo')}
                  </button>
                  <button className="btn-icon" onClick={() => removeMeas(m.id)} aria-label={tr('Elimina')}>
                    <Trash2 size={12} />
                  </button>
                </div>
              </div>
            ))}
          </div>
        </aside>
      </div>
    </div>
  );
};
