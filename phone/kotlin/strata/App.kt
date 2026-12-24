package strata

import android.app.Activity
import android.app.AppComponentFactory
import android.app.Application
import android.app.job.JobInfo
import android.app.job.JobParameters
import android.app.job.JobScheduler
import android.app.job.JobService
import android.content.ComponentName
import android.content.Intent
import android.util.Log
import kotlin.concurrent.thread

/** What stands here works without the Rust part. So a version that fails at its start can still be replaced by the next one. */
class App : Application() {
    val updates by lazy { Updates(this) }
    val starts by lazy { Starts(this, updates.current) }
    /** The screen the person sees now. */
    @Volatile var open: Activity? = null

    override fun onCreate() {
        super.onCreate()
        app = this
        // Android drops the job when the app is stopped by force, so ask for it again every time.
        val scheduler = getSystemService(JobScheduler::class.java)
        if (scheduler.getPendingJob(1) == null) scheduler.schedule(
            JobInfo.Builder(1, ComponentName(this, Sync::class.java))
                .setPeriodic(15 * 60_000L).setRequiredNetworkType(JobInfo.NETWORK_TYPE_ANY).setPersisted(true).build(),
        )
    }

    /** A screen that another one took over from ends after that one began. It must not stop what is the other's by then. */
    fun left(screen: Activity) {
        if (open != screen) return
        open = null
        updates.rest()
    }

    /** Opens the app anew, with the screen that fits now. */
    fun again() {
        // Every part of a download is told as well, and each would open it once more.
        updates.rest()
        startActivity(Intent(this, Main::class.java).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_ACTIVITY_CLEAR_TASK))
    }
}

lateinit var app: App
    private set

/** Shows the update screen in place of the app when there is a newer version, or when the app died at its last starts. */
class Parts : AppComponentFactory() {
    override fun instantiateActivity(loader: ClassLoader, name: String, intent: Intent?): Activity =
        if (name == Main::class.java.name && (app.updates.offer != null || app.starts.broken)) Renew() else super.instantiateActivity(loader, name, intent)
}

/** Every quarter of an hour, when Android allows it: look for a new version and fetch new entries. */
class Sync : JobService() {
    override fun onStartJob(params: JobParameters): Boolean {
        thread {
            try {
                // First, so that nothing in the Rust part can keep a new version away.
                app.updates.check()
                if (app.open == null) app.updates.installQuietly()
                if (!app.starts.broken) Native.sync()
            } catch (e: Exception) {
                Log.w("strata", "background: ${e.message}")
            } finally {
                jobFinished(params, false)
            }
        }
        return true
    }

    override fun onStopJob(params: JobParameters): Boolean {
        if (!app.starts.broken) Native.halt()
        return true
    }
}
