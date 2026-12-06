package io.github.taegyu11.hidway.app

import android.webkit.JavascriptInterface
import io.github.taegyu11.hidway.core.Settings
import org.json.JSONObject

/**
 * The only door between the web UI and the app logic. Every call takes and
 * returns JSON text, like the `invoke` commands of the PC app.
 */
class Bridge(private val host: Host) {
    interface Host {
        val app: HidwayApp
        fun startRelay()
        fun stopRelay()
        fun requestShizuku()
        fun openShizuku()
        fun copy(text: String)
        fun applyTheme(dark: Boolean, background: String)
        fun isSystemDark(): Boolean
    }

    private val controller get() = host.app.controller

    @JavascriptInterface
    fun call(cmd: String, args: String): String = try {
        val a = if (args.isBlank()) JSONObject() else JSONObject(args)
        val result: Any? = when (cmd) {
            "get_status" -> controller.statusJson().put("system_dark", host.isSystemDark())
            "get_logs" -> controller.log.toJson()
            "clear_logs" -> { controller.log.clear(); null }
            "get_settings" -> controller.settings().toJson()
            "save_settings" -> {
                val next = Settings.fromJson(a.getJSONObject("settings"))
                val errors = next.validate()
                if (errors.isNotEmpty()) throw IllegalArgumentException(errors.joinToString("\n"))
                // Saving may restart the relay, which takes a moment: keep the UI thread free.
                Thread { controller.updateSettings(next) }.start()
                next.toJson()
            }
            "start" -> { host.startRelay(); null }
            "stop" -> { host.stopRelay(); null }
            "scan" -> { Thread { controller.scan() }.start(); null }
            "request_shizuku" -> { host.requestShizuku(); null }
            "open_shizuku" -> { host.openShizuku(); null }
            "copy" -> { host.copy(a.optString("text")); null }
            "theme" -> { host.applyTheme(a.optBoolean("dark"), a.optString("background")); null }
            else -> throw IllegalArgumentException("unknown command $cmd")
        }
        JSONObject().put("ok", result ?: JSONObject.NULL).toString()
    } catch (e: Exception) {
        JSONObject().put("error", e.message ?: e.toString()).toString()
    }
}
