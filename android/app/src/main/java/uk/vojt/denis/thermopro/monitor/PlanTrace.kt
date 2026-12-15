package uk.vojt.denis.thermopro.monitor

import android.content.ContentResolver
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.graphics.ImageDecoder
import android.net.Uri
import android.os.Build
import android.util.AtomicFile
import java.io.FileNotFoundException

private const val TRACE_EDGE = 2048

internal fun readTrace(file: AtomicFile): Bitmap? = try {
    file.openRead().use(BitmapFactory::decodeStream)
} catch (_: FileNotFoundException) {
    null
}

internal fun decodeTrace(resolver: ContentResolver, uri: Uri): Bitmap {
    if (Build.VERSION.SDK_INT >= 28) {
        return ImageDecoder.decodeBitmap(ImageDecoder.createSource(resolver, uri)) { decoder, header, _ ->
            val size = header.size
            val scale = (TRACE_EDGE.toFloat() / maxOf(size.width, size.height)).coerceAtMost(1f)
            if (scale < 1f) decoder.setTargetSize(
                (size.width * scale).toInt().coerceAtLeast(1),
                (size.height * scale).toInt().coerceAtLeast(1),
            )
            decoder.allocator = ImageDecoder.ALLOCATOR_SOFTWARE
        }
    }
    val bounds = BitmapFactory.Options().apply { inJustDecodeBounds = true }
    resolver.openInputStream(uri)?.use { BitmapFactory.decodeStream(it, null, bounds) }
    check(bounds.outWidth > 0 && bounds.outHeight > 0) { "Could not open the picture." }
    val options = BitmapFactory.Options()
    while (maxOf(bounds.outWidth, bounds.outHeight) / options.inSampleSize.coerceAtLeast(1) > TRACE_EDGE) {
        options.inSampleSize = options.inSampleSize.coerceAtLeast(1) * 2
    }
    return requireNotNull(resolver.openInputStream(uri)?.use { BitmapFactory.decodeStream(it, null, options) }) {
        "Could not open the picture."
    }
}

internal fun writeTrace(file: AtomicFile, bitmap: Bitmap) {
    val output = file.startWrite()
    try {
        check(bitmap.compress(Bitmap.CompressFormat.PNG, 100, output)) { "Could not save the picture." }
        file.finishWrite(output)
    } catch (e: Exception) {
        file.failWrite(output)
        throw e
    }
}
