package io.github.taegyu11.hidway.app

import android.app.Application
import io.github.taegyu11.hidway.core.RelayController

class HidwayApp : Application() {
    lateinit var platform: AndroidPlatform
        private set
    lateinit var controller: RelayController
        private set

    override fun onCreate() {
        super.onCreate()
        val version = packageManager.getPackageInfo(packageName, 0).versionName ?: "?"
        platform = AndroidPlatform(this)
        controller = RelayController(platform, PrefsStore(this), version)
    }
}
