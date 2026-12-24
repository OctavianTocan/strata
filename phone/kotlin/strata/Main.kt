package strata

import android.content.Context
import android.content.Intent
import android.os.Build
import android.os.Bundle
import android.os.SystemClock
import android.text.format.DateFormat
import dev.rune.RuneActivity
import java.io.File
import java.time.temporal.WeekFields
import java.util.Locale
import kotlin.concurrent.thread
import org.json.JSONArray
import org.json.JSONObject

/** The doors between Android and the Rust part. */
object Native {
    /** Does nothing but bring the Rust part in, once. */
    fun load() = Unit

    init {
        System.loadLibrary("strata")
        begin(app, JSONObject().apply {
            put("file", app.getDatabasePath("strata.db").apply { parentFile?.mkdirs() }.path)
            put("name", if (app.packageName.endsWith(".test")) Build.MODEL + " test" else Build.MODEL)
            put("plain", app.starts.plain)
            put("version", app.updates.name)
            put("full", DateFormat.is24HourFormat(app))
            put("week", WeekFields.of(Locale.getDefault()).firstDayOfWeek.value - 1)
            put("news", JSONArray(app.updates.brought.map { JSONObject().put("code", it.code).put("notes", JSONArray(it.notes)) }))
        }.toString())
    }

    @JvmStatic private external fun begin(context: Context, start: String)
    /** Fetches what is new from every computer once. Returns when that is done. */
    @JvmStatic external fun sync()
    @JvmStatic external fun halt()
    /** The text of a code in a grey picture. */
    @JvmStatic external fun decode(grey: ByteArray, width: Int, height: Int): String?
    /** Says whether it was a code of Strata. */
    @JvmStatic external fun scanned(link: String): Boolean

    /** The Rust part asks for something only Android can do. */
    @JvmStatic fun asked(what: String) = app.mainExecutor.execute {
        when (what) {
            "scan" -> app.open?.run { startActivity(Intent(this, Scan::class.java)) }
            "seen" -> app.updates.seen()
        }
    }
}

/** Notices when the app dies before its first picture. The next start then leaves out the special effects, and after two such deaths only the update screen opens. */
class Starts(context: Context, private val version: Int) {
    private val file = File(context.noBackupFilesDir, "starts")
    /** Deaths in a row, and all deaths of this version. */
    private var row = 0
    private var all = 0
    val broken get() = row >= 2
    val plain: Boolean

    init {
        val kept = runCatching { file.readText().split(' ').map(String::toInt) }.getOrNull()
        if (kept?.size == 3 && kept[0] == version) { row = kept[1]; all = kept[2] }
        plain = row > 0 || all > 1
    }

    /** Counts this start as a death until it has worked. */
    fun begin() = keep(row + 1, all + 1)
    fun worked() { if (row > 0) keep(0, all - 1) }
    /** It was left too early to tell. */
    fun left() = keep(row - 1, all - 1)
    fun again() = keep(1, all)
    private fun keep(row: Int, all: Int) { this.row = row; this.all = all; file.writeText("$version $row $all") }
}

class Main : RuneActivity() {
    private var begun = false
    private var since = 0L

    override fun nativeLibraryName() = "strata"

    override fun onCreate(savedInstanceState: Bundle?) {
        app.starts.begin()
        begun = true
        since = SystemClock.elapsedRealtime()
        Native.load()
        super.onCreate(savedInstanceState)
        // Otherwise Android puts its own bar behind the three buttons.
        window.isNavigationBarContrastEnforced = false
        runeView.onFirstFrame = ::worked
    }

    private fun worked() {
        if (begun) app.starts.worked()
        begun = false
    }

    override fun onStart() {
        super.onStart()
        app.open = this
        app.updates.watch { if (app.updates.offer != null) app.again() }
    }

    override fun onStop() {
        super.onStop()
        // A page that stays empty for this long will never show anything.
        if (begun && SystemClock.elapsedRealtime() - since < 3_000) app.starts.left()
        begun = false
        app.updates.rest()
        if (app.open == this) app.open = null
    }
}
