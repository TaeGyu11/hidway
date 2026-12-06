package io.github.taegyu11.hidway.app

import android.content.Context
import io.github.taegyu11.hidway.core.Settings
import io.github.taegyu11.hidway.core.SettingsStore
import org.json.JSONObject

class PrefsStore(context: Context) : SettingsStore {
    private val prefs = context.getSharedPreferences("hidway", Context.MODE_PRIVATE)

    override fun load(): Settings = try {
        Settings.fromJson(JSONObject(prefs.getString("settings", "{}") ?: "{}"))
    } catch (e: Exception) {
        Settings()
    }

    override fun save(s: Settings) {
        prefs.edit().putString("settings", s.toJson().toString()).apply()
    }
}
