package dev.miyabisun.videodesk

import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import java.io.File

class JsonCodecTest {
    private fun samplesDir(): File {
        var dir: File? = File(System.getProperty("user.dir") ?: ".").canonicalFile
        while (dir != null) {
            val candidate = File(dir, "client/src/testing/samples")
            if (candidate.isDirectory) return candidate
            dir = dir.parentFile
        }
        error("Could not locate client/src/testing/samples from ${System.getProperty("user.dir")}")
    }

    private fun sampleBody(name: String): String {
        val file = File(samplesDir(), name)
        assertTrue("Missing server contract sample: ${file.path}", file.isFile)
        val envelope = JSONObject(file.readText(Charsets.UTF_8))
        return envelope.get("body").toString()
    }

    @Test
    fun parsesRealLabelsSamples() {
        val labels = JsonCodec.parseLabels(sampleBody("labels.json"))
        assertEquals(1, labels.size)
        assertEquals("default", labels.single().id)
        assertEquals("未分類", labels.single().name)
        assertFalse(labels.single().r18)
        assertEquals(0, labels.single().jobs)
        assertEquals(0, labels.single().videos)

        val zoned = JsonCodec.parseLabels(sampleBody("labels.zoning.json"))
        assertTrue("Expected multiple labels in labels.zoning.json", zoned.size >= 2)
        assertTrue("Expected at least one R18 label in labels.zoning.json", zoned.any { it.r18 })
    }

    @Test
    fun parsesRealInfoSamples() {
        val info = JsonCodec.parseInfo(sampleBody("info.json"))
        assertEquals(24, info.fps)
        assertEquals(0.4, info.videoMegapixels, 1e-6)
        assertEquals(listOf(1, 3, 5, 8), info.seconds)
        assertEquals(5, info.defaultSeconds)
        assertTrue(info.upscale)
        assertTrue(info.models.isNotEmpty())
        assertTrue(info.imageModels.isNotEmpty())
        assertNull(info.defaultRoughUpscale)
        assertNull(info.defaultCutUpscale)

        val one = JsonCodec.parseInfo(sampleBody("info.one.json"))
        assertEquals(1, one.models.size)
    }

    @Test
    fun parsesInfoWithUpscalePresetsAndModels() {
        val raw = """
            {
              "version": "0.1.96",
              "fps": 24,
              "video_megapixels": 0.4,
              "upscale": true,
              "upscale_presets": [
                {"name": "RelayVSR 2x", "kind": "relay_vsr"},
                {"name": "SPAN 2x", "kind": "model"}
              ],
              "default_rough_upscale": "SPAN 2x",
              "default_cut_upscale": "RelayVSR 2x",
              "models": [
                {"name": "Tri-PRISM", "unet": "tri.safetensors", "steps": 8, "sampler": "lcm", "scheduler": "simple"}
              ],
              "image_models": [
                {"name": "Omni", "unet": "omni.safetensors", "family": "qwen-image-2.1"}
              ]
            }
        """.trimIndent()
        val info = JsonCodec.parseInfo(raw)
        assertEquals("0.1.96", info.version)
        assertEquals(24, info.fps)
        assertEquals(0.4, info.videoMegapixels, 1e-6)
        assertTrue(info.upscale)
        assertEquals(2, info.upscalePresets.size)
        assertEquals("relay_vsr", info.upscalePresets[0].kind)
        assertEquals("RelayVSR 2x", info.defaultCutUpscale)
        assertEquals("Tri-PRISM", info.models.single().name)
        assertEquals("Omni", info.imageModels.single().name)
    }

    @Test
    fun parsesAllRealJobsListSamplesFromRustServer() {
        val jobFiles = samplesDir().listFiles { f ->
            f.isFile && f.name.startsWith("jobs.") && f.name.endsWith(".json")
        }?.sortedBy { it.name }.orEmpty()
        assertTrue("Expected jobs.*.json contract samples", jobFiles.size >= 20)

        for (file in jobFiles) {
            val jobs = JsonCodec.parseJobs(sampleBody(file.name))
            assertTrue("Expected non-empty jobs list in ${file.name}", jobs.isNotEmpty())
            assertTrue("Expected non-blank job id in ${file.name}", jobs.all { it.id.isNotBlank() })
        }

        val done = JsonCodec.parseJobs(sampleBody("jobs.done.json")).single()
        assertEquals("id-1", done.id)
        assertEquals(Kind.VIDEO, done.kind)
        assertEquals(Phase.DONE, done.phase)
        assertEquals(1, done.using)
        assertNull(done.chosen)
        assertEquals("本体 A", done.takes.single().model?.name)

        val pics = JsonCodec.parseJobs(sampleBody("jobs.pictures.json")).single()
        assertEquals("first.png", pics.pictures.first?.file)
        assertEquals(32, pics.pictures.first?.width)
        assertEquals(listOf("ref1.png"), pics.pictures.refs.map { it.file })

        val stillSteps = JsonCodec.parseJobs(sampleBody("jobs.still-steps.json")).single()
        assertEquals(2, stillSteps.steps.size)
        assertEquals("帽子をかぶせる", stillSteps.steps[0].instruction)
        assertEquals(listOf("step2-ref1.png"), stillSteps.steps[0].refs.map { it.file })
        assertEquals("背景を夜にする", stillSteps.steps[1].instruction)

        val still = JsonCodec.parseJobs(sampleBody("jobs.still-takes.json")).single()
        assertEquals(Kind.STILL, still.kind)
        assertEquals(3, still.takes.size)
        assertEquals("画像 A", still.takes.first().imageModel?.name)

        val templated = JsonCodec.parseJobs(sampleBody("jobs.still-templates.json")).single()
        assertTrue("Expected templated still job to set hasTemplates", templated.hasTemplates)
    }

    @Test
    fun parsesRealSingleJobAndHoldSamplesFromRustServer() {
        val chosen = JsonCodec.parseJob(sampleBody("chosen.json"))
        assertEquals(2, chosen.chosen)
        assertEquals(2, chosen.takes.size)

        val milestone = JsonCodec.parseJob(sampleBody("milestone.json"))
        assertTrue(milestone.milestone)
        assertEquals(2, milestone.takes.single().sampleSteps)

        val refined = JsonCodec.parseJob(sampleBody("refined.json"))
        assertEquals(2, refined.takes.size)
        assertEquals(Phase.QUEUED, refined.takes[1].phase)

        val upscaled = JsonCodec.parseJob(sampleBody("upscaled.json"))
        assertEquals(3, upscaled.takes.size)
        assertEquals(2, upscaled.takes[2].upscaledFrom)

        val settled = JsonCodec.parseJob(sampleBody("settled.json"))
        assertEquals(2, settled.chosen)
        assertEquals(1, settled.takes.size)

        val keyframe = JsonCodec.parseJob(sampleBody("keyframe.json"))
        assertEquals(Kind.STILL, keyframe.kind)
        assertTrue(keyframe.milestone)
        assertNull(keyframe.takes.single().imageModel)

        val stopping = JsonCodec.parseJob(sampleBody("take-stopping.json"))
        val stoppingTake = stopping.takes.first { it.n == 5 }
        assertTrue(stoppingTake.stopping)
        assertTrue(stoppingTake.discard)
        assertNotNull(stopping.takes.first { it.n == 2 }.failure)

        val delMaking = JsonCodec.parseJob(sampleBody("deleted.making.json"))
        assertTrue(delMaking.takes.single().stopping)

        val holdIdle = JsonCodec.parseHolding(sampleBody("hold.json"))
        assertFalse(holdIdle.held)
        assertTrue(holdIdle.idle)

        val holdPlaced = JsonCodec.parseHolding(sampleBody("hold-placed.json"))
        assertTrue(holdPlaced.held)

        val holdLifted = JsonCodec.parseHolding(sampleBody("hold-lifted.json"))
        assertFalse(holdLifted.held)
    }

    @Test
    fun parsesJobsWrapperWithBetweenAndUpscalePreset() {
        val raw = """
            {
              "jobs": [
                {
                  "id": "job-1",
                  "created_unix": 1700000000,
                  "instruction": "振り返って微笑む",
                  "setting": "夕方の教室",
                  "seconds": 5,
                  "shape": "tall",
                  "kind": "video",
                  "label": "default",
                  "phase": "done",
                  "chosen": 2,
                  "using": 2,
                  "take": 2,
                  "last_take": 2,
                  "milestone": true,
                  "cut": true,
                  "between": ["kf-1", "kf-2"],
                  "pictures": {
                    "first": {"file": "first.png", "width": 480, "height": 864},
                    "last": null,
                    "base": null
                  },
                  "takes": [
                    {
                      "n": 1,
                      "seed": 111,
                      "phase": "done",
                      "video": "tmp/job-1_00001_.mp4",
                      "sample_steps": 2,
                      "megapixels": 0.4,
                      "model": {"name": "Tri-PRISM", "unet": "tri.safetensors", "steps": 8}
                    },
                    {
                      "n": 2,
                      "seed": 111,
                      "phase": "done",
                      "video": "tmp/job-1-t2_00001_.mp4",
                      "upscale": true,
                      "upscale_preset": "RelayVSR 2x",
                      "model": {"name": "Tri-PRISM", "unet": "tri.safetensors", "steps": 8}
                    }
                  ]
                }
              ],
              "videos": ["job-1"]
            }
        """.trimIndent()
        val jobs = JsonCodec.parseJobs(raw)
        assertEquals(1, jobs.size)
        val job = jobs.single()
        assertEquals("job-1", job.id)
        assertEquals("夕方の教室", job.setting)
        assertEquals("kf-1" to "kf-2", job.between)
        assertEquals("first.png", job.pictures.first?.file)
        assertTrue(job.milestone)
        assertTrue(job.cut)
        assertFalse(job.archived)
        assertEquals(2, job.takes.size)
        assertEquals(2, job.takes[0].sampleSteps)
        assertNull(job.takes[0].upscalePreset)
        assertTrue(job.takes[1].upscale)
        assertEquals("RelayVSR 2x", job.takes[1].upscalePreset)
    }
}
