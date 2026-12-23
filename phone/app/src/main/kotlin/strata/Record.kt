package strata

import java.time.LocalDate
import kotlin.math.abs

/** The pictures for a project. Luna chooses one by its word, and so can the person. */
val ICONS = linkedMapOf(
    "code" to R.drawable.ic_code, "terminal" to R.drawable.ic_terminal, "bug" to R.drawable.ic_bug_report, "phone" to R.drawable.ic_smartphone,
    "computer" to R.drawable.ic_laptop_mac, "server" to R.drawable.ic_dns, "database" to R.drawable.ic_database, "cloud" to R.drawable.ic_cloud,
    "web" to R.drawable.ic_language, "chip" to R.drawable.ic_memory, "key" to R.drawable.ic_key, "lock" to R.drawable.ic_lock,
    "shield" to R.drawable.ic_shield, "design" to R.drawable.ic_palette, "brush" to R.drawable.ic_brush, "picture" to R.drawable.ic_image,
    "camera" to R.drawable.ic_photo_camera, "video" to R.drawable.ic_movie, "tv" to R.drawable.ic_tv, "music" to R.drawable.ic_music_note,
    "microphone" to R.drawable.ic_mic, "headphones" to R.drawable.ic_headphones, "game" to R.drawable.ic_sports_esports, "puzzle" to R.drawable.ic_extension,
    "writing" to R.drawable.ic_edit_note, "book" to R.drawable.ic_menu_book, "notes" to R.drawable.ic_sticky_note_2, "course" to R.drawable.ic_school,
    "language" to R.drawable.ic_translate, "search" to R.drawable.ic_search, "science" to R.drawable.ic_science, "math" to R.drawable.ic_calculate,
    "chart" to R.drawable.ic_bar_chart, "list" to R.drawable.ic_checklist, "calendar" to R.drawable.ic_calendar_month, "clock" to R.drawable.ic_schedule,
    "chat" to R.drawable.ic_forum, "mail" to R.drawable.ic_mail, "call" to R.drawable.ic_call, "people" to R.drawable.ic_group,
    "person" to R.drawable.ic_person, "handshake" to R.drawable.ic_handshake, "briefcase" to R.drawable.ic_work, "office" to R.drawable.ic_apartment,
    "law" to R.drawable.ic_gavel, "shop" to R.drawable.ic_shopping_bag, "cart" to R.drawable.ic_shopping_cart, "money" to R.drawable.ic_payments,
    "bank" to R.drawable.ic_account_balance, "receipt" to R.drawable.ic_receipt_long, "box" to R.drawable.ic_inventory_2, "delivery" to R.drawable.ic_local_shipping,
    "home" to R.drawable.ic_home, "furniture" to R.drawable.ic_chair, "plant" to R.drawable.ic_potted_plant, "pet" to R.drawable.ic_pets,
    "child" to R.drawable.ic_child_care, "health" to R.drawable.ic_favorite, "medicine" to R.drawable.ic_medication, "sport" to R.drawable.ic_fitness_center,
    "running" to R.drawable.ic_directions_run, "bike" to R.drawable.ic_directions_bike, "car" to R.drawable.ic_directions_car, "train" to R.drawable.ic_train,
    "travel" to R.drawable.ic_flight, "map" to R.drawable.ic_map, "food" to R.drawable.ic_restaurant, "cooking" to R.drawable.ic_skillet,
    "coffee" to R.drawable.ic_local_cafe, "party" to R.drawable.ic_celebration, "gift" to R.drawable.ic_redeem, "tool" to R.drawable.ic_build,
    "energy" to R.drawable.ic_bolt, "weather" to R.drawable.ic_partly_cloudy_day, "star" to R.drawable.ic_star, "flag" to R.drawable.ic_flag,
    "rocket" to R.drawable.ic_rocket_launch, "idea" to R.drawable.ic_lightbulb, "link" to R.drawable.ic_link, "layers" to R.drawable.ic_layers,
)

/** How many colours a project can have. The last one is grey, which nothing gets unless the person picks it. */
const val COLORS = 10

/**
 * What pieces of work add up to over the weeks. A computer gave it its name and its picture, and what the person changed goes on top.
 * Several computers can know the same one, each by an id of its own: the phone goes by the [key].
 * [number] is made from the key and gives a project its shape.
 */
data class Project(
    val key: String, val name: String, val icon: String, val about: String, val category: String, val number: Int, val color: Int,
    val pinned: Boolean, val hidden: Boolean,
)

/** One move forward in a piece of work: the recordings of a day that were about the same thing, from the newest to the oldest. */
class Move(val name: String, val entries: List<Entry>) {
    val key = entries.last().key
    val start = entries.last().start
    val end = entries.maxOf { it.end }
    val time = spent(entries)
}

/**
 * Steps with the same goal, from the newest to the oldest. A step that belongs to nothing bigger is a piece of its own, and then nothing is [said] about it.
 * What one day has of a piece knows the [whole].
 */
class Piece(val id: String, val said: Work?, val project: Project?, val steps: List<Entry>, whole: Piece? = null) {
    val name = said?.name ?: steps[0].title
    val start = steps.last().start
    val end = steps.maxOf { it.end }
    val time = spent(steps)
    val category = steps.map { it.category }.most().orEmpty()

    val whole = whole ?: this

    /** What was done, from the newest to the oldest. */
    val moves by lazy {
        steps.groupBy { if (it.step.isEmpty()) it.key else "${dayOf(it.start)} ${it.step}" }.values.map { all -> Move(all[0].step.ifEmpty { all[0].title }, all) }
    }

    /** A single recording says everything itself. A list with one step would only repeat it. */
    val single = steps.size == 1

    /** Where it stands, which only its last day knows. */
    val now = if (single) steps[0].summary else said?.now?.takeIf { end == this.whole.end }.orEmpty()

    /** What this is called in the timeline, where every day has a part of its own. */
    val line = if (said == null) id else "$id ${dayOf(start).toEpochDay()}"
}

/** One day: its pieces of work from the newest to the oldest, the [short] things between them, and how long the computers were [idle]. */
class Day(val day: LocalDate, val pieces: List<Piece> = emptyList(), val short: List<Piece> = emptyList(), val idle: Long = 0)

/** A single recording that stays below this many seconds is a short thing. */
private const val SHORT = 600

/** Everything the computers recorded, put together for the screens. [all] of it goes from the newest to the oldest. */
class Record(
    all: List<Entry>, works: List<Work> = emptyList(), told: List<Told> = emptyList(), labels: List<Label> = emptyList(),
    places: List<Place> = emptyList(), wanted: List<Wanted> = emptyList(),
) {
    private val entries = once(all)

    /** Everything that somebody did. */
    val steps = entries.filter { it.category != "Idle" }

    private val places = places.associateBy { it.work }

    /** The computer with most of its steps says what a piece of work is, and the one with the newest step knows where it stands. */
    private val works = run {
        val count = steps.groupingBy { it.work to it.host }.eachCount()
        val last = steps.asReversed().associate { it.work to it.host }
        works.groupBy { it.id }.mapValues { (id, all) -> all.maxBy { count[id to it.host] ?: 0 }.copy(now = (all.find { it.host == last[id] } ?: all[0]).now) }
    }

    /** The id that stands for each id and for each name. Computers that gave a project the same name mean the same one. */
    private val keys = HashMap<String, String>().apply {
        for ((name, all) in told.filter { it.name.isNotEmpty() }.groupBy { it.name.lowercase() }) {
            val key = all.minOf { it.id }
            for (id in all.map { it.id } + name) put(id, key)
        }
    }
    private fun key(name: String) = keys[name] ?: keys[name.lowercase()] ?: name

    /** What the computers say about each project, by its key. */
    private val said = told.filter { it.name.isNotEmpty() }.groupBy { key(it.id) }

    /** All pieces of work, and the steps that can stand for one. */
    private val there by lazy { steps.mapTo(HashSet(this.works.keys)) { it.key } }

    /** A piece of work that the person put together with another one goes by that one, as long as there is such a one. */
    private fun piece(id: String, seen: Set<String> = emptySet()): String {
        val same = places[id]?.same.orEmpty()
        return if (same.isEmpty() || same in seen || same !in there) id else piece(same, seen + id)
    }

    /** The piece that a step belongs to. A step without one is a piece by itself. */
    private fun piece(step: Entry) = piece(if (step.work in works) step.work else step.key)

    /** Where the computers filed a step. */
    private fun filed(step: Entry) = key(works[piece(step)]?.project ?: step.project)

    /** What the person said about each project. Before projects had ids, they went by the names of folders. */
    private val labels = run {
        val folders = steps.filter { it.project.isNotEmpty() }.groupBy({ it.project }) { filed(it) }.mapValues { it.value.most().orEmpty() }
        labels.sortedBy { it.project in keys }.associateBy { l -> key(l.project).takeIf { it != l.project || it in keys } ?: folders[l.project]?.ifEmpty { null } ?: l.project }
    }

    /** A project that the person put together with another one goes by that one. */
    private fun lead(key: String, seen: Set<String> = emptySet()): String {
        val next = labels[key]?.same?.ifEmpty { null }?.let { key(it) } ?: key
        return if (next == key || next in seen) key else lead(next, seen + key)
    }

    /** The project of a step: where the person put it, or else where the computers did. */
    private fun project(step: Entry): String = when (val put = places[piece(step)]?.project.orEmpty()) {
        NOWHERE -> ""
        "" -> filed(step).let { if (it.isEmpty()) it else lead(it) }
        else -> lead(key(put))
    }

    /** By their keys, from the newest to the oldest. */
    val projects: Map<String, Project>

    /** The colours of projects that had none yet. They are to be kept, so that a project never changes its colour by itself. */
    val painted: List<Label>

    val days: List<Day>

    /** All pieces of work as a whole, from the newest to the oldest. */
    val pieces: List<Piece>

    /** The pieces that some steps belong to, which may be parts of [whole] ones. */
    private fun group(steps: List<Entry>, whole: Map<String, Piece> = emptyMap()) = steps.groupBy { piece(it) }
        .map { (id, steps) -> Piece(id, works[id], projects[project(steps[0])], steps, whole[id]) }.sortedByDescending { it.end }

    init {
        val groups = steps.groupBy { project(it) }.filterKeys { it.isNotEmpty() }
        val keys = groups.keys.toList()
        val colors = keys.map { this.labels[it]?.color ?: -1 }.toIntArray()
        painted = keys.indices.filter { colors[it] < 0 }.flatMap { i ->
            // The one that stands farthest away in the list.
            val color = (0..<COLORS - 1).maxBy { color -> colors.indices.filter { colors[it] == color }.minOfOrNull { abs(it - i) } ?: Int.MAX_VALUE }
            colors[i] = color
            label(keys[i]) { copy(color = color) }.asList()
        }
        projects = groups.mapValues { (key, steps) ->
            val label = this.labels[key]
            // The computer where most of it happened says what it is.
            val count = steps.groupingBy { it.host }.eachCount()
            val best = said[key]?.maxByOrNull { count[it.host] ?: 0 }
            // A computer with an older version of Strata has pictures for pieces of work instead.
            val icon = best?.icon ?: steps.asReversed().mapNotNull { this.works[it.work]?.icon }.filter { it in ICONS }.most()
            Project(
                key, label?.name?.ifEmpty { null } ?: best?.name ?: key,
                label?.icon?.ifEmpty { null } ?: icon.orEmpty(), best?.about.orEmpty(), steps.map { it.category }.most().orEmpty(),
                key.hashCode() and Int.MAX_VALUE, colors[keys.indexOf(key)], label?.pinned == true, label?.hidden == true,
            )
        }
        pieces = group(steps)
        val whole = pieces.associateBy { it.id }
        days = entries.groupBy { dayOf(it.start) }.map { (day, all) ->
            val (idle, real) = all.partition { it.category == "Idle" }
            val (long, short) = part(group(real, whole))
            Day(day, long, short, spent(idle))
        }
    }

    private val within = pieces.groupBy { it.project?.key }
    fun of(project: Project) = within[project.key].orEmpty()

    /** All projects, the last one that something happened in first. */
    val recent = projects.values.sortedByDescending { of(it).firstOrNull()?.end ?: 0 }

    /** Projects that the person asked for and that nothing belongs to yet, each with its name if it has one by now. */
    val asked: List<Pair<Wanted, String>> = wanted.filter { lead(key(it.id)) !in projects }.map { w -> w to told.find { it.id == w.id }?.name.orEmpty() }

    /** A project by any of its ids and names. */
    fun project(name: String) = projects[lead(key(name))]

    /** What a project is called, also one that the person put together with another. */
    fun name(key: String) = labels[key]?.name?.ifEmpty { null } ?: said[key]?.first()?.name ?: key

    /** What the computers call a project. */
    fun plain(project: Project) = said[project.key]?.first()?.name ?: project.key

    /** What the person says about a project after this [change], once for each id that the computers know it by. */
    fun label(key: String, change: Label.() -> Label) = (said[key].orEmpty().map { it.id }.toSet() + key).map { (labels[key] ?: Label(it)).copy(project = it).change() }.toTypedArray()

    /** Where the person put a piece of work. */
    fun place(work: String) = places[work] ?: Place(work)

    /** The keys of the projects that the person put together with this one. */
    fun joined(project: Project) = labels.keys.filter { it != project.key && lead(it) == project.key }.sortedBy { name(it) }

    /** Projects whose names look like that of this one. */
    fun alike(project: Project): List<Project> {
        fun plain(name: String) = name.lowercase().filter(Char::isLetterOrDigit)
        val mine = plain(project.name)
        return projects.values.filter { other -> other.key != project.key && plain(other.name).let { minOf(it.length, mine.length) >= 4 && (it in mine || mine in it) } }
    }

    /** The piece of work that is going on at a [time]. */
    fun current(time: Long) = pieces.firstOrNull { it.said != null }?.takeIf { it.end > time - 45 * 60 }?.id
}

/** Two computers can know the same recording, as when both have read a conversation. It counts once, as the computer has it that knows more of that day. */
private fun once(all: List<Entry>): List<Entry> {
    val twice = all.groupBy { it.id }.filterValues { it.size > 1 }
    if (twice.isEmpty()) return all
    val count = all.groupingBy { dayOf(it.start) to it.host }.eachCount()
    val one = twice.mapValues { (_, same) -> same.maxWith(compareBy({ count[dayOf(it.start) to it.host] }, { it.host })) }
    return all.filter { (one[it.id] ?: it) === it }
}

/** What gets a row of its own, and the short things, which share one unless there is only one. */
fun part(pieces: List<Piece>): Pair<List<Piece>, List<Piece>> {
    val (short, long) = pieces.partition { it.time < SHORT && it.whole.steps.size == 1 }
    return if (short.size > 1) long to short else pieces to emptyList()
}

/** What is there most often. */
private fun <T> Iterable<T>.most(): T? = groupingBy { it }.eachCount().maxByOrNull { it.value }?.key
