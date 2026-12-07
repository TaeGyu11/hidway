package io.github.taegyu11.hidway.core

import org.json.JSONObject

/** User settings. Stored as JSON by [SettingsStore]; unknown or bad values fall back to defaults. */
data class Settings(
    val port: Int = 3240,
    /** Take the Bluetooth devices exclusively so the tablet itself ignores their input. */
    val grab: Boolean = true,
    /** Mouse sensitivity matching: PC mouse DPI and Bluetooth mouse DPI (0 = not used). */
    val pcDpi: Int = 0,
    val btDpi: Int = 0,
    /** Extra multiplier on top of the DPI ratio (or the whole multiplier without DPIs). */
    val fineTune: Double = 1.0,
    /** "system", "light" or "dark". */
    val theme: String = "system",
) {
    val usesDpi: Boolean get() = pcDpi > 0 && btDpi > 0

    /** Same formula as the core's `Translator::scale_for`. */
    val scale: Double get() = if (usesDpi) pcDpi.toDouble() / btDpi * fineTune else fineTune

    /** Returns a message per invalid field, empty when valid. */
    fun validate(): List<String> = buildList {
        if (port !in 1..65535) add("포트는 1~65535 사이여야 합니다")
        if (pcDpi < 0 || btDpi < 0) add("DPI는 0 이상이어야 합니다")
        if ((pcDpi > 0) != (btDpi > 0)) add("PC 마우스와 블루투스 마우스 DPI를 둘 다 입력하거나 둘 다 비워 두세요")
        if (pcDpi > 50000 || btDpi > 50000) add("DPI 값이 너무 큽니다")
        if (!(fineTune > 0.05 && fineTune <= 20.0)) add("미세 조정 배율은 0.05보다 크고 20 이하여야 합니다")
        if (theme !in setOf("system", "light", "dark")) add("알 수 없는 테마입니다")
    }

    /** Arguments for `hidway serve`. */
    fun serveArgs(): List<String> = buildList {
        add("serve"); add("--json"); add("--wait")
        add("--port"); add(port.toString())
        if (usesDpi) {
            add("--pc-dpi"); add(pcDpi.toString())
            add("--bt-dpi"); add(btDpi.toString())
        }
        add("--scale"); add(fineTune.toString())
        if (!grab) add("--no-grab")
    }

    fun toJson(): JSONObject = JSONObject()
        .put("port", port).put("grab", grab).put("pc_dpi", pcDpi).put("bt_dpi", btDpi)
        .put("fine_tune", fineTune).put("theme", theme).put("scale", scale)

    companion object {
        fun fromJson(o: JSONObject): Settings {
            val d = Settings()
            return Settings(
                port = o.optInt("port", d.port),
                grab = o.optBoolean("grab", d.grab),
                pcDpi = o.optInt("pc_dpi", d.pcDpi),
                btDpi = o.optInt("bt_dpi", d.btDpi),
                fineTune = o.optDouble("fine_tune", d.fineTune).let { if (it.isNaN()) d.fineTune else it },
                theme = o.optString("theme", d.theme),
            )
        }
    }
}

interface SettingsStore {
    fun load(): Settings
    fun save(s: Settings)
}
