package strata

import android.app.PendingIntent
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.pm.PackageInstaller
import android.content.pm.PackageManager
import android.util.Log
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.withContext
import org.json.JSONObject
import java.io.File
import java.io.IOException
import java.net.HttpURLConnection
import java.net.URI
import java.security.MessageDigest

sealed interface Update {
    /** [checked] is null until the server has answered once. */
    data class Current(val checked: Long?) : Update
    data class Ready(val name: String) : Update
    data class Installing(val name: String) : Update
    data class Failed(val why: String) : Update
}

/** New versions come from our own server. Android only accepts them when they carry the signature of this version. */
class Updates(private val context: Context) {
    val state = MutableStateFlow<Update>(Update.Current(null))
    private val one = Mutex()
    private val file = File(context.cacheDir, "update.apk")

    /** Asks the server, and downloads a newer version when there is one. */
    suspend fun check() = withContext(Dispatchers.IO) {
        if (BuildConfig.UPDATES.isEmpty() || !one.tryLock()) return@withContext
        try {
            val latest = JSONObject(String(open("strata.json").inputStream.use { it.readNBytes(10_000) }))
            if (latest.getInt("versionCode") <= BuildConfig.VERSION_CODE) {
                file.delete()
                state.value = Update.Current(now())
                return@withContext
            }
            val (size, hash) = latest.getLong("size") to latest.getString("sha256")
            if (file.length() != size || hash(file) != hash) {
                open(latest.getString("file")).inputStream.use { from -> file.outputStream().use { from.copyTo(it) } }
                if (file.length() != size || hash(file) != hash) throw IOException("the download is damaged")
            }
            state.value = Update.Ready(latest.getString("versionName"))
        } catch (e: CancellationException) {
            throw e
        } catch (e: Exception) {
            Log.i("strata", "update: ${e.message}")
            if (state.value !is Update.Ready) state.value = Update.Failed("The update server could not be reached.")
        } finally { one.unlock() }
    }

    private fun open(name: String) = (URI(BuildConfig.UPDATES).resolve(name).toURL().openConnection() as HttpURLConnection).apply {
        connectTimeout = 10_000
        readTimeout = 30_000
        useCaches = false
        if (responseCode != 200) throw IOException("$name: $responseCode")
    }

    private fun hash(file: File): String {
        val digest = MessageDigest.getInstance("SHA-256")
        file.inputStream().use { from -> val part = ByteArray(65536); while (true) { val n = from.read(part); if (n < 0) break; digest.update(part, 0, n) } }
        return digest.digest().joinToString("") { "%02x".format(it) }
    }

    /** Android lets an app replace itself without asking once the app has installed itself before. */
    suspend fun installQuietly() {
        val from = context.packageManager.getInstallSourceInfo(context.packageName).installingPackageName
        if (state.value is Update.Ready && from == context.packageName) install()
    }

    suspend fun install() = withContext(Dispatchers.IO) {
        val ready = state.value as? Update.Ready ?: return@withContext
        state.value = Update.Installing(ready.name)
        try {
            val installer = context.packageManager.packageInstaller
            installer.mySessions.forEach { runCatching { installer.abandonSession(it.sessionId) } }
            val params = PackageInstaller.SessionParams(PackageInstaller.SessionParams.MODE_FULL_INSTALL).apply {
                setAppPackageName(context.packageName)
                setSize(file.length())
                setInstallReason(PackageManager.INSTALL_REASON_USER)
                setRequireUserAction(PackageInstaller.SessionParams.USER_ACTION_NOT_REQUIRED)
            }
            installer.openSession(installer.createSession(params)).use { session ->
                session.openWrite("strata.apk", 0, file.length()).use { to -> file.inputStream().use { it.copyTo(to) }; session.fsync(to) }
                val back = Intent(context, Installed::class.java)
                session.commit(PendingIntent.getBroadcast(context, 0, back, PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_MUTABLE).intentSender)
            }
        } catch (e: IOException) {
            state.value = Update.Failed("The update could not be prepared: ${e.message}")
        }
    }
}

/** Android's answer to an installation. When it went well the app has already been replaced. */
class Installed : BroadcastReceiver() {
    override fun onReceive(context: Context, intent: Intent) {
        val app = context.applicationContext as App
        when (val status = intent.getIntExtra(PackageInstaller.EXTRA_STATUS, PackageInstaller.STATUS_FAILURE)) {
            PackageInstaller.STATUS_PENDING_USER_ACTION -> {
                val ask = intent.getParcelableExtra(Intent.EXTRA_INTENT, Intent::class.java) ?: return
                context.startActivity(ask.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK))
            }
            PackageInstaller.STATUS_SUCCESS -> Unit
            PackageInstaller.STATUS_FAILURE_ABORTED -> app.updates.state.update { if (it is Update.Installing) Update.Ready(it.name) else it }
            else -> {
                Log.w("strata", "install: $status ${intent.getStringExtra(PackageInstaller.EXTRA_STATUS_MESSAGE)}")
                app.updates.state.value = Update.Failed("Android did not accept the update.")
            }
        }
    }
}
