package io.github.taegyu11.hidway.core

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import java.io.InputStream
import java.io.PipedInputStream
import java.io.PipedOutputStream
import java.util.concurrent.CountDownLatch
import java.util.concurrent.TimeUnit

class FakeProcess : CoreProcess {
    private val outPipe = PipedOutputStream()
    private val errPipe = PipedOutputStream()
    override val stdout: InputStream = PipedInputStream(outPipe, 1 shl 16)
    override val stderr: InputStream = PipedInputStream(errPipe, 1 shl 16)
    private val exited = CountDownLatch(1)
    @Volatile var code = 0
    @Volatile var destroyed = false

    fun emit(line: String) {
        outPipe.write((line + "\n").toByteArray()); outPipe.flush()
    }
    fun stderr(line: String) {
        errPipe.write((line + "\n").toByteArray()); errPipe.flush()
    }
    fun exit(c: Int) {
        code = c
        outPipe.close(); errPipe.close()
        exited.countDown()
    }
    override fun destroy() {
        destroyed = true
        exit(143)
    }
    override fun waitFor(): Int {
        exited.await(); return code
    }
}

class FakePlatform(var priv: Privilege = Privilege.READY) : Platform {
    val launched = mutableListOf<List<String>>()
    val processes = mutableListOf<FakeProcess>()
    var launchError: String? = null
    var listOutput: List<String> = emptyList()

    override fun privilege() = PrivilegeStatus(priv)
    override fun launch(args: List<String>): CoreProcess {
        launchError?.let { throw IllegalStateException(it) }
        launched += args
        val p = FakeProcess()
        processes += p
        if (args.first() == "list") {
            Thread {
                listOutput.forEach(p::emit); p.exit(0)
            }.start()
        }
        return p
    }
    override fun network() = NetworkInfo("192.168.219.118", "100.101.24.7", emptyList())
}

class MemoryStore(var saved: Settings = Settings()) : SettingsStore {
    override fun load() = saved
    override fun save(s: Settings) { saved = s }
}

class RelayControllerTest {
    private fun eventually(what: String, check: () -> Boolean) {
        val end = System.currentTimeMillis() + 3000
        while (System.currentTimeMillis() < end) {
            if (check()) return
            Thread.sleep(10)
        }
        throw AssertionError("timed out waiting for $what")
    }

    private fun controller(p: FakePlatform = FakePlatform(), s: Settings = Settings()) =
        RelayController(p, MemoryStore(s), "0.1.0")

    @Test
    fun start_runs_core_and_follows_events() {
        val p = FakePlatform()
        val c = controller(p, Settings(pcDpi = 1600, btDpi = 800))
        assertNull(c.start())
        assertEquals(listOf("serve", "--json", "--wait", "--port", "3240", "--pc-dpi", "1600", "--bt-dpi", "800", "--scale", "1.0"), p.launched[0])
        val proc = p.processes[0]
        proc.emit("""{"ev":"start","version":"0.1.0","port":3240,"scale":2.0000}""")
        proc.emit("""{"ev":"listening","addr":"0.0.0.0:3240"}""")
        eventually("running") { c.state() == ServerState.RUNNING }

        proc.emit("""{"ev":"device","path":"/dev/input/event7","name":"K380","kind":"keyboard","state":"grabbed","detail":""}""")
        eventually("keyboard ready") { c.statusJson().getJSONObject("keyboard").getString("state") == "ready" }
        assertEquals("missing", c.statusJson().getJSONObject("mouse").getString("state"))
        assertEquals("idle", controller(FakePlatform()).statusJson().getString("exclusive"))
        assertEquals("off", controller(FakePlatform(), Settings(grab = false)).statusJson().getString("exclusive"))

        assertEquals("on", c.statusJson().getString("exclusive"))
        proc.emit("""{"ev":"device","path":"/dev/input/event8","name":"M","kind":"mouse","state":"grab_failed","detail":"busy"}""")
        eventually("partial grab") { c.statusJson().getString("exclusive") == "partial" }

        proc.emit("""{"ev":"attached","peer":"100.70.1.2:50000"}""")
        eventually("pc attached") { c.peer() == "100.70.1.2:50000" }
        assertEquals("active", c.statusJson().getJSONObject("keyboard").getString("state"))

        proc.emit("""{"ev":"detached"}""")
        eventually("pc detached") { c.peer() == null }

        c.stop()
        assertTrue(proc.destroyed)
        assertTrue(c.waitUntilStopped(2000))
        assertEquals(ServerState.STOPPED, c.state())
    }

    @Test
    fun unexpected_exit_is_an_error_with_reason() {
        val p = FakePlatform()
        val c = controller(p)
        c.start()
        val proc = p.processes[0]
        proc.emit("""{"ev":"error","message":"cannot listen on port 3240: Address already in use"}""")
        eventually("error logged") { c.log.count(Level.ERROR) == 1 }
        proc.exit(1)
        eventually("error state") { c.state() == ServerState.ERROR }
        val server = c.statusJson().getJSONObject("server")
        assertEquals("error", server.getString("state"))
        assertTrue(server.getString("detail").contains("Address already in use"))
        // Start works again after an error.
        assertNull(c.start())
        assertEquals(2, p.launched.size)
    }

    @Test
    fun start_needs_shizuku() {
        val p = FakePlatform(Privilege.NO_PERMISSION)
        val c = controller(p)
        val err = c.start()
        assertTrue(err!!.contains("Shizuku"))
        assertTrue(p.launched.isEmpty())
        assertEquals(ServerState.STOPPED, c.state())
        assertEquals("no_permission", c.statusJson().getJSONObject("privilege").getString("state"))
    }

    @Test
    fun launch_failure_is_shown() {
        val p = FakePlatform().apply { launchError = "binder died" }
        val c = controller(p)
        assertEquals("binder died", c.start())
        assertEquals(ServerState.ERROR, c.state())
    }

    @Test
    fun scan_lists_bluetooth_keyboards_and_mice_only() {
        val p = FakePlatform().apply {
            listOutput = listOf(
                """{"path":"/dev/input/event3","name":"gpio-keys","bus":25,"vendor":0,"product":0,"kind":"keyboard","bluetooth":false}""",
                """{"path":"/dev/input/event8","name":"MX Master 3","bus":5,"vendor":1133,"product":45091,"kind":"mouse","bluetooth":true}""",
            )
        }
        val c = controller(p)
        c.scan()
        val s = c.statusJson()
        assertEquals(1, s.getJSONArray("devices").length())
        assertEquals("available", s.getJSONObject("mouse").getString("state"))
        assertEquals("MX Master 3", s.getJSONObject("mouse").getString("name"))
        assertEquals("missing", s.getJSONObject("keyboard").getString("state"))
    }

    @Test
    fun invalid_settings_are_rejected_and_valid_ones_saved() {
        val store = MemoryStore()
        val c = RelayController(FakePlatform(), store, "0.1.0")
        assertTrue(c.updateSettings(Settings(port = 0)).isNotEmpty())
        assertTrue(c.updateSettings(Settings(pcDpi = 800)).isNotEmpty())
        assertTrue(c.updateSettings(Settings(port = 4000, theme = "dark")).isEmpty())
        assertEquals(4000, store.saved.port)
    }

    @Test
    fun changing_settings_while_running_restarts_core() {
        val p = FakePlatform()
        val c = controller(p)
        c.start()
        p.processes[0].emit("""{"ev":"listening","addr":"0.0.0.0:3240"}""")
        eventually("running") { c.state() == ServerState.RUNNING }
        assertTrue(c.updateSettings(Settings(fineTune = 1.5)).isEmpty())
        assertTrue(p.processes[0].destroyed)
        assertEquals(2, p.launched.size)
        assertEquals("1.5", p.launched[1].last())
    }
}

class SettingsAndEventsTest {
    @Test
    fun scale_matches_core_formula() {
        assertEquals(2.0, Settings(pcDpi = 1600, btDpi = 800).scale, 1e-9)
        assertEquals(1.0, Settings(pcDpi = 1600, btDpi = 800, fineTune = 0.5).scale, 1e-9)
        assertEquals(1.25, Settings(fineTune = 1.25).scale, 1e-9)
    }

    @Test
    fun settings_round_trip_and_defaults() {
        val s = Settings(port = 4000, grab = false, pcDpi = 1600, btDpi = 1000, fineTune = 1.1, theme = "dark")
        assertEquals(s, Settings.fromJson(s.toJson()))
        assertEquals(Settings(), Settings.fromJson(org.json.JSONObject("{}")))
        assertTrue(Settings(grab = false).serveArgs().contains("--no-grab"))
    }

    @Test
    fun parses_core_events() {
        assertEquals(CoreEvent.Attached("1.2.3.4:5"), CoreEvent.parse("""{"ev":"attached","peer":"1.2.3.4:5"}"""))
        assertEquals(CoreEvent.Detached, CoreEvent.parse("""{"ev":"detached"}"""))
        assertEquals(CoreEvent.Text("thread 'main' panicked"), CoreEvent.parse("thread 'main' panicked"))
        assertNull(CoreEvent.parse("   "))
        val leds = CoreEvent.parse("""{"ev":"leds","num":true,"caps":true,"scroll":false}""")
        assertEquals(CoreEvent.Leds(true, true, false), leds)
    }

    @Test
    fun classifies_addresses() {
        val n = Network.classify(listOf("lo" to "127.0.0.1", "wlan0" to "192.168.219.118", "tun0" to "100.101.24.7", "rmnet0" to "10.1.2.3"))
        assertEquals("192.168.219.118", n.wifi)
        assertEquals("100.101.24.7", n.tailscale)
        assertEquals(listOf("10.1.2.3"), n.others)
        assertTrue(!Network.isTailscale("100.128.0.1"))
    }

    @Test
    fun log_dedups_and_caps() {
        val log = LogBook(capacity = 3)
        log.info("a"); log.info("a"); log.warn("b"); log.info("c"); log.info("d")
        assertEquals(listOf("d", "c", "b"), log.entries().map { it.message })
    }
}
