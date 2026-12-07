package io.github.taegyu11.hidway.core

import org.json.JSONArray
import org.json.JSONObject
import java.io.BufferedReader
import java.io.InputStream
import java.io.InputStreamReader
import java.util.concurrent.TimeUnit
import kotlin.concurrent.thread

/** How the app can run the core with shell rights (through Shizuku). */
enum class Privilege { NOT_INSTALLED, NOT_RUNNING, UNSUPPORTED, NO_PERMISSION, READY }

data class PrivilegeStatus(val state: Privilege, val detail: String = "")

/** A running `hidway` process. */
interface CoreProcess {
    val stdout: InputStream
    val stderr: InputStream
    fun destroy()
    fun waitFor(): Int
}

/** Everything the controller needs from Android, so that it can be tested on a plain JVM. */
interface Platform {
    fun privilege(): PrivilegeStatus
    /** Starts `hidway <args>` with shell rights. Throws with a readable message on failure. */
    fun launch(args: List<String>): CoreProcess
    fun network(): NetworkInfo
}

enum class ServerState { STOPPED, STARTING, RUNNING, STOPPING, ERROR }

data class DeviceView(val path: String, val name: String, val kind: String, val state: String, val detail: String)

/**
 * The app's core logic: starts and stops the relay, follows its events and
 * builds the status the UI shows. Holds no Android UI code.
 */
class RelayController(
    private val platform: Platform,
    private val store: SettingsStore,
    val appVersion: String,
    val log: LogBook = LogBook(),
    private val clock: () -> Long = System::currentTimeMillis,
) {
    private var settings: Settings = store.load()
    private var state = ServerState.STOPPED
    private var stateDetail = ""
    private var startedAt: Long? = null
    private var process: CoreProcess? = null
    private var generation = 0
    private var stopRequested = false
    private var lastError: String? = null
    private var peer: String? = null
    private var peerSince: Long? = null
    private var waiting = false
    private var leds = Triple(false, false, false)
    private var running = LinkedHashMap<String, DeviceView>()
    private var available: List<ListedDevice> = emptyList()
    private var scanError: String? = null

    /** Called after every change, for example to refresh the notification. */
    @Volatile
    var onChange: (() -> Unit)? = null

    init {
        log.info("HIDway $appVersion 시작")
    }

    @Synchronized
    fun settings(): Settings = settings

    @Synchronized
    fun state(): ServerState = state

    @Synchronized
    fun peer(): String? = peer

    /** Saves new settings. Returns error messages; empty on success. */
    fun updateSettings(new: Settings): List<String> {
        val errors = new.validate()
        if (errors.isNotEmpty()) return errors
        val restart: Boolean
        synchronized(this) {
            val old = settings
            settings = new
            store.save(new)
            restart = (state == ServerState.RUNNING || state == ServerState.STARTING) &&
                old.serveArgs() != new.serveArgs()
        }
        log.info("설정을 저장했습니다")
        if (restart) {
            log.info("새 설정으로 다시 시작합니다")
            stop()
            waitUntilStopped(3000)
            start()
        }
        changed()
        return emptyList()
    }

    /** Starts the relay. Returns an error message, or null when it is starting. */
    fun start(): String? {
        val priv = platform.privilege()
        if (priv.state != Privilege.READY) {
            val msg = privilegeMessage(priv)
            log.error("시작할 수 없습니다: $msg")
            return msg
        }
        val gen: Int
        val args: List<String>
        synchronized(this) {
            if (state == ServerState.RUNNING || state == ServerState.STARTING) return null
            if (state == ServerState.STOPPING) return "중지하는 중입니다. 잠시 후 다시 시도하세요"
            generation += 1
            gen = generation
            stopRequested = false
            lastError = null
            state = ServerState.STARTING
            stateDetail = ""
            peer = null
            waiting = false
            running.clear()
            args = settings.serveArgs()
        }
        log.info("릴레이 시작 (포트 ${settings.port}, 감도 ${"%.2f".format(settings.scale)}배)")
        changed()
        val p = try {
            platform.launch(args)
        } catch (e: Exception) {
            val msg = e.message ?: e.toString()
            synchronized(this) {
                state = ServerState.ERROR
                stateDetail = msg
            }
            log.error("코어를 실행하지 못했습니다: $msg")
            changed()
            return msg
        }
        synchronized(this) { process = p }
        thread(name = "hidway-stdout", isDaemon = true) {
            readLines(p.stdout) { line -> CoreEvent.parse(line)?.let { handle(gen, it) } }
        }
        thread(name = "hidway-stderr", isDaemon = true) {
            readLines(p.stderr) { line ->
                if (line.isNotBlank()) {
                    synchronized(this) { if (gen == generation) lastError = line.trim() }
                    log.warn(line.trim())
                }
            }
        }
        thread(name = "hidway-wait", isDaemon = true) {
            val code = try { p.waitFor() } catch (e: InterruptedException) { -1 }
            onExit(gen, code)
        }
        return null
    }

    fun stop() {
        val p: CoreProcess?
        synchronized(this) {
            if (state != ServerState.RUNNING && state != ServerState.STARTING) {
                if (state == ServerState.ERROR) {
                    state = ServerState.STOPPED
                    stateDetail = ""
                }
                return
            }
            stopRequested = true
            state = ServerState.STOPPING
            p = process
        }
        log.info("릴레이를 중지합니다")
        changed()
        p?.destroy()
    }

    /** Waits for the process to end, for restarts and tests. */
    fun waitUntilStopped(timeoutMs: Long): Boolean {
        val end = clock() + timeoutMs
        while (clock() < end) {
            val s = state()
            if (s != ServerState.STOPPING && s != ServerState.RUNNING && s != ServerState.STARTING) return true
            Thread.sleep(20)
        }
        return false
    }

    /** Lists Bluetooth keyboards and mice with `hidway list --json` (only while stopped). */
    fun scan() {
        if (platform.privilege().state != Privilege.READY) return
        synchronized(this) { if (state == ServerState.RUNNING || state == ServerState.STARTING) return }
        try {
            val p = platform.launch(listOf("list", "--json"))
            val found = mutableListOf<ListedDevice>()
            val reader = thread(isDaemon = true) {
                readLines(p.stdout) { line -> ListedDevice.parse(line)?.let { synchronized(found) { found += it } } }
            }
            reader.join(TimeUnit.SECONDS.toMillis(5))
            p.destroy()
            val bt = synchronized(found) { found.filter { it.bluetooth && it.kind != "other" } }
            synchronized(this) {
                available = bt
                scanError = null
            }
        } catch (e: Exception) {
            synchronized(this) { scanError = e.message ?: e.toString() }
        }
        changed()
    }

    internal fun handle(gen: Int, ev: CoreEvent) {
        synchronized(this) { if (gen != generation) return }
        when (ev) {
            is CoreEvent.Start -> log.info("코어 ${ev.version} 실행 (감도 ${"%.2f".format(ev.scale)}배)")
            is CoreEvent.Listening -> {
                synchronized(this) {
                    if (state == ServerState.STARTING) {
                        state = ServerState.RUNNING
                        startedAt = clock()
                    }
                }
                log.info("PC 연결을 기다리는 중 (${ev.addr})")
            }
            is CoreEvent.Device -> {
                synchronized(this) {
                    if (ev.state == "gone") running.remove(ev.path)
                    else running[ev.path] = DeviceView(ev.path, ev.name, ev.kind, ev.state, ev.detail)
                    if (ev.state == "grabbed" || ev.state == "open") waiting = false
                }
                val who = "${ev.name.ifEmpty { ev.path }} (${kindLabel(ev.kind)})"
                when (ev.state) {
                    "grabbed" -> log.info("장치 연결: $who")
                    "open" -> log.info("장치 연결: $who, 태블릿에도 입력됨")
                    "grab_failed" -> log.warn("독점 사용 실패: $who. 태블릿에도 입력됩니다")
                    "gone" -> log.warn("장치 연결 끊김: $who")
                    else -> log.error("장치를 열 수 없습니다: $who ${ev.detail}".trim())
                }
            }
            is CoreEvent.Attached -> {
                synchronized(this) {
                    peer = ev.peer
                    peerSince = clock()
                }
                log.info("PC 연결됨: ${ev.peer}")
            }
            CoreEvent.Detached -> {
                synchronized(this) {
                    peer = null
                    peerSince = null
                }
                log.info("PC 연결 해제")
            }
            is CoreEvent.Leds -> synchronized(this) { leds = Triple(ev.num, ev.caps, ev.scroll) }
            is CoreEvent.Waiting -> {
                synchronized(this) { waiting = true }
                log.info("블루투스 키보드나 마우스를 기다리는 중")
            }
            is CoreEvent.Error -> {
                synchronized(this) { lastError = ev.message }
                log.error(ev.message)
            }
            is CoreEvent.Text -> log.warn(ev.line)
        }
        changed()
    }

    private fun onExit(gen: Int, code: Int) {
        synchronized(this) {
            if (gen != generation) return
            process = null
            running.clear()
            peer = null
            peerSince = null
            startedAt = null
            waiting = false
            if (stopRequested) {
                state = ServerState.STOPPED
                stateDetail = ""
            } else {
                state = ServerState.ERROR
                stateDetail = lastError ?: "코어가 예기치 않게 종료되었습니다 (코드 $code)"
            }
        }
        if (state() == ServerState.STOPPED) log.info("릴레이가 중지되었습니다")
        else log.error("릴레이가 멈췄습니다: ${synchronized(this) { stateDetail }}")
        changed()
    }

    fun statusJson(): JSONObject {
        val priv = platform.privilege()
        val net = platform.network()
        synchronized(this) {
            val devices = if (running.isNotEmpty()) running.values.toList()
            else available.map { DeviceView(it.path, it.name, it.kind, "available", "") }
            return JSONObject()
                .put("version", appVersion)
                .put("server", JSONObject()
                    .put("state", state.name.lowercase())
                    .put("detail", stateDetail)
                    .put("since", startedAt ?: JSONObject.NULL)
                    .put("waiting", waiting))
                .put("pc", if (peer == null) JSONObject.NULL else JSONObject().put("peer", peer).put("since", peerSince))
                .put("privilege", JSONObject().put("state", priv.state.name.lowercase()).put("detail", privilegeMessage(priv)))
                .put("network", JSONObject()
                    .put("wifi", net.wifi ?: JSONObject.NULL)
                    .put("tailscale", net.tailscale ?: JSONObject.NULL)
                    .put("port", settings.port))
                .put("devices", JSONArray().also { arr ->
                    devices.forEach {
                        arr.put(JSONObject().put("path", it.path).put("name", it.name).put("kind", it.kind)
                            .put("state", it.state).put("detail", it.detail))
                    }
                })
                .put("exclusive", exclusive(running.values.toList()))
                .put("keyboard", summary(devices, "keyboard"))
                .put("mouse", summary(devices, "mouse"))
                .put("leds", JSONObject().put("num", leds.first).put("caps", leds.second).put("scroll", leds.third))
                .put("scale", settings.scale)
                .put("scan_error", scanError ?: JSONObject.NULL)
                .put("errors", log.count(Level.ERROR))
        }
    }

    /**
     * Whether other apps on the tablet (for example a remote streaming client)
     * are kept from seeing the devices: `on` (every open device grabbed),
     * `partial` (some grab failed), `off` (disabled in settings) or `idle`.
     */
    private fun exclusive(open: List<DeviceView>): String = when {
        !settings.grab -> "off"
        open.isEmpty() -> "idle"
        open.all { it.state == "grabbed" } -> "on"
        else -> "partial"
    }

    /** `active` (sent to the PC), `ready` (open, no PC yet), `warn`, `available` or `missing`. */
    private fun summary(devices: List<DeviceView>, kind: String): JSONObject {
        val d = devices.firstOrNull { it.kind == kind || it.kind == "combo" }
            ?: return JSONObject().put("state", "missing").put("name", "")
        val s = when (d.state) {
            "grabbed", "open" -> if (peer != null) "active" else "ready"
            "available" -> "available"
            else -> "warn"
        }
        return JSONObject().put("state", s).put("name", d.name).put("detail", d.detail)
    }

    private fun changed() {
        try { onChange?.invoke() } catch (_: Exception) { }
    }

    companion object {
        fun privilegeMessage(p: PrivilegeStatus): String = when (p.state) {
            Privilege.READY -> "Shizuku 권한 있음"
            Privilege.NOT_INSTALLED -> "Shizuku 앱을 설치하세요"
            Privilege.NOT_RUNNING -> "Shizuku를 실행하세요 (무선 디버깅으로 시작)"
            Privilege.UNSUPPORTED -> "Shizuku 버전이 너무 오래되었습니다. 업데이트하세요"
            Privilege.NO_PERMISSION -> "HIDway에 Shizuku 권한을 허용하세요"
        } + if (p.detail.isNotEmpty() && p.state != Privilege.READY) " (${p.detail})" else ""

        fun kindLabel(kind: String) = when (kind) {
            "keyboard" -> "키보드"
            "mouse" -> "마우스"
            "combo" -> "키보드+마우스"
            else -> kind
        }

        private fun readLines(stream: InputStream, onLine: (String) -> Unit) {
            try {
                BufferedReader(InputStreamReader(stream, Charsets.UTF_8)).use { r ->
                    while (true) {
                        val line = r.readLine() ?: break
                        onLine(line)
                    }
                }
            } catch (_: Exception) {
                // The stream closes when the process is destroyed.
            }
        }
    }
}
