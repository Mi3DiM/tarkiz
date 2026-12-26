package app.tarkiz

import android.content.Context
import android.content.Intent
import android.graphics.Bitmap
import android.graphics.Canvas
import android.util.Base64
import org.json.JSONArray
import org.json.JSONObject
import java.io.ByteArrayOutputStream
import java.util.Calendar

/** Builds the exact Snapshot JSON shape the shared web UI expects. */
object SnapshotBuilder {

    private val iconCache = HashMap<String, String?>()

    /** Real launcher icon as a PNG data URI (cached per package). */
    @Synchronized
    private fun iconDataUri(ctx: Context, pkg: String): String? {
        if (iconCache.containsKey(pkg)) return iconCache[pkg]
        val uri: String? = try {
            val drawable = ctx.packageManager.getApplicationIcon(pkg)
            val size = 96
            val bmp = Bitmap.createBitmap(size, size, Bitmap.Config.ARGB_8888)
            val canvas = Canvas(bmp)
            drawable.setBounds(0, 0, size, size)
            drawable.draw(canvas)
            val baos = ByteArrayOutputStream()
            bmp.compress(Bitmap.CompressFormat.PNG, 100, baos)
            "data:image/png;base64," + Base64.encodeToString(baos.toByteArray(), Base64.NO_WRAP)
        } catch (e: Exception) {
            null
        }
        iconCache[pkg] = uri
        return uri
    }

    private fun startOfDay(ms: Long): Long {
        val c = Calendar.getInstance()
        c.timeInMillis = ms
        c.set(Calendar.HOUR_OF_DAY, 0); c.set(Calendar.MINUTE, 0); c.set(Calendar.SECOND, 0); c.set(Calendar.MILLISECOND, 0)
        return c.timeInMillis
    }

    private fun clipped(start: Long, end: Long, from: Long, to: Long): Long {
        val s = maxOf(start, from); val e = minOf(end, to)
        return maxOf(0L, (e - s) / 1000)
    }

    fun build(ctx: Context, db: TarkizDb): JSONObject {
        val now = System.currentTimeMillis()
        val todayStart = startOfDay(now)
        val weekStart = todayStart - 6 * 86_400_000L
        val deviceId = db.deviceId()
        val ignored = db.ignoredKeys()
        val allowed = db.allowedKeys()

        fun defaultIgnoredKey(k: String): Boolean = when {
            k.startsWith("exe:") -> Categories.isDefaultIgnoredExe(k.removePrefix("exe:").lowercase())
            k.startsWith("pkg:") -> Categories.isDefaultIgnored(k.removePrefix("pkg:"))
            else -> false
        }

        val segments = db.segmentsSince(weekStart).filter { s ->
            if (ignored.contains(s.appKey)) return@filter false
            val canonAllowed = Categories.canonicalForKey(s.appKey)?.let { allowed.contains(it.id) } == true
            if (allowed.contains(s.appKey) || canonAllowed) return@filter true
            // Default-excluded patterns (secondary utilities) — applies to
            // native pkg segments and desktop-synced exe segments alike.
            if (s.appKey.startsWith("pkg:") && Categories.isDefaultIgnored(s.appKey.removePrefix("pkg:"))) return@filter false
            val exe = s.exe
            if (exe != null && Categories.isDefaultIgnoredExe(exe.lowercase())) return@filter false
            true
        }
        val today = segments.filter { it.endedAt >= todayStart }

        data class Agg(var name: String, var detail: String?, var category: String, var seconds: Long = 0, var playing: Long = 0, var source: String = "", var iconPkg: String? = null)
        val byApp = LinkedHashMap<String, Agg>()
        val byCat = HashMap<String, Long>()
        val byDevice = HashMap<String, Long>()
        var todayTotal = 0L
        var todayThis = 0L
        var saved = 0L

        for (seg in today) {
            val secs = clipped(seg.startedAt, seg.endedAt, todayStart, now)
            if (secs <= 0) continue
            todayTotal += secs
            if (seg.originDevice == deviceId) todayThis += secs
            byCat[seg.category] = (byCat[seg.category] ?: 0L) + secs
            byDevice[seg.originDevice] = (byDevice[seg.originDevice] ?: 0L) + secs
            // Merge platform variants of the same app (exe:/pkg:) into one
            // row; domains stay separate sites. Official name derived at
            // snapshot time (applies retroactively to synced segments).
            val canon = Categories.canonicalForKey(seg.appKey)
            val aggKey = canon?.id ?: seg.appKey
            val a = byApp.getOrPut(aggKey) { Agg(seg.appName, seg.domain ?: seg.exe, seg.category) }
            a.name = when {
                canon != null -> canon.name
                seg.appKey.startsWith("domain:") -> Categories.prettyDomain(seg.domain ?: seg.appKey.removePrefix("domain:"))
                seg.appKey.startsWith("exe:") -> seg.exe?.let { Categories.exePrettyName(it) } ?: seg.appName
                else -> seg.appName
            }
            a.category = seg.category
            if (a.iconPkg == null && seg.appKey.startsWith("pkg:")) a.iconPkg = seg.appKey.removePrefix("pkg:")
            if (a.detail == null) a.detail = seg.domain ?: seg.exe
            if (a.source.isEmpty()) a.source = Categories.sourceForKey(seg.appKey)
            a.seconds += secs
            if (seg.kind == "playing") a.playing += secs
        }
        saved = (byCat["learning"] ?: 0L) + (byCat["work"] ?: 0L)

        val byAppArr = JSONArray()
        val sortedApps = byApp.entries.sortedByDescending { it.value.seconds }
        for ((key, a) in sortedApps) {
            byAppArr.put(JSONObject().apply {
                put("key", key); put("name", a.name)
                if (a.detail != null) put("detail", a.detail)
                put("category", a.category); put("seconds", a.seconds); put("playingSeconds", a.playing)
                put("icon", Categories.iconFor(key, a.name)); put("color", Categories.colorForKey(key)); put("source", a.source)
                a.iconPkg?.let { pkg ->
                    val uri = iconDataUri(ctx, pkg)
                    if (uri != null) put("iconData", uri)
                }
            })
        }

        val byCatArr = JSONArray()
        for ((c, secs) in byCat) byCatArr.put(JSONObject().apply { put("category", c); put("seconds", secs) })

        val peers = db.peers()
        fun deviceName(id: String): String = when {
            id == deviceId -> db.deviceName()
            else -> peers.firstOrNull { it.id == id }?.name ?: "جهاز آخر"
        }
        val byDevArr = JSONArray()
        for ((id, secs) in byDevice) byDevArr.put(JSONObject().apply { put("deviceId", id); put("name", deviceName(id)); put("seconds", secs) })

        val weekArr = JSONArray()
        for (i in 0..6) {
            val from = weekStart + i * 86_400_000L
            var secs = 0L
            for (seg in segments) secs += clipped(seg.startedAt, seg.endedAt, from, from + 86_400_000L)
            weekArr.put(JSONObject().apply { put("dayStart", from); put("seconds", secs) })
        }

        // Heatmap
        val heat = Array(7) { LongArray(24) }
        val cal = Calendar.getInstance()
        for (seg in segments) {
            var t = maxOf(seg.startedAt, weekStart)
            val end = minOf(seg.endedAt, now)
            while (t < end) {
                cal.timeInMillis = t
                val intoHour = (cal.get(Calendar.MINUTE) * 60 + cal.get(Calendar.SECOND)).toLong()
                val toEnd = if (intoHour == 0L) 3600L else 3600L - intoHour
                val chunkEnd = minOf(t + toEnd * 1000, end)
                val secs = maxOf(0L, (chunkEnd - t) / 1000)
                val dayIdx = ((startOfDay(t) - weekStart) / 86_400_000L).coerceIn(0, 6).toInt()
                heat[dayIdx][cal.get(Calendar.HOUR_OF_DAY)] += secs
                t = chunkEnd
            }
        }
        val heatArr = JSONArray()
        for (d in 0..6) for (h in 0..23) {
            heatArr.put(JSONObject().apply { put("day", d); put("hour", h); put("seconds", heat[d][h]) })
        }

        fun groupSecs(pred: (Seg) -> Boolean): Long {
            var s = 0L
            for (seg in today) if (pred(seg)) s += clipped(seg.startedAt, seg.endedAt, todayStart, now)
            return s
        }
        val groupsArr = JSONArray().apply {
            put(JSONObject().apply {
                put("id", "youtube-everywhere"); put("name", "YouTube — في كل مكان")
                put("memberLabels", JSONArray().apply { put("youtube.com"); put("YouTube (Android)"); put("YouTube (PC)") })
                put("secondsToday", groupSecs { it.appKey.contains("youtube") || (it.domain?.contains("youtube") == true) || (it.domain?.contains("youtu.be") == true) })
            })
            put(JSONObject().apply {
                put("id", "social-all"); put("name", "التواصل الاجتماعي")
                put("memberLabels", JSONArray().apply { put("WhatsApp"); put("Instagram"); put("Telegram"); put("X / Facebook") })
                put("secondsToday", groupSecs { it.category == "social" })
            })
            put(JSONObject().apply {
                put("id", "entertainment-all"); put("name", "الترفيه كله")
                put("memberLabels", JSONArray().apply { put("YouTube"); put("Netflix"); put("Twitch"); put("Spotify"); put("TikTok") })
                put("secondsToday", groupSecs { it.category == "entertainment" })
            })
        }

        val lastPeerSync = peers.map { it.lastSync }.maxOrNull()?.takeIf { it > 0 }
        val devicesArr = JSONArray().apply {
            put(JSONObject().apply {
                put("id", deviceId); put("name", db.deviceName()); put("kind", "android"); put("online", true)
                if (lastPeerSync != null) put("lastSyncAt", lastPeerSync)
                put("detail", "هذا الجهاز")
            })
            for (p in peers) {
                val online = now - p.lastSeen < 180_000 || now - p.lastSync < 300_000
                put(JSONObject().apply {
                    put("id", p.id); put("name", p.name); put("kind", p.kind); put("online", online)
                    if (p.lastSync > 0) put("lastSyncAt", p.lastSync)
                    put("detail", "${p.ip}:${p.port}")
                })
            }
        }

        val discoveredArr = JSONArray()
        for (f in DiscoveryCache.found) {
            if (now - f.seenAt < 180_000 && f.id != deviceId) {
                discoveredArr.put(JSONObject().apply {
                    put("id", f.id); put("name", f.name); put("ip", f.ip); put("port", f.port); put("kind", f.kind)
                })
            }
        }

        // Known apps/sites: segment keys + ignored table + launcher apps,
        // grouped by canonical app identity (exe+pkg variants merge into one
        // entry). IP/localhost domains stay out of this list.
        data class KG(var name: String, var category: String, val keys: MutableList<String> = mutableListOf(), var iconPkg: String? = null)
        val groups = LinkedHashMap<String, KG>()
        fun addKnown(k: String, storedName: String, c: String) {
            if (k.startsWith("domain:")) {
                val dom = k.removePrefix("domain:")
                val isIp = dom == "localhost" ||
                    (dom.split('.').size == 4 && dom.split('.').all { it.isNotEmpty() && it.all(Char::isDigit) })
                if (isIp) return
                val g = groups.getOrPut(k) { KG(Categories.prettyDomain(dom), c) }
                if (g.category.isEmpty()) g.category = c
                if (!g.keys.contains(k)) g.keys.add(k)
                return
            }
            val canon = Categories.canonicalForKey(k)
            val gid = canon?.id ?: k
            val displayName = when {
                canon != null -> canon.name
                k.startsWith("exe:") -> Categories.exePrettyName(k.removePrefix("exe:"))
                else -> storedName
            }
            val g = groups.getOrPut(gid) { KG(displayName, c) }
            if (g.category.isEmpty()) g.category = c
            if (!g.keys.contains(k)) g.keys.add(k)
            if (g.iconPkg == null && k.startsWith("pkg:")) g.iconPkg = k.removePrefix("pkg:")
        }
        for ((k, n, c) in db.distinctApps()) addKnown(k, n, c)
        for ((k, n, c) in db.knownIgnored()) addKnown(k, n, c)
        try {
            val intent = Intent(Intent.ACTION_MAIN).addCategory(Intent.CATEGORY_LAUNCHER)
            val resolved = ctx.packageManager.queryIntentActivities(intent, 0)
            for (ri in resolved) {
                val pkg = ri.activityInfo.packageName
                val name = try { ri.loadLabel(ctx.packageManager).toString() } catch (e: Exception) { pkg.substringAfterLast('.') }
                addKnown("pkg:$pkg", name, Categories.categoryForPackage(pkg))
            }
        } catch (e: Exception) { }
        val knownArr = JSONArray()
        for ((gid, g) in groups.entries.sortedBy { it.key }) {
            val isIgnored = g.keys.all { k ->
                ignored.contains(k) || (!allowed.contains(k) && !allowed.contains(gid) && defaultIgnoredKey(k))
            }
            knownArr.put(JSONObject().apply {
                put("key", gid); put("name", g.name); put("category", if (g.category.isEmpty()) "other" else g.category); put("ignored", isIgnored)
                put("icon", Categories.iconFor(gid, g.name)); put("color", Categories.colorForKey(gid))
                g.iconPkg?.let { pkg ->
                    val uri = iconDataUri(ctx, pkg)
                    if (uri != null) put("iconData", uri)
                }
            })
        }

        val goalsArr = JSONArray()
        for ((cat, minutes) in db.goals()) {
            val used = (byCat[cat] ?: 0L)
            goalsArr.put(JSONObject().apply {
                put("category", cat); put("minutes", minutes); put("usedMinutes", (used + 59) / 60)
            })
        }

        val cooldownsArr = JSONArray()
        for (c in db.activeCooldowns()) {
            cooldownsArr.put(JSONObject().apply {
                put("id", c.id); put("label", c.label); put("targetKey", c.targetKey); put("until", c.until); put("origin", c.origin)
            })
        }

        val liveObj = TrackerService.liveNow?.let { l ->
            JSONObject().apply {
                put("key", l.key); put("name", l.name)
                if (l.detail != null) put("detail", l.detail)
                put("kind", l.kind); put("startedAt", l.startedAt); put("category", l.category)
                put("icon", l.icon); put("color", l.color); put("deviceName", l.deviceName); put("deviceKind", "android")
                if (l.key.startsWith("pkg:")) {
                    val uri = iconDataUri(ctx, l.key.removePrefix("pkg:"))
                    if (uri != null) put("iconData", uri)
                }
            }
        }

        val focusUntil = db.getSetting("focus_until")?.toLongOrNull()?.takeIf { it > now }

        return JSONObject().apply {
            put("platform", "android")
            put("device", JSONObject().apply {
                put("id", deviceId); put("name", db.deviceName()); put("kind", "android"); put("online", true)
                if (lastPeerSync != null) put("lastSyncAt", lastPeerSync)
            })
            put("permissions", JSONObject().apply { put("usageAccess", Permissions.hasUsageAccess(ctx)) })
            put("pairingCode", db.pairingCode())
            if (liveObj != null) put("live", liveObj) else put("live", JSONObject.NULL)
            put("todayTotalSec", todayTotal)
            put("todayThisDeviceSec", todayThis)
            put("savedTodaySec", saved)
            put("byApp", byAppArr)
            put("knownApps", knownArr)
            put("byCategory", byCatArr)
            put("byDevice", byDevArr)
            put("week", weekArr)
            put("heatmap", heatArr)
            put("cooldowns", cooldownsArr)
            put("devices", devicesArr)
            put("discovered", discoveredArr)
            put("groups", groupsArr)
            put("goals", goalsArr)
            put("ignoredKeys", JSONArray(ignored.toList()))
            put("settings", JSONObject().apply {
                put("idleSec", db.idleThresholdSec()); put("storeTitles", true)
                put("retentionDays", db.retentionDays())
                put("strictness", db.getSetting("strictness") ?: "gentle")
            })
            if (focusUntil != null) put("focusUntil", focusUntil) else put("focusUntil", JSONObject.NULL)
        }
    }
}
