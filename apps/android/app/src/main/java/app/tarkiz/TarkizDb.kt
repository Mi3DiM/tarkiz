package app.tarkiz

import android.content.ContentValues
import android.content.Context
import android.database.sqlite.SQLiteDatabase
import android.database.sqlite.SQLiteOpenHelper
import android.os.Build
import org.json.JSONArray
import org.json.JSONObject
import java.util.UUID

data class Seg(
    var originDevice: String,
    var originSeq: Long,
    val appKey: String,
    val appName: String,
    val exe: String?,
    val domain: String?,
    val title: String?,
    val category: String,
    val kind: String,
    val startedAt: Long,
    val endedAt: Long,
)

data class CooldownRow(
    val id: String,
    val label: String,
    val targetKey: String,
    val until: Long,
    val origin: String,
    val cancelled: Boolean,
)

data class PeerRow(
    val id: String,
    val name: String,
    val kind: String,
    val ip: String,
    val port: Int,
    val token: String,
    val lastSeen: Long,
    val lastSync: Long,
    val lastPushedSeq: Long,
)

class TarkizDb(ctx: Context) : SQLiteOpenHelper(ctx.applicationContext, "tarkiz.db", null, 1) {

    override fun onConfigure(db: SQLiteDatabase) {
        super.onConfigure(db)
        try { setWriteAheadLoggingEnabled(true) } catch (e: Exception) { }
    }

    override fun onCreate(db: SQLiteDatabase) {
        db.execSQL(
            """CREATE TABLE segments(
                origin_device TEXT NOT NULL, origin_seq INTEGER NOT NULL,
                app_key TEXT NOT NULL, app_name TEXT NOT NULL,
                exe TEXT, domain TEXT, title TEXT,
                category TEXT NOT NULL, kind TEXT NOT NULL,
                started_at INTEGER NOT NULL, ended_at INTEGER NOT NULL,
                UNIQUE(origin_device, origin_seq))"""
        )
        db.execSQL("CREATE INDEX IF NOT EXISTS idx_segments_time ON segments(ended_at)")
        db.execSQL("CREATE TABLE settings(key TEXT PRIMARY KEY, value TEXT NOT NULL)")
        db.execSQL("CREATE TABLE ignored(app_key TEXT PRIMARY KEY, app_name TEXT, category TEXT)")
        db.execSQL("CREATE TABLE goals(category TEXT PRIMARY KEY, minutes INTEGER NOT NULL)")
        db.execSQL(
            """CREATE TABLE cooldowns(
                id TEXT PRIMARY KEY, label TEXT NOT NULL, target_key TEXT NOT NULL,
                until INTEGER NOT NULL, origin TEXT NOT NULL, cancelled INTEGER NOT NULL DEFAULT 0)"""
        )
        db.execSQL(
            """CREATE TABLE peers(
                id TEXT PRIMARY KEY, name TEXT NOT NULL, kind TEXT NOT NULL DEFAULT 'windows',
                ip TEXT NOT NULL, port INTEGER NOT NULL DEFAULT 49871, token TEXT NOT NULL,
                last_seen INTEGER NOT NULL DEFAULT 0, last_sync INTEGER NOT NULL DEFAULT 0,
                last_pushed_seq INTEGER NOT NULL DEFAULT 0)"""
        )
        db.execSQL("INSERT OR IGNORE INTO goals(category,minutes) VALUES('entertainment',60),('learning',60),('work',240),('social',60)")
    }

    override fun onUpgrade(db: SQLiteDatabase, oldVersion: Int, newVersion: Int) {}

    @Synchronized
    fun getSetting(key: String): String? {
        val db = readableDatabase
        db.rawQuery("SELECT value FROM settings WHERE key=?", arrayOf(key)).use { c ->
            return if (c.moveToFirst()) c.getString(0) else null
        }
    }

    @Synchronized
    fun setSetting(key: String, value: String) {
        val v = ContentValues().apply { put("key", key); put("value", value) }
        writableDatabase.insertWithOnConflict("settings", null, v, SQLiteDatabase.CONFLICT_REPLACE)
    }

    /** Explicitly allowed keys (user re-enabled a default-excluded app). Stored as a JSON array in settings. */
    fun allowedKeys(): Set<String> {
        val raw = getSetting("allowed_keys") ?: return emptySet()
        return try {
            val arr = JSONArray(raw)
            (0 until arr.length()).map { arr.optString(it) }.filter { it.isNotEmpty() }.toSet()
        } catch (e: Exception) {
            emptySet()
        }
    }

    @Synchronized
    fun setAllowed(key: String, allowed: Boolean) {
        val cur = allowedKeys().toMutableSet()
        if (allowed) cur.add(key) else cur.remove(key)
        setSetting("allowed_keys", JSONArray(cur.toList()).toString())
    }

    fun deviceId(): String {
        getSetting("device_id")?.let { return it }
        val id = UUID.randomUUID().toString()
        setSetting("device_id", id)
        return id
    }

    fun deviceName(): String {
        val maker = Build.MANUFACTURER?.replaceFirstChar { it.uppercase() } ?: "هاتف"
        val model = Build.MODEL ?: ""
        return "الهاتف — $maker $model".trim()
    }

    fun pairingCode(): String {
        getSetting("pairing_code")?.let { return it }
        val code = newPairingCode()
        setSetting("pairing_code", code)
        return code
    }

    fun idleThresholdSec(): Long = getSetting("idle_sec")?.toLongOrNull() ?: 90L
    fun retentionDays(): Long = getSetting("retention_days")?.toLongOrNull() ?: 90L

    @Synchronized
    fun ignoredKeys(): Set<String> {
        val out = HashSet<String>()
        readableDatabase.rawQuery("SELECT app_key FROM ignored", null).use { c ->
            while (c.moveToNext()) out.add(c.getString(0))
        }
        return out
    }

    @Synchronized
    fun knownIgnored(): List<Triple<String, String, String>> {
        val out = ArrayList<Triple<String, String, String>>()
        readableDatabase.rawQuery("SELECT app_key, app_name, category FROM ignored", null).use { c ->
            while (c.moveToNext()) out.add(Triple(c.getString(0), c.getString(1) ?: "", c.getString(2) ?: "other"))
        }
        return out
    }

    @Synchronized
    fun setIgnored(appKey: String, appName: String, category: String, ignored: Boolean) {
        val db = writableDatabase
        if (ignored) {
            val v = ContentValues().apply { put("app_key", appKey); put("app_name", appName); put("category", category) }
            db.insertWithOnConflict("ignored", null, v, SQLiteDatabase.CONFLICT_IGNORE)
        } else {
            db.delete("ignored", "app_key=?", arrayOf(appKey))
        }
    }

    @Synchronized
    fun insertLocalSegment(seg: Seg) {
        val device = deviceId()
        seg.originDevice = device
        val db = writableDatabase
        var seq = 1L
        db.rawQuery("SELECT COALESCE(MAX(origin_seq),0)+1 FROM segments WHERE origin_device=?", arrayOf(device)).use { c ->
            if (c.moveToFirst()) seq = c.getLong(0)
        }
        seg.originSeq = seq
        insertSegmentRow(db, seg)
    }

    @Synchronized
    fun insertRemoteSegments(segs: List<Seg>) {
        val db = writableDatabase
        db.beginTransaction()
        try {
            for (s in segs) insertSegmentRow(db, s)
            db.setTransactionSuccessful()
        } finally {
            db.endTransaction()
        }
    }

    private fun insertSegmentRow(db: SQLiteDatabase, s: Seg) {
        val v = ContentValues().apply {
            put("origin_device", s.originDevice); put("origin_seq", s.originSeq)
            put("app_key", s.appKey); put("app_name", s.appName)
            put("exe", s.exe); put("domain", s.domain); put("title", s.title)
            put("category", s.category); put("kind", s.kind)
            put("started_at", s.startedAt); put("ended_at", s.endedAt)
        }
        db.insertWithOnConflict("segments", null, v, SQLiteDatabase.CONFLICT_IGNORE)
    }

    fun segmentsSince(sinceMs: Long): List<Seg> {
        val out = ArrayList<Seg>()
        readableDatabase.rawQuery(
            "SELECT origin_device,origin_seq,app_key,app_name,exe,domain,title,category,kind,started_at,ended_at FROM segments WHERE ended_at>=? ORDER BY started_at",
            arrayOf(sinceMs.toString()),
        ).use { c ->
            while (c.moveToNext()) {
                out.add(Seg(c.getString(0), c.getLong(1), c.getString(2), c.getString(3),
                    if (c.isNull(4)) null else c.getString(4),
                    if (c.isNull(5)) null else c.getString(5),
                    if (c.isNull(6)) null else c.getString(6),
                    c.getString(7), c.getString(8), c.getLong(9), c.getLong(10)))
            }
        }
        return out
    }

    fun localSegmentsAfter(afterSeq: Long): List<Seg> {
        val device = deviceId()
        val out = ArrayList<Seg>()
        readableDatabase.rawQuery(
            "SELECT origin_device,origin_seq,app_key,app_name,exe,domain,title,category,kind,started_at,ended_at FROM segments WHERE origin_device=? AND origin_seq>? ORDER BY origin_seq LIMIT 2000",
            arrayOf(device, afterSeq.toString()),
        ).use { c ->
            while (c.moveToNext()) {
                out.add(Seg(c.getString(0), c.getLong(1), c.getString(2), c.getString(3),
                    if (c.isNull(4)) null else c.getString(4),
                    if (c.isNull(5)) null else c.getString(5),
                    if (c.isNull(6)) null else c.getString(6),
                    c.getString(7), c.getString(8), c.getLong(9), c.getLong(10)))
            }
        }
        return out
    }

    fun maxSeqByOrigin(): Map<String, Long> {
        val out = HashMap<String, Long>()
        readableDatabase.rawQuery("SELECT origin_device, MAX(origin_seq) FROM segments GROUP BY origin_device", null).use { c ->
            while (c.moveToNext()) out[c.getString(0)] = c.getLong(1)
        }
        return out
    }

    fun distinctApps(): List<Triple<String, String, String>> {
        val out = ArrayList<Triple<String, String, String>>()
        readableDatabase.rawQuery("SELECT app_key, MIN(app_name), MIN(category) FROM segments GROUP BY app_key ORDER BY app_key", null).use { c ->
            while (c.moveToNext()) out.add(Triple(c.getString(0), c.getString(1), c.getString(2)))
        }
        return out
    }

    @Synchronized
    fun upsertCooldown(c: CooldownRow) {
        val v = ContentValues().apply {
            put("id", c.id); put("label", c.label); put("target_key", c.targetKey)
            put("until", c.until); put("origin", c.origin); put("cancelled", if (c.cancelled) 1 else 0)
        }
        writableDatabase.insertWithOnConflict("cooldowns", null, v, SQLiteDatabase.CONFLICT_REPLACE)
    }

    @Synchronized
    fun cancelCooldown(id: String) {
        val v = ContentValues().apply { put("cancelled", 1) }
        writableDatabase.update("cooldowns", v, "id=?", arrayOf(id))
    }

    fun cooldowns(): List<CooldownRow> {
        val out = ArrayList<CooldownRow>()
        readableDatabase.rawQuery("SELECT id,label,target_key,until,origin,cancelled FROM cooldowns ORDER BY until DESC", null).use { c ->
            while (c.moveToNext()) out.add(CooldownRow(c.getString(0), c.getString(1), c.getString(2), c.getLong(3), c.getString(4), c.getInt(5) != 0))
        }
        return out
    }

    fun activeCooldowns(): List<CooldownRow> {
        val now = System.currentTimeMillis()
        return cooldowns().filter { !it.cancelled && it.until > now }
    }

    fun goals(): List<Pair<String, Long>> {
        val out = ArrayList<Pair<String, Long>>()
        readableDatabase.rawQuery("SELECT category, minutes FROM goals ORDER BY category", null).use { c ->
            while (c.moveToNext()) out.add(c.getString(0) to c.getLong(1))
        }
        return out
    }

    @Synchronized
    fun setGoal(category: String, minutes: Long) {
        val v = ContentValues().apply { put("category", category); put("minutes", minutes) }
        writableDatabase.insertWithOnConflict("goals", null, v, SQLiteDatabase.CONFLICT_REPLACE)
    }

    @Synchronized
    fun upsertPeer(p: PeerRow) {
        val db = writableDatabase
        val existing = peerById(p.id)
        val v = ContentValues().apply {
            put("id", p.id); put("name", p.name); put("kind", p.kind); put("ip", p.ip); put("port", p.port)
            put("token", p.token)
            put("last_seen", maxOf(p.lastSeen, existing?.lastSeen ?: 0))
            put("last_sync", maxOf(p.lastSync, existing?.lastSync ?: 0))
            put("last_pushed_seq", existing?.lastPushedSeq ?: p.lastPushedSeq)
        }
        db.insertWithOnConflict("peers", null, v, SQLiteDatabase.CONFLICT_REPLACE)
    }

    fun peers(): List<PeerRow> {
        val out = ArrayList<PeerRow>()
        readableDatabase.rawQuery("SELECT id,name,kind,ip,port,token,last_seen,last_sync,last_pushed_seq FROM peers ORDER BY name", null).use { c ->
            while (c.moveToNext()) out.add(PeerRow(c.getString(0), c.getString(1), c.getString(2), c.getString(3), c.getInt(4), c.getString(5), c.getLong(6), c.getLong(7), c.getLong(8)))
        }
        return out
    }

    fun peerById(id: String): PeerRow? = peers().firstOrNull { it.id == id }

    @Synchronized
    fun touchPeer(id: String, ip: String, seenMs: Long, syncMs: Long?) {
        val v = ContentValues().apply {
            put("last_seen", seenMs); put("ip", ip)
            if (syncMs != null) put("last_sync", syncMs)
        }
        writableDatabase.update("peers", v, "id=?", arrayOf(id))
    }

    @Synchronized
    fun setPeerPushedSeq(id: String, seq: Long) {
        writableDatabase.execSQL("UPDATE peers SET last_pushed_seq=MAX(last_pushed_seq,?) WHERE id=?", arrayOf(seq.toString(), id))
    }

    @Synchronized
    fun prune() {
        val cutoff = System.currentTimeMillis() - retentionDays().coerceAtLeast(1) * 86_400_000L
        val db = writableDatabase
        db.delete("segments", "ended_at<?", arrayOf(cutoff.toString()))
        db.delete("cooldowns", "until<? AND cancelled=1", arrayOf(cutoff.toString()))
    }

    companion object {
        @Volatile
        private var INSTANCE: TarkizDb? = null

        /** One helper/connection pool per process — sharing avoids cross-instance SQLite lock stalls. */
        fun get(ctx: Context): TarkizDb = INSTANCE ?: synchronized(this) {
            INSTANCE ?: TarkizDb(ctx.applicationContext).also { INSTANCE = it }
        }

        fun newPairingCode(): String {
            var n = (System.currentTimeMillis() * 2654435761L) % 1_000_000L
            if (n < 0) n = -n
            return String.format("%06d", n)
        }

        fun segToJson(s: Seg): JSONObject = JSONObject().apply {
            put("originDevice", s.originDevice); put("originSeq", s.originSeq)
            put("appKey", s.appKey); put("appName", s.appName)
            put("exe", s.exe ?: JSONObject.NULL); put("domain", s.domain ?: JSONObject.NULL); put("title", s.title ?: JSONObject.NULL)
            put("category", s.category); put("kind", s.kind)
            put("startedAt", s.startedAt); put("endedAt", s.endedAt)
        }

        fun segFromJson(o: JSONObject): Seg = Seg(
            originDevice = o.optString("originDevice"),
            originSeq = o.optLong("originSeq"),
            appKey = o.optString("appKey"),
            appName = o.optString("appName"),
            exe = if (o.isNull("exe")) null else o.optString("exe").ifEmpty { null },
            domain = if (o.isNull("domain")) null else o.optString("domain").ifEmpty { null },
            title = if (o.isNull("title")) null else o.optString("title").ifEmpty { null },
            category = o.optString("category", "other"),
            kind = o.optString("kind", "foreground"),
            startedAt = o.optLong("startedAt"),
            endedAt = o.optLong("endedAt"),
        )
    }
}
