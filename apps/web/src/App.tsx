import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import type { Snapshot, Category, Lang, KnownApp } from './types';
import { DICTS, dirOf, type TKey } from './i18n';
import { fmtDuration, fmtClock, fmtRemaining, CATEGORY_COLORS } from './logic';
import * as bridge from './bridge';

type Tab = 'overview' | 'stats' | 'groups' | 'devices' | 'settings';

const LANGS: Lang[] = ['ar', 'en', 'fr'];
const CATS: Category[] = ['learning', 'work', 'entertainment', 'social', 'tools', 'other'];

/** Real platform app icon when provided, otherwise a colored letter tile. */
function AppIcon({ letter, color, iconData, pulse, mini }: { letter: string; color: string; iconData?: string | null; pulse?: boolean; mini?: boolean }) {
  if (iconData) {
    return <img className={`app-icon-img${mini ? ' mini' : ''}${pulse ? ' pulse' : ''}`} src={iconData} alt="" />;
  }
  return (
    <span className={`app-icon${pulse ? ' pulse' : ''}${mini ? ' mini' : ''}`} style={{ background: color }}>
      {letter}
    </span>
  );
}

/** Inline SVG device glyph: monitor (PC), phone, or globe (browser). */
function DeviceIcon({ kind }: { kind?: string }) {
  const common = { width: 16, height: 16, viewBox: '0 0 24 24', fill: 'none', stroke: 'currentColor', strokeWidth: 1.8, className: 'device-icon', 'aria-hidden': true } as const;
  if (kind === 'android') {
    return (
      <svg {...common}>
        <rect x="7" y="2" width="10" height="20" rx="2" />
        <line x1="10.5" y1="18.5" x2="13.5" y2="18.5" />
      </svg>
    );
  }
  if (kind === 'browser') {
    return (
      <svg {...common}>
        <circle cx="12" cy="12" r="9" />
        <path d="M3 12h18M12 3c2.5 2.6 3.8 5.7 3.8 9s-1.3 6.4-3.8 9c-2.5-2.6-3.8-5.7-3.8-9S9.5 5.6 12 3z" />
      </svg>
    );
  }
  return (
    <svg {...common}>
      <rect x="3" y="4" width="18" height="12" rx="2" />
      <path d="M8 20h8M12 16v4" />
    </svg>
  );
}

export default function App() {
  const [lang, setLang] = useState<Lang>(() => (localStorage.getItem('tarkiz.lang') as Lang) || 'ar');
  const [theme, setTheme] = useState<'light' | 'dark'>(() => (localStorage.getItem('tarkiz.theme') as 'light' | 'dark') || 'light');
  const [snapshot, setSnapshot] = useState<Snapshot | null>(null);
  const [expanded, setExpanded] = useState(false);
  const [tab, setTab] = useState<Tab>('overview');
  const [scope, setScope] = useState<'all' | 'this'>('all');
  const [selected, setSelected] = useState<Set<string>>(new Set());
  const [cooldownMin, setCooldownMin] = useState(20);
  const [pairCode, setPairCode] = useState('');
  const [pairIp, setPairIp] = useState('');
  const [trackQuery, setTrackQuery] = useState('');
  const [toast, setToast] = useState<string | null>(null);
  const [now, setNow] = useState(Date.now());
  const toastTimer = useRef<number | undefined>(undefined);

  const t = useCallback((k: TKey) => DICTS[lang][k] ?? DICTS.ar[k] ?? k, [lang]);
  const catLabel = useCallback(
    (c: Category) => t(('cat' + c[0].toUpperCase() + c.slice(1)) as TKey),
    [t],
  );

  useEffect(() => {
    document.documentElement.lang = lang;
    document.documentElement.dir = dirOf(lang);
    localStorage.setItem('tarkiz.lang', lang);
  }, [lang]);
  useEffect(() => {
    localStorage.setItem('tarkiz.theme', theme);
  }, [theme]);
  useEffect(() => {
    const id = window.setInterval(() => setNow(Date.now()), 1000);
    return () => window.clearInterval(id);
  }, []);

  const refresh = useCallback(async () => {
    try {
      const s = await bridge.getSnapshot();
      setSnapshot(s);
    } catch {
      /* keep last snapshot on transient failures */
    }
  }, []);

  useEffect(() => {
    refresh();
    const id = window.setInterval(refresh, 5000);
    return () => window.clearInterval(id);
  }, [refresh]);

  const showToast = useCallback(
    (msg: string) => {
      setToast(msg);
      window.clearTimeout(toastTimer.current);
      toastTimer.current = window.setTimeout(() => setToast(null), 4200);
    },
    [],
  );

  const apply = useCallback(
    async (p: Promise<Snapshot>, msgKey?: TKey) => {
      const s = await p;
      setSnapshot(s);
      if (msgKey) showToast(t(msgKey));
      return s;
    },
    [showToast, t],
  );

  const toggleExpand = () => {
    const next = !expanded;
    setExpanded(next);
    void bridge.setWindowExpanded(next);
  };

  const toggleSelect = (key: string) =>
    setSelected((prev) => {
      const n = new Set(prev);
      if (n.has(key)) n.delete(key);
      else n.add(key);
      return n;
    });

  const shownTodaySec = useMemo(() => {
    if (!snapshot) return 0;
    return scope === 'all' ? snapshot.todayTotalSec : snapshot.todayThisDeviceSec;
  }, [snapshot, scope]);

  const maxWeek = useMemo(() => Math.max(60, ...(snapshot?.week.map((w) => w.seconds) ?? [1])), [snapshot]);
  const maxHeat = useMemo(() => Math.max(60, ...(snapshot?.heatmap.map((h) => h.seconds) ?? [1])), [snapshot]);
  const maxDevice = useMemo(() => Math.max(60, ...(snapshot?.byDevice.map((d) => d.seconds) ?? [1])), [snapshot]);
  const maxApp = useMemo(() => Math.max(60, ...(snapshot?.byApp.map((a) => a.seconds) ?? [1])), [snapshot]);

  if (!snapshot) {
    return (
      <div className="app" data-theme={theme} dir={dirOf(lang)}>
        <div className="loading">
          <div className="brand-mark big">ت</div>
          <p>{t('tagline')}</p>
        </div>
      </div>
    );
  }

  const s = snapshot;
  const liveElapsed = s.live ? Math.max(0, (now - s.live.startedAt) / 1000) : 0;
  const focusLeft = s.focusUntil && s.focusUntil > now ? s.focusUntil - now : 0;
  const activeCooldowns = s.cooldowns.filter((c) => c.until > now);
  const entertainmentGoal = s.goals.find((g) => g.category === 'entertainment');
  const closeToGoal = entertainmentGoal != null && entertainmentGoal.usedMinutes < entertainmentGoal.minutes;
  const locale = lang === 'ar' ? 'ar' : lang === 'fr' ? 'fr-FR' : 'en-US';

  const renderOverview = () => (
    <>
      <section className="hero card">
        <div className="hero-row">
          <div>
            <div className="hero-label">{t('today')}</div>
            <div className="hero-value">{fmtDuration(shownTodaySec, lang)}</div>
            <div className="hero-sub">
              {t('savedToday')}: <strong>{fmtDuration(s.savedTodaySec, lang)}</strong>
            </div>
          </div>
          <div className="scope-toggle" role="tablist">
            <button className={scope === 'all' ? 'on' : ''} onClick={() => setScope('all')}>{t('allDevices')}</button>
            <button className={scope === 'this' ? 'on' : ''} onClick={() => setScope('this')}>{t('thisDevice')}</button>
          </div>
        </div>
        <div className="gentle-note">
          {closeToGoal ? t('closeToGoal') : t('onTrack')} · {t('savedHint')}
        </div>
        {s.byCategory.length > 0 && (
          <div className="cat-bar" aria-label="categories">
            {s.byCategory.map((c) => (
              <span
                key={c.category}
                title={`${catLabel(c.category)}: ${fmtDuration(c.seconds, lang)}`}
                style={{ width: `${Math.max(2, (c.seconds / Math.max(1, shownTodaySec)) * 100)}%`, background: CATEGORY_COLORS[c.category] }}
              />
            ))}
          </div>
        )}
      </section>

      <section className="card live-card">
        <div className="card-title">{t('liveNow')}</div>
        {s.live ? (
          <div className="live-row">
            <AppIcon letter={s.live.icon} color={s.live.color} iconData={s.live.iconData} pulse />
            <div className="live-main">
              <div className="live-name">{s.live.name}</div>
              <div className="live-detail">
                {s.live.kind === 'playing' ? t('playingNow') : s.live.kind === 'browsing' ? t('browsingNow') : s.live.kind === 'paused' ? t('pausedNow') : t('foregroundNow')}
                {(s.live.kind === 'playing' || s.live.kind === 'browsing') && s.live.detail ? ` — ${s.live.detail}` : ''}
                {' · '}
                <span title={s.live.deviceName}><DeviceIcon kind={s.live.deviceKind} /></span>
              </div>
            </div>
            <div className="live-timer">{fmtClock(liveElapsed)}</div>
          </div>
        ) : (
          <div className="idle-row">
            <span className="app-icon calm" style={{ background: '#8a94a6' }}>◐</span>
            <div>
              <div className="live-name">{t('idleNow')}</div>
              <div className="live-detail">{t('idleHint')}</div>
            </div>
          </div>
        )}
        {focusLeft > 0 ? (
          <div className="focus-chip">
            <span>🎯 {t('focusActive')}: {fmtClock(focusLeft / 1000)}</span>
            <button onClick={() => void apply(bridge.cancelFocus())}>{t('focusCancel')}</button>
          </div>
        ) : null}
      </section>

      <section className="card">
        <div className="card-title">{t('topToday')}</div>
        {s.byApp.length === 0 ? (
          <div className="empty">
            <div className="empty-title">{t('noUsageYet')}</div>
            <div className="empty-sub">{t('noUsageDesc')}</div>
          </div>
        ) : (
          <ul className="app-list">
            {s.byApp.slice(0, 7).map((a) => (
              <li key={a.key} className={selected.has(a.key) ? 'sel' : ''}>
                <label className="app-row">
                  <input type="checkbox" checked={selected.has(a.key)} onChange={() => toggleSelect(a.key)} />
                  <AppIcon letter={a.icon} color={a.color} iconData={a.iconData} />
                  <span className="app-meta">
                    <span className="app-name">{a.name}</span>
                    <span className="meter"><span style={{ width: `${(a.seconds / maxApp) * 100}%`, background: a.color }} /></span>
                  </span>
                  <span className="app-time">
                    {fmtDuration(a.seconds, lang)}
                    {a.playingSeconds > 0 && <small>{t('playing')}: {fmtDuration(a.playingSeconds, lang)}</small>}
                  </span>
                  <span className="cat-dot" style={{ background: CATEGORY_COLORS[a.category] }} title={catLabel(a.category)} />
                </label>
              </li>
            ))}
          </ul>
        )}
        <p className="hint">{t('selectHint')}</p>
        <div className="actions">
          <button
            className="btn primary"
            disabled={selected.size === 0}
            onClick={() => {
              const targets = s.byApp.filter((a) => selected.has(a.key)).map((a) => ({ key: a.key, name: a.name }));
              void apply(bridge.closeAndCooldown(targets, cooldownMin), 'cooldownStarted').then(() => setSelected(new Set()));
            }}
          >
            {t('closeCooldown')} ({selected.size} {t('selected')})
          </button>
          <select value={cooldownMin} onChange={(e) => setCooldownMin(Number(e.target.value))} aria-label={t('minutes')}>
            {[5, 10, 20, 30, 60, 120].map((m) => (
              <option key={m} value={m}>{m} {t('minutes')}</option>
            ))}
          </select>
        </div>
        <div className="actions secondary">
          <button className="btn" onClick={() => void apply(bridge.startFocus(25), 'focusStarted')}>{t('focusStart')}</button>
          <button className="btn" onClick={() => void apply(bridge.silenceCategory('entertainment', 60), 'silenced')}>{t('silenceHour')}</button>
        </div>
        {activeCooldowns.length > 0 && (
          <div className="cooldown-strip">
            {activeCooldowns.slice(0, 3).map((c) => (
              <span key={c.id} className="chip">
                {c.label} · {fmtRemaining(c.until - now, lang)} {t('remaining')}
                <button onClick={() => void apply(bridge.cancelCooldown(c.id))} aria-label={t('cancel')}>×</button>
              </span>
            ))}
          </div>
        )}
      </section>
      <p className="gentle-note center">{t('gentleNote')}</p>
    </>
  );

  const renderStats = () => (
    <>
      <section className="card">
        <div className="card-title">{t('statsTitle')}</div>
        <div className="week-bars">
          {s.week.map((w) => (
            <div key={w.dayStart} className="week-col">
              <div className="week-bar-wrap">
                <div className="week-bar" style={{ height: `${Math.max(4, (w.seconds / maxWeek) * 100)}%` }} />
              </div>
              <div className="week-label">{new Intl.DateTimeFormat(locale, { weekday: 'short' }).format(new Date(w.dayStart))}</div>
              <div className="week-value">{fmtDuration(w.seconds, lang)}</div>
            </div>
          ))}
        </div>
      </section>
      <section className="card">
        <div className="card-title">{t('perDevice')}</div>
        {s.byDevice.map((d) => (
          <div key={d.deviceId} className="device-bar-row">
            <span className="device-bar-name" title={d.name}>
              <DeviceIcon kind={s.devices.find((x) => x.id === d.deviceId)?.kind} />
            </span>
            <span className="meter grow"><span style={{ width: `${(d.seconds / maxDevice) * 100}%`, background: '#2e9e6b' }} /></span>
            <span className="device-bar-sec">{fmtDuration(d.seconds, lang)}</span>
          </div>
        ))}
      </section>
      <section className="card">
        <div className="card-title">{t('perApp')}</div>
        <ul className="app-list">
          {s.byApp.slice(0, 10).map((a) => (
            <li key={a.key}>
              <div className="app-row static">
                <AppIcon letter={a.icon} color={a.color} iconData={a.iconData} />
                <span className="app-meta">
                  <span className="app-name">{a.name}</span>
                  <span className="meter"><span style={{ width: `${(a.seconds / maxApp) * 100}%`, background: CATEGORY_COLORS[a.category] }} /></span>
                </span>
                <span className="app-time">{fmtDuration(a.seconds, lang)}<small>{catLabel(a.category)}</small></span>
              </div>
            </li>
          ))}
        </ul>
      </section>
      <section className="card">
        <div className="card-title">{t('heatmapTitle')}</div>
        <div className="heatmap" dir="ltr">
          {Array.from({ length: 7 }, (_, d) => (
            <div key={d} className="heat-row">
              {Array.from({ length: 24 }, (_, h) => {
                const cell = s.heatmap.find((x) => x.day === d && x.hour === h);
                const v = cell?.seconds ?? 0;
                const op = v <= 0 ? 0.06 : 0.12 + (v / maxHeat) * 0.8;
                return <span key={h} className="heat-cell" style={{ opacity: op }} title={`${['Mon','Tue','Wed','Thu','Fri','Sat','Sun'][d]} ${h}:00 — ${fmtDuration(v, lang)}`} />;
              })}
            </div>
          ))}
        </div>
        <p className="hint">{t('heatmapHint')}</p>
      </section>
    </>
  );

  const renderGroups = () => (
    <>
      <section className="card">
        <div className="card-title">{t('groupsTitle')}</div>
        <p className="hint top">{t('groupsDesc')}</p>
        {s.groups.map((g) => (
          <div key={g.id} className="group-row">
            <div>
              <div className="group-name">{g.name}</div>
              <div className="group-members">{g.memberLabels.join(' · ')}</div>
            </div>
            <div className="group-sec">
              <small>{t('membersToday')}</small>
              {fmtDuration(g.secondsToday, lang)}
            </div>
          </div>
        ))}
      </section>
      <section className="card">
        <div className="card-title">{t('activeCooldowns')}</div>
        {activeCooldowns.length === 0 ? (
          <p className="hint">{t('noCooldowns')}</p>
        ) : (
          activeCooldowns.map((c) => (
            <div key={c.id} className="cooldown-row">
              <span>{c.label}</span>
              <span className="cd-left">{fmtRemaining(c.until - now, lang)} {t('remaining')}</span>
              <button className="btn small danger-ghost" onClick={() => void apply(bridge.cancelCooldown(c.id))}>{t('cancel')}</button>
            </div>
          ))
        )}
      </section>
    </>
  );

  const renderDevices = () => (
    <>
      <section className="card">
        <div className="card-title">{t('devicesTitle')} — {s.device.name}</div>
        <div className="pair-code-box">
          <div className="pair-label">{t('pairingCode')}</div>
          <div className="pair-code">
            {s.pairingCode ?? '------'}
            <button className="btn small" onClick={() => void apply(bridge.rotatePairingCode())}>{t('rotateCode')}</button>
          </div>
          <p className="hint">{t('pairingHint')}</p>
        </div>
        <div className="pair-form">
          <input placeholder={t('enterCode')} value={pairCode} inputMode="numeric" maxLength={6} onChange={(e) => setPairCode(e.target.value.replace(/\D/g, ''))} />
          <input placeholder={t('enterIp')} value={pairIp} onChange={(e) => setPairIp(e.target.value)} dir="ltr" />
          <button
            className="btn primary"
            disabled={pairCode.length !== 6}
            onClick={async () => {
              const r = await bridge.requestPair(pairIp.trim(), pairCode);
              showToast(r.ok ? t('pairedOk') : `${r.ok ? '' : ''}${r.message || t('pairedOk')}`);
              if (r.ok) void refresh();
            }}
          >
            {t('pair')}
          </button>
          <button className="btn" onClick={() => void apply(bridge.syncNow(), 'syncOk')}>{t('syncNow')}</button>
        </div>
      </section>
      <section className="card">
        <div className="card-title">{t('discovered')}</div>
        {s.discovered.length === 0 ? (
          <p className="hint">{t('noDiscovered')}</p>
        ) : (
          s.discovered.map((d) => (
            <div key={d.id + d.ip} className="device-row">
              <span className="dot on" />
              <span title={d.kind}><DeviceIcon kind={d.kind} /></span>
              <span className="device-row-name">{d.name}<small dir="ltr"> {d.ip}:{d.port}</small></span>
              <button className="btn small" onClick={() => setPairIp(d.ip)}>{t('pair')}</button>
            </div>
          ))
        )}
      </section>
      <section className="card">
        {s.devices.map((d) => (
          <div key={d.id} className="device-row">
            <span className={`dot ${d.online ? 'on' : 'off'}`} />
            <span title={d.name}><DeviceIcon kind={d.kind} /></span>
            <span className="device-sync">
              {d.online ? t('online') : t('offline')} · {t('lastSync')}:{' '}
              {d.lastSyncAt ? new Intl.DateTimeFormat(locale, { hour: '2-digit', minute: '2-digit' }).format(new Date(d.lastSyncAt)) : t('never')}
            </span>
          </div>
        ))}
      </section>
    </>
  );

  const renderSettings = () => (
    <>
      {s.platform === 'android' && s.permissions.usageAccess === false && (
        <section className="card warn">
          <div className="card-title">{t('usagePermission')}</div>
          <p className="hint top">{t('usagePermissionDesc')}</p>
          <button className="btn primary" onClick={() => bridge.openUsageAccess()}>{t('openUsageSettings')}</button>
        </section>
      )}
      {s.platform === 'android' && (
        <section className="card">
          <div className="card-title">{t('battery')}</div>
          <p className="hint top">{t('batteryDesc')}</p>
          <button className="btn" onClick={() => bridge.openBatterySettings()}>{t('openBatterySettings')}</button>
        </section>
      )}
      <section className="card">
        <div className="card-title">{t('settingsTitle')}</div>
        <label className="field">
          <span>{t('idleThreshold')}: <strong>{s.settings.idleSec}{t('minutes') === 'min' ? 's' : ' ' + t('minutes')}</strong></span>
          <input
            type="range" min={30} max={300} step={15} value={s.settings.idleSec}
            onChange={(e) => void apply(bridge.updateSetting('idleSec', e.target.value))}
          />
          <small className="hint">{t('idleDesc')}</small>
        </label>
        <label className="switch-row">
          <span>{t('storeTitles')}<small className="hint block">{t('storeTitlesDesc')}</small></span>
          <input
            type="checkbox" checked={s.settings.storeTitles}
            onChange={(e) => void apply(bridge.updateSetting('storeTitles', String(e.target.checked)))}
          />
        </label>
        <label className="field inline">
          <span>{t('retention')}</span>
          <select value={s.settings.retentionDays} onChange={(e) => void apply(bridge.updateSetting('retentionDays', e.target.value))}>
            {[30, 90, 180, 365].map((d) => (
              <option key={d} value={d}>{d} {t('days')}</option>
            ))}
          </select>
        </label>
        <div className="field">
          <span>{t('strictness')}</span>
          <div className="seg">
            {(['observe', 'gentle', 'close'] as const).map((v) => (
              <button key={v} className={s.settings.strictness === v ? 'on' : ''} onClick={() => void apply(bridge.updateSetting('strictness', v))}>
                {v === 'observe' ? t('strictObserve') : v === 'gentle' ? t('strictGentle') : t('strictClose')}
              </button>
            ))}
          </div>
        </div>
        <div className="field">
          <span>{t('language')}</span>
          <div className="seg">
            {LANGS.map((l) => (
              <button key={l} className={lang === l ? 'on' : ''} onClick={() => setLang(l)}>{l === 'ar' ? 'العربية' : l === 'en' ? 'English' : 'Français'}</button>
            ))}
          </div>
        </div>
        <div className="field">
          <span>{t('theme')}</span>
          <div className="seg">
            <button className={theme === 'light' ? 'on' : ''} onClick={() => setTheme('light')}>{t('themeLight')}</button>
            <button className={theme === 'dark' ? 'on' : ''} onClick={() => setTheme('dark')}>{t('themeDark')}</button>
          </div>
        </div>
      </section>
      <section className="card">
        <div className="card-title">{t('goalsTitle')}</div>
        {s.goals.map((g) => (
          <label key={g.category} className="goal-row">
            <span className="cat-dot" style={{ background: CATEGORY_COLORS[g.category] }} />
            <span className="goal-name">{catLabel(g.category)}<small> · {g.usedMinutes} {t('goalMinutes')} {t('goalReached')}</small></span>
            <input
              type="number" min={0} step={5} defaultValue={g.minutes} key={`${g.category}-${g.minutes}`}
              onBlur={(e) => void apply(bridge.setGoal(g.category, Number(e.target.value) || 0))}
            />
          </label>
        ))}
      </section>
      <section className="card">
        <div className="card-title">{t('trackingTitle')}</div>
        <p className="hint top">{t('ignoredDesc')}</p>
        <input
          className="search-input"
          placeholder={t('searchApps')}
          value={trackQuery}
          onChange={(e) => setTrackQuery(e.target.value)}
        />
        {(() => {
          const q = trackQuery.trim().toLowerCase();
          const matches = (a: KnownApp) =>
            !q || a.name.toLowerCase().includes(q) || a.key.toLowerCase().includes(q);
          const byName = (x: KnownApp, y: KnownApp) => x.name.localeCompare(y.name);
          const apps = s.knownApps.filter((a) => !a.key.startsWith('domain:')).filter(matches);
          const sites = s.knownApps.filter((a) => a.key.startsWith('domain:')).filter(matches);
          const trackedApps = apps.filter((a) => !a.ignored).sort(byName);
          const untrackedApps = apps.filter((a) => a.ignored).sort(byName);
          const trackedSites = sites.filter((a) => !a.ignored).sort(byName);
          const untrackedSites = sites.filter((a) => a.ignored).sort(byName);
          const row = (a: KnownApp) => (
            <label key={a.key} className="switch-row compact">
              <span>
                <AppIcon letter={a.icon} color={a.color} iconData={a.iconData} mini /> {a.name}
                {a.key.startsWith('domain:') && <small dir="ltr"> · {a.key.replace('domain:', '')}</small>}
              </span>
              <input
                type="checkbox"
                checked={!a.ignored}
                onChange={(e) => void apply(bridge.setIgnored(a.key, !e.target.checked))}
              />
            </label>
          );
          const group = (title: string, items: KnownApp[]) =>
            items.length > 0 ? (
              <div key={title}>
                <div className="track-group-title">{title} ({items.length})</div>
                {items.map(row)}
              </div>
            ) : null;
          return (
            <>
              {group(`${t('appsSection')} · ${t('trackedSection')}`, trackedApps)}
              {group(`${t('appsSection')} · ${t('notTrackedSection')}`, untrackedApps)}
              {group(`${t('sitesSection')} · ${t('trackedSection')}`, trackedSites)}
              {group(`${t('sitesSection')} · ${t('notTrackedSection')}`, untrackedSites)}
              {sites.length === 0 && !q && <p className="hint">{t('sitesEmpty')}</p>}
              {q && apps.length === 0 && sites.length === 0 && <p className="hint">{t('noMatches')}</p>}
            </>
          );
        })()}
      </section>
    </>
  );

  const tabs: { id: Tab; label: string }[] = [
    { id: 'overview', label: t('tabOverview') },
    { id: 'stats', label: t('tabStats') },
    { id: 'groups', label: t('tabGroups') },
    { id: 'devices', label: t('tabDevices') },
    { id: 'settings', label: t('tabSettings') },
  ];

  return (
    <div className="app" data-theme={theme} dir={dirOf(lang)}>
      <header className="topbar">
        <div className="brand">
          <span className="brand-mark">ت</span>
          <span className="brand-text">
            <strong>{t('appName')}</strong>
            <small>{t('tagline')}</small>
          </span>
        </div>
        <div className="top-actions">
          <div className="seg lang-seg">
            {LANGS.map((l) => (
              <button key={l} className={lang === l ? 'on' : ''} onClick={() => setLang(l)}>{l === 'ar' ? 'ع' : l === 'en' ? 'EN' : 'FR'}</button>
            ))}
          </div>
          <button className="btn small expand-btn" onClick={toggleExpand}>{expanded ? t('collapse') : t('expand')}</button>
        </div>
      </header>

      {s.platform === 'web' && <div className="demo-badge">{t('demoBadge')}</div>}
      {s.platform === 'android' && s.permissions.usageAccess === false && (
        <button className="perm-banner" onClick={() => bridge.openUsageAccess()}>
          {t('usagePermission')} — {t('openUsageSettings')}
        </button>
      )}

      {expanded && (
        <nav className="tabs">
          {tabs.map((tb) => (
            <button key={tb.id} className={tab === tb.id ? 'on' : ''} onClick={() => setTab(tb.id)}>{tb.label}</button>
          ))}
        </nav>
      )}

      <main className="content">
        {tab === 'overview' ? renderOverview() : null}
        {expanded && tab === 'stats' ? renderStats() : null}
        {expanded && tab === 'groups' ? renderGroups() : null}
        {expanded && tab === 'devices' ? renderDevices() : null}
        {expanded && tab === 'settings' ? renderSettings() : null}
      </main>

      {toast && <div className="toast">{toast}</div>}
    </div>
  );
}
