package uk.vojt.denis.thermopro.monitor

import java.time.Instant
import java.time.ZoneId
import java.time.ZoneOffset
import kotlin.math.roundToLong

internal data class HistorySpan(val from: Long, val to: Long) {
    val length: Long get() = to - from

    fun fraction(time: Double): Double = (time - from) / length

    fun at(fraction: Double): Double = from + length * fraction

    fun transform(anchor: Double, pan: Double, zoom: Double, bounds: HistorySpan): HistorySpan {
        val minimum = minOf(600L, bounds.length, length)
        val width = (length / zoom).roundToLong().coerceIn(minimum, bounds.length)
        val start = (at(anchor) - width * (anchor + pan)).roundToLong()
            .coerceIn(bounds.from, bounds.to - width)
        return HistorySpan(start, start + width)
    }
}

// The picker encodes calendar dates at UTC midnight. Query whole days in local time.
internal fun historyDates(startMillis: Long, endMillis: Long, zone: ZoneId, now: Long): HistorySpan? {
    fun date(millis: Long) = Instant.ofEpochMilli(millis).atOffset(ZoneOffset.UTC).toLocalDate()
    val start = date(startMillis).atStartOfDay(zone).toEpochSecond()
    val end = date(endMillis).plusDays(1).atStartOfDay(zone).toEpochSecond().coerceAtMost(now)
    return if (start < end) HistorySpan(start, end) else null
}
