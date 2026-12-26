export type Category = 'learning' | 'work' | 'entertainment' | 'social' | 'tools' | 'other';
export type LiveKind = 'playing' | 'browsing' | 'foreground' | 'paused';
export type Platform = 'desktop' | 'android' | 'web';
export type Lang = 'ar' | 'en' | 'fr';

export interface AppUsage {
  key: string;
  name: string;
  detail?: string;
  category: Category;
  seconds: number;
  playingSeconds: number;
  icon: string;
  /** Real platform app icon as a data URI (PNG), when the platform provides one. */
  iconData?: string | null;
  color: string;
  source: 'desktop' | 'android' | 'extension';
}

export interface KnownApp {
  key: string;
  name: string;
  category: Category;
  ignored: boolean;
  icon: string;
  iconData?: string | null;
  color: string;
}

export interface LiveNow {
  key: string;
  name: string;
  detail?: string;
  kind: LiveKind;
  startedAt: number; // epoch ms
  category: Category;
  icon: string;
  iconData?: string | null;
  color: string;
  deviceName: string;
  deviceKind?: 'windows' | 'android' | 'browser';
}

export interface DeviceInfo {
  id: string;
  name: string;
  kind: 'windows' | 'android' | 'browser';
  online: boolean;
  lastSyncAt: number | null;
  detail?: string;
}

export interface DiscoveredDevice {
  id: string;
  name: string;
  ip: string;
  port: number;
  kind: string;
}

export interface Cooldown {
  id: string;
  label: string;
  targetKey: string;
  until: number; // epoch ms
  origin: string;
}

export interface GroupInfo {
  id: string;
  name: string;
  memberLabels: string[];
  secondsToday: number;
}

export interface GoalInfo {
  category: Category;
  minutes: number;
  usedMinutes: number;
}

export interface TarkizSettings {
  idleSec: number;
  storeTitles: boolean;
  retentionDays: number;
  strictness: 'observe' | 'gentle' | 'close';
}

export interface Snapshot {
  platform: Platform;
  device: DeviceInfo;
  permissions: { usageAccess?: boolean; notifications?: boolean };
  pairingCode?: string;
  live: LiveNow | null;
  todayTotalSec: number;
  todayThisDeviceSec: number;
  savedTodaySec: number;
  byApp: AppUsage[];
  knownApps: KnownApp[];
  byCategory: { category: Category; seconds: number }[];
  byDevice: { deviceId: string; name: string; seconds: number }[];
  week: { dayStart: number; seconds: number }[];
  heatmap: { day: number; hour: number; seconds: number }[];
  cooldowns: Cooldown[];
  devices: DeviceInfo[];
  discovered: DiscoveredDevice[];
  groups: GroupInfo[];
  goals: GoalInfo[];
  ignoredKeys: string[];
  settings: TarkizSettings;
  focusUntil: number | null;
}

export interface CooldownTarget {
  key: string;
  name: string;
}
