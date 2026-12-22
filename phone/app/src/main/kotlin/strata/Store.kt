package strata

import android.content.ContentValues
import android.content.Context
import android.database.Cursor
import android.database.sqlite.SQLiteDatabase
import android.database.sqlite.SQLiteOpenHelper
import computer.iroh.SecretKey
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.update
import org.json.JSONObject

/** One line on the timeline. Times are in seconds. [ai] says which AIs a conversation was with, when the app it was in runs several. */
data class Entry(
    val host: String, val id: String, val start: Long, val end: Long,
    val title: String, val summary: String, val project: String, val category: String, val source: String, val ai: String,
) {
    val key get() = host + id
}

data class Step(val title: String, val why: String, val project: String)

/** A paired computer. [status] is the last thing it said about itself. */
data class Host(val id: String, val relay: String, val token: String, val name: String, val have: Long, val seen: Long, val status: String) {
    private val said = runCatching { JSONObject(status) }.getOrDefault(JSONObject())
    val trouble: List<String> = said.optJSONArray("trouble")?.let { a -> List(a.length()) { a.getString(it) } }.orEmpty()
    val next: List<Step> = said.optJSONArray("next")?.let { a ->
        List(a.length()) { a.getJSONObject(it).run { Step(optString("title"), optString("why"), optString("project")) } }
    }.orEmpty()
}

/** Everything the app remembers. Computers send only what changed, so the timeline is all here and opens without a connection. */
class Store(context: Context) : SQLiteOpenHelper(context, "strata.db", null, 2) {
    /** Counts up whenever something on the screen may have changed. */
    val version = MutableStateFlow(0)

    override fun onCreate(db: SQLiteDatabase) {
        db.execSQL("create table host (id text primary key, relay text not null, token text not null, name text not null, have integer not null, seen integer not null, status text not null)")
        db.execSQL("create table entry (host text not null, id text not null, start integer not null, end integer not null, title text not null, summary text not null, project text not null, category text not null, source text not null, ai text not null default '', primary key (host, id))")
        db.execSQL("create index entry_start on entry (start)")
        db.execSQL("create table self (key blob not null)")
    }

    override fun onUpgrade(db: SQLiteDatabase, from: Int, to: Int) {
        db.execSQL("alter table entry add column ai text not null default ''")
        // The computers may have sent the AIs to the app before it could keep them, so they send everything again.
        db.execSQL("update host set have = 0")
    }

    private fun <T> list(sql: String, vararg args: Any, row: (Cursor) -> T): List<T> =
        readableDatabase.rawQuery(sql, args.map { it.toString() }.toTypedArray()).use { c -> buildList { while (c.moveToNext()) add(row(c)) } }

    /** This phone's own key. Computers know the phone by it. */
    @Synchronized
    fun key(): ByteArray = list("select key from self") { it.getBlob(0) }.firstOrNull()
        ?: SecretKey.generate().toBytes().also { writableDatabase.insertOrThrow("self", null, ContentValues().apply { put("key", it) }) }

    fun hosts(): List<Host> = list("select id, relay, token, name, have, seen, status from host order by name") {
        Host(it.getString(0), it.getString(1), it.getString(2), it.getString(3), it.getLong(4), it.getLong(5), it.getString(6))
    }

    private fun entry(c: Cursor) = Entry(
        c.getString(0), c.getString(1), c.getLong(2), c.getLong(3), c.getString(4), c.getString(5), c.getString(6), c.getString(7), c.getString(8), c.getString(9),
    )

    fun between(from: Long, to: Long): List<Entry> =
        list("select host, id, start, end, title, summary, project, category, source, ai from entry where start >= ? and start < ? order by start, end desc", from, to, row = ::entry)

    fun newest(count: Int): List<Entry> =
        list("select host, id, start, end, title, summary, project, category, source, ai from entry order by end desc limit $count", row = ::entry)

    fun all(): List<Entry> = list("select host, id, start, end, title, summary, project, category, source, ai from entry order by start desc, end", row = ::entry)

    fun add(host: Host) {
        writableDatabase.execSQL(
            "insert into host values (?, ?, ?, ?, 0, 0, '') on conflict (id) do update set relay = excluded.relay, token = excluded.token, name = excluded.name",
            arrayOf(host.id, host.relay, host.token, host.name),
        )
        version.update { it + 1 }
    }

    fun forget(host: String) {
        writableDatabase.run {
            beginTransaction()
            try {
                delete("entry", "host = ?", arrayOf(host))
                delete("host", "id = ?", arrayOf(host))
                setTransactionSuccessful()
            } finally { endTransaction() }
        }
        version.update { it + 1 }
    }

    fun seen(host: String) = writableDatabase.execSQL("update host set seen = ? where id = ?", arrayOf<Any>(now(), host))

    /** Saves lines from a computer, all or none, so that nothing is skipped when the connection ends halfway. */
    fun take(host: String, lines: List<JSONObject>) {
        val db = writableDatabase
        db.beginTransaction()
        try {
            for (line in lines) {
                line.optJSONObject("status")?.let { db.execSQL("update host set status = ?, name = ? where id = ?", arrayOf(it.toString(), it.getString("name"), host)) }
                val e = line.optJSONObject("entry") ?: continue
                if (e.getBoolean("gone")) db.delete("entry", "host = ? and id = ?", arrayOf(host, e.getString("id")))
                // A computer that this phone just forgot may still be sending.
                else db.execSQL(
                    "insert or replace into entry (host, id, start, end, title, summary, project, category, source, ai) select ?, ?, ?, ?, ?, ?, ?, ?, ?, ? where exists (select 1 from host where id = ?)",
                    arrayOf(host, e.getString("id"), e.getLong("start"), e.getLong("end"), e.getString("title"), e.getString("summary"),
                        e.getString("project"), e.getString("category"), e.getString("source"), e.optString("ai"), host),
                )
                db.execSQL("update host set have = max(have, ?) where id = ?", arrayOf<Any>(e.getLong("seq"), host))
            }
            db.execSQL("update host set seen = ? where id = ?", arrayOf<Any>(now(), host))
            db.setTransactionSuccessful()
        } finally { db.endTransaction() }
        version.update { it + 1 }
    }
}

fun now() = System.currentTimeMillis() / 1000
