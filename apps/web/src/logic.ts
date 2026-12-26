import type { Category, Lang } from './types';

export interface SegmentLike {
  key: string;
  name: string;
  category: Category;
  kind: string;
  startedAt: number; // epoch ms
  endedAt: number; // epoch ms
}

export interface AppTotal {
  key: string;
  name: string;
  category: Category;
  seconds: number;
  playingSeconds: number;
}

/** Aggregate raw segments into per-app totals. Pure & unit-tested. */
export function aggregateByApp(segments: SegmentLike[]): AppTotal[] {
  const map = new Map<string, AppTotal>();
  for (const s of segments) {
    const secs = Math.max(0, Math.floor((s.endedAt - s.startedAt) / 1000));
    const cur = map.get(s.key) ?? { key: s.key, name: s.name, category: s.category, seconds: 0, playingSeconds: 0 };
    cur.seconds += secs;
    if (s.kind === 'playing') cur.playingSeconds += secs;
    map.set(s.key, cur);
  }
  return [...map.values()].sort((a, b) => b.seconds - a.seconds);
}

/** Local midnight (epoch ms) for a given date. */
export function startOfDay(d: Date): number {
  const c = new Date(d);
  c.setHours(0, 0, 0, 0);
  return c.getTime();
}

/** Split a segment across hour buckets: returns [{hourStart, seconds}] */
export function splitByHour(startedAt: number, endedAt: number): { hourStart: number; seconds: number }[] {
  const out: { hourStart: number; seconds: number }[] = [];
  let t = Math.floor(startedAt / 1000);
  const end = Math.floor(endedAt / 1000);
  while (t < end) {
    const d = new Date(t * 1000);
    const hourEnd = new Date(d.getFullYear(), d.getMonth(), d.getDate(), d.getHours() + 1).getTime() / 1000;
    const sliceEnd = Math.min(end, hourEnd);
    out.push({ hourStart: new Date(d.getFullYear(), d.getMonth(), d.getDate(), d.getHours()).getTime(), seconds: sliceEnd - t });
    t = sliceEnd;
  }
  return out;
}

const UNIT = {
  ar: { h: 'س', m: 'د', s: 'ث' },
  en: { h: 'h', m: 'm', s: 's' },
  fr: { h: 'h', m: 'min', s: 's' },
} as const;

/** "2س 14د" / "2h 14m" — compact, locale-aware. */
export function fmtDuration(totalSec: number, lang: Lang = 'ar'): string {
  const u = UNIT[lang];
  const s = Math.max(0, Math.floor(totalSec));
  const h = Math.floor(s / 3600);
  const m = Math.floor((s % 3600) / 60);
  const sec = s % 60;
  if (h > 0) return m > 0 ? `${h}${u.h} ${m}${u.m}` : `${h}${u.h}`;
  if (m > 0) return `${m}${u.m} ${sec > 0 && m < 10 ? `${sec}${u.s}` : ''}`.trim();
  return `${sec}${u.s}`;
}

/** Clock for live timers: mm:ss or h:mm:ss */
export function fmtClock(totalSec: number): string {
  const s = Math.max(0, Math.floor(totalSec));
  const h = Math.floor(s / 3600);
  const m = Math.floor((s % 3600) / 60);
  const sec = s % 60;
  const mm = h > 0 ? String(m).padStart(2, '0') : String(m);
  const ss = String(sec).padStart(2, '0');
  return h > 0 ? `${h}:${mm}:${ss}` : `${mm}:${ss}`;
}

/** Remaining time humanisation for cooldowns/focus. */
export function fmtRemaining(msLeft: number, lang: Lang = 'ar'): string {
  return fmtDuration(Math.ceil(msLeft / 1000), lang);
}

export function initials(name: string): string {
  const cleaned = name.replace(/[^A-Za-z\u0600-\u06FF0-9 ]/g, '').trim();
  if (!cleaned) return '•';
  const parts = cleaned.split(/\s+/).filter(Boolean);
  if (parts.length === 1) return parts[0].slice(0, 2);
  return (parts[0][0] + parts[1][0]).slice(0, 2);
}

export const CATEGORY_COLORS: Record<Category, string> = {
  learning: '#2e9e6b',
  work: '#3b82c4',
  entertainment: '#e0713a',
  social: '#9b6dd6',
  tools: '#8a94a6',
  other: '#6b7a8d',
};
