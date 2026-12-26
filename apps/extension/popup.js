/* Tarkiz popup — connection status, per-site ignore toggle, cooldown control. */
'use strict';

const BRIDGE = 'http://127.0.0.1:17307';
const $ = (id) => document.getElementById(id);
let currentHost = '';
let ignoredDomains = new Set();

async function loadIgnored() {
  try {
    const r = await chrome.storage.local.get('ignoredDomains');
    ignoredDomains = new Set(r.ignoredDomains || []);
  } catch (e) { ignoredDomains = new Set(); }
}

async function saveIgnored() {
  await chrome.storage.local.set({ ignoredDomains: [...ignoredDomains] });
}

function renderSite() {
  const nameEl = $('siteName');
  const btn = $('siteToggle');
  if (!currentHost) {
    nameEl.textContent = 'صفحة داخلية لا تُتتبّع';
    btn.disabled = true;
    btn.textContent = 'تجاهل هذا الموقع';
    return;
  }
  nameEl.textContent = currentHost;
  btn.disabled = false;
  btn.textContent = ignoredDomains.has(currentHost) ? 'إلغاء التجاهل' : 'تجاهل هذا الموقع';
}

async function refresh() {
  let st = null;
  try {
    const res = await fetch(BRIDGE + '/state', { cache: 'no-store' });
    if (res.ok) st = await res.json();
  } catch (e) { /* desktop offline */ }

  $('status').innerHTML = st
    ? '<span class="ok">● متصل — التتبع يعمل</span>'
    : '<span class="off">● تطبيق الحاسوب غير متصل</span><div class="muted" style="margin-top:4px">شغّل «تركيز» على الحاسوب وسيبدأ التتبع تلقائياً.</div>';

  const box = $('cooldowns');
  const cds = (st && st.cooldowns) || [];
  if (cds.length === 0) {
    box.innerHTML = '<span class="muted">لا تهدئة جارية.</span>';
  } else {
    box.innerHTML = '';
    for (const c of cds) {
      const row = document.createElement('div');
      row.className = 'cd-row';
      const mins = Math.max(1, Math.ceil((c.until - Date.now()) / 60000));
      const left = document.createElement('span');
      left.textContent = (c.label || c.domain) + ' · متبقي ~' + mins + ' دقيقة';
      const btn = document.createElement('button');
      btn.className = 'ghost danger';
      btn.textContent = 'إلغاء';
      btn.addEventListener('click', async () => {
        try {
          await fetch(BRIDGE + '/cancel-id', {
            method: 'POST',
            headers: { 'Content-Type': 'application/json' },
            body: JSON.stringify({ id: c.id }),
          });
        } catch (e) { /* offline */ }
        refresh();
      });
      row.appendChild(left);
      row.appendChild(btn);
      box.appendChild(row);
    }
  }
}

(async function init() {
  await loadIgnored();
  try {
    const [tab] = await chrome.tabs.query({ active: true, currentWindow: true });
    if (tab && tab.url) currentHost = new URL(tab.url).hostname || '';
  } catch (e) { currentHost = ''; }
  renderSite();
  refresh();
  setInterval(refresh, 5000);
})();

$('siteToggle').addEventListener('click', async () => {
  if (!currentHost) return;
  if (ignoredDomains.has(currentHost)) ignoredDomains.delete(currentHost);
  else ignoredDomains.add(currentHost);
  await saveIgnored();
  renderSite();
});
