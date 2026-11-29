package dev.miyabisun.videodesk

import android.app.Application

/** Applies the persisted Sumi/Kinari night mode before any Activity inflates. */
class VideoDeskApp : Application() {
    override fun onCreate() {
        super.onCreate()
        DeskSession.ensureLoaded(this)
        UiKit.applyTheme(this, DeskSession.config.theme)
    }
}
