package dev.miyabisun.videodesk

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class JsonCodecTest {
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
        assertEquals("RelayVSR 2x", info.defaultCutUpscale)
        assertEquals("Tri-PRISM", info.models.single().name)
        assertEquals("Omni", info.imageModels.single().name)
    }

    @Test
    fun parsesJobsTakesAndOptionalFields() {
        val raw = """
            [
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
            ]
        """.trimIndent()
        val jobs = JsonCodec.parseJobs(raw)
        assertEquals(1, jobs.size)
        val job = jobs.single()
        assertEquals("job-1", job.id)
        assertEquals("夕方の教室", job.setting)
        assertEquals("kf-1" to "kf-2", job.between)
        assertEquals("first.png", job.pictures.first?.file)
        assertTrue(job.milestone)
        assertFalse(job.archived)
        assertEquals(2, job.takes.size)
        assertEquals(2, job.takes[0].sampleSteps)
        assertNull(job.takes[0].upscalePreset)
        assertTrue(job.takes[1].upscale)
        assertEquals("RelayVSR 2x", job.takes[1].upscalePreset)
    }
}
