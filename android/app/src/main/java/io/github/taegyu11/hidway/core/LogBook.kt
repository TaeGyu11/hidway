package io.github.taegyu11.hidway.core

import org.json.JSONArray
import org.json.JSONObject

enum class Level { INFO, WARN, ERROR }

data class LogEntry(val time: Long, val level: Level, val message: String)

/** In-memory log shown in the UI, newest first, capped like the PC app's. */
class LogBook(private val clock: () -> Long = System::currentTimeMillis, private val capacity: Int = 500) {
    private val entries = ArrayDeque<LogEntry>()

    @Synchronized
    fun push(level: Level, message: String) {
        val last = entries.firstOrNull()
        if (last != null && last.level == level && last.message == message) return
        if (entries.size == capacity) entries.removeLast()
        entries.addFirst(LogEntry(clock(), level, message))
    }

    fun info(m: String) = push(Level.INFO, m)
    fun warn(m: String) = push(Level.WARN, m)
    fun error(m: String) = push(Level.ERROR, m)

    @Synchronized
    fun entries(): List<LogEntry> = entries.toList()

    @Synchronized
    fun count(level: Level): Int = entries.count { it.level == level }

    @Synchronized
    fun clear() = entries.clear()

    fun toJson(): JSONArray = JSONArray().also { arr ->
        entries().forEach {
            arr.put(JSONObject().put("time", it.time).put("level", it.level.name.lowercase()).put("message", it.message))
        }
    }
}
