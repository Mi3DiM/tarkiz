package app.tarkiz

import android.content.Context
import android.content.pm.PackageManager
import java.util.Locale

/** Mirrors apps/desktop/src-tauri/src/categories.rs on Windows. */
object Categories {

    data class Canon(val id: String, val name: String, val exes: List<String>, val pkgs: List<String>)

    val CANONICAL: List<Canon> = listOf(
        Canon("app:chrome", "Google Chrome", listOf("chrome.exe"), listOf("com.android.chrome")),
        Canon("app:edge", "Microsoft Edge", listOf("msedge.exe"), listOf("com.microsoft.edge")),
        Canon("app:firefox", "Mozilla Firefox", listOf("firefox.exe"), listOf("org.mozilla.firefox")),
        Canon("app:whatsapp", "WhatsApp", listOf("whatsapp.exe", "whatsapp.root.exe"), listOf("com.whatsapp", "com.whatsapp.w4b")),
        Canon("app:telegram", "Telegram", listOf("telegram.exe"), listOf("org.telegram.messenger")),
        Canon("app:spotify", "Spotify", listOf("spotify.exe"), listOf("com.spotify.music")),
        Canon("app:discord", "Discord", listOf("discord.exe"), listOf("com.discord")),
        Canon("app:vscode", "VS Code", listOf("code.exe"), emptyList()),
        Canon("app:youtube", "YouTube", listOf("youtube.exe"), listOf("com.google.android.youtube")),
    )

    fun canonicalForKey(key: String): Canon? {
        if (key.startsWith("exe:")) {
            val e = key.removePrefix("exe:").lowercase()
            return CANONICAL.firstOrNull { e in it.exes }
        }
        if (key.startsWith("pkg:")) {
            val p = key.removePrefix("pkg:").lowercase()
            return CANONICAL.firstOrNull { p in it.pkgs }
        }
        return null
    }

    fun canonicalById(id: String): Canon? = CANONICAL.firstOrNull { it.id == id }

    fun variantKeys(c: Canon): List<String> =
        c.exes.map { "exe:$it" } + c.pkgs.map { "pkg:$it" }

    fun prettyDomain(domain: String): String {
        val d = domain.lowercase()
        return when {
            d.contains("youtube") || d.contains("youtu.be") -> "YouTube"
            d.contains("github") -> "GitHub"
            d.contains("facebook") -> "Facebook"
            d.contains("instagram") -> "Instagram"
            d.contains("netflix") -> "Netflix"
            d.contains("wikipedia") -> "Wikipedia"
            else -> {
                val host = d.removePrefix("www.")
                val first = host.split('.').firstOrNull().orEmpty()
                first.replaceFirstChar { it.uppercase() }
            }
        }
    }

    fun categoryForPackage(pkg: String): String {
        val p = pkg.lowercase(Locale.ROOT)
        return when {
            p.contains("youtube") || p.contains("netflix") || p.contains("spotify") ||
                p.contains("twitch") || p.contains("musically") || p.contains("vimeo") -> "entertainment"
            p.contains("duolingo") || p.contains("khanacademy") || p.contains("coursera") ||
                p.contains("udemy") || p.contains("wikipedia") -> "learning"
            p.contains("whatsapp") || p.contains("telegram") || p.contains("instagram") ||
                p.contains("facebook") || p.contains("twitter") || p == "com.x.android" ||
                p.contains("reddit") || p.contains("discord") || p.contains("signal") -> "social"
            p.contains("gmail") || p.contains("outlook") || p.contains("linkedin") ||
                p.contains("slack") || p.contains("notion") || p.contains("telegram") -> "work"
            p.contains("chrome") || p.contains("firefox") || p.contains("browser") ||
                p.contains("samsung.android.app") -> "other"
            else -> "other"
        }
    }

    fun categoryForDomain(domain: String): String {
        val d = domain.lowercase(Locale.ROOT)
        return when {
            d.contains("youtube") || d.contains("youtu.be") || d.contains("netflix") ||
                d.contains("twitch") || d.contains("tiktok") || d.contains("vimeo") || d.contains("spotify") -> "entertainment"
            d.contains("github") || d.contains("stackoverflow") || d.contains("wikipedia") ||
                d.contains("khanacademy") || d.contains("coursera") || d.contains("udemy") -> "learning"
            d.contains("mail.google") || d.contains("docs.google") || d.contains("linkedin") || d.contains("notion") -> "work"
            d.contains("facebook") || d.contains("instagram") || d.contains("x.com") || d.contains("reddit") -> "social"
            else -> "other"
        }
    }

    /** Prayer/Adhan apps, timers, file managers and system UI are never tracked by default. */
    fun isDefaultIgnored(pkg: String): Boolean {
        val p = pkg.lowercase(Locale.ROOT)
        if (p == "app.tarkiz") return true
        if (p == "android" || p.startsWith("com.android.systemui") ||
            p.startsWith("com.google.android.inputmethod") || p.startsWith("com.android.inputmethod") ||
            p.contains("keyguard") || p.contains("permissioncontroller")
        ) return true
        val needles = listOf(
            "adhan", "adan", "athaan", "muezzin", "prayer", "salah", "muslimpro", "athkar",
            "timer", "countdown", "stopwatch", "alarmclock", "clock", "calculator",
            "fileexplorer", "fileexplorer", "documentsui", "filemanager", "miui.fileexplorer",
            "launcher", "home", "inputmethod", "systemui",
            // Settings / security center / package installer: secondary system utilities
            "securitycenter", "packageinstaller"
        )
        if (p == "com.android.settings" || p.startsWith("com.miui.securitycenter")) return true
        return needles.any { p.contains(it) }
    }

    private val labelCache = HashMap<String, String>()

    @Synchronized
    /** Windows exe names (from segments synced from the desktop) that are never tracked. Mirrors categories.rs. */
    fun isDefaultIgnoredExe(exeLower: String): Boolean {
        val needles = listOf(
            "tarkiz", "adhan", "adan.exe", "athaan", "muezzin", "prayer", "salah", "muslimpro",
            "timer", "countdown", "explorer.exe", "searchhost", "searchapp",
            "startmenuexperiencehost", "shellexperiencehost", "textinputhost", "lockapp",
            "applicationframehost", "runtimebroker", "dwm.exe", "csrss", "fontdrvhost",
            "sihost", "taskhostw", "winlogon", "userinit", "ctfmon", "smartscreen",
            "securityhealth", "widgetservice", "widgets.exe",
            "pickerhost", "systemsettings", "control.exe", "taskmgr", "regedit", "mmc.exe",
            "msiexec", "trustedinstaller", "setup.exe", "install.exe", "consent.exe",
            "credentialuibroker", "dllhost.exe", "wmiprvse",
        )
        return needles.any { exeLower.contains(it) }
    }

    /** Official display name for a Windows exe (mirrors categories.rs) — applied at snapshot time to synced segments. */
    fun exePrettyName(exe: String): String {
        val lower = exe.lowercase()
        if (lower.contains("opencode")) return "OpenCode"
        if (lower.contains("whatsapp")) return "WhatsApp"
        return when (lower) {
            "chrome.exe" -> "Google Chrome"
            "doit.exe" -> "DoIt"
            "msedge.exe" -> "Microsoft Edge"
            "firefox.exe" -> "Firefox"
            "brave.exe" -> "Brave"
            "code.exe" -> "VS Code"
            "devenv.exe" -> "Visual Studio"
            "winword.exe" -> "Word"
            "excel.exe" -> "Excel"
            "powerpnt.exe" -> "PowerPoint"
            "outlook.exe" -> "Outlook"
            "spotify.exe" -> "Spotify"
            "vlc.exe" -> "VLC"
            "discord.exe" -> "Discord"
            "telegram.exe" -> "Telegram"
            "notion.exe" -> "Notion"
            "obsidian.exe" -> "Obsidian"
            else -> {
                var stem = lower.removeSuffix(".exe")
                if (stem.endsWith(".root")) stem = stem.dropLast(5)
                if (stem.endsWith("-desktop")) stem = stem.dropLast(8)
                stem.replaceFirstChar { it.uppercase() }
            }
        }
    }

    fun prettyName(ctx: Context, pkg: String): String {
        labelCache[pkg]?.let { return it }
        val name = try {
            val pm = ctx.packageManager
            val info = pm.getApplicationInfo(pkg, 0)
            pm.getApplicationLabel(info).toString()
        } catch (e: Exception) {
            pkg.substringAfterLast('.').replaceFirstChar { it.uppercase() }
        }
        labelCache[pkg] = name
        return name
    }

    fun iconFor(key: String, name: String): String {
        if (key.startsWith("pkg:") && key.contains("youtube")) return "YT"
        if (key.startsWith("domain:youtube")) return "YT"
        if (key.startsWith("domain:github")) return "GH"
        if (key.startsWith("domain:facebook")) return "FB"
        if (key.startsWith("domain:instagram")) return "IG"
        val cleaned = name.filter { it.isLetterOrDigit() || it.isWhitespace() }.trim()
        val parts = cleaned.split(Regex("\\s+")).filter { it.isNotEmpty() }
        return when {
            parts.isEmpty() -> "•"
            parts.size == 1 -> parts[0].take(2)
            else -> parts.take(2).map { it.first() }.joinToString("")
        }
    }

    private val palette = listOf("#2e9e6b", "#3b82c4", "#e0713a", "#9b6dd6", "#c2517a", "#4a90a4", "#b7791f", "#5a7d4f")

    fun colorForKey(key: String): String {
        var h = 0
        for (c in key) h = h * 31 + c.code
        return palette[((h % palette.size) + palette.size) % palette.size]
    }

    fun sourceForKey(key: String): String = when {
        key.startsWith("domain:") -> "extension"
        key.startsWith("pkg:") -> "android"
        else -> "desktop"
    }
}
