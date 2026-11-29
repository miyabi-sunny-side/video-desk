package dev.miyabisun.videodesk

/**
 * Pure, side-effect-free triage rules mirroring video-desk's web workbench semantics
 * (`client/src/lib/workbench.ts` and `client/src/lib/takes.ts`).
 */
object TriageLogic {
    fun isKeyframe(job: Job): Boolean = job.kind == Kind.STILL && job.milestone

    fun isBridgingCut(job: Job): Boolean = job.kind == Kind.VIDEO && job.between != null

    fun isCutVideo(job: Job): Boolean =
        job.kind == Kind.VIDEO &&
            (job.cut || job.between != null || job.milestone || job.pictures.last != null)

    fun isRoughVideo(job: Job): Boolean = job.kind == Kind.VIDEO && !isCutVideo(job)

    /** Whether a job has finished media waiting for the user's decision. */
    fun needsReview(job: Job): Boolean {
        if (job.using == null || job.milestone || job.archived) return false
        val chosen = job.chosen ?: return true
        return job.takes.any { it.isMade && it.n > chosen }
    }

    fun filterJobs(jobs: List<Job>, filter: ListFilter): List<Job> = when (filter) {
        ListFilter.PENDING -> jobs.filter(::needsReview)
        ListFilter.WORKSHOP -> jobs.filter { !it.milestone && !it.archived }
        ListFilter.STORYBOARD -> storyboardJobs(jobs)
        ListFilter.ARCHIVE -> jobs.filter { it.archived && !it.milestone }
    }

    /** Storyboard order: keyframes interleaved with their bridging cuts, followed by standalone confirmed cuts. */
    fun storyboardJobs(jobs: List<Job>): List<Job> {
        val keyframes = jobs.filter(::isKeyframe)
        val videos = jobs.filter { it.kind == Kind.VIDEO && !it.archived }
        val paired = mutableSetOf<String>()
        val result = mutableListOf<Job>()
        for (i in keyframes.indices) {
            val kf = keyframes[i]
            result += kf
            val next = keyframes.getOrNull(i + 1) ?: continue
            val cuts = videos.filter { it.between?.first == kf.id && it.between.second == next.id }
            cuts.forEach { paired += it.id }
            val chosenCut = cuts.lastOrNull { it.milestone } ?: cuts.lastOrNull()
            if (chosenCut != null) result += chosenCut
        }
        videos.filter { it.milestone && it.id !in paired }.forEach { result += it }
        return result
    }

    /** Videos to play back-to-back in sequential preview (`通し再生`). */
    fun previewVideos(jobs: List<Job>): List<Job> {
        val sbVideos = storyboardJobs(jobs).filter { it.kind == Kind.VIDEO && it.using != null }
        if (sbVideos.isNotEmpty()) return sbVideos
        return jobs.filter { it.kind == Kind.VIDEO && !it.archived && it.using != null }
    }

    fun roleLabel(job: Job): String = when {
        isKeyframe(job) -> "絵コンテ KF"
        job.kind == Kind.STILL -> "KF候補"
        isBridgingCut(job) || job.cut || job.pictures.last != null -> "本動画カット"
        job.milestone -> "本編カット"
        else -> "ラフ動画"
    }

    fun canFinish1Mp(job: Job, take: Take, info: DeskInfo?): Boolean =
        (info?.upscale == true) &&
            isRoughVideo(job) &&
            take.isMade &&
            !take.usesUpscale

    fun canRefineSteps(job: Job, take: Take): Boolean {
        val model = take.model ?: return false
        val steps = take.sampleSteps ?: return false
        return job.kind == Kind.VIDEO && take.isMade && !take.usesUpscale && steps < model.steps
    }

    fun canChainRefineCut(job: Job, take: Take, info: DeskInfo?): Boolean =
        (info?.upscale == true) &&
            isCutVideo(job) &&
            canRefineSteps(job, take)

    fun canDirectUpscale(job: Job, take: Take, info: DeskInfo?): Boolean =
        (info?.upscale == true) &&
            isCutVideo(job) &&
            take.isMade &&
            !take.usesUpscale &&
            !canRefineSteps(job, take)

    fun canMarkCutOk(job: Job, take: Take): Boolean =
        isCutVideo(job) && take.isMade

    fun canPromoteKf(job: Job, take: Take): Boolean =
        job.kind == Kind.STILL && take.isMade

    fun canSettle(job: Job, take: Take): Boolean =
        take.isMade && job.takes.size > 1

    fun canCompareLastFrames(job: Job): Boolean =
        job.kind == Kind.VIDEO && job.takes.count { it.isMade } >= 2

    fun lastFrameTakes(job: Job, info: DeskInfo?): List<Take> =
        orderedTakes(job, info).filter { it.isMade }

    fun lastFrameColumns(shape: String, widthDp: Int): Int = when {
        widthDp >= 560 -> if (shape == "wide") 3 else 4
        shape == "tall" && widthDp >= 420 -> 3
        else -> 2
    }

    /** Builds an editable retake draft carrying over pictures, role, and original draft quality. */
    fun buildRetakeDraft(job: Job, viewed: Take?, info: DeskInfo?): RetakeDraft {
        val take = viewed ?: job.takes.firstOrNull { it.n == job.take } ?: job.takes.firstOrNull()
        val offeredNames = if (job.kind == Kind.STILL) {
            info?.imageModels?.map { it.name }.orEmpty()
        } else {
            info?.models?.map { it.name }.orEmpty()
        }
        val preferredModel = take?.let { takeModelName(job, it) }
        val resolvedModel = when {
            offeredNames.isEmpty() -> preferredModel
            preferredModel != null && preferredModel in offeredNames -> preferredModel
            else -> offeredNames.first()
        }
        val quality = if (take != null) rerollQualityOpts(job, take, count = 1) else TakeQualityOpts()
        fun jobPic(p: Picture?): String? = p?.let { "job:${job.id}/${it.file}" }

        return if (job.kind == Kind.VIDEO) {
            RetakeDraft(
                kind = Kind.VIDEO,
                label = job.label,
                setting = job.setting.orEmpty(),
                instruction = job.instruction,
                seconds = if (job.seconds > 0) job.seconds else (info?.defaultSeconds ?: 5),
                shape = job.shape,
                model = resolvedModel,
                count = 1,
                sampleSteps = quality.steps,
                megapixels = quality.megapixels,
                cut = isCutVideo(job),
                between = job.between,
                firstRef = jobPic(job.pictures.first),
                lastRef = jobPic(job.pictures.last),
                refPics = job.pictures.refs.mapNotNull(::jobPic),
            )
        } else {
            RetakeDraft(
                kind = Kind.STILL,
                label = job.label,
                instruction = job.instruction,
                seconds = 0,
                shape = job.shape,
                model = resolvedModel,
                count = 1,
                baseRef = jobPic(job.pictures.base),
                refPics = job.pictures.refs.mapNotNull(::jobPic),
                steps = job.steps.map { step ->
                    RetakeStep(
                        instruction = step.instruction,
                        refPics = step.refs.mapNotNull(::jobPic),
                    )
                },
            )
        }
    }

    /** Orders takes by the server's offered model order, then by take number. */
    fun orderedTakes(job: Job, info: DeskInfo?): List<Take> {
        val offered = if (job.kind == Kind.STILL) {
            info?.imageModels?.map { it.name to it.unet }.orEmpty()
        } else {
            info?.models?.map { it.name to it.unet }.orEmpty()
        }
        fun rank(t: Take): Int {
            val pair = if (job.kind == Kind.STILL) {
                t.imageModel?.let { it.name to it.unet }
            } else {
                t.model?.let { it.name to it.unet }
            } ?: return offered.size + 1
            val idx = offered.indexOf(pair)
            return if (idx >= 0) idx else offered.size
        }
        return job.takes.sortedWith(
            compareBy<Take>(::rank)
                .thenBy { takeModelName(job, it) ?: "\uFFFF" }
                .thenBy { it.n },
        )
    }

    fun takeModelName(job: Job, take: Take): String? =
        if (job.kind == Kind.STILL) take.imageModel?.name else take.model?.name

    /** Take number to jump to after deleting `deletedN` in visual order. */
    fun neighborTake(takes: List<Take>, deletedN: Int): Int? {
        val idx = takes.indexOfFirst { it.n == deletedN }
        if (idx < 0 || takes.size < 2) return null
        return (takes.getOrNull(idx + 1) ?: takes.getOrNull(idx - 1))?.n
    }

    /** Preserves draft resolution/steps when adding extra gacha takes on mobile. */
    fun rerollQualityOpts(job: Job, viewed: Take, count: Int = 1): TakeQualityOpts {
        if (job.kind != Kind.VIDEO) return TakeQualityOpts(count = count)
        val source = if (!viewed.usesUpscale && (viewed.sampleSteps != null || viewed.megapixels != null)) {
            viewed
        } else {
            job.takes.firstOrNull { !it.usesUpscale && (it.sampleSteps != null || it.megapixels != null) }
        }
        return TakeQualityOpts(
            steps = source?.sampleSteps,
            megapixels = source?.megapixels,
            count = count,
        )
    }

    fun takeBadges(take: Take): List<String> = buildList {
        when {
            take.upscaleMegapixels != null -> add("${formatMp(take.upscaleMegapixels)}MP")
            take.upscaledFrom != null || take.upscale -> add("2倍")
        }
        if (take.sampleSteps != null) add("${take.sampleSteps}step")
        if (take.megapixels != null && take.upscaleMegapixels == null) {
            add("${formatMp(take.megapixels)}MP")
        }
    }

    fun phaseLabel(take: Take): String = when {
        take.stopping -> "停止中"
        take.upscaling -> "高解像度化中"
        else -> when (take.phase) {
            Phase.QUEUED -> "待機中"
            Phase.WRITING -> "プロンプト作成中"
            Phase.WAITING -> "GPU待ち"
            Phase.GENERATING -> "生成中"
            Phase.DONE -> "完成"
            Phase.FAILED -> "失敗"
            Phase.CANCELLED -> "中止"
        }
    }

    fun resolveUpscaleSelection(stored: UpscaleSelection, info: DeskInfo?): UpscaleSelection {
        val presets = info?.upscalePresets.orEmpty()
        if (presets.isEmpty()) return UpscaleSelection(null, null)
        val valid = presets.map { it.name }.toSet()
        val first = presets.first().name
        fun pick(saved: String?, fallback: String?): String = when {
            saved != null && saved in valid -> saved
            fallback != null && fallback in valid -> fallback
            else -> first
        }
        return UpscaleSelection(
            rough = pick(stored.rough, info?.defaultRoughUpscale),
            cut = pick(stored.cut, info?.defaultCutUpscale),
        )
    }

    /**
     * Whether a scrollable list is displaced below its top edge, so a downward drag must scroll
     * back up instead of triggering pull-to-refresh.
     */
    fun canListScrollUp(
        childCount: Int,
        firstVisiblePosition: Int,
        firstChildTop: Int,
        listPaddingTop: Int,
    ): Boolean = childCount > 0 && (firstVisiblePosition > 0 || firstChildTop < listPaddingTop)

    private fun formatMp(mp: Double): String =
        if (mp % 1.0 == 0.0) mp.toInt().toString() else mp.toString()
}
