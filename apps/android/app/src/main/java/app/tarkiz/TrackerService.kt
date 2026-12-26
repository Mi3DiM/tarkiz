package app.tarkiz

import android.app.KeyguardManager
import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.Service
import android.app.usage.UsageEvents
import android.app.usage.UsageStatsManager
import android.content.Context
import android.content.Intent
import android.content.pm.ServiceInfo
import android.os.Build
import android.os.Handler
import android.os.HandlerThread
import android.os.IBinder
import android.os.PowerManager
import java.net.ServerSocket

data class LiveInfo(
    val key: String,
    val name: String,
    val detail: String?,
    val kind: String,
    val startedAt: Long,
    val category: String,
    val icon: String,
    val color: String,
    val deviceName: String,
)

/**
 * Foreground service that polls UsageEvents every 5 seconds and turns them
 * into segments (same model as the Windows tracker). Honest scope: it knows
 * the foreground *package* and its duration — it cannot see inside apps, so
 * e.g. YouTube counts as foreground time, labelled as such in the UI.
 */
class TrackerService : Service() {

    private lateinit var db: TarkizDb
    private var bgThread: HandlerThread? = null
    private lateinit var bgHandler: Handler
    private var serverSocket: ServerSocket? = null
    private var lastLoggedFg: String? = null

    private var currKey: String? = null
    private var currName: String = ""
    private var currCategory: String = "other"
    private var currStarted: Long = 0
    private var lastTickAt: Long = System.currentTimeMillis()

    private val tickRunnable = object : Runnable {
        override fun run() {
            try { tick() } catch (e: Exception) {
                android.util.Log.w("TarkizTracker", "tick failed", e)
            }
            bgHandler.postDelayed(this, 5000)
        }
    }

    private val syncRunnable = object : Runnable {
        override fun run() {
            Thread { try { SyncClient.syncAll(db) } catch (e: Exception) { } }.start()
            bgHandler.postDelayed(this, 60_000)
        }
    }

    override fun onCreate() {
        super.onCreate()
        db = TarkizDb.get(this)
        bgThread = HandlerThread("tarkiz-tracker").apply { start() }
        bgHandler = Handler(bgThread!!.looper)
        createChannel()
        val notif = buildNotification()
        if (Build.VERSION.SDK_INT >= 34) {
            startForeground(NOTIF_ID, notif, ServiceInfo.FOREGROUND_SERVICE_TYPE_SPECIAL_USE)
        } else if (Build.VERSION.SDK_INT >= 29) {
            startForeground(NOTIF_ID, notif, ServiceInfo.FOREGROUND_SERVICE_TYPE_SPECIAL_USE)
        } else {
            startForeground(NOTIF_ID, notif)
        }
        bgHandler.post(tickRunnable)
        bgHandler.postDelayed(syncRunnable, 8000)
        serverSocket = SyncClient.startServer(db) { }
    }

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        return START_STICKY
    }

    override fun onBind(intent: Intent?): IBinder? = null

    override fun onDestroy() {
        if (::bgHandler.isInitialized) {
            bgHandler.removeCallbacks(tickRunnable)
            bgHandler.removeCallbacks(syncRunnable)
        }
        bgThread?.quitSafely()
        try { serverSocket?.close() } catch (e: Exception) { }
        super.onDestroy()
    }

    private fun createChannel() {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
            val nm = getSystemService(NotificationManager::class.java)
            val ch = NotificationChannel(CHANNEL_ID, getString(R.string.tracker_channel), NotificationManager.IMPORTANCE_LOW)
            ch.description = "تركيز — تتبع استخدام التطبيقات بموافقتك"
            ch.setShowBadge(false)
            nm?.createNotificationChannel(ch)
        }
    }

    private fun buildNotification(): Notification {
        val openIntent = PendingIntent.getActivity(
            this, 0,
            Intent(this, MainActivity::class.java).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_ACTIVITY_CLEAR_TOP),
            PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE,
        )
        val builder = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
            Notification.Builder(this, CHANNEL_ID)
        } else {
            @Suppress("DEPRECATION")
            Notification.Builder(this)
        }
        return builder
            .setSmallIcon(android.R.drawable.ic_menu_compass)
            .setContentTitle(getString(R.string.tracker_notif_title))
            .setContentText(getString(R.string.tracker_notif_text))
            .setContentIntent(openIntent)
            .setOngoing(true)
            .build()
    }

    private fun flushCurrent(endedAt: Long) {
        val key = currKey ?: return
        if (endedAt > currStarted) {
            val pkg = key.removePrefix("pkg:")
            db.insertLocalSegment(
                Seg(
                    originDevice = "", originSeq = 0,
                    appKey = key, appName = currName,
                    exe = null, domain = null, title = null,
                    category = currCategory, kind = "foreground",
                    startedAt = currStarted, endedAt = endedAt,
                )
            )
            // keep pkg unused warning away
            pkg.hashCode()
        }
        currKey = null
    }

    private fun foregroundPackage(now: Long): String? {
        val usm = getSystemService(Context.USAGE_STATS_SERVICE) as? UsageStatsManager ?: return null
        val events = try { usm.queryEvents(now - 30_000, now) } catch (e: Exception) { null } ?: return null
        val ev = UsageEvents.Event()
        var fg: String? = null
        while (events.hasNextEvent()) {
            events.getNextEvent(ev)
            when (ev.eventType) {
                UsageEvents.Event.ACTIVITY_RESUMED -> fg = ev.packageName?.toString()
                UsageEvents.Event.ACTIVITY_PAUSED, UsageEvents.Event.ACTIVITY_STOPPED -> {
                    if (ev.packageName?.toString() == fg) fg = null
                }
            }
        }
        return fg
    }

    private fun tick() {
        val now = System.currentTimeMillis()
        val pm = getSystemService(Context.POWER_SERVICE) as PowerManager
        val km = getSystemService(Context.KEYGUARD_SERVICE) as KeyguardManager
        val screenOn = pm.isInteractive
        val locked = try { km.isKeyguardLocked } catch (e: Exception) { false }

        if (!Permissions.hasUsageAccess(this) || !screenOn || locked) {
            flushCurrent(lastTickAt.coerceAtMost(now))
            liveNow = null
            lastTickAt = now
            return
        }

        val pkg = foregroundPackage(now)
        if (pkg.isNullOrEmpty()) {
            flushCurrent(lastTickAt.coerceAtMost(now))
            liveNow = null
            lastTickAt = now
            return
        }

        val key = "pkg:$pkg"
        // Record secondary apps too (the snapshot layer filters them from
        // totals by default, so they can be re-enabled from the list).
        if (pkg == "app.tarkiz" || db.ignoredKeys().contains(key)) {
            flushCurrent(now)
            liveNow = null
            lastTickAt = now
            return
        }

        val name = Categories.prettyName(this, pkg)
        val category = Categories.categoryForPackage(pkg)
        if (pkg != lastLoggedFg) {
            lastLoggedFg = pkg
            android.util.Log.d("TarkizTracker", "fg=$pkg")
        }
        if (currKey != key) {
            flushCurrent(now)
            currKey = key; currName = name; currCategory = category; currStarted = now
        } else if (now - currStarted >= 30_000) {
            flushCurrent(now)
            currKey = key; currName = name; currCategory = category; currStarted = now
        }

        liveNow = LiveInfo(
            key = key, name = name, detail = pkg, kind = "foreground",
            startedAt = currStarted, category = category,
            icon = Categories.iconFor(key, name), color = Categories.colorForKey(key),
            deviceName = db.deviceName(),
        )
        lastTickAt = now
    }

    companion object {
        private const val NOTIF_ID = 1001
        private const val CHANNEL_ID = "tarkiz_tracking"

        @Volatile
        var liveNow: LiveInfo? = null

        fun start(ctx: Context) {
            try {
                val intent = Intent(ctx, TrackerService::class.java)
                if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
                    ctx.startForegroundService(intent)
                } else {
                    ctx.startService(intent)
                }
            } catch (e: Exception) {
                // Android 12+ may refuse background FGS starts; the UI will retry on open.
            }
        }
    }
}
