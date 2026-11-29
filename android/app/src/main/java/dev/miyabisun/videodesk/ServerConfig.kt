package dev.miyabisun.videodesk

import android.content.Context
import java.io.File
import java.io.IOException
import java.net.URI
import java.nio.file.Files
import java.nio.file.StandardCopyOption

/**
 * Local settings persisted in `video-desk.yaml` under the app's external files directory
 * (matching home-link's human-editable YAML pattern so ADB or the Settings UI can configure it).
 */
data class ServerConfig(
    val primaryUrl: String = DEFAULT_PRIMARY_URL,
    val fallbackUrl: String = DEFAULT_FALLBACK_URL,
    val roughUpscale: String? = null,
    val cutUpscale: String? = null,
    val theme: ThemePref = ThemePref.DARK,
    val themeExplicit: Boolean = false,
    val defaultMuted: Boolean = true,
    val lastLabel: String = "default",
) {
    val candidateUrls: List<String>
        get() = listOfNotNull(normalizeUrl(primaryUrl), normalizeUrl(fallbackUrl)).distinct()

    val upscaleSelection: UpscaleSelection
        get() = UpscaleSelection(rough = roughUpscale, cut = cutUpscale)

    fun toYaml(): String = buildString {
        appendLine("# video-desk mobile settings")
        appendLine("url: ${quote(primaryUrl)}")
        appendLine("fallback_url: ${quote(fallbackUrl)}")
        roughUpscale?.let { appendLine("rough_upscale: ${quote(it)}") }
        cutUpscale?.let { appendLine("cut_upscale: ${quote(it)}") }
        appendLine("theme: ${quote(theme.key)}")
        appendLine("theme_explicit: $themeExplicit")
        appendLine("default_muted: $defaultMuted")
        appendLine("last_label: ${quote(lastLabel)}")
    }

    companion object {
        const val FILE = "video-desk.yaml"
        const val DEFAULT_PRIMARY_URL = "http://agent-hub:5018"
        const val DEFAULT_FALLBACK_URL = ""

        fun normalizeUrl(raw: String): String? {
            val trimmed = raw.trim().trimEnd('/')
            if (trimmed.isEmpty()) return null
            val withScheme = if ("://" in trimmed) trimmed else "http://$trimmed"
            val uri = runCatching { URI(withScheme) }.getOrNull() ?: return null
            val scheme = uri.scheme?.lowercase() ?: return null
            if (scheme != "http" && scheme != "https") return null
            if (uri.host.isNullOrBlank()) return null
            return withScheme
        }

        fun parse(text: String): ServerConfig {
            val map = mutableMapOf<String, String>()
            for (line in text.removePrefix("\uFEFF").lines()) {
                val stripped = Regex("\\s#.*$").replace(line, "").trim()
                if (stripped.isEmpty() || stripped.startsWith("#")) continue
                val colon = stripped.indexOf(':')
                if (colon <= 0) continue
                val key = stripped.substring(0, colon).trim()
                val value = unquote(stripped.substring(colon + 1).trim())
                map[key] = value
            }
            val themeExplicit = map["theme_explicit"]?.lowercase() == "true"
            val rawTheme = map["theme"]
            val theme = when {
                rawTheme == null -> ThemePref.DARK
                !themeExplicit && rawTheme == ThemePref.AUTO.key -> ThemePref.DARK
                else -> ThemePref.fromKey(rawTheme)
            }
            return ServerConfig(
                primaryUrl = map["url"] ?: DEFAULT_PRIMARY_URL,
                fallbackUrl = map["fallback_url"] ?: DEFAULT_FALLBACK_URL,
                roughUpscale = map["rough_upscale"]?.takeIf { it.isNotEmpty() },
                cutUpscale = map["cut_upscale"]?.takeIf { it.isNotEmpty() },
                theme = theme,
                themeExplicit = themeExplicit,
                defaultMuted = map["default_muted"]?.lowercase()?.let { it != "false" } ?: true,
                lastLabel = map["last_label"]?.takeIf { it.isNotEmpty() } ?: "default",
            )
        }

        private fun file(context: Context): File? = context.getExternalFilesDir(null)?.resolve(FILE)

        fun load(context: Context): ServerConfig {
            val f = file(context) ?: return ServerConfig()
            if (!f.isFile) return ServerConfig()
            return runCatching { parse(f.readText()) }.getOrDefault(ServerConfig())
        }

        fun save(context: Context, config: ServerConfig): Boolean {
            val target = file(context) ?: return false
            target.parentFile?.mkdirs()
            val tmp = File(target.parentFile, "${target.name}.tmp")
            return try {
                tmp.writeText(config.toYaml())
                Files.move(
                    tmp.toPath(),
                    target.toPath(),
                    StandardCopyOption.ATOMIC_MOVE,
                    StandardCopyOption.REPLACE_EXISTING,
                )
                true
            } catch (_: IOException) {
                tmp.delete()
                false
            }
        }

        private fun quote(v: String): String = "\"${v.replace("\\", "\\\\").replace("\"", "\\\"")}\""

        private fun unquote(v: String): String =
            if (v.length >= 2 && v.first() == v.last() && (v.first() == '"' || v.first() == '\'')) {
                v.substring(1, v.length - 1).replace("\\\"", "\"").replace("\\\\", "\\")
            } else {
                v
            }
    }
}
