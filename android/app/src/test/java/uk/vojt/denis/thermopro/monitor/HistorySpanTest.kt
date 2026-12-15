package uk.vojt.denis.thermopro.monitor

import java.time.Instant
import java.time.ZoneId
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class HistorySpanTest {
    private val bounds = HistorySpan(0, 100_000)

    @Test
    fun zoomKeepsTheTimeUnderThePinch() {
        val original = HistorySpan(40_000, 50_000)
        val next = original.transform(anchor = .25, pan = 0.0, zoom = 2.0, bounds)
        assertEquals(5_000L, next.length)
        assertEquals(original.at(.25), next.at(.25), 0.0)
    }

    @Test
    fun panningStopsAtTheBoundsAndZoomHasAMinimumDuration() {
        val original = HistorySpan(40_000, 50_000)
        assertEquals(HistorySpan(0, 10_000), original.transform(.5, 10.0, 1.0, bounds))
        assertEquals(HistorySpan(90_000, 100_000), original.transform(.5, -10.0, 1.0, bounds))
        assertEquals(600L, original.transform(.5, 0.0, 1_000.0, bounds).length)
    }

    @Test
    fun calendarDatesFollowLocalMidnightAcrossDaylightSaving() {
        val day = Instant.parse("2026-03-29T00:00:00Z").toEpochMilli()
        val zone = ZoneId.of("Europe/Prague")
        val from = Instant.parse("2026-03-28T23:00:00Z").epochSecond
        val to = Instant.parse("2026-03-29T22:00:00Z").epochSecond
        assertEquals(HistorySpan(from, to), historyDates(day, day, zone, to + 1))
        assertEquals(HistorySpan(from, to - 300), historyDates(day, day, zone, to - 300))
        assertNull(historyDates(day, day, zone, from - 1))
    }
}
