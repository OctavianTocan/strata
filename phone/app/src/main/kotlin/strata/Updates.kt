package strata

import android.app.PendingIntent
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.pm.PackageInstaller
import android.content.pm.PackageManager
import android.net.Uri
import android.provider.Settings
import android.util.Log
import java.io.File
import java.io.IOException
import java.net.HttpURLConnection
import java.net.URI
import java.security.MessageDigest
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.currentCoroutineContext
import kotlinx.coroutines.ensureActive
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.coroutines.withContext
import org.json.JSONException
import org.json.JSONObject

/** What one version brought. Its number counts the minutes since 1970, so it is also its date. */
class News(val code: Int, val notes: List<String>)

/** A newer version, and how far its way onto this phone is. Of its file, [got] is already here. */
data class Update(val code: Int, val news: List<News>, val phase: Phase = Phase.Ready, val got: Float = 0f)

/** Android wants the person to allow updates once: that is [Asking]. */
enum class Phase { Ready, Asking, Loading, Installing, Failed }

/** New versions come from our own server. Android only accepts them when they carry the signature of this version. */
class Updates(private val context: Context) {
    private val kept = context.getSharedPreferences("updates", Context.MODE_PRIVATE)
    private val file = File(context.cacheDir, "update.apk")

    /** Tells Android which code to compile while it installs. An update works without it as well, but the new version moves less smoothly at first. */
    private val hints = File(context.cacheDir, "update.dm")
    private val work = CoroutineScope(SupervisorJob() + Dispatchers.IO)
    private val one = Mutex()

    /** What the server said last. So the app knows of a newer version from its first moment, also without a connection. */
    private val offer get() = runCatching { JSONObject(kept.getString("offer", null)!!) }.getOrNull()
    val state = MutableStateFlow(offer?.newer())

    /** What this version brought, until the person has seen it. A first installation brings nothing new. */
    val brought = MutableStateFlow(kept.getInt("version", 0).let { if (it == 0) emptyList() else offer?.news(it, BuildConfig.VERSION_CODE).orEmpty() })

    /** The installation that counts. Android also reports the end of older ones. */
    @Volatile var session = 0

    init { if (brought.value.isEmpty()) seen() }

    fun seen() {
        kept.edit().putInt("version", BuildConfig.VERSION_CODE).apply()
        brought.value = emptyList()
    }

    private fun JSONObject.newer() = getInt("versionCode").takeIf { it > BuildConfig.VERSION_CODE }?.let { Update(it, news(BuildConfig.VERSION_CODE, it)) }

    /** What came after one version, up to another. */
    private fun JSONObject.news(after: Int, last: Int): List<News> {
        val all = optJSONArray("news") ?: return emptyList()
        return List(all.length()) { i -> all.getJSONObject(i).run { News(getInt("code"), getJSONArray("notes").let { notes -> List(notes.length(), notes::getString) }) } }
            .filter { it.code in after + 1..last && it.notes.isNotEmpty() }
    }

    /** Asks the server, and downloads a newer version when there is one. */
    suspend fun check() = withContext(Dispatchers.IO) {
        if (BuildConfig.UPDATES.isEmpty() || !one.tryLock()) return@withContext
        try { fetch() } catch (e: IOException) { Log.i("strata", "update: ${e.message}") } catch (e: JSONException) { Log.w("strata", "update: ${e.message}") } finally { one.unlock() }
    }

    private suspend fun fetch() {
        val raw = open("strata.json").inputStream.use { String(it.readNBytes(100_000)) }
        val said = JSONObject(raw)
        val new = said.newer()
        kept.edit().putString("offer", raw).apply()
        state.update { if (new == null) null else it?.copy(code = new.code, news = new.news) ?: new }
        if (new == null) { file.delete(); hints.delete(); return }
        if (!here()) {
            val name = said.getString("file")
            try { open(name.replace(".apk", ".dm")).inputStream.use { from -> hints.outputStream().use { from.copyTo(it) } } } catch (_: IOException) { hints.delete() }
            open(name).inputStream.use { from ->
                file.outputStream().use { to ->
                    val part = ByteArray(65536)
                    var size = 0L
                    while (true) {
                        currentCoroutineContext().ensureActive()
                        val n = from.read(part)
                        if (n < 0) break
                        to.write(part, 0, n)
                        size += n
                        state.update { it?.copy(got = size.toFloat() / said.getLong("size")) }
                    }
                }
            }
            if (!here()) throw IOException("the download is damaged")
        }
        state.update { it?.copy(got = 1f) }
    }

    /** Whether the whole file is on this phone. */
    private fun here() = offer?.let { file.length() == it.getLong("size") && hash() == it.getString("sha256") } == true

    private fun open(name: String) = (URI(BuildConfig.UPDATES).resolve(name).toURL().openConnection() as HttpURLConnection).apply {
        connectTimeout = 10_000
        readTimeout = 30_000
        useCaches = false
        if (responseCode != 200) throw IOException("$name: $responseCode")
    }

    private fun hash(): String {
        val digest = MessageDigest.getInstance("SHA-256")
        file.inputStream().use { from -> val part = ByteArray(65536); while (true) { val n = from.read(part); if (n < 0) break; digest.update(part, 0, n) } }
        return digest.digest().joinToString("") { "%02x".format(it) }
    }

    private fun allowed() = context.packageManager.canRequestPackageInstalls()

    /** Android lets an app replace itself without asking once the app has installed itself before. */
    suspend fun installQuietly() {
        val from = context.packageManager.getInstallSourceInfo(context.packageName).installingPackageName
        if (state.value?.let { it.phase == Phase.Ready && it.got == 1f } == true && from == context.packageName && allowed()) install().join()
    }

    /** Goes on when the person comes back from Android's settings and has allowed it. */
    fun resume() { if (state.value?.phase == Phase.Asking && allowed()) install() }

    /** Downloads what is missing and installs it, also when the person leaves the app meanwhile. */
    fun install(from: Context = context) = work.launch {
        fun phase(new: Phase) = state.update { it?.copy(phase = new) }
        if (!allowed()) {
            phase(Phase.Asking)
            // Opened by the screen itself, so Back leads to it again.
            from.startActivity(Intent(Settings.ACTION_MANAGE_UNKNOWN_APP_SOURCES, Uri.fromParts("package", context.packageName, null)))
            return@launch
        }
        phase(Phase.Loading)
        one.withLock {
            try {
                if (!here()) fetch()
                if (state.value == null) return@withLock
                phase(Phase.Installing)
                val installer = context.packageManager.packageInstaller
                installer.mySessions.forEach { runCatching { installer.abandonSession(it.sessionId) } }
                val params = PackageInstaller.SessionParams(PackageInstaller.SessionParams.MODE_FULL_INSTALL).apply {
                    setAppPackageName(context.packageName)
                    setSize(file.length())
                    setInstallReason(PackageManager.INSTALL_REASON_USER)
                    setRequireUserAction(PackageInstaller.SessionParams.USER_ACTION_NOT_REQUIRED)
                }
                session = installer.createSession(params)
                installer.openSession(session).use { new ->
                    fun put(from: File, name: String) = new.openWrite(name, 0, from.length()).use { to -> from.inputStream().use { it.copyTo(to) }; new.fsync(to) }
                    put(file, "strata.apk")
                    if (hints.exists()) put(hints, "strata.dm")
                    val back = Intent(context, Installed::class.java)
                    new.commit(PendingIntent.getBroadcast(context, 0, back, PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_MUTABLE).intentSender)
                }
            } catch (e: CancellationException) {
                throw e
            } catch (e: Exception) {
                Log.w("strata", "install: ${e.message}")
                failed()
            }
        }
    }

    /** Tries once more without the hints, in case they were the reason. */
    fun failed() { if (hints.delete()) install() else state.update { it?.copy(phase = Phase.Failed) } }
}

/** Android's answer to an installation. When it went well, the app has closed, and Android does not let it open again by itself. */
class Installed : BroadcastReceiver() {
    override fun onReceive(context: Context, intent: Intent) {
        val app = context.applicationContext as App
        val session = intent.getIntExtra(PackageInstaller.EXTRA_SESSION_ID, 0)
        val status = intent.getIntExtra(PackageInstaller.EXTRA_STATUS, PackageInstaller.STATUS_FAILURE)
        if (session != app.updates.session) return
        fun phase(new: Phase) = app.updates.state.update { it?.copy(phase = new) }
        when (status) {
            PackageInstaller.STATUS_SUCCESS -> Unit
            PackageInstaller.STATUS_PENDING_USER_ACTION -> {
                val ask = intent.getParcelableExtra(Intent.EXTRA_INTENT, Intent::class.java)
                // Android shows its question only over an open app.
                if (ask != null && app.visible) context.startActivity(ask.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)) else phase(Phase.Ready)
            }
            PackageInstaller.STATUS_FAILURE_ABORTED -> phase(Phase.Ready)
            else -> {
                Log.w("strata", "install: $status ${intent.getStringExtra(PackageInstaller.EXTRA_STATUS_MESSAGE)}")
                app.updates.failed()
            }
        }
    }
}
