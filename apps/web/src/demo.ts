import type { Snapshot, Category } from './types';
import { startOfDay, CATEGORY_COLORS } from './logic';

/** Deterministic demo snapshot used when the web UI runs in a plain browser. */
export function demoSnapshot(now = Date.now()): Snapshot {
  const day = startOfDay(new Date(now));
  const byApp = [
    { key: 'domain:youtube.com', name: 'YouTube', detail: 'youtube.com', category: 'entertainment' as Category, seconds: 3240, playingSeconds: 2510, icon: 'YT', color: '#e0713a', source: 'extension' as const },
    { key: 'pkg:com.google.android.youtube', name: 'YouTube', detail: 'Android', category: 'entertainment' as Category, seconds: 1560, playingSeconds: 0, icon: 'YT', color: '#c85a32', source: 'android' as const },
    { key: 'exe:code.exe', name: 'VS Code', detail: 'Code', category: 'work' as Category, seconds: 5400, playingSeconds: 0, icon: 'VS', color: '#3b82c4', source: 'desktop' as const },
    { key: 'domain:github.com', name: 'GitHub', detail: 'github.com', category: 'learning' as Category, seconds: 1800, playingSeconds: 0, icon: 'GH', color: '#2e9e6b', source: 'extension' as const },
    { key: 'pkg:com.whatsapp', name: 'WhatsApp', detail: 'WhatsApp', category: 'social' as Category, seconds: 900, playingSeconds: 0, icon: 'WA', color: '#9b6dd6', source: 'android' as const },
    { key: 'exe:chrome.exe', name: 'Chrome', detail: 'Navigateur', category: 'other' as Category, seconds: 660, playingSeconds: 0, icon: 'CH', color: '#6b7a8d', source: 'desktop' as const },
  ];
  const totalEnt = 3240 + 1560;
  const week = Array.from({ length: 7 }, (_, i) => ({
    dayStart: day - (6 - i) * 86400000,
    seconds: [9200, 11200, 7800, 13100, 8600, 5400, 13560][i],
  }));
  const heatmap = [];
  for (let d = 0; d < 7; d++) {
    for (let h = 0; h < 24; h++) {
      const base = h >= 9 && h <= 12 ? 1500 : h >= 20 && h <= 23 ? 2100 : h >= 14 && h <= 17 ? 900 : h >= 7 && h <= 8 ? 500 : 60;
      const v = Math.max(0, Math.round(base * (0.55 + ((d * 7 + h * 13) % 10) / 12)));
      heatmap.push({ day: d, hour: h, seconds: v });
    }
  }
  void totalEnt;
  return {
    platform: 'web',
    device: { id: 'demo', name: 'Navigateur (démo)', kind: 'browser', online: true, lastSyncAt: now },
    permissions: {},
    pairingCode: '000000',
    live: {
      key: 'domain:youtube.com',
      name: 'YouTube',
      detail: 'youtube.com — درس رياضيات',
      kind: 'playing',
      startedAt: now - 7 * 60000 - 23000,
      category: 'entertainment',
      icon: 'YT',
      color: '#e0713a',
      deviceName: 'PC — Bureau',
      deviceKind: 'windows',
    },
    todayTotalSec: byApp.reduce((a, b) => a + b.seconds, 0),
    todayThisDeviceSec: 5400 + 1800 + 3240 + 660,
    savedTodaySec: 5400 + 1800,
    byApp,
    knownApps: [
      { key: 'exe:adhan.exe', name: 'برنامج الأذان', category: 'tools', ignored: true, icon: 'أذ', color: '#8a94a6' },
      { key: 'exe:explorer.exe', name: 'مستكشف الملفات', category: 'tools', ignored: true, icon: 'مل', color: '#8a94a6' },
      ...byApp.map((a) => ({ key: a.key, name: a.name, category: a.category, ignored: false, icon: a.icon, color: a.color })),
    ],
    byCategory: [
      { category: 'work', seconds: 5400 },
      { category: 'entertainment', seconds: 4800 },
      { category: 'learning', seconds: 1800 },
      { category: 'social', seconds: 900 },
      { category: 'other', seconds: 660 },
    ],
    byDevice: [
      { deviceId: 'pc', name: 'PC — Bureau', seconds: 11100 },
      { deviceId: 'phone', name: 'الهاتف', seconds: 2460 },
    ],
    week,
    heatmap,
    cooldowns: [],
    devices: [
      { id: 'pc', name: 'PC — Bureau', kind: 'windows', online: true, lastSyncAt: now },
      { id: 'phone', name: 'الهاتف — Xiaomi', kind: 'android', online: true, lastSyncAt: now - 120000 },
    ],
    discovered: [],
    groups: [
      { id: 'youtube-everywhere', name: 'YouTube — partout', memberLabels: ['youtube.com', 'YouTube (Android)'], secondsToday: 4800 },
      { id: 'social', name: 'Réseaux sociaux', memberLabels: ['WhatsApp', 'Instagram', 'X'], secondsToday: 900 },
    ],
    goals: [
      { category: 'entertainment', minutes: 60, usedMinutes: 80 },
      { category: 'learning', minutes: 60, usedMinutes: 30 },
      { category: 'work', minutes: 240, usedMinutes: 90 },
    ],
    ignoredKeys: ['exe:adhan.exe', 'exe:explorer.exe'],
    settings: { idleSec: 90, storeTitles: true, retentionDays: 90, strictness: 'gentle' },
    focusUntil: null,
  };
}

export { CATEGORY_COLORS };
