package dev.miyabisun.videodesk

import okhttp3.mockwebserver.MockResponse
import okhttp3.mockwebserver.MockWebServer
import org.json.JSONObject
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test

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

    @Test
    fun sendsRefineUpscaleSettleDeleteAndHoldRequests() {
        val jobJson = """
            {"id":"j1","created_unix":1,"instruction":"テスト","seconds":5,"shape":"tall",
             "kind":"video","label":"default","phase":"done","chosen":1,"using":1,"take":1,"last_take":1,
             "takes":[{"n":1,"seed":7,"phase":"done","video":"tmp/j1.mp4"}]}
        """.trimIndent()

        server.enqueue(MockResponse().setResponseCode(201).setBody(jobJson))
        api.refineTake("j1", 1, upscale = true, upscaleMegapixels = null, upscalePreset = "RelayVSR 2x")
        val refineReq = server.takeRequest()
        assertEquals("POST", refineReq.method)
        assertEquals("/api/jobs/j1/takes/1/refine", refineReq.path)
        val refineBody = JSONObject(refineReq.body.readUtf8())
        assertTrue(refineBody.getBoolean("upscale"))
        assertEquals("RelayVSR 2x", refineBody.getString("upscale_preset"))

        server.enqueue(MockResponse().setResponseCode(201).setBody(jobJson))
        api.upscaleTake("j1", 1, upscalePreset = "SPAN 2x")
        val upReq = server.takeRequest()
        assertEquals("/api/jobs/j1/takes/1/upscale", upReq.path)
        assertEquals("SPAN 2x", JSONObject(upReq.body.readUtf8()).getString("upscale_preset"))

        server.enqueue(MockResponse().setResponseCode(200).setBody(jobJson))
        api.chooseTake("j1", 1)
        val chooseReq = server.takeRequest()
        assertEquals("PATCH", chooseReq.method)
        assertEquals(1, JSONObject(chooseReq.body.readUtf8()).getInt("chosen"))

        server.enqueue(MockResponse().setResponseCode(204))
        assertNull(api.deleteTake("j1", 1))
        val delReq = server.takeRequest()
        assertEquals("DELETE", delReq.method)
        assertEquals("/api/jobs/j1/takes/1", delReq.path)

        server.enqueue(MockResponse().setResponseCode(200).setBody("""{"held":true,"making":0,"queued":3,"idle":true}"""))
        val hold = api.setHold(true)
        assertTrue(hold.held)
        assertEquals("PUT", server.takeRequest().method)
    }

    @Test
    fun capturesApiRefusalMessageOn400() {
        server.enqueue(
            MockResponse()
                .setResponseCode(400)
                .setBody("""{"error":"no_such_upscale_preset","message":"no preset"}"""),
        )
        val err = runCatching { api.upscaleTake("j1", 1, "ghost") }.exceptionOrNull()
        assertTrue(err is DeskRefusedException)
        assertEquals("no_such_upscale_preset", (err as DeskRefusedException).code)
    }
}
