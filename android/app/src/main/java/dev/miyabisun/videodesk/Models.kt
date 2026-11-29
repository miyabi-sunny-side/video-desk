package dev.miyabisun.videodesk

/** Video or still generation kind. */
enum class Kind { VIDEO, STILL }

/** Execution phase of a take or job. */
enum class Phase { QUEUED, WRITING, WAITING, GENERATING, DONE, FAILED, CANCELLED }

/** Top-level filter tabs mirroring video-desk's triage workflow. */
enum class ListFilter { PENDING, WORKSHOP, STORYBOARD, ARCHIVE }

/** App night-mode preference mapped to UiModeManager. */
enum class ThemePref(val key: String) {
    AUTO("auto"),
    DARK("dark"),
    LIGHT("light");

    companion object {
        fun fromKey(raw: String?): ThemePref = entries.firstOrNull { it.key == raw } ?: DARK
    }
}

data class VideoModel(
    val name: String,
    val unet: String,
    val steps: Int,
    val sampler: String = "",
    val scheduler: String = "",
)

data class ImageModel(
    val name: String,
    val unet: String,
    val family: String = "",
)

data class UpscalePreset(
    val name: String,
    val kind: String,
)

data class DeskInfo(
    val version: String,
    val fps: Int,
    val videoMegapixels: Double,
    val upscale: Boolean,
    val upscalePresets: List<UpscalePreset>,
    val defaultRoughUpscale: String?,
    val defaultCutUpscale: String?,
    val models: List<VideoModel>,
    val imageModels: List<ImageModel>,
    val seconds: List<Int> = listOf(1, 3, 5, 8),
    val defaultSeconds: Int = 5,
)

data class Label(
    val id: String,
    val name: String,
    val r18: Boolean,
    val jobs: Int,
    val videos: Int,
)

data class Failure(
    val at: String,
    val message: String,
)

data class Picture(
    val file: String,
    val width: Int,
    val height: Int,
)

data class JobPictures(
    val first: Picture? = null,
    val last: Picture? = null,
    val base: Picture? = null,
    val refs: List<Picture> = emptyList(),
)

data class JobStep(
    val instruction: String,
    val refs: List<Picture> = emptyList(),
)

data class Take(
    val n: Int,
    val seed: Long,
    val phase: Phase,
    val video: String?,
    val failure: Failure? = null,
    val stopping: Boolean = false,
    val discard: Boolean = false,
    val model: VideoModel? = null,
    val imageModel: ImageModel? = null,
    val sampleSteps: Int? = null,
    val megapixels: Double? = null,
    val upscaledFrom: Int? = null,
    val upscale: Boolean = false,
    val upscaleMegapixels: Double? = null,
    val upscalePreset: String? = null,
    val upscaling: Boolean = false,
) {
    val isMade: Boolean get() = phase == Phase.DONE && video != null
    val isInFlight: Boolean
        get() = phase == Phase.QUEUED || phase == Phase.WRITING ||
            phase == Phase.WAITING || phase == Phase.GENERATING
    val usesUpscale: Boolean
        get() = upscaledFrom != null || upscale || upscaleMegapixels != null
}

data class Job(
    val id: String,
    val createdUnix: Long,
    val instruction: String,
    val setting: String? = null,
    val seconds: Int,
    val shape: String,
    val kind: Kind,
    val label: String,
    val phase: Phase,
    val takes: List<Take>,
    val chosen: Int?,
    val using: Int?,
    val take: Int,
    val lastTake: Int,
    val milestone: Boolean = false,
    val cut: Boolean = false,
    val archived: Boolean = false,
    val hasTemplates: Boolean = false,
    val between: Pair<String, String>? = null,
    val pictures: JobPictures = JobPictures(),
    val steps: List<JobStep> = emptyList(),
)

data class RetakeStep(
    val instruction: String,
    val refPics: List<String> = emptyList(),
)

data class RetakeDraft(
    val kind: Kind,
    val label: String,
    val setting: String = "",
    val instruction: String = "",
    val seconds: Int = 5,
    val shape: String = "wide",
    val model: String? = null,
    val count: Int = 1,
    val sampleSteps: Int? = null,
    val megapixels: Double? = null,
    val cut: Boolean = false,
    val between: Pair<String, String>? = null,
    val firstRef: String? = null,
    val lastRef: String? = null,
    val baseRef: String? = null,
    val refPics: List<String> = emptyList(),
    val steps: List<RetakeStep> = emptyList(),
)

data class Holding(
    val held: Boolean,
    val making: Int,
    val queued: Int,
    val idle: Boolean,
)

data class TakeQualityOpts(
    val steps: Int? = null,
    val megapixels: Double? = null,
    val count: Int = 1,
)

data class UpscaleSelection(
    val rough: String? = null,
    val cut: String? = null,
)
