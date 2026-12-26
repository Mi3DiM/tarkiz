const el = document.getElementById('state');
async function check() {
  try {
    const res = await fetch('http://127.0.0.1:17307/state', { cache: 'no-store' });
    if (!res.ok) throw new Error('bad');
    const data = await res.json();
    const n = (data.cooldowns || []).length;
    el.innerHTML = '<span class="ok">● متصل بتطبيق تركيز على الحاسوب</span><br>' +
      'مواقع في فترة تهدئة: ' + n +
      (data.focusUntil ? '<br>جلسة تركيز عبر التطبيق جارية' : '');
  } catch (e) {
    el.innerHTML = '<span class="off">● تطبيق سطح المكتب غير متصل الآن</span><br>افتح «تركيز» على الحاسوب وسيبدأ التتبع تلقائياً.';
  }
}
check();
document.getElementById('open').addEventListener('click', function () {
  el.innerHTML = 'افتح تطبيق <b>تركيز</b> من قائمة ابدأ على الحاسوب — ستظهر إحصائياتك هناك مباشرة.';
});
