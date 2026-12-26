# Contributing to Tarkiz

شكراً لاهتمامك! تركيز مشروع مفتوح المصدر (MIT) يرحب بالمساهمات.

## بيئة التطوير
- Node ≥ 20، Rust stable، JDK 21 لأندرويد، Android SDK (منصة 35).
- `npm run web:install` ثم جرّب الواجهة في المتصفح: `npm run web:dev` (وضع تجريبي ببيانات وهمية).

## قبل فتح PR
```bash
npm run check        # اختبارات ويب + Rust + بناء الواجهة
./scripts/build-all.ps1   # بناء كامل (اختياري)
```
- التزم بـ Conventional Commits (`feat:`, `fix:`, `docs:`, `refactor:`…).
- أضف اختباراً لأي منطق جديد (Vitest للويب، `cargo test` للنواة).
- نصوص الواجهة تُترجم في `apps/web/src/i18n.ts` للغات الثلاث معاً (ar/en/fr) — لا PR بنصوص ناقصة لغة.
- أي قرار معماري كبير: أضف ADR في `docs/adr/`.

## إرشادات سريعة
- الواجهة لا تتكلم مع النظام مباشرة: أي قدرة جديدة خلف جسر المنصة (Tauri command / AndroidBridge) بنفس شكل `Snapshot`.
- لا تكسر بروتوكول المزامنة (`docs/PROTOCOL.md`) دون تحديث الوثيقة ورفع الإصدار.
- الخصوصية خط أحمر: لا تحليلات، لا سحابة، لا محتوى شاشة. أي إذن جديد يحتاج تبريراً في PR.
