package strata

import java.time.LocalDate

/** The pictures for a piece of work. The computers choose one by its word. */
val ICONS = linkedMapOf(
    "code" to R.drawable.ic_code, "terminal" to R.drawable.ic_terminal, "phone" to R.drawable.ic_smartphone, "computer" to R.drawable.ic_laptop_mac,
    "server" to R.drawable.ic_dns, "web" to R.drawable.ic_language, "design" to R.drawable.ic_palette, "picture" to R.drawable.ic_image,
    "video" to R.drawable.ic_movie, "music" to R.drawable.ic_music_note, "game" to R.drawable.ic_sports_esports, "writing" to R.drawable.ic_edit_note,
    "book" to R.drawable.ic_menu_book, "course" to R.drawable.ic_school, "search" to R.drawable.ic_search, "science" to R.drawable.ic_science,
    "chart" to R.drawable.ic_bar_chart, "list" to R.drawable.ic_checklist, "calendar" to R.drawable.ic_calendar_month, "chat" to R.drawable.ic_forum,
    "mail" to R.drawable.ic_mail, "people" to R.drawable.ic_group, "briefcase" to R.drawable.ic_work, "shop" to R.drawable.ic_shopping_bag,
    "money" to R.drawable.ic_payments, "box" to R.drawable.ic_inventory_2, "home" to R.drawable.ic_home, "health" to R.drawable.ic_favorite,
    "sport" to R.drawable.ic_fitness_center, "travel" to R.drawable.ic_flight, "food" to R.drawable.ic_restaurant, "tool" to R.drawable.ic_build,
    "lock" to R.drawable.ic_lock,
)

/** How many colours a project can have. */
const val COLORS = 5

/**
 * What pieces of work add up to over the weeks. The computers call it [key], and the person sees [name]. It has the picture [icon], or the one of its [category].
 * [number] tells how many projects came before it, which gives it a shape, and a [color] unless the person picked one.
 */
data class Project(val key: String, val name: String, val icon: String, val category: String, val number: Int, val color: Int)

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

    /** Where it stands. Only its last day knows that. */
    val now = if (said == null) steps[0].summary else if (end == this.whole.end) said.now else ""

    /** What this is called in the timeline, where every day has a part of its own. */
    val line = if (said == null) id else "$id ${dayOf(start).toEpochDay()}"
}

/** One day: its pieces of work from the newest to the oldest, the [short] things between them, and how long the computers were [idle]. */
class Day(val day: LocalDate, val pieces: List<Piece> = emptyList(), val short: List<Piece> = emptyList(), val idle: Long = 0)

/** What stays below this many seconds and belongs to nothing bigger is a short thing. */
private const val SHORT = 600

/** Everything the computers recorded, put together for the screens. The [entries] go from the newest to the oldest. */
class Record(entries: List<Entry>, works: List<Work>, labels: List<Label>) {
    private val labels = labels.associateBy { it.project }

    /** Everything that somebody did. */
    val steps = entries.filter { it.category != "Idle" }

    /** The computer with most of its steps says what a piece of work is, and the one with the newest step knows where it stands. */
    private val works = run {
        val count = steps.groupingBy { it.work to it.host }.eachCount()
        val last = steps.asReversed().associate { it.work to it.host }
        works.groupBy { it.id }.mapValues { (id, all) -> all.maxBy { count[id to it.host] ?: 0 }.copy(now = (all.find { it.host == last[id] } ?: all[0]).now) }
    }

    /** By the name the computers use. */
    val projects: Map<String, Project>
    val days: List<Day>

    /** All pieces of work as a whole, from the newest to the oldest. */
    val pieces: List<Piece>

    /** A project that the person put together with another one goes by the name of that one. */
    private fun lead(name: String): String = labels[name]?.same?.ifEmpty { null }?.let(::lead) ?: name

    private fun name(entry: Entry) = works[entry.work]?.project ?: entry.project

    /** The pieces that some steps belong to, which may be parts of [whole] ones. */
    private fun group(steps: List<Entry>, whole: Map<String, Piece> = emptyMap()) = steps.groupBy { if (it.work in works) it.work else it.key }
        .map { (id, steps) -> Piece(id, works[id], projects[lead(name(steps[0]))], steps, whole[id]) }.sortedByDescending { it.end }

    init {
        val numbers = LinkedHashMap<String, Int>()
        for (step in steps.asReversed()) name(step).let { if (it.isNotEmpty()) numbers.getOrPut(it) { numbers.size } }
        projects = steps.filter { name(it).isNotEmpty() }.groupBy { lead(name(it)) }.mapValues { (key, steps) ->
            val label = this.labels[key]
            val number = numbers[key] ?: numbers.getValue(name(steps.last()))
            // Its first few pieces of work choose the picture, so it doesn't change with every new one.
            val icon = steps.asReversed().mapNotNull { this.works[it.work] }.distinct().take(5).map { it.icon }.filter { it in ICONS }.most()
            Project(key, label?.name?.ifEmpty { null } ?: key, label?.icon?.ifEmpty { null } ?: icon.orEmpty(), steps.map { it.category }.most().orEmpty(), number, label?.color?.takeIf { it >= 0 } ?: (number % COLORS))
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

    /** A project by any of its names. */
    fun project(name: String) = projects[lead(name)]

    /** What the person said about a name. */
    fun label(name: String) = labels[name] ?: Label(name)

    /** The names that the person put together with a project. */
    fun joined(project: Project) = labels.keys.filter { it != project.key && lead(it) == project.key }.sorted()

    /** Projects whose names look like that of this one. */
    fun alike(project: Project): List<Project> {
        fun plain(name: String) = name.lowercase().filter(Char::isLetterOrDigit)
        val names = setOf(plain(project.key), plain(project.name))
        return projects.values.filter { other ->
            other.key != project.key && setOf(plain(other.key), plain(other.name)).any { a -> names.any { b -> minOf(a.length, b.length) >= 4 && (a in b || b in a) } }
        }
    }

    /** The piece of work that is going on at a [time]. */
    fun current(time: Long) = pieces.firstOrNull { it.said != null }?.takeIf { it.end > time - 45 * 60 }?.id
}

/** What gets a row of its own, and the short things, which share one unless there is only one. */
fun part(pieces: List<Piece>): Pair<List<Piece>, List<Piece>> {
    val (short, long) = pieces.partition { it.said == null && it.time < SHORT }
    return if (short.size > 1) long to short else pieces to emptyList()
}

/** What is there most often. */
private fun <T> Iterable<T>.most(): T? = groupingBy { it }.eachCount().maxByOrNull { it.value }?.key
