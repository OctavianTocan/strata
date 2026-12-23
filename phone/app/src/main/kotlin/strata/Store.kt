package strata

import android.content.ContentValues
import android.content.Context
import android.database.Cursor
import android.database.sqlite.SQLiteDatabase
import android.database.sqlite.SQLiteOpenHelper
import computer.iroh.SecretKey
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.update
import org.json.JSONArray
import org.json.JSONObject

/** One line on the timeline. Times are in seconds. [ai] says which AIs a conversation was with, when the app it was in runs several. [work] is the piece of work it belongs to. */
data class Entry(
    val host: String, val id: String, val start: Long, val end: Long,
    val title: String, val summary: String, val project: String, val category: String, val source: String, val ai: String, val work: String = "",
) {
    val key get() = host + id
}

/** Entries with the same goal, gathered under one name by a computer. [now] says where it stood at [at]. */
data class Work(val host: String, val id: String, val name: String, val now: String, val project: String, val icon: String)

/** What the person changed about a project. [same] is the project that this one is only another name for. */
data class Label(val project: String, val name: String = "", val icon: String = "", val color: Int = -1, val same: String = "")

/** What the person wants every title and summary to follow. */
data class Wish(val text: String, val at: Long)

data class Step(val title: String, val why: String, val project: String)

/** A paired computer. [status] is the last thing it said about itself. */
data class Host(val id: String, val relay: String, val token: String, val name: String, val have: Long, val seen: Long, val status: String) {
    private val said = runCatching { JSONObject(status) }.getOrDefault(JSONObject())
    val trouble: List<String> = said.optJSONArray("trouble")?.let { a -> List(a.length()) { a.getString(it) } }.orEmpty()
    val next: List<Step> = said.optJSONArray("next")?.let { a ->
        List(a.length()) { a.getJSONObject(it).run { Step(optString("title"), optString("why"), optString("project")) } }
    }.orEmpty()
    /** A computer with an older version of Strata can't be told anything. */
    val listens = said.has("words")
    val wish: Wish? = said.optJSONObject("words")?.run { Wish(optString("text"), optLong("at")) }
}

/** Everything the app remembers. Computers send only what changed, so the timeline is all here and opens without a connection. */
class Store(context: Context) : SQLiteOpenHelper(context, "strata.db", null, 3) {
    /** Counts up whenever something on the screen may have changed. */
    val version = MutableStateFlow(0)

    override fun onCreate(db: SQLiteDatabase) {
        db.execSQL("create table host (id text primary key, relay text not null, token text not null, name text not null, have integer not null, seen integer not null, status text not null)")
        db.execSQL("create table entry (host text not null, id text not null, start integer not null, end integer not null, title text not null, summary text not null, project text not null, category text not null, source text not null, ai text not null default '', work text not null default '', primary key (host, id))")
        db.execSQL("create index entry_start on entry (start)")
        db.execSQL("create table self (key blob not null)")
        pieces(db)
    }

    private fun pieces(db: SQLiteDatabase) {
        db.execSQL("create table work (host text not null, id text not null, name text not null, now text not null, project text not null, icon text not null, at integer not null, primary key (host, id))")
        db.execSQL("create table label (project text primary key, name text not null, icon text not null, color integer not null, same text not null)")
        db.execSQL("create table wish (text text not null, at integer not null)")
    }

    override fun onUpgrade(db: SQLiteDatabase, from: Int, to: Int) {
        if (from < 2) db.execSQL("alter table entry add column ai text not null default ''")
        if (from < 3) {
            db.execSQL("alter table entry add column work text not null default ''")
            pieces(db)
        }
        // The computers may have sent something new to the app before it could keep it, so they send everything again.
        db.execSQL("update host set have = 0")
    }

    private fun <T> list(sql: String, vararg args: Any, row: (Cursor) -> T): List<T> =
        readableDatabase.rawQuery(sql, args.map { it.toString() }.toTypedArray()).use { c -> buildList { while (c.moveToNext()) add(row(c)) } }

    /** Changes several things, all or none. */
    private fun change(act: SQLiteDatabase.() -> Unit) {
        writableDatabase.run {
            beginTransaction()
            try {
                act()
                setTransactionSuccessful()
            } finally { endTransaction() }
        }
        version.update { it + 1 }
    }

    /** This phone's own key. Computers know the phone by it. */
    @Synchronized
    fun key(): ByteArray = list("select key from self") { it.getBlob(0) }.firstOrNull()
        ?: SecretKey.generate().toBytes().also { writableDatabase.insertOrThrow("self", null, ContentValues().apply { put("key", it) }) }

    fun hosts(): List<Host> = list("select id, relay, token, name, have, seen, status from host order by name") {
        Host(it.getString(0), it.getString(1), it.getString(2), it.getString(3), it.getLong(4), it.getLong(5), it.getString(6))
    }

    /** From the newest to the oldest. */
    fun entries(): List<Entry> = list("select host, id, start, end, title, summary, project, category, source, ai, work from entry order by start desc, end") {
        Entry(it.getString(0), it.getString(1), it.getLong(2), it.getLong(3), it.getString(4), it.getString(5), it.getString(6), it.getString(7), it.getString(8), it.getString(9), it.getString(10))
    }

    /** Two computers can know the same piece of work. */
    fun works(): List<Work> = list("select host, id, name, now, project, icon from work") {
        Work(it.getString(0), it.getString(1), it.getString(2), it.getString(3), it.getString(4), it.getString(5))
    }

    fun labels(): List<Label> = list("select project, name, icon, color, same from label") {
        Label(it.getString(0), it.getString(1), it.getString(2), it.getInt(3), it.getString(4))
    }

    fun label(vararg labels: Label) = change {
        for (l in labels) execSQL("insert or replace into label values (?, ?, ?, ?, ?)", arrayOf<Any>(l.project, l.name, l.icon, l.color, l.same))
    }

    /** The newest wish, wherever the person wrote it: with two phones, the computers bring it from one to the other. */
    fun wish(): Wish? = (list("select text, at from wish") { Wish(it.getString(0), it.getLong(1)) } + hosts().mapNotNull { it.wish }).maxByOrNull { it.at }

    fun wish(text: String) = change {
        delete("wish", null, null)
        execSQL("insert into wish values (?, ?)", arrayOf<Any>(text, now()))
    }

    /** What the phone tells a computer: the person's wish, and the pieces of work that are going on elsewhere. */
    fun news(host: String): JSONObject = JSONObject().apply {
        wish()?.let { put("words", JSONObject().put("text", it.text).put("at", it.at)) }
        val works = list(
            "select id, name, now, project, icon, at from work w where host <> ? and exists (select 1 from entry e where e.host = w.host and e.work = w.id and e.end > ?) order by at desc limit 40",
            host, now() - 7 * 86400,
        ) {
            JSONObject().put("id", it.getString(0)).put("name", it.getString(1)).put("now", it.getString(2)).put("project", it.getString(3)).put("icon", it.getString(4)).put("at", it.getLong(5))
        }
        if (works.isNotEmpty()) put("work", JSONArray(works))
    }

    fun add(host: Host) = change {
        execSQL(
            "insert into host values (?, ?, ?, ?, 0, 0, '') on conflict (id) do update set relay = excluded.relay, token = excluded.token, name = excluded.name",
            arrayOf(host.id, host.relay, host.token, host.name),
        )
    }

    fun forget(host: String) = change {
        for (table in listOf("entry", "work")) delete(table, "host = ?", arrayOf(host))
        delete("host", "id = ?", arrayOf(host))
    }

    fun seen(host: String) = writableDatabase.execSQL("update host set seen = ? where id = ?", arrayOf<Any>(now(), host))

    /** Saves lines from a computer, all or none, so that nothing is skipped when the connection ends halfway. */
    fun take(host: String, lines: List<JSONObject>) = change {
        // A computer that this phone just forgot may still be sending.
        if (list("select 1 from host where id = ?", host) { }.isEmpty()) return@change
        for (line in lines) {
            line.optJSONObject("status")?.let { execSQL("update host set status = ?, name = ? where id = ?", arrayOf(it.toString(), it.getString("name"), host)) }
            val (table, row) = listOf("entry", "work").firstNotNullOfOrNull { table -> line.optJSONObject(table)?.let { table to it } } ?: continue
            val id = row.getString("id")
            if (row.getBoolean("gone")) delete(table, "host = ? and id = ?", arrayOf(host, id))
            else if (table == "work") execSQL(
                "insert or replace into work values (?, ?, ?, ?, ?, ?, ?)",
                arrayOf<Any>(host, id, row.getString("name"), row.getString("now"), row.getString("project"), row.getString("icon"), row.getLong("at")),
            )
            else execSQL(
                "insert or replace into entry (host, id, start, end, title, summary, project, category, source, ai, work) values (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
                arrayOf<Any>(host, id, row.getLong("start"), row.getLong("end"), row.getString("title"), row.getString("summary"), row.getString("project"),
                    row.getString("category"), row.getString("source"), row.optString("ai"), row.optString("work")),
            )
            execSQL("update host set have = max(have, ?) where id = ?", arrayOf<Any>(row.getLong("seq"), host))
        }
        execSQL("update host set seen = ? where id = ?", arrayOf<Any>(now(), host))
    }
}

fun now() = System.currentTimeMillis() / 1000
