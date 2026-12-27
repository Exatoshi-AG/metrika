import { tr, trErr } from '../tr';
import React, { useCallback, useEffect, useRef, useState } from 'react';
import { invoke } from '@tauri-apps/api/core';
import {
  CheckCircle2,
  CreditCard,
  Download,
  ExternalLink,
  FolderOpen,
  KeyRound,
  Loader2,
  RefreshCw,
  ShieldCheck,
  ShoppingBag,
  Sparkles,
  Trash2,
  X,
} from 'lucide-react';
import type {
  OpenCatalogInstallReport,
  OpenCatalogLicense,
  StoreCatalogResponse,
  StoreCheckoutResponse,
  StoreOrderPollResponse,
  StorePackListing,
  StoreRestoreResponse,
} from '../types';
import type { Lang } from '../i18n';

interface Props {
  open: boolean;
  lang: Lang;
  onClose: () => void;
  onCatalogChanged: () => Promise<void>;
  onNotify: (msg: string, isError?: boolean) => void;
}

interface PendingOrder {
  orderToken: string;
  packSlug: string;
  packName: string;
  checkoutUrl: string;
  mode: string;
  startedAt: number;
}

function fmtPrice(cents: number, interval: string, currency = 'CHF'): string {
  if (cents <= 0) return tr('Gratis');
  const amount = (cents / 100).toFixed(cents % 100 === 0 ? 0 : 2);
  if (interval === 'year') return tr('{0} {1} / anno', currency, amount);
  if (interval === 'month') return tr('{0} {1} / mese', currency, amount);
  return `${currency} ${amount}`;
}

export const CatalogStoreModal: React.FC<Props> = ({
  open,
  lang,
  onClose,
  onCatalogChanged,
  onNotify,
}) => {
  const [tab, setTab] = useState<'store' | 'licenses'>('store');
  const [packFilter, setPackFilter] = useState<'all' | 'free' | 'unlimited' | 'vertical'>('all');
  const [billingProfile, setBillingProfile] = useState<'CH' | 'IT_B2B' | 'EU_B2B' | 'ABROAD_PRIV'>('CH');
  const [paymentMode, setPaymentMode] = useState<'subscription' | 'one_time'>('subscription');
  const [catalog, setCatalog] = useState<StoreCatalogResponse | null>(null);
  const [licenses, setLicenses] = useState<OpenCatalogLicense[]>([]);
  const [loading, setLoading] = useState(false);
  const [busySlug, setBusySlug] = useState<string | null>(null);
  const [pendingOrder, setPendingOrder] = useState<PendingOrder | null>(null);
  const [lastInstalled, setLastInstalled] = useState<{
    name: string;
    items: number;
    licenseKey?: string | null;
  } | null>(null);

  // Restore purchases state
  const [restoreEmail, setRestoreEmail] = useState('');
  const [restoreKey, setRestoreKey] = useState('');
  const [restoreCode, setRestoreCode] = useState('');
  const [restoreStep, setRestoreStep] = useState<'idle' | 'code_sent'>('idle');
  const [restoreHint, setRestoreHint] = useState<string | null>(null);
  const [restoreBusy, setRestoreBusy] = useState(false);

  const pollTimerRef = useRef<number | null>(null);

  const refreshStore = useCallback(async () => {
    setLoading(true);
    try {
      const [cat, lics] = await Promise.all([
        invoke<StoreCatalogResponse>('store_fetch_catalog', { lang }),
        invoke<OpenCatalogLicense[]>('open_catalog_list_licenses'),
      ]);
      setCatalog(cat);
      setLicenses(lics);
    } catch (e) {
      onNotify(trErr(e), true);
    } finally {
      setLoading(false);
    }
  }, [lang, onNotify]);

  useEffect(() => {
    if (open) {
      refreshStore();
    } else if (pollTimerRef.current) {
      window.clearInterval(pollTimerRef.current);
      pollTimerRef.current = null;
    }
  }, [open, refreshStore]);

  const checkPendingOrder = useCallback(
    async (order: PendingOrder, silent = true) => {
      try {
        const res = await invoke<StoreOrderPollResponse>('store_poll_and_install', {
          orderToken: order.orderToken,
        });
        if (res.status === 'installed' && res.install_report) {
          if (pollTimerRef.current) {
            window.clearInterval(pollTimerRef.current);
            pollTimerRef.current = null;
          }
          setPendingOrder(null);
          setLastInstalled({
            name: res.install_report.pack.name,
            items: res.install_report.items_installed,
            licenseKey: res.license_key,
          });
          await onCatalogChanged();
          await refreshStore();
          onNotify(
            tr('Pagamento confermato! "{0}" installato automaticamente ({1} voci FTS5 · firma Ed25519 verificata)', res.install_report.pack.name, res.install_report.items_installed)
          );
        } else if (res.status === 'failed' || res.status === 'canceled') {
          if (pollTimerRef.current) {
            window.clearInterval(pollTimerRef.current);
            pollTimerRef.current = null;
          }
          setPendingOrder(null);
          onNotify(tr('Pagamento annullato o non completato.'), true);
        } else if (!silent) {
          onNotify(tr('Pagamento ancora in attesa su Stripe — completa la finestra nel browser.'));
        }
      } catch (e) {
        if (!silent) onNotify(trErr(e), true);
      }
    },
    [onCatalogChanged, refreshStore, onNotify]
  );

  // Automatic 2-second polling while Stripe Checkout is open in system browser
  useEffect(() => {
    if (!open || !pendingOrder) return;
    const id = window.setInterval(() => {
      // Stop polling after 15 minutes
      if (Date.now() - pendingOrder.startedAt > 15 * 60 * 1000) {
        window.clearInterval(id);
        pollTimerRef.current = null;
        return;
      }
      checkPendingOrder(pendingOrder, true);
    }, 2000);
    pollTimerRef.current = id;
    return () => {
      window.clearInterval(id);
      pollTimerRef.current = null;
    };
  }, [open, pendingOrder, checkPendingOrder]);

  if (!open) return null;

  const handleActionPack = async (pack: StorePackListing) => {
    setBusySlug(pack.slug);
    setLastInstalled(null);
    try {
      // Already licensed or free pack -> direct 1-click download & install/update!
      if (pack.price_chf_cents <= 0 || pack.licensed) {
        const rep = await invoke<OpenCatalogInstallReport>('store_install_pack', {
          packSlug: pack.slug,
          downloadUrl: pack.download_url || null,
          expectedSha256: pack.sha256 || null,
          licenseKey: pack.license_key || null,
        });
        setLastInstalled({
          name: rep.pack.name,
          items: rep.items_installed,
          licenseKey: pack.license_key,
        });
        await onCatalogChanged();
        await refreshStore();
        onNotify(
          tr('"{0}" v{1} installato ({2} voci FTS5 in {3} ms)', rep.pack.name, rep.pack.version, rep.items_installed, rep.elapsed_ms)
        );
        return;
      }

      // Paid pack -> 0-friction Stripe Checkout in browser + automatic polling & auto-install!
      const billingCountry =
        billingProfile === 'CH'
          ? 'CH'
          : billingProfile === 'IT_B2B'
          ? 'IT'
          : billingProfile === 'EU_B2B'
          ? 'DE'
          : null;
      const billingBusiness = billingProfile === 'IT_B2B' || billingProfile === 'EU_B2B' ? true : billingProfile === 'ABROAD_PRIV' ? false : null;
      const res = await invoke<StoreCheckoutResponse>('store_start_checkout', {
        packSlug: pack.slug,
        email: null,
        companyName: null,
        lang,
        billingCountry,
        billingBusiness,
        paymentMode,
      });

      if (res.installed && res.install_report) {
        setLastInstalled({
          name: res.install_report.pack.name,
          items: res.install_report.items_installed,
        });
        await onCatalogChanged();
        await refreshStore();
        onNotify(`"${res.install_report.pack.name}" installato!`);
      } else if (res.order_token && res.checkout_url) {
        setPendingOrder({
          orderToken: res.order_token,
          packSlug: pack.slug,
          packName: pack.name,
          checkoutUrl: res.checkout_url,
          mode: res.mode,
          startedAt: Date.now(),
        });
        onNotify(
          tr('Checkout Stripe aperto nel browser — al termine del pagamento Metrika installerà "{0}" automaticamente.', pack.name)
        );
      }
    } catch (e) {
      onNotify(trErr(e), true);
    } finally {
      setBusySlug(null);
    }
  };

  const handleDeletePack = async (pack: StorePackListing) => {
    setBusySlug(pack.slug);
    try {
      await invoke<boolean>('open_catalog_delete_pack', { packSlug: pack.slug });
      await onCatalogChanged();
      await refreshStore();
      onNotify(tr('Pacchetto "{0}" rimosso dal database locale.', pack.name));
    } catch (e) {
      onNotify(trErr(e), true);
    } finally {
      setBusySlug(null);
    }
  };

  const handleImportLocalCat = async () => {
    try {
      const picked = await invoke<string | null>('pick_local_file', {
        prompt: tr('Scegli un pacchetto catalogo .metrikacat'),
        extensions: ['metrikacat'],
      });
      if (!picked) return;
      setBusySlug('__local__');
      const rep = await invoke<OpenCatalogInstallReport>('open_catalog_import_local_file', {
        filePath: picked,
      });
      await onCatalogChanged();
      await refreshStore();
      onNotify(
        tr('Importato "{0}" ({1} voci · firma {2})', rep.pack.name, rep.items_installed, rep.signature_verified ? tr('Ed25519 verificata') : 'locale/community')
      );
    } catch (e) {
      onNotify(trErr(e), true);
    } finally {
      setBusySlug(null);
    }
  };

  const handleRestore = async (e: React.FormEvent) => {
    e.preventDefault();
    setRestoreBusy(true);
    try {
      const res = await invoke<StoreRestoreResponse>('store_restore_purchases', {
        email: restoreEmail.trim() || null,
        licenseKey: restoreKey.trim() || null,
        code: restoreStep === 'code_sent' ? restoreCode.trim() || null : null,
        lang,
      });
      if (res.step === 'code_sent') {
        setRestoreStep('code_sent');
        setRestoreHint(res.sandbox_code_hint || null);
        onNotify(res.message || tr('Codice di verifica inviato via email.'));
      } else if (res.step === 'restored') {
        setRestoreStep('idle');
        setRestoreCode('');
        setRestoreHint(null);
        await onCatalogChanged();
        await refreshStore();
        onNotify(
          tr('Ripristinate {0} licenze e installati {1} pacchetti!', res.licenses_restored, res.installed_packs.length)
        );
        setTab('store');
      } else {
        onNotify(res.message || tr('Nessun acquisto trovato per questi dati.'), true);
      }
    } catch (err) {
      onNotify(trErr(err), true);
    } finally {
      setRestoreBusy(false);
    }
  };

  const handleOpenBillingPortal = async (licenseKey: string) => {
    try {
      await invoke<string>('store_open_billing_portal', { licenseKey, lang });
      onNotify(tr('Portale fatturazione Stripe aperto nel browser.'));
    } catch (err) {
      onNotify(trErr(err), true);
    }
  };

  const isSandbox = catalog?.mode === 'sandbox';
  const isOffline = catalog?.offline_fallback;

  return (
    <div className="modal-backdrop" onClick={(e) => e.target === e.currentTarget && onClose()}>
      <div className="modal-card" style={{ maxWidth: 780 }}>
        <div className="modal-head">
          <span style={{ display: 'flex', alignItems: 'center', gap: 8 }}>
            <ShoppingBag size={16} className="ic-emerald" />
            {tr('Metrika Catalog Store — Database Edili CH 0-Friction')}
            {catalog && (
              <span
                className={isOffline ? 'status-pill status-bozza' : isSandbox ? 'status-pill status-inviato' : 'tag-ok'}
                style={{ fontSize: 10, padding: '2px 7px' }}
              >
                {isOffline
                  ? 'Offline'
                  : isSandbox
                  ? tr('Stripe SANDBOX (Collaudo)')
                  : 'Stripe LIVE'}
              </span>
            )}
          </span>
          <button type="button" className="btn-icon" onClick={onClose} aria-label={tr('Chiudi')}>
            <X size={15} />
          </button>
        </div>

        <div className="setup-tabs">
          <button
            type="button"
            className={`setup-tab ${tab === 'store' ? 'active' : ''}`}
            onClick={() => setTab('store')}
          >
            <Sparkles size={13} className="ic-emerald" />{' '}{tr('Cataloghi Disponibili (')}{catalog?.packs.length ?? 0})
          </button>
          <button
            type="button"
            className={`setup-tab ${tab === 'licenses' ? 'active' : ''}`}
            onClick={() => setTab('licenses')}
          >
            <KeyRound size={13} className="ic-blue" />{' '}{tr('Licenze & Ripristina (')}{licenses.length})
          </button>
        </div>

        <div className="modal-body" style={{ gap: 12, maxHeight: '70vh', overflowY: 'auto' }}>
          {/* Active Stripe Checkout Waiting Banner */}
          {pendingOrder && (
            <div
              className="card card-pad"
              style={{
                background: 'var(--ic-blue-bg)',
                borderColor: 'var(--accent)',
                display: 'flex',
                flexDirection: 'column',
                gap: 8,
              }}
            >
              <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', gap: 8, flexWrap: 'wrap' }}>
                <div style={{ display: 'flex', alignItems: 'center', gap: 8, fontWeight: 700, fontSize: 12.5 }}>
                  <Loader2 size={15} className="ic-blue" style={{ animation: 'spin 1s linear infinite' }} />
                  {tr('In attesa di conferma Stripe per «')}{pendingOrder.packName}&raquo;…
                </div>
                <div style={{ display: 'flex', gap: 6 }}>
                  <button
                    type="button"
                    className="btn btn-sm btn-primary"
                    onClick={() => checkPendingOrder(pendingOrder, false)}
                  >
                    <RefreshCw size={12} />{' '}{tr('Verifica ora')}
                  </button>
                  <button
                    type="button"
                    className="btn btn-sm"
                    onClick={() => invoke('open_external_url', { url: pendingOrder.checkoutUrl })}
                  >
                    <ExternalLink size={12} />{' '}{tr('Riapri Stripe')}
                  </button>
                  <button
                    type="button"
                    className="btn btn-sm"
                    onClick={() => setPendingOrder(null)}
                  >
                    {tr('Annulla')}
                  </button>
                </div>
              </div>
              <div style={{ fontSize: 11.5, color: 'var(--text-secondary)' }}>
                {tr('Appena completi il pagamento nel browser, Metrika scarica automaticamente il pacchetto, verifica la firma crittografica')}{' '}<strong>Ed25519 Exatoshi AG</strong>{' '}{tr('e indicizza tutte le voci FTS5 senza riavviare.')}
              </div>
            </div>
          )}

          {/* Success celebration banner */}
          {lastInstalled && (
            <div
              className="card card-pad"
              style={{
                background: 'var(--ok-bg)',
                borderColor: 'var(--ok-green)',
                display: 'flex',
                alignItems: 'center',
                justifyContent: 'space-between',
                gap: 10,
                flexWrap: 'wrap',
              }}
            >
              <div style={{ display: 'flex', alignItems: 'center', gap: 8, fontSize: 12 }}>
                <CheckCircle2 size={16} className="ic-emerald" />
                <div>
                  <strong>{lastInstalled.name}</strong>{' '}{tr('pronto all\'uso (')}{lastInstalled.items}{' '}{tr('voci indicizzate FTS5 con scomposizione 4 elementi).')}
                  {lastInstalled.licenseKey && (
                    <div className="mono" style={{ fontSize: 11, marginTop: 2 }}>
                      {tr('Chiave licenza salvata:')}{' '}<strong>{lastInstalled.licenseKey}</strong>
                    </div>
                  )}
                </div>
              </div>
              <button type="button" className="btn btn-sm btn-primary" onClick={onClose}>
                {tr('Inizia a computare →')}
              </button>
            </div>
          )}

          {tab === 'store' && (
            <>
              <div
                style={{
                  display: 'flex',
                  alignItems: 'center',
                  justifyContent: 'space-between',
                  gap: 8,
                  fontSize: 11.5,
                  color: 'var(--text-secondary)',
                }}
              >
                <span>
                  <ShieldCheck size={13} className="ic-emerald" style={{ verticalAlign: -2, marginRight: 4 }} />
                  {tr('100% originale Exatoshi AG · firma Ed25519 · licenza aziendale (0 seats, 4 lingue, agenti AI inclusi) · rimborso motivato entro 14 gg.')}
                </span>
                <button type="button" className="btn btn-sm" disabled={loading} onClick={refreshStore}>
                  <RefreshCw size={12} /> {loading ? tr('Aggiornamento…') : tr('Aggiorna')}
                </button>
              </div>

              <div style={{ display: 'flex', gap: 6, flexWrap: 'wrap' }}>
                {(
                  [
                    ['all', tr('Tutti ({0})', catalog?.packs.length ?? 0)],
                    ['unlimited', 'Unlimited All-in-One (-38%)'],
                    ['vertical', tr('Settori CH (Edilizia · Impianti · Genio · Ristrutt.)')],
                    ['free', tr('Gratis & Open Data')],
                  ] as const
                ).map(([k, lbl]) => (
                  <button
                    key={k}
                    type="button"
                    className={`pill ${packFilter === k ? 'active' : ''}`}
                    onClick={() => setPackFilter(k)}
                  >
                    {lbl}
                  </button>
                ))}
              </div>

              <div
                style={{
                  display: 'flex',
                  gap: 8,
                  flexWrap: 'wrap',
                  alignItems: 'center',
                  justifyContent: 'space-between',
                  padding: '8px 10px',
                  borderRadius: 8,
                  background: 'var(--bg-subtle, rgba(148,163,184,0.08))',
                  border: '1px solid var(--border-subtle, rgba(148,163,184,0.2))',
                  fontSize: 11.5,
                }}
              >
                <div style={{ display: 'flex', gap: 8, flexWrap: 'wrap', alignItems: 'center' }}>
                  <label style={{ display: 'flex', alignItems: 'center', gap: 5 }}>
                    <span style={{ color: 'var(--text-secondary)', fontWeight: 600 }}>{tr('Regime fiscale:')}</span>
                    <select
                      className="input"
                      style={{ padding: '3px 6px', fontSize: 11.5, height: 26 }}
                      value={billingProfile}
                      onChange={(e) => setBillingProfile(e.target.value as 'CH' | 'IT_B2B' | 'EU_B2B' | 'ABROAD_PRIV')}
                    >
                      <option value="CH">{tr('Svizzera / LI (IVA 8.1% incl.)')}</option>
                      <option value="IT_B2B">{tr('Italia B2B (esente IVA CH · art. 8 LIVA)')}</option>
                      <option value="EU_B2B">{tr('UE / Estero B2B (esente IVA CH · art. 8 LIVA)')}</option>
                      <option value="ABROAD_PRIV">{tr('Privato estero')}</option>
                    </select>
                  </label>
                  <label style={{ display: 'flex', alignItems: 'center', gap: 5 }}>
                    <span style={{ color: 'var(--text-secondary)', fontWeight: 600 }}>{tr('Pagamento:')}</span>
                    <select
                      className="input"
                      style={{ padding: '3px 6px', fontSize: 11.5, height: 26 }}
                      value={paymentMode}
                      onChange={(e) => setPaymentMode(e.target.value as 'subscription' | 'one_time')}
                    >
                      <option value="subscription">{tr('Abbonamento annuale (Carta)')}</option>
                      <option value="one_time">{tr('1 anno singolo (Carta / TWINT, senza rinnovo)')}</option>
                    </select>
                  </label>
                </div>
                <button
                  type="button"
                  className="btn btn-sm"
                  onClick={() =>
                    invoke('open_external_url', {
                      url: `${catalog?.store_url || 'https://metrika.homes'}/account/${lang}/licenses/`,
                    })
                  }
                >
                  <ExternalLink size={11} />{' '}{tr('Area clienti (Portale)')}
                </button>
              </div>

              <div style={{ display: 'grid', gridTemplateColumns: '1fr', gap: 10 }}>
                {(catalog?.packs || [])
                  .filter((p) => {
                    if (packFilter === 'free') return p.price_chf_cents <= 0;
                    if (packFilter === 'unlimited') return p.tier === 'unlimited';
                    if (packFilter === 'vertical') return p.price_chf_cents > 0 && p.tier !== 'unlimited';
                    return true;
                  })
                  .map((p) => {
                  const isBusy = busySlug === p.slug;
                  const isInstalled = Boolean(p.installed_version);
                  const isFree = p.price_chf_cents <= 0;
                  const isUnlimited = p.tier === 'unlimited';
                  return (
                    <div
                      key={p.slug}
                      className="card card-pad"
                      style={{
                        display: 'flex',
                        justifyContent: 'space-between',
                        alignItems: 'stretch',
                        gap: 14,
                        borderColor: isUnlimited ? 'var(--ok-green)' : p.tier === 'pro' ? 'var(--accent)' : undefined,
                        background: isUnlimited ? 'var(--ok-bg)' : undefined,
                      }}
                    >
                      <div style={{ flex: 1, minWidth: 0, display: 'flex', flexDirection: 'column', gap: 4 }}>
                        <div style={{ display: 'flex', alignItems: 'center', gap: 6, flexWrap: 'wrap' }}>
                          <span style={{ fontWeight: 800, fontSize: 13.5 }}>{p.name}</span>
                          <span
                            className={
                              isFree
                                ? 'tag-ok'
                                : p.tier === 'pro'
                                ? 'doc-badge'
                                : 'status-pill status-inviato'
                            }
                            style={{ fontSize: 10 }}
                          >
                            {p.badge || (isFree ? 'GRATIS' : 'PRO CH')}
                          </span>
                          {isInstalled && (
                            <span className="tag-ok" style={{ fontSize: 10 }}>
                              <CheckCircle2 size={10} style={{ verticalAlign: -1, marginRight: 3 }} />
                              {tr('Installato v')}{p.installed_version}
                            </span>
                          )}
                          {p.update_available && (
                            <span className="status-pill status-inviato" style={{ fontSize: 10 }}>
                              {tr('Aggiornamento v')}{p.version}
                            </span>
                          )}
                        </div>
                        <div style={{ fontSize: 12, color: 'var(--text-secondary)', lineHeight: 1.4 }}>
                          {p.description || p.tagline}
                        </div>
                        <div
                          className="mono"
                          style={{
                            fontSize: 10.8,
                            color: 'var(--text-muted)',
                            display: 'flex',
                            gap: 10,
                            flexWrap: 'wrap',
                            marginTop: 2,
                          }}
                        >
                          <span>{p.item_count}{' '}{tr('voci FTS5')}</span>
                          <span>·</span>
                          <span>{p.languages.map((l) => l.toUpperCase()).join('/')}</span>
                          <span>·</span>
                          <span>{tr('Regione:')}{' '}{p.region}</span>
                          <span>·</span>
                          <span>{p.publisher}</span>
                        </div>
                      </div>

                      <div
                        style={{
                          display: 'flex',
                          flexDirection: 'column',
                          alignItems: 'flex-end',
                          justifyContent: 'space-between',
                          gap: 8,
                          minWidth: 175,
                          flexShrink: 0,
                        }}
                      >
                        <div style={{ textAlign: 'right' }}>
                          <div className="mono" style={{ fontWeight: 800, fontSize: 14, color: isFree ? 'var(--ok-green)' : 'var(--text-primary)' }}>
                            {fmtPrice(p.price_chf_cents, p.billing_interval, p.currency)}
                          </div>
                          {!isFree && (
                            <div style={{ fontSize: 10, color: 'var(--text-muted)' }}>
                              {billingProfile === 'IT_B2B' || billingProfile === 'EU_B2B'
                                ? tr('Licenza aziendale (0 seats) · Esente IVA CH (art. 8 LIVA)')
                                : p.vat_included
                                ? tr('Licenza aziendale (0 seats) · IVA 8.1% incl.')
                                : tr('Licenza aziendale (0 seats) · + IVA 8.1%')}
                            </div>
                          )}
                        </div>

                        <div style={{ display: 'flex', gap: 6, alignItems: 'center' }}>
                          {isInstalled && (
                            <button
                              type="button"
                              className="btn-icon row-action-trash"
                              title={tr('Rimuovi pacchetto locale')}
                              disabled={isBusy}
                              onClick={() => handleDeletePack(p)}
                            >
                              <Trash2 size={13} />
                            </button>
                          )}
                          <button
                            type="button"
                            className={`btn btn-sm ${!isInstalled || p.update_available ? 'btn-primary' : ''}`}
                            disabled={isBusy || (isOffline && !isInstalled)}
                            onClick={() => handleActionPack(p)}
                          >
                            {isBusy ? (
                              <>
                                <Loader2 size={12} />{' '}{tr('Installazione…')}
                              </>
                            ) : isFree || p.licensed ? (
                              <>
                                <Download size={12} />{' '}
                                {!isInstalled
                                  ? isFree
                                    ? tr('Installa Gratis')
                                    : tr('Installa (Licenziato)')
                                  : p.update_available
                                  ? tr('Aggiorna 1-Clic')
                                  : tr('Reinstalla')}
                              </>
                            ) : (
                              <>
                                <CreditCard size={12} />{' '}{tr('Acquista e Installa')}
                              </>
                            )}
                          </button>
                        </div>
                      </div>
                    </div>
                  );
                })}
              </div>
            </>
          )}

          {tab === 'licenses' && (
            <div style={{ display: 'flex', flexDirection: 'column', gap: 12 }}>
              {/* Active local licenses */}
              <div className="card card-pad" style={{ display: 'flex', flexDirection: 'column', gap: 8 }}>
                <div style={{ fontWeight: 700, fontSize: 12.5 }}>{tr('Licenze attive su questo computer')}</div>
                {licenses.length === 0 ? (
                  <div style={{ fontSize: 12, color: 'var(--text-muted)' }}>
                    {tr('Nessuna licenza Pro salvata localmente. Acquista un pacchetto dallo Store oppure ripristina un acquisto precedente qui sotto.')}
                  </div>
                ) : (
                  licenses.map((lic) => (
                    <div
                      key={lic.license_key}
                      style={{
                        display: 'flex',
                        justifyContent: 'space-between',
                        alignItems: 'center',
                        gap: 8,
                        padding: '8px 10px',
                        borderRadius: 6,
                        background: 'var(--bg-canvas)',
                        border: '1px solid var(--border-subtle)',
                        flexWrap: 'wrap',
                      }}
                    >
                      <div>
                        <div className="mono" style={{ fontWeight: 700, fontSize: 12 }}>
                          {lic.license_key}{' '}
                          <span className="tag-ok" style={{ fontSize: 10, marginLeft: 4 }}>
                            {lic.status}
                          </span>
                        </div>
                        <div style={{ fontSize: 11, color: 'var(--text-muted)' }}>
                          {tr('Pack:')}{' '}<strong>{lic.pack_slug}</strong> · {lic.email || 'n/d'}
                          {lic.valid_until ? ' ' + tr('· valido fino al {0}', lic.valid_until.slice(0, 10)) : ''}
                        </div>
                      </div>
                      <button
                        type="button"
                        className="btn btn-sm"
                        onClick={() => handleOpenBillingPortal(lic.license_key)}
                      >
                        <ExternalLink size={12} />{' '}{tr('Fatture & Abbonamento')}
                      </button>
                    </div>
                  ))
                )}
              </div>

              {/* Restore purchases on a new Mac/PC */}
              <form className="card card-pad" style={{ display: 'flex', flexDirection: 'column', gap: 10 }} onSubmit={handleRestore}>
                <div style={{ fontWeight: 700, fontSize: 12.5 }}>
                  {tr('Ripristina acquisti su un nuovo Mac / PC (1-clic)')}
                </div>
                <div style={{ fontSize: 11.8, color: 'var(--text-secondary)' }}>
                  {tr('Inserisci la tua')}{' '}<strong>{tr('chiave licenza')}</strong> (<code>MTK-…</code>{' '}{tr('ricevuta via email) per reinstallare subito, oppure la tua')}{' '}<strong>{tr('email di acquisto')}</strong>{' '}{tr('per ricevere un codice monouso a 6 cifre.')}
                </div>
                <div className="grid-2">
                  <div className="field">
                    <label>{tr('Chiave licenza (ripristino immediato)')}</label>
                    <input
                      className="input mono"
                      value={restoreKey}
                      onChange={(e) => setRestoreKey(e.target.value)}
                      placeholder="MTK-PRO-XXXX-XXXX"
                    />
                  </div>
                  <div className="field">
                    <label>{tr('Oppure email acquisto Stripe')}</label>
                    <input
                      className="input"
                      type="email"
                      value={restoreEmail}
                      onChange={(e) => setRestoreEmail(e.target.value)}
                      placeholder={tr('studio@esempio.ch')}
                    />
                  </div>
                </div>
                {restoreStep === 'code_sent' && (
                  <div className="field">
                    <label>
                      {tr('Codice a 6 cifre ricevuto via email')}
                      {restoreHint && (
                        <span className="mono" style={{ marginLeft: 8, color: 'var(--accent)' }}>
                          (Sandbox hint: {restoreHint})
                        </span>
                      )}
                    </label>
                    <input
                      className="input mono"
                      value={restoreCode}
                      onChange={(e) => setRestoreCode(e.target.value)}
                      placeholder="123456"
                      autoFocus
                    />
                  </div>
                )}
                <div style={{ display: 'flex', justifyContent: 'flex-end' }}>
                  <button
                    type="submit"
                    className="btn btn-primary btn-sm"
                    disabled={restoreBusy || (!restoreKey.trim() && !restoreEmail.trim())}
                  >
                    <KeyRound size={12} />{' '}
                    {restoreBusy
                      ? tr('Verifica…')
                      : restoreStep === 'code_sent'
                      ? tr('Conferma codice e Reinstalla')
                      : tr('Ripristina e Installa Pack')}
                  </button>
                </div>
              </form>

              {/* Local .metrikacat file import */}
              <div
                className="card card-pad"
                style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', gap: 10, flexWrap: 'wrap' }}
              >
                <div>
                  <div style={{ fontWeight: 700, fontSize: 12.5 }}>{tr('Importa file locale (.metrikacat)')}</div>
                  <div style={{ fontSize: 11.5, color: 'var(--text-muted)' }}>
                    {tr('Supporta pacchetti aziendali personalizzati, listini produttori partner o pacchetti Community.')}
                  </div>
                </div>
                <button type="button" className="btn btn-sm" disabled={busySlug !== null} onClick={handleImportLocalCat}>
                  <FolderOpen size={12} className="ic-amber" />{' '}{tr('Scegli .metrikacat')}
                </button>
              </div>
            </div>
          )}
        </div>

        <div className="modal-foot">
          <span style={{ marginRight: 'auto', fontSize: 11, color: 'var(--text-muted)' }}>
            {tr('Pagamenti sicuri')}{' '}<strong>Stripe (Exatoshi AG, Lugano)</strong>{' '}{tr('· Carta, TWINT (1 anno), Apple Pay, Google Pay · Rimborso motivato 14 gg.')}
          </span>
          <button type="button" className="btn" onClick={onClose}>
            {tr('Chiudi')}
          </button>
        </div>
      </div>
    </div>
  );
};
