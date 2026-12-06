package io.github.taegyu11.hidway.core

import org.json.JSONObject

/** One line of `hidway serve --json` output. */
sealed class CoreEvent {
    data class Start(val version: String, val port: Int, val scale: Double) : CoreEvent()
    data class Listening(val addr: String) : CoreEvent()
    data class Device(val path: String, val name: String, val kind: String, val state: String, val detail: String) : CoreEvent()
    data class Attached(val peer: String) : CoreEvent()
    object Detached : CoreEvent()
    data class Leds(val num: Boolean, val caps: Boolean, val scroll: Boolean) : CoreEvent()
    data class Waiting(val detail: String) : CoreEvent()
    data class Error(val message: String) : CoreEvent()
    /** Not JSON (for example a panic message): kept as text for the log. */
    data class Text(val line: String) : CoreEvent()

    companion object {
        fun parse(line: String): CoreEvent? {
            val t = line.trim()
            if (t.isEmpty()) return null
            if (!t.startsWith("{")) return Text(t)
            val o = try { JSONObject(t) } catch (e: Exception) { return Text(t) }
            return when (o.optString("ev")) {
                "start" -> Start(o.optString("version"), o.optInt("port"), o.optDouble("scale", 1.0))
                "listening" -> Listening(o.optString("addr"))
                "device" -> Device(o.optString("path"), o.optString("name"), o.optString("kind"), o.optString("state"), o.optString("detail"))
                "attached" -> Attached(o.optString("peer"))
                "detached" -> Detached
                "leds" -> Leds(o.optBoolean("num"), o.optBoolean("caps"), o.optBoolean("scroll"))
                "waiting" -> Waiting(o.optString("detail"))
                "error" -> Error(o.optString("message"))
                else -> Text(t)
            }
        }
    }
}

/** One line of `hidway list --json`. */
data class ListedDevice(val path: String, val name: String, val kind: String, val bluetooth: Boolean) {
    companion object {
        fun parse(line: String): ListedDevice? {
            val t = line.trim()
            if (!t.startsWith("{")) return null
            return try {
                val o = JSONObject(t)
                ListedDevice(o.optString("path"), o.optString("name"), o.optString("kind"), o.optBoolean("bluetooth"))
            } catch (e: Exception) {
                null
            }
        }
    }
}
