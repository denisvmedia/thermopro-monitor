package uk.vojt.denis.thermopro.monitor

import android.graphics.Bitmap
import androidx.compose.ui.graphics.asAndroidBitmap
import androidx.compose.ui.test.SemanticsNodeInteraction
import androidx.compose.ui.test.captureToImage
import java.io.File

internal fun SemanticsNodeInteraction.saveScreenshot(directory: File, name: String) {
    captureToImage().asAndroidBitmap().savePng(directory, name)
}

internal fun Bitmap.savePng(directory: File, name: String) {
    File(directory, name).outputStream().use {
        check(compress(Bitmap.CompressFormat.PNG, 100, it))
    }
}
