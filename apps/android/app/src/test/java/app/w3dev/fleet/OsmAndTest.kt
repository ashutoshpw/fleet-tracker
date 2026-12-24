package app.w3dev.fleet

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import kotlin.random.Random

class OsmAndTest {

    private val fix = Fix(
        time = 1_766_582_400_123L,
        latitude = 28.6139,
        longitude = 77.209,
        altitude = 216.5,
        speedMetersPerSecond = 10f,
        bearing = 90f,
        accuracy = 4.5f,
        battery = 81,
        charging = false,
    )

    @Test
    fun buildsQueryInTraccarUnits() {
        assertEquals(
            "id=1234567890&timestamp=1766582400&lat=28.6139&lon=77.209&speed=19.43844" +
                "&bearing=90&altitude=216.5&accuracy=4.5&batt=81&charge=false",
            OsmAnd.query("1234567890", fix),
        )
    }

    @Test
    fun leavesOutUnknownFields() {
        val bare = Fix(time = 1_000L, latitude = -33.5, longitude = 151.25)
        assertEquals("id=abc&timestamp=1&lat=-33.5&lon=151.25", OsmAnd.query("abc", bare))
    }

    @Test
    fun encodesDeviceId() {
        assertTrue(OsmAnd.query("a b&c", fix).startsWith("id=a+b%26c&"))
    }

    @Test
    fun buildsUrl() {
        assertEquals(
            "https://fleet.example.com/?id=1&timestamp=1766582400&lat=28.6139&lon=77.209&speed=19.43844" +
                "&bearing=90&altitude=216.5&accuracy=4.5&batt=81&charge=false",
            OsmAnd.url(" https://fleet.example.com/ ", "1", fix),
        )
    }

    @Test
    fun rejectsBadServers() {
        assertNull(OsmAnd.url("fleet.example.com", "1", fix))
        assertFalse(OsmAnd.isValidServer("https://x.com/?a=1"))
        assertFalse(OsmAnd.isValidServer("https://"))
        assertTrue(OsmAnd.isValidServer("http://10.0.0.2:5055"))
    }

    @Test
    fun settingsValidation() {
        val ok = Settings("https://x.example.com", "123", 30, 0, Accuracy.HIGH)
        assertTrue(ok.isValid())
        assertFalse(ok.copy(intervalSeconds = 0).isValid())
        assertFalse(ok.copy(distanceMeters = -1).isValid())
        assertFalse(ok.copy(deviceId = " ").isValid())
    }

    @Test
    fun deviceIdIsTenDigitsWithoutLeadingZero() {
        repeat(100) {
            val id = Settings.newDeviceId(Random(it))
            assertEquals(10, id.length)
            assertTrue(id.all(Char::isDigit))
            assertTrue(id[0] != '0')
        }
    }
}
