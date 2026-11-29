package dev.miyabisun.videodesk

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class TriageLogicTest {
    private val info = DeskInfo(
        version = "0.1.96",
        fps = 24,
        videoMegapixels = 0.4,
        upscale = true,
        upscalePresets = listOf(
            UpscalePreset("SeedVR2(FP16) 3B", "seedvr2"),
            UpscalePreset("RelayVSR 2x", "relay_vsr"),
            UpscalePreset("SPAN 2x", "model"),
        ),
        defaultRoughUpscale = "SeedVR2(FP16) 3B",
        defaultCutUpscale = "RelayVSR 2x",
        models = listOf(
            VideoModel("Tri-PRISM", "tri.safetensors", steps = 8),
            VideoModel("V1.0", "v1.safetensors", steps = 8),
        ),
        imageModels = listOf(ImageModel("Omni", "omni.safetensors")),
    )

    private fun take(
        n: Int,
        phase: Phase = Phase.DONE,
        video: String? = "tmp/j-t$n.mp4",
        model: VideoModel? = info.models[0],
        sampleSteps: Int? = null,
        megapixels: Double? = null,
        upscaledFrom: Int? = null,
        upscale: Boolean = false,
        upscaleMegapixels: Double? = null,
        upscalePreset: String? = null,
    ) = Take(
        n = n,
        seed = n.toLong() * 100L,
        phase = phase,
        video = if (phase == Phase.DONE) video else null,
        model = model,
        sampleSteps = sampleSteps,
        megapixels = megapixels,
        upscaledFrom = upscaledFrom,
        upscale = upscale,
        upscaleMegapixels = upscaleMegapixels,
        upscalePreset = upscalePreset,
    )

    private fun job(
        id: String,
        kind: Kind = Kind.VIDEO,
        takes: List<Take> = listOf(take(1)),
        chosen: Int? = null,
        using: Int? = takes.firstOrNull { it.isMade }?.n,
        milestone: Boolean = false,
        cut: Boolean = false,
        archived: Boolean = false,
        between: Pair<String, String>? = null,
    ) = Job(
        id = id,
        createdUnix = 1000,
        instruction = "テスト $id",
        seconds = if (kind == Kind.VIDEO) 5 else 0,
        shape = "tall",
        kind = kind,
        label = "default",
        phase = takes.last().phase,
        takes = takes,
        chosen = chosen,
        using = using,
        take = chosen ?: using ?: takes.last().n,
        lastTake = takes.maxOf { it.n },
        milestone = milestone,
        cut = cut,
        archived = archived,
        between = between,
    )

    @Test
    fun pendingFilterMatchesNeedsReviewAndExcludesArchivedOrMilestone() {
        val unpicked = job("j1", takes = listOf(take(1)))
        val chosenOldNewerFinished = job("j2", takes = listOf(take(1), take(2)), chosen = 1)
        val chosenLatest = job("j3", takes = listOf(take(1), take(2)), chosen = 2)
        val stillRunning = job("j4", takes = listOf(take(1, phase = Phase.GENERATING)), using = null)
        val promoted = job("j5", takes = listOf(take(1)), milestone = true)
        val archived = job("j6", takes = listOf(take(1)), archived = true)

        val all = listOf(unpicked, chosenOldNewerFinished, chosenLatest, stillRunning, promoted, archived)
        assertEquals(listOf("j1", "j2"), TriageLogic.filterJobs(all, ListFilter.PENDING).map { it.id })
        assertEquals(listOf("j1", "j2", "j3", "j4"), TriageLogic.filterJobs(all, ListFilter.WORKSHOP).map { it.id })
        assertEquals(listOf("j5"), TriageLogic.filterJobs(all, ListFilter.STORYBOARD).map { it.id })
        assertEquals(listOf("j6"), TriageLogic.filterJobs(all, ListFilter.ARCHIVE).map { it.id })
    }

    @Test
    fun roughVsCutActionsFollowWebContract() {
        val roughDraft = take(1, sampleSteps = 2, megapixels = 0.2)
        val roughJob = job("r1", takes = listOf(roughDraft))
        assertTrue(TriageLogic.canFinish1Mp(roughJob, roughDraft, info))
        assertFalse(TriageLogic.canChainRefineCut(roughJob, roughDraft, info))
        assertFalse(TriageLogic.canMarkCutOk(roughJob, roughDraft))

        // 0.4MP rough video STILL uses 1MP finish (never cut settings!)
        val rough04 = take(1, sampleSteps = 2, megapixels = 0.4)
        val rough04Job = job("r2", takes = listOf(rough04))
        assertTrue(TriageLogic.canFinish1Mp(rough04Job, rough04, info))
        assertFalse(TriageLogic.canChainRefineCut(rough04Job, rough04, info))
        assertEquals("ラフ動画", TriageLogic.roleLabel(rough04Job))

        // Standalone 0.2MP production cut (`cut = true`) STILL uses cut settings (never 1MP rough!)
        val cut02 = take(1, sampleSteps = 2, megapixels = 0.2)
        val cut02Job = job("c0", takes = listOf(cut02), cut = true)
        assertFalse(TriageLogic.canFinish1Mp(cut02Job, cut02, info))
        assertTrue(TriageLogic.canChainRefineCut(cut02Job, cut02, info))
        assertTrue(TriageLogic.canMarkCutOk(cut02Job, cut02))
        assertEquals("本動画カット", TriageLogic.roleLabel(cut02Job))

        val cutDraft = take(1, sampleSteps = 2, megapixels = 0.4)
        val cutJob = job("c1", takes = listOf(cutDraft), between = "kf1" to "kf2")
        assertFalse(TriageLogic.canFinish1Mp(cutJob, cutDraft, info))
        assertTrue(TriageLogic.canChainRefineCut(cutJob, cutDraft, info))
        assertTrue(TriageLogic.canMarkCutOk(cutJob, cutDraft))

        val cutFull = take(2, sampleSteps = null, megapixels = 0.4)
        assertFalse(TriageLogic.canChainRefineCut(cutJob, cutFull, info))
        assertTrue(TriageLogic.canDirectUpscale(cutJob, cutFull, info))

        val cutUpscaled = take(3, upscaledFrom = 2, upscalePreset = "RelayVSR 2x")
        assertFalse(TriageLogic.canDirectUpscale(cutJob, cutUpscaled, info))
        assertEquals(listOf("2倍"), TriageLogic.takeBadges(cutUpscaled))
    }

    @Test
    fun neighborTakeSelectsNextThenPreviousOrNull() {
        val takes = listOf(take(1), take(4), take(7))
        assertEquals(4, TriageLogic.neighborTake(takes, 1))
        assertEquals(7, TriageLogic.neighborTake(takes, 4))
        assertEquals(4, TriageLogic.neighborTake(takes, 7))
        assertNull(TriageLogic.neighborTake(listOf(take(1)), 1))
    }

    @Test
    fun orderedTakesGroupByOfferedModelOrder() {
        val t1 = take(1, model = info.models[1])
        val t2 = take(2, model = info.models[0])
        val t3 = take(3, model = info.models[1])
        val j = job("j1", takes = listOf(t1, t2, t3))
        assertEquals(listOf(2, 1, 3), TriageLogic.orderedTakes(j, info).map { it.n })
    }

    @Test
    fun takeQualityPreservesDraftQualityWhenViewingUpscaledTake() {
        val draft = take(1, sampleSteps = 2, megapixels = 0.2)
        val finished = take(2, upscaleMegapixels = 1.0, upscalePreset = "SeedVR2(FP16) 3B")
        val j = job("j1", takes = listOf(draft, finished))
        assertEquals(
            TakeQualityOpts(steps = 2, megapixels = 0.2, count = 3),
            TriageLogic.rerollQualityOpts(j, finished, count = 3),
        )
    }

    @Test
    fun resolveUpscaleSelectionFallsBackToServerDefaultsThenFirst() {
        assertEquals(
            UpscaleSelection("SeedVR2(FP16) 3B", "RelayVSR 2x"),
            TriageLogic.resolveUpscaleSelection(UpscaleSelection(null, null), info),
        )
        assertEquals(
            UpscaleSelection("SPAN 2x", "RelayVSR 2x"),
            TriageLogic.resolveUpscaleSelection(UpscaleSelection("SPAN 2x", "deleted-preset"), info),
        )
    }

    @Test
    fun previewSequencePrefersStoryboardCutsAndFallsBackToDoneVideos() {
        val kf1 = job("kf1", kind = Kind.STILL, milestone = true)
        val kf2 = job("kf2", kind = Kind.STILL, milestone = true)
        val cut = job("cut1", kind = Kind.VIDEO, between = "kf1" to "kf2", milestone = true)
        val rough = job("rough1", kind = Kind.VIDEO)

        assertEquals(listOf("cut1"), TriageLogic.previewVideos(listOf(kf1, kf2, cut, rough)).map { it.id })
        assertEquals(listOf("rough1"), TriageLogic.previewVideos(listOf(rough)).map { it.id })
    }

    @Test
    fun lastFrameComparisonRequiresTwoDoneVideoTakesAndComputesColumns() {
        val oneDone = job("v1", takes = listOf(take(1), take(2, phase = Phase.GENERATING)))
        assertFalse(TriageLogic.canCompareLastFrames(oneDone))

        val twoDone = job(
            "v2",
            takes = listOf(
                take(1, model = info.models[1]),
                take(2, model = info.models[0]),
                take(3, phase = Phase.FAILED, model = info.models[0]),
            ),
        )
        assertTrue(TriageLogic.canCompareLastFrames(twoDone))
        assertEquals(listOf(2, 1), TriageLogic.lastFrameTakes(twoDone, info).map { it.n })

        val stillMulti = job("s1", kind = Kind.STILL, takes = listOf(take(1), take(2)))
        assertFalse(TriageLogic.canCompareLastFrames(stillMulti))

        assertEquals(2, TriageLogic.lastFrameColumns("wide", 390))
        assertEquals(2, TriageLogic.lastFrameColumns("tall", 390))
        assertEquals(3, TriageLogic.lastFrameColumns("tall", 440))
        assertEquals(3, TriageLogic.lastFrameColumns("wide", 720))
        assertEquals(4, TriageLogic.lastFrameColumns("tall", 720))
    }

    @Test
    fun buildRetakeDraftPreservesDraftQualityPicturesCutAndFallsBackModel() {
        val draftTake = take(1, model = VideoModel("RemovedModel", "old.safetensors", 8), sampleSteps = 2, megapixels = 0.2)
        val upTake = take(2, model = info.models[1], upscaleMegapixels = 1.0, upscalePreset = "SeedVR2(FP16) 3B")
        val roughJob = job("r9", takes = listOf(draftTake, upTake)).copy(
            setting = "灰色のスタジオ背景",
            instruction = "右手を振る",
            pictures = JobPictures(
                first = Picture("first.png", 480, 864),
                refs = listOf(Picture("ref1.png", 512, 512), Picture("ref2.png", 512, 512)),
            ),
        )

        val draftFromUp = TriageLogic.buildRetakeDraft(roughJob, upTake, info)
        assertEquals(Kind.VIDEO, draftFromUp.kind)
        assertEquals("灰色のスタジオ背景", draftFromUp.setting)
        assertEquals("右手を振る", draftFromUp.instruction)
        assertEquals(5, draftFromUp.seconds)
        assertEquals("tall", draftFromUp.shape)
        assertEquals("V1.0", draftFromUp.model)
        assertEquals(2, draftFromUp.sampleSteps)
        assertEquals(0.2, draftFromUp.megapixels ?: 0.0, 1e-6)
        assertFalse(draftFromUp.cut)
        assertEquals("job:r9/first.png", draftFromUp.firstRef)
        assertNull(draftFromUp.lastRef)
        assertEquals(listOf("job:r9/ref1.png", "job:r9/ref2.png"), draftFromUp.refPics)

        // When viewed take's model is no longer offered, fall back to first offered model
        val draftRemoved = TriageLogic.buildRetakeDraft(roughJob, draftTake, info)
        assertEquals("Tri-PRISM", draftRemoved.model)

        // Production cut carries cut=true, between, and last frame
        val cutJob = job("c9", takes = listOf(take(1, sampleSteps = 2, megapixels = 0.4)), cut = true, between = "kf1" to "kf2").copy(
            pictures = JobPictures(
                first = Picture("first.png", 480, 864),
                last = Picture("last.png", 480, 864),
            ),
        )
        val cutDraft = TriageLogic.buildRetakeDraft(cutJob, cutJob.takes.first(), info)
        assertTrue(cutDraft.cut)
        assertEquals("kf1" to "kf2", cutDraft.between)
        assertEquals("job:c9/first.png", cutDraft.firstRef)
        assertEquals("job:c9/last.png", cutDraft.lastRef)
        assertEquals(0.4, cutDraft.megapixels ?: 0.0, 1e-6)

        // Multi-step still preserves base, refs, and extra steps
        val stillJob = job("s9", kind = Kind.STILL, takes = listOf(Take(1, 1L, Phase.DONE, "tmp/s.png", imageModel = info.imageModels[0]))).copy(
            instruction = "髪を白くする",
            pictures = JobPictures(base = Picture("base.png", 1024, 1024), refs = listOf(Picture("ref1.png", 512, 512))),
            steps = listOf(JobStep("背景を夜にする", listOf(Picture("step2-ref1.png", 512, 512)))),
        )
        val stillDraft = TriageLogic.buildRetakeDraft(stillJob, stillJob.takes.first(), info)
        assertEquals(Kind.STILL, stillDraft.kind)
        assertEquals("Omni", stillDraft.model)
        assertEquals("job:s9/base.png", stillDraft.baseRef)
        assertEquals(listOf("job:s9/ref1.png"), stillDraft.refPics)
        assertEquals(1, stillDraft.steps.size)
        assertEquals("背景を夜にする", stillDraft.steps[0].instruction)
        assertEquals(listOf("job:s9/step2-ref1.png"), stillDraft.steps[0].refPics)
    }

    @Test
    fun canListScrollUpAllowsRefreshOnlyWhenFirstItemTopIsInsideViewport() {
        // Empty list: allow pull-to-refresh on empty view
        assertFalse(TriageLogic.canListScrollUp(childCount = 0, firstVisiblePosition = 0, firstChildTop = 0, listPaddingTop = 18))

        // First item sits cleanly at or below top padding: allow pull-to-refresh
        assertFalse(TriageLogic.canListScrollUp(childCount = 6, firstVisiblePosition = 0, firstChildTop = 18, listPaddingTop = 18))
        assertFalse(TriageLogic.canListScrollUp(childCount = 6, firstVisiblePosition = 0, firstChildTop = 24, listPaddingTop = 18))

        // First item partially scrolled above top padding (even by 1px): block pull-to-refresh so upward scroll wins
        assertTrue(TriageLogic.canListScrollUp(childCount = 6, firstVisiblePosition = 0, firstChildTop = 17, listPaddingTop = 18))
        assertTrue(TriageLogic.canListScrollUp(childCount = 6, firstVisiblePosition = 0, firstChildTop = -40, listPaddingTop = 18))

        // Scrolled past first item: block pull-to-refresh regardless of visible child top
        assertTrue(TriageLogic.canListScrollUp(childCount = 6, firstVisiblePosition = 1, firstChildTop = 18, listPaddingTop = 18))
        assertTrue(TriageLogic.canListScrollUp(childCount = 6, firstVisiblePosition = 4, firstChildTop = 0, listPaddingTop = 18))
    }
}
