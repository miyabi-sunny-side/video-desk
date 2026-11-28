package dev.miyabisun.videodesk

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class ServerConfigTest {
    @Test
    fun normalizesUrlsAndRejectsMalformedSchemes() {
        assertEquals("http://agent-hub:5018", ServerConfig.normalizeUrl("http://agent-hub:5018///"))
        assertEquals("http://agent-hub:5018", ServerConfig.normalizeUrl("agent-hub:5018"))
        assertNull(ServerConfig.normalizeUrl("ftp://agent-hub:5018"))
        assertNull(ServerConfig.normalizeUrl("   "))
    }

    @Test
    fun yamlRoundTripPreservesAllSettings() {
        val original = ServerConfig(
            primaryUrl = "http://agent-hub:5018",
            fallbackUrl = "http://192.0.2.10:5018",
            roughUpscale = "SeedVR2(FP16) 3B",
            cutUpscale = "RelayVSR 2x（H3向け・高速）",
            theme = ThemePref.DARK,
            defaultMuted = false,
            lastLabel = "scene-a",
        )
        val parsed = ServerConfig.parse(original.toYaml())
        assertEquals(original, parsed)
        assertEquals(
            listOf("http://agent-hub:5018", "http://192.0.2.10:5018"),
            parsed.candidateUrls,
        )
        assertFalse(parsed.defaultMuted)
        assertTrue(parsed.theme == ThemePref.DARK)
    }
}
