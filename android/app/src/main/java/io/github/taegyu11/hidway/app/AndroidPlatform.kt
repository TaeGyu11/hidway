package io.github.taegyu11.hidway.app

import android.content.Context
import android.content.pm.PackageManager
import io.github.taegyu11.hidway.core.CoreProcess
import io.github.taegyu11.hidway.core.Network
import io.github.taegyu11.hidway.core.NetworkInfo
import io.github.taegyu11.hidway.core.Platform
import io.github.taegyu11.hidway.core.Privilege
import io.github.taegyu11.hidway.core.PrivilegeStatus
import rikka.shizuku.Shizuku
import java.io.File
import java.io.InputStream
import java.net.Inet4Address
import java.net.NetworkInterface

/**
 * Runs the bundled core (`libhidway.so`) as the shell user through Shizuku.
 *
 * The binary is copied to /data/local/tmp first: the shell user can always
 * execute files there, which is not guaranteed for the app's library folder.
 */
class AndroidPlatform(private val context: Context) : Platform {

    override fun privilege(): PrivilegeStatus {
        val installed = try {
            context.packageManager.getPackageInfo(SHIZUKU_PACKAGE, 0); true
        } catch (e: PackageManager.NameNotFoundException) {
            false
        }
        return try {
            when {
                !Shizuku.pingBinder() -> PrivilegeStatus(if (installed) Privilege.NOT_RUNNING else Privilege.NOT_INSTALLED)
                Shizuku.isPreV11() -> PrivilegeStatus(Privilege.UNSUPPORTED)
                Shizuku.checkSelfPermission() != PackageManager.PERMISSION_GRANTED -> PrivilegeStatus(Privilege.NO_PERMISSION)
                else -> PrivilegeStatus(Privilege.READY)
            }
        } catch (e: Exception) {
            PrivilegeStatus(Privilege.NOT_RUNNING, e.message ?: "")
        }
    }

    fun requestPermission() {
        if (Shizuku.pingBinder() && !Shizuku.isPreV11()) Shizuku.requestPermission(PERMISSION_REQUEST)
    }

    override fun launch(args: List<String>): CoreProcess {
        val src = File(context.applicationInfo.nativeLibraryDir, "libhidway.so")
        if (!src.exists()) throw IllegalStateException("앱에 코어 파일이 없습니다 (${src.path})")
        val dst = "/data/local/tmp/hidway-${src.length()}-${src.lastModified() / 1000}"
        val quoted = args.joinToString(" ") { "'" + it.replace("'", "'\\''") + "'" }
        val script = "[ -x $dst ] || { cp '${src.path}' $dst.tmp && chmod 755 $dst.tmp && mv $dst.tmp $dst; } || exit 126; exec $dst $quoted"
        val p = newProcess(arrayOf("sh", "-c", script))
        return object : CoreProcess {
            override val stdout: InputStream = p.inputStream
            override val stderr: InputStream = p.errorStream
            override fun destroy() = p.destroy()
            override fun waitFor(): Int = p.waitFor()
        }
    }

    override fun network(): NetworkInfo {
        val pairs = mutableListOf<Pair<String, String>>()
        try {
            for (ni in NetworkInterface.getNetworkInterfaces()) {
                if (!ni.isUp) continue
                for (a in ni.inetAddresses) {
                    if (a is Inet4Address) a.hostAddress?.let { pairs += ni.name to it }
                }
            }
        } catch (_: Exception) {
        }
        return Network.classify(pairs)
    }

    /** `Shizuku.newProcess` is private since API 13 but still the simplest way to run a command. */
    private fun newProcess(cmd: Array<String>): Process {
        val m = Shizuku::class.java.getDeclaredMethod(
            "newProcess", Array<String>::class.java, Array<String>::class.java, String::class.java,
        )
        m.isAccessible = true
        return try {
            m.invoke(null, cmd, null, null) as Process
        } catch (e: java.lang.reflect.InvocationTargetException) {
            throw IllegalStateException(e.targetException?.message ?: "Shizuku 프로세스를 시작하지 못했습니다", e.targetException)
        }
    }

    companion object {
        const val SHIZUKU_PACKAGE = "moe.shizuku.privileged.api"
        const val PERMISSION_REQUEST = 3240
    }
}
