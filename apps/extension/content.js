/* Tarkiz content script — reports real playback state to the background
 * worker, which forwards heartbeats to the desktop app (127.0.0.1:17307).
 * Only the domain, page title and video state are ever sent — never page
 * text, inputs, or credentials. */
(function () {
  'use strict';
  if (window.__tarkizInjected) return;
  window.__tarkizInjected = true;

  const HEARTBEAT_MS = 5000;
  // Per-site ignore list (managed from the popup): never report these hosts.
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
  } catch (e) { /* storage unavailable */ }
  let videoEl = null;
  let heartbeatTimer = null;
  let lastSent = '';

  function pageTitle() {
    const og = document.querySelector('meta[property="og:title"]');
    if (og && og.getAttribute('content')) return og.getAttribute('content');
    return document.title || '';
  }

  function findVideo() {
    const v = document.querySelector('video');
    return v || null;
  }

  function currentState() {
    const v = videoEl || findVideo();
    const playing = !!(v && !v.paused && !v.ended && v.readyState > 2);
    return {
      domain: location.hostname,
      path: location.pathname,
      title: pageTitle(),
      hasVideo: !!v,
      playing,
      audible: !!(v && !v.muted && !v.paused),
      videoTime: v ? Math.floor(v.currentTime || 0) : 0,
      visible: !document.hidden,
      at: Date.now(),
    };
  }

  function send(kind) {
    try {
      if (ignoredDomains.has(location.hostname)) return;
      const state = currentState();
      state.kind = kind || 'heartbeat';
      const key = [state.domain, state.title, state.hasVideo, state.playing, state.visible].join('|');
      if (kind !== 'force' && key === lastSent) return;
      lastSent = key;
      chrome.runtime.sendMessage({ type: 'tarkiz-state', state }, function () {
        void chrome.runtime.lastError; // desktop app may be offline — fine
      });
    } catch (e) { /* page teardown etc. */ }
  }

  function bindVideo(v) {
    if (!v || v === videoEl) return;
    videoEl = v;
    const notify = function () { send('force'); };
    v.addEventListener('play', notify, true);
    v.addEventListener('playing', notify, true);
    v.addEventListener('pause', notify, true);
    v.addEventListener('ended', notify, true);
    v.addEventListener('volumechange', notify, true);
  }

  // SPA sites (YouTube etc.) swap the <video> element without reloading.
  const observer = new MutationObserver(function () {
    const v = findVideo();
    if (v && v !== videoEl) {
      bindVideo(v);
      send('force');
    }
  });
  observer.observe(document.documentElement, { childList: true, subtree: true });

  document.addEventListener('visibilitychange', function () { send('force'); });
  window.addEventListener('focus', function () { send('force'); });
  window.addEventListener('blur', function () { send('force'); });
  // YouTube SPA soft navigation
  window.addEventListener('yt-navigate-finish', function () {
    lastSent = '';
    setTimeout(function () { bindVideo(findVideo()); send('force'); }, 400);
  });
  window.addEventListener('popstate', function () { send('force'); });

  bindVideo(findVideo());
  send('force');
  heartbeatTimer = setInterval(function () {
    // While a video plays, heartbeat every 5s so the desktop timer is exact.
    const v = videoEl || findVideo();
    if (v && !v.paused && !document.hidden) send('force');
    else send('heartbeat');
  }, HEARTBEAT_MS);

  // Gentle cooldown interstitial: if the desktop says this domain is cooling
  // down, show a calm overlay with remaining time and a self-chosen override.
  let overlayTimer = null;
  function showOverlay(until, label) {
    if (document.getElementById('tarkiz-overlay')) return;
    if (sessionStorage.getItem('tarkiz-bypass-' + location.hostname) === '1') return;
    const el = document.createElement('div');
    el.id = 'tarkiz-overlay';
    el.style.cssText = 'position:fixed;inset:0;z-index:2147483647;background:rgba(14,27,22,.94);color:#e8f1ea;display:flex;flex-direction:column;align-items:center;justify-content:center;gap:14px;font-family:Tahoma,Arial,sans-serif;text-align:center;padding:24px;';
    const mins = Math.max(1, Math.ceil((until - Date.now()) / 60000));
    el.innerHTML =
      '<div style="font-size:44px">🎯</div>' +
      '<div style="font-size:22px;font-weight:bold">أخذتَ استراحة مقصودة' + (label ? ' من ' + label : '') + '</div>' +
      '<div id="tarkiz-count" style="font-size:15px;opacity:.85">متبقّي تقريباً ' + mins + ' دقيقة على هذا الموقع</div>' +
      '<div style="font-size:13px;opacity:.7;max-width:420px;line-height:1.8">تركيز هنا يساعدك على الالتزام بقرارك الهادئ — بلا عقاب. عودة للعمل؟</div>' +
      '<button id="tarkiz-open-anyway" style="background:#2e9e6b;color:#fff;border:0;border-radius:12px;padding:12px 22px;font-size:15px;font-weight:bold;cursor:pointer;font-family:inherit">افتح على أي حال (اختياري)</button>';
    document.documentElement.appendChild(el);
    const btn = document.getElementById('tarkiz-open-anyway');
    btn.addEventListener('click', function () {
      sessionStorage.setItem('tarkiz-bypass-' + location.hostname, '1');
      el.remove();
      if (overlayTimer) clearInterval(overlayTimer);
    });
    overlayTimer = setInterval(function () {
      const left = until - Date.now();
      const c = document.getElementById('tarkiz-count');
      if (!c || left <= 0) {
        el.remove();
        if (overlayTimer) clearInterval(overlayTimer);
        return;
      }
      const m = Math.floor(left / 60000);
      const s = Math.floor((left % 60000) / 1000);
      c.textContent = 'متبقّي ' + m + ':' + String(s).padStart(2, '0') + ' على هذا الموقع';
    }, 1000);
  }

  chrome.runtime.onMessage.addListener(function (msg) {
    if (msg && msg.type === 'tarkiz-resend') {
      lastSent = '';
      send('force');
    }
    if (msg && msg.type === 'tarkiz-cooldown') {
      const hit = (msg.cooldowns || []).find(function (c) {
        return c.domain && (location.hostname === c.domain || location.hostname.endsWith('.' + c.domain));
      });
      if (hit) showOverlay(hit.until, hit.label);
    }
  });

  window.addEventListener('beforeunload', function () {
    if (heartbeatTimer) clearInterval(heartbeatTimer);
    observer.disconnect();
  });
})();
