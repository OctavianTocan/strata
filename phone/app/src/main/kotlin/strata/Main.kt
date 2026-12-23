package strata

import android.app.Application
import android.app.job.JobInfo
import android.app.job.JobParameters
import android.app.job.JobScheduler
import android.app.job.JobService
import android.content.ComponentName
import android.content.Intent
import android.os.Bundle
import android.util.Log
import android.view.View
import android.view.ViewTreeObserver
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import kotlinx.coroutines.*

class App : Application() {
    val store by lazy { Store(this) }
    val link by lazy { Link(this, store) }
    val updates by lazy { Updates(this) }
    var visible = false

    override fun onCreate() {
        super.onCreate()
        // Android drops the job when the app is stopped by force, so ask for it again every time.
        val scheduler = getSystemService(JobScheduler::class.java)
        if (scheduler.getPendingJob(1) == null) scheduler.schedule(
            JobInfo.Builder(1, ComponentName(this, Sync::class.java))
                .setPeriodic(15 * 60_000L).setRequiredNetworkType(JobInfo.NETWORK_TYPE_ANY).setPersisted(true).build(),
        )
    }
}

class Main : ComponentActivity() {
    private val app get() = application as App
    private var work: Job? = null
    /** A pairing code from outside the app. It is only used after the person agrees. */
    private var offered by mutableStateOf<Code?>(null)

    override fun onCreate(saved: Bundle?) {
        super.onCreate(saved)
        enableEdgeToEdge()
        // Otherwise Android puts its own bar behind the three buttons.
        window.isNavigationBarContrastEnforced = false
        if (saved == null) offered = Code.from(intent.dataString)
        var ready = false
        setContent { Strata(app, offered, { ready = true }) { offered = null } }
        // Android's opening picture stays until the first entries are read, so the app never starts empty.
        val view = findViewById<View>(android.R.id.content)
        view.viewTreeObserver.addOnPreDrawListener(object : ViewTreeObserver.OnPreDrawListener {
            override fun onPreDraw() = ready.also { if (it) view.viewTreeObserver.removeOnPreDrawListener(this) }
        })
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        Code.from(intent.dataString)?.let { offered = it }
    }

    override fun onStart() {
        super.onStart()
        app.visible = true
        work = CoroutineScope(Dispatchers.Default).launch {
            launch { app.link.live() }
            launch { while (true) { app.updates.check(); delay(10 * 60_000) } }
        }
    }

    override fun onStop() {
        super.onStop()
        app.visible = false
        work?.cancel()
    }
}

/** Every quarter of an hour, when Android allows it: fetch new entries and look for a new version. */
class Sync : JobService() {
    private var work: Job? = null

    override fun onStartJob(params: JobParameters): Boolean {
        val app = application as App
        work = CoroutineScope(Dispatchers.Default).launch {
            try {
                app.link.sync()
                app.updates.check()
                if (!app.visible) app.updates.installQuietly()
            } catch (e: Exception) {
                if (e !is CancellationException) Log.w("strata", "background: ${e.message}")
            } finally {
                jobFinished(params, false)
            }
        }
        return true
    }

    override fun onStopJob(params: JobParameters): Boolean {
        work?.cancel()
        return true
    }
}
