package dev.miyabisun.videodesk

import android.content.Context

/**
 * In-process state shared across MainActivity, TriageActivity, PreviewActivity, and SettingsActivity
 * so triage mutations reflect instantaneously without reloading the whole label.
 */
internal object DeskSession {
    @Volatile var config: ServerConfig = ServerConfig()
        private set
    @Volatile var api: VideoDeskApi = VideoDeskApi(config.candidateUrls)
        private set
    @Volatile var info: DeskInfo? = null
    @Volatile var labels: List<Label> = emptyList()
    @Volatile var currentLabelId: String = "default"
    @Volatile var currentFilter: ListFilter = ListFilter.PENDING
    @Volatile var jobs: List<Job> = emptyList()
    @Volatile var holding: Holding? = null
    @Volatile var lastFrameCompareMode: Boolean = false

    fun ensureLoaded(context: Context) {
        val loaded = ServerConfig.load(context)
        if (loaded != config) {
            applyConfig(context, loaded, persist = false)
        } else if (api.activeBaseUrl.isEmpty() && loaded.candidateUrls.isNotEmpty()) {
            api = VideoDeskApi(loaded.candidateUrls)
        }
    }

    fun applyConfig(context: Context, next: ServerConfig, persist: Boolean = true) {
        val urlsChanged = next.candidateUrls != config.candidateUrls
        config = next
        currentLabelId = next.lastLabel
        if (urlsChanged) {
            api = VideoDeskApi(next.candidateUrls)
            ThumbLoader.clear()
        }
        if (persist) ServerConfig.save(context, next)
    }

    fun selectLabel(context: Context, labelId: String) {
        currentLabelId = labelId
        if (config.lastLabel != labelId) {
            config = config.copy(lastLabel = labelId)
            ServerConfig.save(context, config)
        }
    }

    fun resolvedUpscale(): UpscaleSelection =
        TriageLogic.resolveUpscaleSelection(config.upscaleSelection, info)

    fun replaceJob(updated: Job) {
        val idx = jobs.indexOfFirst { it.id == updated.id }
        jobs = if (idx >= 0) {
            jobs.toMutableList().apply { this[idx] = updated }
        } else {
            jobs + updated
        }
    }

    fun removeJob(jobId: String) {
        jobs = jobs.filterNot { it.id == jobId }
    }
}
