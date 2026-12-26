package app.tarkiz

import org.json.JSONArray
import org.json.JSONObject
import java.io.BufferedReader
import java.io.InputStreamReader
import java.io.PrintWriter
import java.net.DatagramPacket
import java.net.DatagramSocket
import java.net.InetAddress
import java.net.InetSocketAddress
import java.net.ServerSocket
import java.net.Socket
import java.util.UUID

object DiscoveryCache {
    data class Found(val id: String, val name: String, val ip: String, val port: Int, val kind: String, val seenAt: Long)

    @Volatile
    var found: List<Found> = emptyList()
}

/** LAN sync protocol — mirrors apps/desktop/src-tauri/src/lan.rs (see docs/PROTOCOL.md). */
object SyncClient {
    const val SYNC_PORT = 49871
    const val DISCOVERY_PORT = 49872

    fun selfDevice(db: TarkizDb): JSONObject = JSONObject().apply {
        put("id", db.deviceId())
        put("name", db.deviceName())
        put("kind", "android")
        put("listenPort", SYNC_PORT)
    }

    fun cooldownsToJson(rows: List<CooldownRow>): JSONArray {
        val a = JSONArray()
        for (c in rows) {
            a.put(JSONObject().apply {
                put("id", c.id); put("label", c.label); put("targetKey", c.targetKey)
                put("until", c.until); put("origin", c.origin); put("cancelled", c.cancelled)
            })
        }
        return a
    }

    fun parseCooldowns(a: JSONArray?): List<CooldownRow> {
        if (a == null) return emptyList()
        val out = ArrayList<CooldownRow>()
        for (i in 0 until a.length()) {
            val o = a.optJSONObject(i) ?: continue
            val id = o.optString("id")
            if (id.isEmpty()) continue
            out.add(CooldownRow(id, o.optString("label"), o.optString("targetKey"), o.optLong("until"), o.optString("origin"), o.optBoolean("cancelled")))
        }
        return out
    }

    // ------------------------------------------------------------------
    // Discovery (UDP broadcast)
    // ------------------------------------------------------------------

    fun discover(db: TarkizDb): List<DiscoveryCache.Found> {
        val found = LinkedHashMap<String, DiscoveryCache.Found>()
        var socket: DatagramSocket? = null
        try {
            socket = DatagramSocket()
            socket.broadcast = true
            socket.soTimeout = 4000
            val msg = JSONObject().apply { put("type", "discover") }.toString().toByteArray()
            val packet = DatagramPacket(msg, msg.size, InetAddress.getByName("255.255.255.255"), DISCOVERY_PORT)
            socket.send(packet)
            val deadline = System.currentTimeMillis() + 3500
            val buf = ByteArray(2048)
            while (System.currentTimeMillis() < deadline) {
                val p = DatagramPacket(buf, buf.size)
                try {
                    socket.receive(p)
                } catch (e: Exception) {
                    break
                }
                val text = String(p.data, 0, p.length)
                val o = try { JSONObject(text) } catch (e: Exception) { continue }
                if (o.optString("type") != "announce") continue
                val id = o.optString("id")
                if (id.isEmpty() || id == db.deviceId()) continue
                found[id] = DiscoveryCache.Found(
                    id = id,
                    name = o.optString("name", "جهاز"),
                    ip = p.address.hostAddress ?: "",
                    port = o.optInt("listenPort", SYNC_PORT),
                    kind = o.optString("kind", "windows"),
                    seenAt = System.currentTimeMillis(),
                )
            }
        } catch (e: Exception) {
            // discovery is best-effort; manual IP pairing still works
        } finally {
            socket?.close()
        }
        val prev = DiscoveryCache.found.filter { System.currentTimeMillis() - it.seenAt < 180_000 }
        val merged = (prev + found.values).associateBy { it.id }.values.toList()
        DiscoveryCache.found = merged
        return merged
    }

    // ------------------------------------------------------------------
    // Outbound sync
    // ------------------------------------------------------------------

    data class PairOutcome(val ok: Boolean, val message: String)

    fun requestPair(db: TarkizDb, ipInput: String, code: String): PairOutcome {
        return try {
            var ip = ipInput.trim()
            var port = SYNC_PORT
            if (ip.contains(":")) {
                val parts = ip.split(":")
                val maybePort = parts.last().toIntOrNull()
                if (maybePort != null) {
                    port = maybePort
                    ip = parts.dropLast(1).joinToString(":")
                }
            }
            if (ip.isEmpty()) {
                val discovered = discover(db)
                val first = discovered.firstOrNull()
                    ?: return PairOutcome(false, "لا أجهزة مكتشفة على الشبكة — أدخل عنوان الجهاز يدوياً")
                ip = first.ip; port = first.port
            }
            val socket = Socket()
            socket.connect(InetSocketAddress(ip, port), 6000)
            socket.soTimeout = 8000
            val reader = BufferedReader(InputStreamReader(socket.getInputStream()))
            val writer = PrintWriter(socket.getOutputStream(), true)
            val req = JSONObject().apply {
                put("type", "pair_request"); put("code", code.trim()); put("device", selfDevice(db))
            }
            writer.println(req.toString()); writer.flush()
            val line = reader.readLine() ?: return PairOutcome(false, "لا رد من الجهاز")
            socket.close()
            val resp = JSONObject(line)
            if (resp.optString("type") != "paired") {
                return PairOutcome(false, resp.optString("message", "فشل الاقتران"))
            }
            val dev = resp.optJSONObject("device") ?: JSONObject()
            val peer = PeerRow(
                id = dev.optString("id"), name = dev.optString("name", "جهاز"),
                kind = dev.optString("kind", "windows"), ip = ip,
                port = dev.optInt("listenPort", port), token = resp.optString("token"),
                lastSeen = System.currentTimeMillis(), lastSync = System.currentTimeMillis(), lastPushedSeq = 0,
            )
            if (peer.id.isEmpty() || peer.token.isEmpty()) return PairOutcome(false, "رد غير صالح من الجهاز الآخر")
            db.upsertPeer(peer)
            try { syncOne(db, peer) } catch (e: Exception) { /* initial sync retries periodically */ }
            PairOutcome(true, "تم الاقتران بـ ${peer.name}")
        } catch (e: Exception) {
            PairOutcome(false, "تعذر الاتصال: ${e.message ?: "خطأ شبكة"}")
        }
    }

    fun syncAll(db: TarkizDb) {
        try { discover(db) } catch (e: Exception) { }
        for (peer in db.peers()) {
            try {
                syncOne(db, peer)
            } catch (e: Exception) {
                // peer offline — will retry next cycle
            }
        }
    }

    fun syncOne(db: TarkizDb, peer: PeerRow) {
        val socket = Socket()
        socket.connect(InetSocketAddress(peer.ip, peer.port), 6000)
        socket.soTimeout = 10000
        try {
            val reader = BufferedReader(InputStreamReader(socket.getInputStream()))
            val writer = PrintWriter(socket.getOutputStream(), true)

            val segsJson = JSONArray()
            for (s in db.localSegmentsAfter(peer.lastPushedSeq)) segsJson.put(TarkizDb.segToJson(s))
            val push = JSONObject().apply {
                put("type", "sync_push"); put("token", peer.token); put("device", selfDevice(db))
                put("segments", segsJson); put("cooldowns", cooldownsToJson(db.cooldowns()))
            }
            writer.println(push.toString()); writer.flush()
            val ackLine = reader.readLine() ?: throw RuntimeException("لا رد")
            val ack = JSONObject(ackLine)
            if (ack.optString("type") == "error") throw RuntimeException(ack.optString("message", "خطأ مزامنة"))
            db.setPeerPushedSeq(peer.id, ack.optLong("maxSeq", peer.lastPushedSeq))

            val cursors = JSONObject()
            for ((k, v) in db.maxSeqByOrigin()) cursors.put(k, v)
            val pull = JSONObject().apply {
                put("type", "sync_pull"); put("token", peer.token); put("device", selfDevice(db)); put("cursors", cursors)
            }
            writer.println(pull.toString()); writer.flush()
            val dataLine = reader.readLine() ?: throw RuntimeException("لا رد")
            val data = JSONObject(dataLine)
            if (data.optString("type") == "error") throw RuntimeException(data.optString("message", "خطأ مزامنة"))
            val arr = data.optJSONArray("segments")
            if (arr != null) {
                val segs = ArrayList<Seg>()
                for (i in 0 until arr.length()) {
                    val o = arr.optJSONObject(i) ?: continue
                    segs.add(TarkizDb.segFromJson(o))
                }
                db.insertRemoteSegments(segs)
            }
            for (c in parseCooldowns(data.optJSONArray("cooldowns"))) db.upsertCooldown(c)
            db.touchPeer(peer.id, peer.ip, System.currentTimeMillis(), System.currentTimeMillis())
        } finally {
            try { socket.close() } catch (e: Exception) { }
        }
    }

    // ------------------------------------------------------------------
    // Inbound server handling (desktop initiates pairing/sync to phone)
    // ------------------------------------------------------------------

    fun handleMessage(db: TarkizDb, req: JSONObject, peerIp: String): JSONObject {
        val type = req.optString("type")
        val device = req.optJSONObject("device") ?: JSONObject()
        val deviceId = device.optString("id")
        val now = System.currentTimeMillis()
        return when (type) {
            "pair_request" -> {
                val code = req.optString("code")
                if (code.isEmpty() || code != db.pairingCode() || deviceId.isEmpty()) {
                    JSONObject().apply { put("type", "error"); put("message", "invalid pairing code") }
                } else {
                    val token = UUID.randomUUID().toString()
                    db.upsertPeer(PeerRow(
                        id = deviceId, name = device.optString("name", "جهاز"),
                        kind = device.optString("kind", "windows"), ip = peerIp,
                        port = device.optInt("listenPort", SYNC_PORT), token = token,
                        lastSeen = now, lastSync = now, lastPushedSeq = 0,
                    ))
                    JSONObject().apply { put("type", "paired"); put("token", token); put("device", selfDevice(db)) }
                }
            }
            "ping" -> {
                if (!authorized(db, deviceId, req)) err("unauthorized")
                else {
                    db.touchPeer(deviceId, peerIp, now, null)
                    JSONObject().apply { put("type", "pong"); put("device", selfDevice(db)) }
                }
            }
            "sync_push" -> {
                if (!authorized(db, deviceId, req)) err("unauthorized")
                else {
                    var maxSeq = 0L
                    val arr = req.optJSONArray("segments")
                    if (arr != null) {
                        val segs = ArrayList<Seg>()
                        for (i in 0 until arr.length()) {
                            val o = arr.optJSONObject(i) ?: continue
                            val s = TarkizDb.segFromJson(o)
                            maxSeq = maxOf(maxSeq, s.originSeq)
                            segs.add(s)
                        }
                        db.insertRemoteSegments(segs)
                    }
                    for (c in parseCooldowns(req.optJSONArray("cooldowns"))) db.upsertCooldown(c)
                    db.touchPeer(deviceId, peerIp, now, now)
                    JSONObject().apply { put("type", "push_ack"); put("maxSeq", maxSeq) }
                }
            }
            "sync_pull" -> {
                if (!authorized(db, deviceId, req)) err("unauthorized")
                else {
                    val cursorsObj = req.optJSONObject("cursors") ?: JSONObject()
                    val cutoff = now - db.retentionDays().coerceAtLeast(1) * 86_400_000L
                    val filtered = db.segmentsSince(cutoff).filter { s ->
                        s.originSeq > cursorsObj.optLong(s.originDevice, 0)
                    }.take(5000)
                    val arr = JSONArray()
                    for (s in filtered) arr.put(TarkizDb.segToJson(s))
                    db.touchPeer(deviceId, peerIp, now, now)
                    JSONObject().apply {
                        put("type", "pull_data"); put("segments", arr); put("cooldowns", cooldownsToJson(db.cooldowns()))
                    }
                }
            }
            else -> err("unknown message")
        }
    }

    private fun err(msg: String): JSONObject = JSONObject().apply { put("type", "error"); put("message", msg) }

    private fun authorized(db: TarkizDb, deviceId: String, req: JSONObject): Boolean {
        if (deviceId.isEmpty()) return false
        val token = req.optString("token")
        val peer = db.peerById(deviceId) ?: return false
        return token.isNotEmpty() && peer.token == token
    }

    fun handleClientSocket(db: TarkizDb, socket: Socket, peerIp: String) {
        try {
            val reader = BufferedReader(InputStreamReader(socket.getInputStream()))
            val writer = PrintWriter(socket.getOutputStream(), true)
            while (true) {
                val line = reader.readLine() ?: break
                if (line.isBlank()) continue
                val req = try { JSONObject(line) } catch (e: Exception) { continue }
                val resp = handleMessage(db, req, peerIp)
                writer.println(resp.toString()); writer.flush()
            }
        } catch (e: Exception) {
            // peer disconnected
        } finally {
            try { socket.close() } catch (e: Exception) { }
        }
    }

    fun startServer(db: TarkizDb, onError: (String) -> Unit): ServerSocket? {
        return try {
            val server = ServerSocket()
            server.reuseAddress = true
            server.bind(InetSocketAddress(SYNC_PORT))
            Thread {
                while (!server.isClosed) {
                    try {
                        val client = server.accept()
                        val ip = client.inetAddress?.hostAddress ?: ""
                        Thread { handleClientSocket(db, client, ip) }.start()
                    } catch (e: Exception) {
                        if (!server.isClosed) onError(e.message ?: "server error")
                    }
                }
            }.apply { isDaemon = true; start() }
            server
        } catch (e: Exception) {
            onError(e.message ?: "bind failed")
            null
        }
    }
}
