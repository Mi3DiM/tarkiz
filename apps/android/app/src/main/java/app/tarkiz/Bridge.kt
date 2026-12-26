package app.tarkiz

import android.app.ActivityManager
import android.content.Context
import android.webkit.JavascriptInterface
import org.json.JSONArray
import org.json.JSONObject
import java.util.UUID

/** window.AndroidBridge — synchronous JSON bridge used by the shared web UI. */
class Bridge(private val ctx: Context, private val db: TarkizDb) {

    private fun snapshot(): String = SnapshotBuilder.build(ctx, db).toString()

    @JavascriptInterface
    fun getSnapshot(): String = snapshot()

    @JavascriptInterface
    fun updateSetting(key: String, value: String): String {
        when (key) {
            "idleSec" -> db.setSetting("idle_sec", value)
            "storeTitles" -> db.setSetting("store_titles", value)
            "retentionDays" -> { db.setSetting("retention_days", value); db.prune() }
            "strictness" -> db.setSetting("strictness", value)
        }
        return snapshot()
    }

    @JavascriptInterface
    fun setIgnored(appKey: String, ignored: String): String {
        val wantIgnored = ignored == "true"
        // Canonical app entries (app:chrome) expand to all platform variants.
        val canon = Categories.canonicalById(appKey) ?: Categories.canonicalForKey(appKey)
        val keys = canon?.let { Categories.variantKeys(it) } ?: listOf(appKey)
        val distinct = db.distinctApps()
        for (k in keys) {
            val found = distinct.firstOrNull { it.first == k }
            val name: String
            val category: String
            if (found != null) {
                name = found.second; category = found.third
            } else if (k.startsWith("pkg:")) {
                val pkg = k.removePrefix("pkg:")
                name = Categories.prettyName(ctx, pkg)
                category = Categories.categoryForPackage(pkg)
            } else if (k.startsWith("exe:")) {
                name = Categories.exePrettyName(k.removePrefix("exe:"))
                category = Categories.categoryForPackage(k.removePrefix("exe:"))
            } else if (k.startsWith("domain:")) {
                name = Categories.prettyDomain(k.removePrefix("domain:"))
                category = Categories.categoryForDomain(k.removePrefix("domain:"))
            } else {
                name = k; category = "other"
            }
            db.setIgnored(k, name, category, wantIgnored)
            db.setAllowed(k, !wantIgnored)
        }
        db.setAllowed(appKey, !wantIgnored)
        return snapshot()
    }

    @JavascriptInterface
    fun setGoal(category: String, minutes: String): String {
        db.setGoal(category, minutes.toLongOrNull() ?: 0L)
        return snapshot()
    }

    @JavascriptInterface
    fun closeAndCooldown(targetsJson: String, minutes: Int): String {
        val until = System.currentTimeMillis() + minutes.coerceIn(1, 24 * 60) * 60_000L
        try {
            val arr = JSONArray(targetsJson)
            val am = ctx.getSystemService(Context.ACTIVITY_SERVICE) as ActivityManager
            for (i in 0 until arr.length()) {
                val t = arr.optJSONObject(i) ?: continue
                val key = t.optString("key")
                val name = t.optString("name", key)
                // Canonical app targets expand to per-platform variants so
                // each device enforces with its own key.
                val canon = Categories.canonicalById(key) ?: Categories.canonicalForKey(key)
                val variants = canon?.let { Categories.variantKeys(it) } ?: listOf(key)
                for (vk in variants) {
                    if (vk.startsWith("pkg:")) {
                        try { am.killBackgroundProcesses(vk.removePrefix("pkg:")) } catch (e: Exception) { }
                    }
                    db.upsertCooldown(CooldownRow(UUID.randomUUID().toString(), name, vk, until, db.deviceId(), false))
                }
            }
        } catch (e: Exception) { }
        Thread { try { SyncClient.syncAll(db) } catch (e: Exception) { } }.start()
        return snapshot()
    }

    @JavascriptInterface
    fun cancelCooldown(id: String): String {
        db.cancelCooldown(id)
        Thread { try { SyncClient.syncAll(db) } catch (e: Exception) { } }.start()
        return snapshot()
    }

    @JavascriptInterface
    fun startFocus(minutes: Int): String {
        val until = System.currentTimeMillis() + minutes.coerceIn(1, 12 * 60) * 60_000L
        db.setSetting("focus_until", until.toString())
        return snapshot()
    }

    @JavascriptInterface
    fun cancelFocus(): String {
        db.setSetting("focus_until", "")
        return snapshot()
    }

    @JavascriptInterface
    fun silenceCategory(category: String, minutes: Int): String {
        val until = System.currentTimeMillis() + minutes.coerceIn(1, 24 * 60) * 60_000L
        db.upsertCooldown(CooldownRow(UUID.randomUUID().toString(), category, "category:$category", until, db.deviceId(), false))
        val am = ctx.getSystemService(Context.ACTIVITY_SERVICE) as ActivityManager
        for ((key, _, cat) in db.distinctApps()) {
            if (cat == category && key.startsWith("pkg:")) {
                try { am.killBackgroundProcesses(key.removePrefix("pkg:")) } catch (e: Exception) { }
            }
        }
        Thread { try { SyncClient.syncAll(db) } catch (e: Exception) { } }.start()
        return snapshot()
    }

    @JavascriptInterface
    fun syncNow(): String {
        try { SyncClient.syncAll(db) } catch (e: Exception) { }
        return snapshot()
    }

    @JavascriptInterface
    fun openUsageAccess() {
        Permissions.openUsageAccess(ctx)
    }

    @JavascriptInterface
    fun openBatterySettings() {
        Permissions.openBatterySettings(ctx)
    }

    @JavascriptInterface
    fun rotatePairingCode(): String {
        db.setSetting("pairing_code", TarkizDb.newPairingCode())
        return snapshot()
    }

    @JavascriptInterface
    fun requestPair(ip: String, code: String): String {
        val outcome = SyncClient.requestPair(db, ip, code)
        return JSONObject().apply {
            put("ok", outcome.ok); put("message", outcome.message)
        }.toString()
    }
}
