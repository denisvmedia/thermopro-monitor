package uk.vojt.denis.thermopro.monitor

import android.app.Application
import android.content.Context

class HeatPlanApplication : Application() {
    internal val bluetooth by lazy { BluetoothCollection(this) }

    override fun onCreate() {
        super.onCreate()
        RustTls.initialize(this)
    }
}

internal object RustTls {
    fun initialize(context: Context) {
        System.loadLibrary("thermopro_ffi")
        init(context.applicationContext)
    }

    @JvmStatic
    private external fun init(context: Context)
}
