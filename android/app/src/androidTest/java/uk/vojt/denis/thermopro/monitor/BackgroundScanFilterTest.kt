package uk.vojt.denis.thermopro.monitor

import android.bluetooth.le.ScanFilter
import android.bluetooth.le.ScanRecord
import android.os.Parcel
import androidx.test.filters.SdkSuppress
import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Test

@SdkSuppress(minSdkVersion = 33)
class BackgroundScanFilterTest {
    @Test
    fun manufacturerDataFilterSurvivesTransferToBluetoothService() {
        val parcel = Parcel.obtain()
        try {
            BluetoothScan.backgroundScanFilter().writeToParcel(parcel, 0)
            parcel.setDataPosition(0)
            val filter = ScanFilter.CREATOR.createFromParcel(parcel)
            assertEquals(ScanRecord.DATA_TYPE_MANUFACTURER_SPECIFIC_DATA, filter.advertisingDataType)
            assertArrayEquals(byteArrayOf(0), filter.advertisingDataMask)
        } finally {
            parcel.recycle()
        }
    }
}
