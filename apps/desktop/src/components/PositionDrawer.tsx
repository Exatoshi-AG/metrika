import { tr, trErr } from '../tr';
import React, { useEffect, useState } from 'react';
import { invoke } from '@tauri-apps/api/core';
import { ArrowDown, ArrowUp, Calculator, Lock, Plus, Ruler, Save, Sparkles, Trash2, X } from 'lucide-react';
import {
  formatChf,
  PRICE_TYPES,
  QUANTITY_TYPES,
  type DocumentPosition,
  type EcccEntry,
  type MeasurementLine,
  type SavedPriceAnalysis,
} from '../types';
import { I18N, type Lang } from '../i18n';
import { reflowCrbText } from '../utils/crbFormat';

interface Props {
  position: DocumentPosition;
  measurements: MeasurementLine[];
  lang: Lang;
  width?: number;
  editable?: boolean;
  editableIndex?: number;
  editableTotal?: number;
  onJumpEditable?: (dir: -1 | 1) => void;
  onClose: () => void;
  onUpdated: () => Promise<void>;
  onNotify: (msg: string, isError?: boolean) => void;
}

export const PositionDrawer: React.FC<Props> = ({
  position,
  measurements,
  lang,
  width,
  editable = true,
  editableIndex = -1,
  editableTotal = 0,
  onJumpEditable,
  onClose,
  onUpdated,
  onNotify,
}) => {
  const t = I18N[lang];
  const [tab, setTab] = useState<'details' | 'measurements' | 'kalkulation'>('details');

  // Details state
  const [desc, setDesc] = useState(position.description);
  const [qty, setQty] = useState(position.quantity);
  const [price, setPrice] = useState(position.unit_price);
  const [bkp, setBkp] = useState(position.bkp_code ?? '');
  const [eccc, setEccc] = useState(position.eccc_code ?? '');
  const [ecccOptions, setEcccOptions] = useState<EcccEntry[]>([]);
  const [priceType, setPriceType] = useState(position.price_type || 'A');
  const [quantityType, setQuantityType] = useState(position.quantity_type || 'A');
  const [posRemark, setPosRemark] = useState(position.remark ?? '');
  const [isReserve, setIsReserve] = useState(position.is_reserve);
  const [isAlt, setIsAlt] = useState(position.is_alternative);

  // Measurement form
  const [formula, setFormula] = useState('');
  const [operator, setOperator] = useState('+');
  const [factorPct, setFactorPct] = useState('100');
  const [remark, setRemark] = useState('');
  const [planNum, setPlanNum] = useState('');
  const [formulaPreview, setFormulaPreview] = useState<string | null>(null);

  // Kalkulation (4-element Swiss analytical price)
  const [salH, setSalH] = useState('0');
  const [salRate, setSalRate] = useState('88.00');
  const [salSup, setSalSup] = useState('12');
  const [matCost, setMatCost] = useState('0');
  const [matSup, setMatSup] = useState('8');
  const [invCost, setInvCost] = useState('0');
  const [invSup, setInvSup] = useState('5');
  const [subCost, setSubCost] = useState('0');
  const [subSup, setSubSup] = useState('5');
  const [riskPct, setRiskPct] = useState('10');
  const [lastSavedCalc, setLastSavedCalc] = useState<string | null>(null);

  useEffect(() => {
    setDesc(position.description);
    setQty(position.quantity);
    setPrice(position.unit_price);
    setBkp(position.bkp_code ?? '');
    setEccc(position.eccc_code ?? '');
    setPriceType(position.price_type || 'A');
    setQuantityType(position.quantity_type || 'A');
    setPosRemark(position.remark ?? '');
    setIsReserve(position.is_reserve);
    setIsAlt(position.is_alternative);
    invoke<SavedPriceAnalysis | null>('get_price_analysis', { positionId: position.id })
      .then((pa) => {
        if (pa) {
          setSalH(pa.salary_hours);
          setSalRate(pa.salary_rate_chf);
          setSalSup(pa.salary_supplement_pct);
          setMatCost(pa.material_cost_chf);
          setMatSup(pa.material_supplement_pct);
          setInvCost(pa.inventory_cost_chf);
          setInvSup(pa.inventory_supplement_pct);
          setSubCost(pa.subcontractor_cost_chf);
          setSubSup(pa.subcontractor_supplement_pct);
          setRiskPct(pa.risk_profit_pct);
          setLastSavedCalc(pa.unit_price_final);
        } else {
          setLastSavedCalc(null);
        }
      })
      .catch(() => {});
  }, [position.id]);

  useEffect(() => {
    invoke<EcccEntry[]>('search_eccc', { query: '', standard: null, level: null, lang, limit: 200 })
      .then(setEcccOptions)
      .catch(() => {});
  }, [lang]);

  useEffect(() => {
    if (!formula.trim()) {
      setFormulaPreview(null);
      return;
    }
    const timer = setTimeout(() => {
      invoke<string>('eval_formula_cmd', { expression: formula })
        .then((v) => setFormulaPreview(v))
        .catch(() => setFormulaPreview('err'));
    }, 120);
    return () => clearTimeout(timer);
  }, [formula]);

  const saveDetails = async (jumpNext = false) => {
    if (!editable) return;
    const cleanEccc = eccc.trim().toUpperCase();
    if (cleanEccc && ecccOptions.length > 0 && !ecccOptions.some((o) => o.code.toUpperCase() === cleanEccc)) {
      onNotify(tr('Codice eCCC "{0}" non valido — seleziona un codice dal catalogo eCCC-E / eCCC-GC.', cleanEccc), true);
      return;
    }
    try {
      if ((cleanEccc || null) !== (position.eccc_code ?? null)) {
        await invoke('set_position_eccc', {
          positionId: position.id,
          ecccCode: cleanEccc || null,
        });
      }
      await invoke('update_position', {
        positionId: position.id,
        quantity: qty,
        unitPrice: price,
        description: desc,
        isReserve,
        bkpCode: bkp.trim() || null,
      });
      await invoke('update_position_metadata', {
        positionId: position.id,
        priceType,
        quantityType,
        remark: posRemark,
      });
      if (isAlt !== position.is_alternative) {
        await invoke('set_position_alternative', {
          positionId: position.id,
          isAlternative: isAlt,
        });
      }
      await onUpdated();
      onNotify(tr('Salvata pos. {0}.{1}', position.chapter_code, position.pos_number));
      if (jumpNext && onJumpEditable) {
        onJumpEditable(1);
      }
    } catch (e) {
      onNotify(trErr(e), true);
    }
  };

  const removePosition = async () => {
    try {
      await invoke('delete_position', { positionId: position.id });
      await onUpdated();
      onClose();
      onNotify(tr('Eliminata pos. {0}.{1} (annullabile con Undo)', position.chapter_code, position.pos_number));
    } catch (e) {
      onNotify(trErr(e), true);
    }
  };

  const addMeas = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!formula.trim()) return;
    try {
      await invoke('add_measurement', {
        positionId: position.id,
        formula,
        operator,
        factorPct,
        remark: remark.trim() || null,
        planNumber: planNum.trim() || null,
      });
      setFormula('');
      setRemark('');
      setPlanNum('');
      await onUpdated();
      onNotify(tr('Riga di computo aggiunta e quantità aggiornata'));
    } catch (e) {
      onNotify(trErr(e), true);
    }
  };

  const deleteMeas = async (id: number) => {
    try {
      await invoke('delete_measurement', { measurementId: id });
      await onUpdated();
    } catch (e) {
      onNotify(trErr(e), true);
    }
  };

  const saveCalc = async () => {
    try {
      const saved = await invoke<SavedPriceAnalysis>('save_price_analysis', {
        payload: {
          position_id: position.id,
          salary_hours: salH,
          salary_rate_chf: salRate,
          salary_supplement_pct: salSup,
          material_cost_chf: matCost,
          material_supplement_pct: matSup,
          inventory_cost_chf: invCost,
          inventory_supplement_pct: invSup,
          subcontractor_cost_chf: subCost,
          subcontractor_supplement_pct: subSup,
          risk_profit_pct: riskPct,
          apply_swiss_rounding: true,
          apply_to_position: true,
        },
      });
      setLastSavedCalc(saved.unit_price_final);
      setPrice(saved.unit_price_final);
      await onUpdated();
      onNotify(tr('Prezzo analitico applicato: CHF {0}', formatChf(saved.unit_price_final)));
    } catch (e) {
      onNotify(trErr(e), true);
    }
  };

  return (
    <aside className="drawer" style={width ? { width } : undefined} aria-label={tr('Position Inspector')}>
      <div className="drawer-head">
        <div style={{ display: 'flex', alignItems: 'center', gap: 6, minWidth: 0 }}>
          <span className="doc-badge mono">
            {position.chapter_code}.{position.pos_number}
          </span>
          {!editable && (
            <span className="badge-locked" title={tr('Voce di gerarchia superiore — sola lettura')}>
              <Lock size={10} />{' '}{tr('Bloccata')}
            </span>
          )}
          {position.is_reserve && <span className="badge-r">R</span>}
          {position.is_alternative && <span className="badge-a">A</span>}
          {position.unit && <span className="mono" style={{ color: 'var(--text-muted)' }}>{position.unit}</span>}
        </div>
        <div style={{ display: 'inline-flex', alignItems: 'center', gap: 4, flexShrink: 0 }}>
          {onJumpEditable && editableTotal > 0 && (
            <div className="edit-nav-group" title={tr('Salta tra le posizioni editabili (Alt+↑ / Alt+↓)')}>
              <button
                type="button"
                className="edit-nav-btn"
                disabled={editableIndex === 0}
                onClick={() => onJumpEditable(-1)}
                aria-label={tr('Posizione editabile precedente')}
              >
                <ArrowUp size={12} />
              </button>
              <span className="edit-nav-count mono">
                {editableIndex >= 0 ? `${editableIndex + 1}/${editableTotal}` : `–/${editableTotal}`}
              </span>
              <button
                type="button"
                className="edit-nav-btn"
                disabled={editableIndex >= 0 && editableIndex >= editableTotal - 1}
                onClick={() => onJumpEditable(1)}
                aria-label={tr('Posizione editabile successiva')}
              >
                <ArrowDown size={12} />
              </button>
            </div>
          )}
          <button className="btn-icon" onClick={onClose} aria-label={t.close}>
            <X size={16} />
          </button>
        </div>
      </div>

      <div className="drawer-tabs">
        <button className={`drawer-tab ${tab === 'details' ? 'active' : ''}`} onClick={() => setTab('details')}>
          {t.details}
        </button>
        <button className={`drawer-tab ${tab === 'measurements' ? 'active' : ''}`} onClick={() => setTab('measurements')}>
          <Ruler size={12} style={{ verticalAlign: -2, marginRight: 3 }} />
          {t.measurements} ({measurements.length})
        </button>
        <button className={`drawer-tab ${tab === 'kalkulation' ? 'active' : ''}`} onClick={() => setTab('kalkulation')}>
          <Calculator size={12} style={{ verticalAlign: -2, marginRight: 3 }} />
          {t.priceAnalysis}
        </button>
      </div>

      <div className="drawer-body">
        {!editable && (
          <div className="locked-banner">
            <div style={{ display: 'flex', alignItems: 'center', gap: 6, fontWeight: 700 }}>
              <Lock size={13} />{' '}{tr('Voce di struttura CRB — sola lettura')}
            </div>
            <div style={{ fontSize: 11.2, opacity: 0.9 }}>
              {tr('Solo le posizioni con unità/valori modificabili possono essere editate.')}
            </div>
            {onJumpEditable && editableTotal > 0 && (
              <button
                type="button"
                className="btn btn-primary btn-sm"
                style={{ alignSelf: 'flex-start', marginTop: 2 }}
                onClick={() => onJumpEditable(1)}
              >
                <ArrowDown size={12} />{' '}{tr('Vai alla prossima voce editabile')}
              </button>
            )}
          </div>
        )}

        {tab === 'details' && (
          <>
            <div className="field">
              <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', gap: 6 }}>
                <label>{t.description}</label>
                {editable && (
                  <button
                    type="button"
                    className="btn btn-sm"
                    style={{ padding: '1px 7px', fontSize: 10.5 }}
                    title={tr('Unisci a capo CRB a 30 caratteri e sillabazioni (mo-dificare → modificare)')}
                    onClick={() => setDesc((cur) => reflowCrbText(cur))}
                  >
                    <Sparkles size={11} className="ic-blue" />{' '}{tr('Formatta CRB')}
                  </button>
                )}
              </div>
              <textarea
                className="textarea"
                style={{ minHeight: 145, color: isReserve ? 'var(--reserve-red)' : undefined }}
                value={desc}
                disabled={!editable}
                onChange={(e) => setDesc(e.target.value)}
              />
            </div>

            <div className="grid-2">
              <div className="field">
                <label>{t.qty}</label>
                <input className="input mono" disabled={!editable} value={qty} onChange={(e) => setQty(e.target.value)} />
              </div>
              <div className="field">
                <label>{t.price} (CHF)</label>
                <input className="input mono" disabled={!editable} value={price} onChange={(e) => setPrice(e.target.value)} />
              </div>
            </div>

            <div className="grid-2">
              <div className="field">
                <label>{t.bkp}</label>
                <input className="input mono" disabled={!editable} value={bkp} onChange={(e) => setBkp(e.target.value)} placeholder={tr('es. 211')} />
              </div>
              <div className="field">
                <label>{tr('eCCC / eBKP (SN 506 511)')}</label>
                <input
                  className="input mono"
                  list="eccc-datalist"
                  disabled={!editable}
                  value={eccc}
                  onChange={(e) => setEccc(e.target.value)}
                  placeholder={tr('auto da BKP · es. C2.1')}
                />
                <datalist id="eccc-datalist">
                  {ecccOptions.map((o) => (
                    <option key={`${o.standard}-${o.code}`} value={o.code}>
                      {o.standard} · {o.code} {o.name}
                    </option>
                  ))}
                </datalist>
              </div>
            </div>

            <div className="grid-2">
              <div className="field">
                <label>{tr('Tipo Prezzo SIA 451')}</label>
                <select className="select" disabled={!editable} value={priceType} onChange={(e) => setPriceType(e.target.value)}>
                  {PRICE_TYPES.map((pt) => (
                    <option key={pt.code} value={pt.code}>{tr(pt.label)}</option>
                  ))}
                </select>
              </div>
              <div className="field">
                <label>{tr('Tipo Quantità SIA 451')}</label>
                <select className="select" disabled={!editable} value={quantityType} onChange={(e) => setQuantityType(e.target.value)}>
                  {QUANTITY_TYPES.map((qt) => (
                    <option key={qt.code} value={qt.code}>{tr(qt.label)}</option>
                  ))}
                </select>
              </div>
            </div>

            <div className="field">
              <label>{tr('Osservazione / Nota interna posizione')}</label>
              <input
                className="input"
                disabled={!editable}
                value={posRemark}
                onChange={(e) => setPosRemark(e.target.value)}
                placeholder={tr('es. Prezzo verificato con fornitore')}
              />
            </div>

            <label style={{ display: 'flex', alignItems: 'center', gap: 8, cursor: editable ? 'pointer' : 'not-allowed', opacity: editable ? 1 : 0.65, color: 'var(--reserve-red)', fontWeight: 600 }}>
              <input type="checkbox" disabled={!editable} checked={isReserve} onChange={(e) => setIsReserve(e.target.checked)} />
              {t.reserveLabel}
            </label>

            <label style={{ display: 'flex', alignItems: 'center', gap: 8, cursor: editable ? 'pointer' : 'not-allowed', opacity: editable ? 1 : 0.65, color: 'var(--alt-amber)', fontWeight: 500 }}>
              <input type="checkbox" disabled={!editable} checked={isAlt} onChange={(e) => setIsAlt(e.target.checked)} />
              {t.alternativeLabel}
            </label>

            {editable && (
              <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', gap: 6, flexWrap: 'wrap', paddingTop: 6, borderTop: '1px solid var(--border-subtle)' }}>
                <button className="btn btn-danger btn-sm" onClick={removePosition}>
                  <Trash2 size={13} /> {t.delete}
                </button>
                <div style={{ display: 'inline-flex', gap: 6 }}>
                  <button className="btn btn-sm" onClick={() => saveDetails(false)}>
                    <Save size={13} /> {t.save}
                  </button>
                  {onJumpEditable && editableTotal > 1 && (
                    <button
                      className="btn btn-primary btn-sm"
                      disabled={editableIndex >= editableTotal - 1}
                      onClick={() => saveDetails(true)}
                      title={tr('Salva questa voce e passa subito alla successiva editabile')}
                    >
                      {tr('Salva e')}{' '}<ArrowDown size={12} />
                    </button>
                  )}
                </div>
              </div>
            )}
          </>
        )}

        {tab === 'measurements' && (
          <>
            <form onSubmit={addMeas} style={{ display: 'flex', flexDirection: 'column', gap: 9 }}>
              <div className="field">
                <label>{tr('Formula di computo (SIA 451 / Ausmass)')}</label>
                <input
                  className="input mono"
                  disabled={!editable}
                  value={formula}
                  onChange={(e) => setFormula(e.target.value)}
                  placeholder={t.formulaPlaceholder}
                />
                {formulaPreview && (
                  <div className="mono" style={{ fontSize: 11.5, color: formulaPreview === 'err' ? 'var(--reserve-red)' : 'var(--ok-green)' }}>
                    {formulaPreview === 'err' ? tr('Sintassi non valida') : `= ${formulaPreview} ${position.unit ?? ''}`}
                  </div>
                )}
              </div>
              <div className="grid-3">
                <div className="field">
                  <label>{tr('Segno')}</label>
                  <select className="select mono" disabled={!editable} value={operator} onChange={(e) => setOperator(e.target.value)}>
                    <option value="+">{tr('+ (Somma)')}</option>
                    <option value="-">{tr('- (Deduzione)')}</option>
                  </select>
                </div>
                <div className="field">
                  <label>{tr('Fattore %')}</label>
                  <input className="input mono" disabled={!editable} value={factorPct} onChange={(e) => setFactorPct(e.target.value)} />
                </div>
                <div className="field">
                  <label>{tr('Piano / Tavola')}</label>
                  <input className="input" disabled={!editable} value={planNum} onChange={(e) => setPlanNum(e.target.value)} placeholder="P-01" />
                </div>
              </div>
              <div className="field">
                <label>{tr('Nota / Posizione in cantiere')}</label>
                <input className="input" disabled={!editable} value={remark} onChange={(e) => setRemark(e.target.value)} placeholder={tr('es. Facciata Sud PT')} />
              </div>
              <button type="submit" className="btn btn-primary" disabled={!editable}>
                <Plus size={14} /> {t.addFormula}
              </button>
            </form>

            <div style={{ borderTop: '1px solid var(--border-subtle)', paddingTop: 10, display: 'flex', flexDirection: 'column', gap: 6 }}>
              {measurements.length === 0 ? (
                <div style={{ color: 'var(--text-muted)', fontSize: 12 }}>{tr('Nessuna riga di computo registrata.')}</div>
              ) : (
                measurements.map((m) => (
                  <div
                    key={m.id}
                    style={{
                      display: 'flex',
                      alignItems: 'center',
                      justifyContent: 'space-between',
                      padding: '7px 9px',
                      borderRadius: 6,
                      background: 'var(--bg-canvas)',
                      border: '1px solid var(--border-subtle)',
                    }}
                  >
                    <div>
                      <div className="mono" style={{ fontWeight: 600, fontSize: 12 }}>
                        {m.operator} {m.formula} = {formatChf(m.quantity, 3)}
                      </div>
                      {(m.remark || m.plan_number) && (
                        <div style={{ fontSize: 11, color: 'var(--text-muted)' }}>
                          {[m.plan_number, m.remark].filter(Boolean).join(' · ')}
                        </div>
                      )}
                    </div>
                    {editable && (
                      <button className="btn-icon" onClick={() => deleteMeas(m.id)} aria-label={t.delete}>
                        <Trash2 size={13} />
                      </button>
                    )}
                  </div>
                ))
              )}
            </div>
          </>
        )}

        {tab === 'kalkulation' && (
          <>
            <div style={{ fontSize: 11.5, color: 'var(--text-muted)' }}>
              {tr('Calcolo analitico svizzero a 4 elementi con arrotondamento a scaglioni (Rappenrundung).')}
            </div>
            <div className="grid-3">
              <div className="field">
                <label>{tr('Ore salario')}</label>
                <input className="input mono" disabled={!editable} value={salH} onChange={(e) => setSalH(e.target.value)} />
              </div>
              <div className="field">
                <label>{tr('CHF/ora')}</label>
                <input className="input mono" disabled={!editable} value={salRate} onChange={(e) => setSalRate(e.target.value)} />
              </div>
              <div className="field">
                <label>{tr('Suppl. %')}</label>
                <input className="input mono" disabled={!editable} value={salSup} onChange={(e) => setSalSup(e.target.value)} />
              </div>
            </div>
            <div className="grid-2">
              <div className="field">
                <label>{tr('Materiali (CHF)')}</label>
                <input className="input mono" disabled={!editable} value={matCost} onChange={(e) => setMatCost(e.target.value)} />
              </div>
              <div className="field">
                <label>{tr('Suppl. materiali (%)')}</label>
                <input className="input mono" disabled={!editable} value={matSup} onChange={(e) => setMatSup(e.target.value)} />
              </div>
            </div>
            <div className="grid-2">
              <div className="field">
                <label>{tr('Inventario / Macchine (CHF)')}</label>
                <input className="input mono" disabled={!editable} value={invCost} onChange={(e) => setInvCost(e.target.value)} />
              </div>
              <div className="field">
                <label>{tr('Suppl. inventario (%)')}</label>
                <input className="input mono" disabled={!editable} value={invSup} onChange={(e) => setInvSup(e.target.value)} />
              </div>
            </div>
            <div className="grid-2">
              <div className="field">
                <label>{tr('Subappaltatori (CHF)')}</label>
                <input className="input mono" disabled={!editable} value={subCost} onChange={(e) => setSubCost(e.target.value)} />
              </div>
              <div className="field">
                <label>{tr('Suppl. subappalto (%)')}</label>
                <input className="input mono" disabled={!editable} value={subSup} onChange={(e) => setSubSup(e.target.value)} />
              </div>
            </div>
            <div className="field">
              <label>{tr('Rischio & Utile (%)')}</label>
              <input className="input mono" disabled={!editable} value={riskPct} onChange={(e) => setRiskPct(e.target.value)} />
            </div>

            {lastSavedCalc && (
              <div className="card card-pad" style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center' }}>
                <span style={{ fontWeight: 600 }}>{tr('Prezzo unitario calcolato')}</span>
                <span className="mono" style={{ fontSize: 15, fontWeight: 800, color: 'var(--accent)' }}>
                  CHF {formatChf(lastSavedCalc)}
                </span>
              </div>
            )}

            <button className="btn btn-primary" disabled={!editable} onClick={saveCalc}>
              <Calculator size={14} /> {t.saveAndApplyPrice}
            </button>
          </>
        )}
      </div>
    </aside>
  );
};
