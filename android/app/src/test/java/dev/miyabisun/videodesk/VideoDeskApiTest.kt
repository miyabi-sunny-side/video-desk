package dev.miyabisun.videodesk

import okhttp3.mockwebserver.MockResponse
import okhttp3.mockwebserver.MockWebServer
import org.json.JSONObject
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test
import java.io.File

class VideoDeskApiTest {
    private lateinit var server: MockWebServer
    private lateinit var api: VideoDeskApi

    @Before
    fun setUp() {
        server = MockWebServer()
        server.start()
        api = VideoDeskApi(listOf(server.url("").toString().trimEnd('/')))
    }

    @After
    fun tearDown() {
        server.shutdown()
    }

    private fun sampleBody(name: String): String {
        var dir: File? = File(System.getProperty("user.dir") ?: ".").canonicalFile
        while (dir != null) {
            val f = File(dir, "client/src/testing/samples/$name")
            if (f.isFile) return JSONObject(f.readText(Charsets.UTF_8)).get("body").toString()
            dir = dir.parentFile
        }
        error("Sample not found: $name")
    }

    @Test
    fun fetchesWrappedLabelsAndJobsFromRealContractPayloads() {
        server.enqueue(MockResponse().setResponseCode(200).setBody(sampleBody("labels.json")))
        val labels = api.labels()
        val labelReq = server.takeRequest()
        assertEquals("GET", labelReq.method)
        assertEquals("/api/labels", labelReq.path)
        assertEquals("default", labels.single().id)
        assertEquals("未分類", labels.single().name)

        server.enqueue(MockResponse().setResponseCode(200).setBody(sampleBody("jobs.done.json")))
        val jobs = api.jobs("id-2")
        val jobsReq = server.takeRequest()
        assertEquals("GET", jobsReq.method)
        assertEquals("/api/jobs?label=id-2", jobsReq.path)
        assertEquals("id-1", jobs.single().id)
    }

    @Test
    fun sendsRealNewHoldBodyOnPauseAndEmptyDeleteOnResume() {
        server.enqueue(MockResponse().setResponseCode(200).setBody(sampleBody("hold-placed.json")))
        val held = api.setHold(true)
        assertTrue(held.held)
        val putReq = server.takeRequest()
        assertEquals("PUT", putReq.method)
        assertEquals("/api/hold", putReq.path)
        val holdBody = JSONObject(putReq.body.readUtf8())
        assertEquals("画面", holdBody.getString("by"))
        assertEquals("画面から", holdBody.getString("reason"))
        assertTrue(holdBody.isNull("minutes"))

        server.enqueue(MockResponse().setResponseCode(200).setBody(sampleBody("hold-lifted.json")))
        val resumed = api.setHold(false)
        assertFalse(resumed.held)
        val delReq = server.takeRequest()
        assertEquals("DELETE", delReq.method)
        assertEquals("/api/hold", delReq.path)
        assertEquals(0L, delReq.bodySize)
    }

    @Test
    fun sendsRefineUpscaleSettleDeleteAndChooseRequests() {
        val jobJson = sampleBody("chosen.json")

        server.enqueue(MockResponse().setResponseCode(201).setBody(sampleBody("refined.json")))
        api.refineTake("id-6", 1, upscale = true, upscaleMegapixels = null, upscalePreset = "RelayVSR 2x")
        val refineReq = server.takeRequest()
        assertEquals("POST", refineReq.method)
        assertEquals("/api/jobs/id-6/takes/1/refine", refineReq.path)
        val refineBody = JSONObject(refineReq.body.readUtf8())
        assertTrue(refineBody.getBoolean("upscale"))
        assertEquals("RelayVSR 2x", refineBody.getString("upscale_preset"))

        server.enqueue(MockResponse().setResponseCode(201).setBody(sampleBody("upscaled.json")))
        api.upscaleTake("id-6", 2, upscalePreset = "SPAN 2x")
        val upReq = server.takeRequest()
        assertEquals("/api/jobs/id-6/takes/2/upscale", upReq.path)
        assertEquals("SPAN 2x", JSONObject(upReq.body.readUtf8()).getString("upscale_preset"))

        server.enqueue(MockResponse().setResponseCode(200).setBody(jobJson))
        api.chooseTake("id-1", 2)
        val chooseReq = server.takeRequest()
        assertEquals("PATCH", chooseReq.method)
        assertEquals(2, JSONObject(chooseReq.body.readUtf8()).getInt("chosen"))

        server.enqueue(MockResponse().setResponseCode(200).setBody(sampleBody("settled.json")))
        val settled = api.settleTake("id-1", 2)
        assertEquals(2, settled.chosen)
        assertEquals("/api/jobs/id-1/takes/2/settle", server.takeRequest().path)

        server.enqueue(MockResponse().setResponseCode(204))
        assertNull(api.deleteTake("id-1", 3))
        val delReq = server.takeRequest()
        assertEquals("DELETE", delReq.method)
        assertEquals("/api/jobs/id-1/takes/3", delReq.path)

        server.enqueue(MockResponse().setResponseCode(202).setBody(sampleBody("take-stopping.json")))
        val stopping = api.deleteTake("id-2", 5)
        assertNotNull(stopping)
        assertTrue(stopping!!.takes.first { it.n == 5 }.stopping)
    }

    @Test
    fun capturesApiRefusalMessageOn400And404() {
        server.enqueue(
            MockResponse()
                .setResponseCode(400)
                .setBody("""{"error":"no_such_upscale_preset","message":"no preset"}"""),
        )
        val err = runCatching { api.upscaleTake("j1", 1, "ghost") }.exceptionOrNull()
        assertTrue(err is DeskRefusedException)
        assertEquals("no_such_upscale_preset", (err as DeskRefusedException).code)

        server.enqueue(
            MockResponse()
                .setResponseCode(404)
                .setBody("""{"error":"not_found","message":"no such job"}"""),
        )
        val notFound = runCatching { api.chooseTake("gone", 1) }.exceptionOrNull()
        assertTrue(notFound is DeskRefusedException)
        assertEquals("対象はすでに削除されています", notFound!!.message)
    }

    @Test
    fun createsRetakeVideoAndStillJobsWithMultipartFields() {
        server.enqueue(MockResponse().setResponseCode(201).setBody(sampleBody("ordered.json")))
        val created = api.createJob(
            RetakeDraft(
                kind = Kind.VIDEO,
                label = "scene-1",
                setting = "灰色のスタジオ",
                instruction = "右手を大きく振る",
                seconds = 3,
                shape = "tall",
                model = "TenStrip/10Eros-Max Orthfix",
                count = 3,
                sampleSteps = 2,
                megapixels = 0.2,
                cut = true,
                between = "kf-1" to "kf-2",
                firstRef = "job:old-1/first.png",
                lastRef = "job:old-1/last.png",
                refPics = listOf("job:old-1/ref1.png"),
            ),
        )
        assertEquals("id-1", created.id)
        val req = server.takeRequest()
        assertEquals("POST", req.method)
        assertEquals("/api/jobs", req.path)
        val body = req.body.readUtf8()
        fun hasPart(raw: String, name: String, value: String): Boolean {
            val pattern = Regex(
                """Content-Disposition: form-data; name="${Regex.escape(name)}"\r\n(?:[^\r\n]+\r\n)*\r\n${Regex.escape(value)}\r\n""",
            )
            return pattern.containsMatchIn(raw)
        }
        assertTrue(hasPart(body, "kind", "video"))
        assertTrue(hasPart(body, "label", "scene-1"))
        assertTrue(hasPart(body, "setting", "灰色のスタジオ"))
        assertTrue(hasPart(body, "instruction", "右手を大きく振る"))
        assertTrue(hasPart(body, "seconds", "3"))
        assertTrue(hasPart(body, "shape", "tall"))
        assertTrue(hasPart(body, "model", "TenStrip/10Eros-Max Orthfix"))
        assertTrue(hasPart(body, "count", "3"))
        assertTrue(hasPart(body, "steps", "2"))
        assertTrue(hasPart(body, "megapixels", "0.2"))
        assertTrue(hasPart(body, "cut", "true"))
        assertTrue(hasPart(body, "between_first", "kf-1"))
        assertTrue(hasPart(body, "between_last", "kf-2"))
        assertTrue(hasPart(body, "first", "job:old-1/first.png"))
        assertTrue(hasPart(body, "last", "job:old-1/last.png"))
        assertTrue(hasPart(body, "ref", "job:old-1/ref1.png"))

        server.enqueue(MockResponse().setResponseCode(201).setBody(sampleBody("ordered.still.json")))
        api.createJob(
            RetakeDraft(
                kind = Kind.STILL,
                label = "scene-1",
                instruction = "帽子を赤くする",
                shape = "square",
                model = "画像 A",
                count = 2,
                baseRef = "job:s-1/base.png",
                refPics = listOf("job:s-1/ref1.png"),
                steps = listOf(RetakeStep("背景を夕焼けにする", listOf("job:s-1/step2-ref1.png"))),
            ),
        )
        val stillBody = server.takeRequest().body.readUtf8()
        assertTrue(hasPart(stillBody, "kind", "still"))
        assertTrue(hasPart(stillBody, "base", "job:s-1/base.png"))
        assertTrue(hasPart(stillBody, "step", "背景を夕焼けにする"))
        assertTrue(hasPart(stillBody, "ref", "job:s-1/step2-ref1.png"))
        assertTrue(hasPart(stillBody, "count", "2"))
    }
}
