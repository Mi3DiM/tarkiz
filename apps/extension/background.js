/* Tarkiz background worker:
 * - receives per-tab state from content scripts
 * - forwards the ACTIVE tab heartbeat to the desktop app (127.0.0.1:17307)
 * - polls cooldowns and tells tabs to show the gentle overlay / or closes
 *   matching tabs when the user chose "close" strictness on the desktop.
 */
'use strict';

const BRIDGE = 'http://127.0.0.1:17307';
let lastTabState = null;
let lastSentAt = 0;

// Sites the user chose to ignore from the popup: never forwarded.
let ignoredDomains = new Set();
try {
  chrome.storage.local.get('ignoredDomains', function (r) {
    ignoredDomains = new Set((r && r.ignoredDomains) || []);
  });
  chrome.storage.onChanged.addListener(function (changes, area) {
    if (area === 'local' && changes.ignoredDomains) {
      ignoredDomains = new Set(changes.ignoredDomains.newValue || []);
    }
  });
} catch (e) { /* storage unavailable in this context */ }

async function postTab(state) {
  try {
    await fetch(BRIDGE + '/tab', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({
        domain: state.domain || '',
        title: state.title || '',
        playing: !!state.playing,
        hasVideo: !!state.hasVideo,
        audible: !!state.audible,
        active: state.visible !== false,
      }),
    });
    lastSentAt = Date.now();
  } catch (e) { /* desktop app offline — silently retry next heartbeat */ }
}

async function fetchState() {
  try {
    const res = await fetch(BRIDGE + '/state', { cache: 'no-store' });
    if (!res.ok) return null;
    return await res.json();
  } catch (e) {
    return null;
  }
}

async function broadcastCooldowns() {
  const st = await fetchState();
  if (!st || !Array.isArray(st.cooldowns) || st.cooldowns.length === 0) return;
  const tabs = await chrome.tabs.query({});
  for (const tab of tabs) {
    if (!tab.id || !tab.url) continue;
    let host = '';
    try { host = new URL(tab.url).hostname; } catch (e) { continue; }
    const hit = st.cooldowns.find(function (c) {
      return c.domain && (host === c.domain || host.endsWith('.' + c.domain));
    });
    if (hit) {
      try {
        await chrome.tabs.sendMessage(tab.id, { type: 'tarkiz-cooldown', cooldowns: st.cooldowns });
      } catch (e) { /* content script not ready */ }
    }
  }
}

chrome.runtime.onMessage.addListener(function (msg, sender) {
  if (!msg || msg.type !== 'tarkiz-state' || !msg.state) return;
  if (ignoredDomains.has(msg.state.domain)) return;
  lastTabState = msg.state;
  // Forward immediately for play/pause transitions, else throttled.
  const now = Date.now();
  if (msg.state.kind === 'force' || now - lastSentAt > 4000) {
    postTab(msg.state);
  }
});

// Active-tab changes: tell the desktop right away which tab is in front.
chrome.tabs.onActivated.addListener(async function () {
  const [tab] = await chrome.tabs.query({ active: true, currentWindow: true });
  if (tab) {
    try {
      await chrome.tabs.sendMessage(tab.id, { type: 'tarkiz-resend' });
    } catch (e) { /* tab without content script */ }
  }
  if (lastTabState) postTab({ ...lastTabState, visible: true });
});

// Poll cooldowns every 20s + on startup; push overlay state to matching tabs.
chrome.alarms.create('tarkiz-cooldown-poll', { periodInMinutes: 0.5 });
chrome.alarms.onAlarm.addListener(function (alarm) {
  if (alarm.name === 'tarkiz-cooldown-poll') {
    broadcastCooldowns();
  }
});
broadcastCooldowns();
