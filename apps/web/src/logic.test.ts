import { describe, it, expect } from 'vitest';
import { aggregateByApp, fmtDuration, fmtClock, splitByHour } from './logic';

describe('aggregateByApp', () => {
  it('sums foreground and playing seconds per app', () => {
    const t0 = new Date(2026, 0, 1, 10, 0, 0).getTime();
    const out = aggregateByApp([
      { key: 'a', name: 'A', category: 'work', kind: 'foreground', startedAt: t0, endedAt: t0 + 60000 },
      { key: 'a', name: 'A', category: 'work', kind: 'playing', startedAt: t0 + 60000, endedAt: t0 + 150000 },
      { key: 'b', name: 'B', category: 'social', kind: 'foreground', startedAt: t0, endedAt: t0 + 30000 },
    ]);
    expect(out[0]).toMatchObject({ key: 'a', seconds: 150, playingSeconds: 90 });
    expect(out[1]).toMatchObject({ key: 'b', seconds: 30 });
  });
  it('ignores negative spans', () => {
    const out = aggregateByApp([
      { key: 'a', name: 'A', category: 'other', kind: 'foreground', startedAt: 5000, endedAt: 1000 },
    ]);
    expect(out[0].seconds).toBe(0);
  });
});

describe('fmtDuration', () => {
  it('formats hours/minutes per locale', () => {
    expect(fmtDuration(3661, 'en')).toBe('1h 1m');
    expect(fmtDuration(125, 'en')).toBe('2m 5s');
    expect(fmtDuration(45, 'ar')).toContain('ث');
    expect(fmtDuration(7200, 'fr')).toBe('2h');
  });
});

describe('fmtClock', () => {
  it('formats timers', () => {
    expect(fmtClock(65)).toBe('1:05');
    expect(fmtClock(3665)).toBe('1:01:05');
  });
});

describe('splitByHour', () => {
  it('splits across an hour boundary conserving total', () => {
    const start = new Date(2026, 0, 1, 10, 30, 0).getTime();
    const end = new Date(2026, 0, 1, 11, 15, 0).getTime();
    const parts = splitByHour(start, end);
    expect(parts).toHaveLength(2);
    expect(parts.reduce((a, p) => a + p.seconds, 0)).toBe(2700);
  });
});
