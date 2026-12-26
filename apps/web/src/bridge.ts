import type { Snapshot, CooldownTarget, Platform } from './types';
import { demoSnapshot } from './demo';

interface AndroidBridgeLike {
  getSnapshot(): string;
  updateSetting(key: string, value: string): string;
  setIgnored(appKey: string, ignored: string): string;
  setGoal(category: string, minutes: string): string;
  closeAndCooldown(targetsJson: string, minutes: number): string;
  cancelCooldown(id: string): string;
  startFocus(minutes: number): string;
  cancelFocus(): string;
  silenceCategory(category: string, minutes: number): string;
  syncNow(): string;
  openUsageAccess(): void;
  openBatterySettings(): void;
  rotatePairingCode(): string;
  requestPair(ip: string, code: string): string;
}

declare global {
  interface Window {
    AndroidBridge?: AndroidBridgeLike;
    __TAURI_INTERNALS__?: unknown;
    __TAURI__?: unknown;
  }
}

let demoState: Snapshot | null = null;
function getDemo(): Snapshot {
  if (!demoState) demoState = demoSnapshot();
  // keep live timer anchored at first load
  if (demoState.live && Math.random() < 0.0001) demoState.live.startedAt = Date.now() - 420000;
  return demoState;
}

async function tauriInvoke<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
  const { invoke } = await import('@tauri-apps/api/core');
  return invoke<T>(cmd, args);
}

export function detectPlatform(): Platform {
  if (typeof window === 'undefined') return 'web';
  if (window.AndroidBridge) return 'android';
  if (window.__TAURI_INTERNALS__ || window.__TAURI__) return 'desktop';
  return 'web';
}

export const IS_DEMO = detectPlatform() === 'web';

export async function getSnapshot(): Promise<Snapshot> {
  const p = detectPlatform();
  if (p === 'android') return JSON.parse(window.AndroidBridge!.getSnapshot()) as Snapshot;
  if (p === 'desktop') return tauriInvoke<Snapshot>('get_snapshot');
  return getDemo();
}

export async function updateSetting(key: string, value: string): Promise<Snapshot> {
  const p = detectPlatform();
  if (p === 'android') return JSON.parse(window.AndroidBridge!.updateSetting(key, value));
  if (p === 'desktop') return tauriInvoke<Snapshot>('update_setting', { key, value });
  const s = getDemo();
  if (key === 'idleSec') s.settings.idleSec = Number(value);
  if (key === 'storeTitles') s.settings.storeTitles = value === 'true';
  if (key === 'retentionDays') s.settings.retentionDays = Number(value);
  if (key === 'strictness') s.settings.strictness = value as Snapshot['settings']['strictness'];
  return s;
}

export async function setIgnored(appKey: string, ignored: boolean): Promise<Snapshot> {
  const p = detectPlatform();
  if (p === 'android') return JSON.parse(window.AndroidBridge!.setIgnored(appKey, String(ignored)));
  if (p === 'desktop') return tauriInvoke<Snapshot>('set_ignored', { appKey, ignored });
  const s = getDemo();
  s.knownApps = s.knownApps.map((a) => (a.key === appKey ? { ...a, ignored } : a));
  s.ignoredKeys = ignored ? [...new Set([...s.ignoredKeys, appKey])] : s.ignoredKeys.filter((k) => k !== appKey);
  return s;
}

export async function setGoal(category: string, minutes: number): Promise<Snapshot> {
  const p = detectPlatform();
  if (p === 'android') return JSON.parse(window.AndroidBridge!.setGoal(category, String(minutes)));
  if (p === 'desktop') return tauriInvoke<Snapshot>('set_goal', { category, minutes });
  const s = getDemo();
  s.goals = s.goals.map((g) => (g.category === category ? { ...g, minutes } : g));
  return s;
}

export async function closeAndCooldown(targets: CooldownTarget[], minutes: number): Promise<Snapshot> {
  const p = detectPlatform();
  if (p === 'android') return JSON.parse(window.AndroidBridge!.closeAndCooldown(JSON.stringify(targets), minutes));
  if (p === 'desktop') return tauriInvoke<Snapshot>('close_and_cooldown', { targets, minutes });
  const s = getDemo();
  const until = Date.now() + minutes * 60000;
  s.cooldowns = [
    ...targets.map((t, i) => ({ id: `demo-${Date.now()}-${i}`, label: t.name, targetKey: t.key, until, origin: 'demo' })),
    ...s.cooldowns,
  ];
  return s;
}

export async function cancelCooldown(id: string): Promise<Snapshot> {
  const p = detectPlatform();
  if (p === 'android') return JSON.parse(window.AndroidBridge!.cancelCooldown(id));
  if (p === 'desktop') return tauriInvoke<Snapshot>('cancel_cooldown', { id });
  const s = getDemo();
  s.cooldowns = s.cooldowns.filter((c) => c.id !== id);
  return s;
}

export async function startFocus(minutes: number): Promise<Snapshot> {
  const p = detectPlatform();
  if (p === 'android') return JSON.parse(window.AndroidBridge!.startFocus(minutes));
  if (p === 'desktop') return tauriInvoke<Snapshot>('start_focus', { minutes });
  const s = getDemo();
  s.focusUntil = Date.now() + minutes * 60000;
  return s;
}

export async function cancelFocus(): Promise<Snapshot> {
  const p = detectPlatform();
  if (p === 'android') return JSON.parse(window.AndroidBridge!.cancelFocus());
  if (p === 'desktop') return tauriInvoke<Snapshot>('cancel_focus');
  const s = getDemo();
  s.focusUntil = null;
  return s;
}

export async function silenceCategory(category: string, minutes: number): Promise<Snapshot> {
  const p = detectPlatform();
  if (p === 'android') return JSON.parse(window.AndroidBridge!.silenceCategory(category, minutes));
  if (p === 'desktop') return tauriInvoke<Snapshot>('silence_category', { category, minutes });
  const s = getDemo();
  s.cooldowns = [{ id: `demo-silence-${Date.now()}`, label: category, targetKey: `category:${category}`, until: Date.now() + minutes * 60000, origin: 'demo' }, ...s.cooldowns];
  return s;
}

export async function syncNow(): Promise<Snapshot> {
  const p = detectPlatform();
  if (p === 'android') return JSON.parse(window.AndroidBridge!.syncNow());
  if (p === 'desktop') return tauriInvoke<Snapshot>('sync_now');
  return getDemo();
}

export async function rotatePairingCode(): Promise<Snapshot> {
  const p = detectPlatform();
  if (p === 'android') return JSON.parse(window.AndroidBridge!.rotatePairingCode());
  if (p === 'desktop') return tauriInvoke<Snapshot>('rotate_pairing_code');
  return getDemo();
}

export async function requestPair(ip: string, code: string): Promise<{ ok: boolean; message: string }> {
  const p = detectPlatform();
  try {
    if (p === 'android') return JSON.parse(window.AndroidBridge!.requestPair(ip, code));
    if (p === 'desktop') return await tauriInvoke('pair_with', { ip, code });
  } catch (e) {
    return { ok: false, message: String(e) };
  }
  return { ok: false, message: 'demo' };
}

export function openUsageAccess(): void {
  if (window.AndroidBridge) window.AndroidBridge.openUsageAccess();
}
export function openBatterySettings(): void {
  if (window.AndroidBridge) window.AndroidBridge.openBatterySettings();
}

/** Desktop only: resize the Tauri window between compact and expanded. */
export async function setWindowExpanded(expanded: boolean): Promise<void> {
  if (detectPlatform() !== 'desktop') return;
  try {
    await tauriInvoke('set_window_expanded', { expanded });
  } catch {
    /* older builds */
  }
}
