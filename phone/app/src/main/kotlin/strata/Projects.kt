package strata

import androidx.activity.compose.BackHandler
import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.spring
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyListState
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.text.input.KeyboardActionHandler
import androidx.compose.foundation.text.input.TextFieldLineLimits
import androidx.compose.foundation.text.input.TextFieldState
import androidx.compose.foundation.text.input.rememberTextFieldState
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.runtime.saveable.listSaver
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardCapitalization
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import java.time.LocalDate
import java.time.YearMonth
import kotlin.concurrent.thread
import kotlin.math.abs

// The pages that lie over the tabs.

/** All of a piece of work ("w" and its id), or a project ("p" and its key). */
class Over(val id: String) {
    val list = LazyListState()
}

/** The pages over the tabs, the newest last. [depth] says how many of them are there, also while one comes or goes. */
class Pile(ids: List<String> = emptyList()) {
    val pages = ids.map(::Over).toMutableStateList()
    val depth = Animatable(ids.size.toFloat())

    /** How many there should be. One more may be on its way out. */
    var count by mutableIntStateOf(ids.size)
        private set
    val top get() = pages.getOrNull(count - 1)

    suspend fun open(id: String) {
        if (top?.id == id) return
        rest()
        pages += Over(id)
        go(count + 1)
    }

    suspend fun back() = go((count - 1).coerceAtLeast(0))

    /** The finger let go before the page was gone. */
    suspend fun stay() = go(count)

    /** Takes all of them away as if there were one. */
    suspend fun clear() {
        rest()
        if (count > 1) {
            pages.removeRange(0, count - 1)
            count = 1
            depth.snapTo(1f)
        }
        back()
    }

    private suspend fun go(to: Int) {
        count = to
        depth.animateTo(to.toFloat(), spring(1f, 380f))
        rest()
    }

    private fun rest() {
        while (pages.size > count) pages.removeAt(pages.lastIndex)
    }

    companion object {
        val Saver = listSaver<Pile, String>({ pile -> pile.pages.take(pile.count).map { it.id } }, { Pile(it) })
    }
}

/** The tabs and every page over them. A page comes in from the right, while what lies below moves aside a little and gets darker. */
@Composable
fun Pile.Layers(tabs: @Composable () -> Unit, page: @Composable (Over) -> Unit) {
    val scrim = MaterialTheme.extra.scrim
    @Composable
    fun Layer(i: Int, content: @Composable () -> Unit) = Box(
        Modifier.fillMaxSize().graphicsLayer {
            val x = (i - depth.value).coerceIn(-1f, 1f)
            translationX = size.width * (if (x > 0f) x else x / 4)
            // Nobody sees what lies fully covered or still waits outside.
            alpha = if (abs(x) < 1f) 1f else 0f
            clip = x > 0f
            shape = RoundedCornerShape(31.dp)
        }.drawWithContent {
            drawContent()
            val x = (depth.value - i).coerceIn(0f, 1f)
            if (x > 0f) drawRect(scrim.copy(alpha = scrim.alpha * x))
        }.then(if (i > 0) Modifier.pointerInput(Unit) {} else Modifier).then(if (i == count) Modifier else Modifier.clearAndSetSemantics {}),
    ) { content() }
    Layer(0, tabs)
    pages.forEachIndexed { i, it -> key(it) { Layer(i + 1) { page(it) } } }
}

/** A page over the tabs: a way back, its [name] as soon as the big one is gone, and a panel. */
@Composable
private fun Sheet(name: String, list: LazyListState, side: Dp, back: () -> Unit, trail: @Composable () -> Unit = {}, content: @Composable () -> Unit) {
    val top = WindowInsets.statusBars.asPaddingValues().calculateTopPadding()
    val gone by remember(list) { derivedStateOf { list.firstVisibleItemIndex > 0 } }
    val f by animateFloatAsState(if (gone) 1f else 0f, swift(200), label = "name")
    Box(Modifier.fillMaxSize().background(MaterialTheme.colorScheme.background)) {
        Row(Modifier.padding(start = side, top = top + 6.dp, end = side).height(44.dp), Arrangement.spacedBy(12.dp), Alignment.CenterVertically) {
            Round(R.drawable.ic_arrow_back, "Back", act = back)
            Text(
                name, Modifier.weight(1f).graphicsLayer { alpha = f; translationY = (1f - f) * 8.dp.toPx() }.clearAndSetSemantics {},
                maxLines = 1, overflow = TextOverflow.Ellipsis, style = MaterialTheme.typography.titleLargeEmphasized,
            )
            trail()
        }
        Box(Modifier.padding(top = top + 28.dp + with(LocalDensity.current) { 28.sp.toDp() }).fillMaxSize().clip(RoundedCornerShape(topStart = 31.dp, topEnd = 31.dp)).background(MaterialTheme.extra.panel)) { content() }
    }
}

/** The big name at the start of a page, beside its picture in the shape of the project. */
@Composable
private fun Top(look: Kind, project: Project?, name: String, more: String, start: Dp, going: Boolean = false, line: Modifier = Modifier) = Row(Modifier.padding(start = start)) {
    Mark(look, project, Modifier.padding(top = 18.dp).size(48.dp), going, says = null)
    Column(Modifier.padding(start = 10.dp).then(line).fillMaxWidth().padding(vertical = 18.dp)) {
        Text(name, Modifier.semantics { heading() }, style = MaterialTheme.typography.headlineSmallEmphasized)
        Quiet(more)
    }
}

/** All of a piece of work, day by day. */
@Composable
fun History(piece: Piece, rows: Rows, list: LazyListState, side: Dp, bottom: Dp, back: () -> Unit) {
    val today = dayOf(clock())
    val lines = remember(piece, today) {
        schedule(piece.steps.groupBy { dayOf(it.start) }.map { (day, steps) -> Day(day, steps.map { Piece(it.key, null, null, listOf(it)) }) }, YearMonth.from(today))
    }
    Sheet(piece.name, list, side, back) {
        Timeline(lines, rows, list, side, bottom, bare = true) {
            Top(look(piece), piece.project, piece.name, about(piece.project?.name, "${duration(piece.time)} since ${dayOf(piece.start).dated()}"), 8.dp)
        }
    }
}

// Projects.

/** How much time some pieces of work took in the last seven days. */
fun week(pieces: List<Piece>, today: LocalDate): Long {
    val from = today.minusDays(6).begin()
    return spent(pieces.flatMap { it.steps }.filter { it.start >= from })
}

/** A project in a list: what it is about lately, and how long it took this week, or when something last happened. */
@Composable
fun Item(project: Project, record: Record, today: LocalDate, modifier: Modifier = Modifier, open: () -> Unit) {
    val look = look(project)
    val pieces = record.of(project)
    val week = remember(pieces, today) { week(pieces, today) }
    Row(
        modifier.fillMaxWidth().wider(8.dp).clip(RoundedCornerShape(16.dp)).clickable(onClickLabel = "Show the project", onClick = open).padding(horizontal = 8.dp, vertical = 7.dp),
        Arrangement.spacedBy(12.dp),
    ) {
        Symbol(look.icon, tint = look.ink, modifier = Modifier.offset(y = beside(MaterialTheme.typography.titleMediumEmphasized, 24.dp)))
        Column(Modifier.weight(1f)) {
            Row(horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                Text(project.name, Modifier.weight(1f), style = MaterialTheme.typography.titleMediumEmphasized)
                Quiet(if (week > 0) duration(week) else dayOf(pieces[0].start).brief(), Modifier.padding(top = 2.dp))
            }
            Text(
                pieces.filter { it.said != null }.ifEmpty { pieces }.take(4).joinToString { it.name },
                color = MaterialTheme.colorScheme.onSurfaceVariant, maxLines = 1, overflow = TextOverflow.Ellipsis, style = MaterialTheme.typography.bodyMedium,
            )
        }
    }
}

/** All projects: those of this week, then the others from the newest to the oldest. */
@Composable
fun Projects(record: Record, list: LazyListState, side: Dp, bottom: Dp, open: (Project) -> Unit) {
    val today = dayOf(clock())
    val (week, before) = remember(record, today) { today.minusDays(6).begin().let { from -> record.recent.partition { record.of(it)[0].end > from } } }
    LazyColumn(Modifier.fillMaxSize(), list, PaddingValues(start = side, end = side, bottom = bottom)) {
        // Keeps the list at its start when a project comes first.
        item("start") { Spacer(Modifier.height(travel + 8.dp)) }
        if (record.recent.isEmpty()) item("none") {
            Text("Projects show up here by themselves once your computers know what you work on.", Modifier.padding(top = 12.dp), MaterialTheme.colorScheme.onSurfaceVariant, style = MaterialTheme.typography.bodyLarge)
        }
        items(week, { it.key }) { Item(it, record, today, arriving()) { open(it) } }
        if (week.isNotEmpty() && before.isNotEmpty()) item("earlier") { Quiet("Earlier", Modifier.padding(top = 20.dp, bottom = 4.dp).semantics { heading() }) }
        items(before, { it.key }) { Item(it, record, today, arriving()) { open(it) } }
    }
}

/** "Today", "Yesterday", "This week", "Last week", "November" or "November 2025". */
private fun LocalDate.group(today: LocalDate) = when {
    this >= today -> "Today"
    this == today.minusDays(1) -> "Yesterday"
    this > today.minusDays(7) -> "This week"
    this > today.minusDays(14) -> "Last week"
    year == today.year -> YearMonth.from(this).name()
    else -> "${YearMonth.from(this).name()} $year"
}

private fun LocalDate.short(today: LocalDate) = if (this > today.minusDays(14)) slim() else brief()

/** When a piece of work was: at these times, or on these days. */
@Composable
private fun spread(piece: Piece, today: LocalDate): String {
    val (from, to) = dayOf(piece.start) to dayOf(piece.steps[0].start)
    return when {
        from != to -> "${from.short(today)} – ${to.short(today)}"
        to >= today.minusDays(1) -> span(piece.start, piece.end)
        else -> to.short(today)
    }
}

@Composable
private fun at(step: Entry, today: LocalDate): String {
    val day = dayOf(step.start)
    return if (day == today) span(step.start) else day.short(today)
}

/** A row on the line of a project, which opens right where it is. */
@Composable
private fun Twig(id: String, rows: Rows, last: Boolean, modifier: Modifier, title: @Composable () -> Unit, more: @Composable ColumnScope.() -> Unit) {
    val open = id in rows.open.value
    Column(
        modifier.padding(start = 58.dp).branch(end = last) { 1f }.fillMaxWidth().wider(8.dp).clip(RoundedCornerShape(16.dp))
            .clickable(onClickLabel = if (open) "Show less" else "Show more") { rows.turn(id) }.padding(start = 8.dp, top = 10.dp, end = 8.dp, bottom = 4.dp),
    ) {
        title()
        Grow(open, Modifier.fillMaxWidth()) { if (it) Column(Modifier.fillMaxWidth().padding(top = 6.dp, bottom = 8.dp), content = more) else Spacer(Modifier.fillMaxWidth()) }
    }
}

/** A project over time: its pieces of work from the newest to the oldest, all on one line that comes out of its picture. */
@Composable
fun One(project: Project, record: Record, rows: Rows, list: LazyListState, side: Dp, bottom: Dp, back: () -> Unit, change: () -> Unit) {
    val time = clock()
    val today = dayOf(time)
    val pieces = record.of(project)
    val now = record.current(time)
    val groups = remember(pieces, today) { pieces.groupBy { dayOf(it.steps[0].start).group(today) }.map { (name, some) -> part(some).let { (long, short) -> Triple(name, long, short) } } }
    Sheet(project.name, list, side, back, { Round(R.drawable.ic_more_horiz, "Change the project", act = change) }) {
        LazyColumn(Modifier.fillMaxSize(), list, PaddingValues(start = side, end = side, bottom = bottom)) {
            item("start") {
                val week = week(pieces, today)
                val more = if (week > 0) "${duration(week)} this week" else "${duration(spent(pieces.flatMap { it.steps }))} since ${dayOf(pieces.minOf { it.start }).dated()}"
                Top(look(project), project, project.name, more, 0.dp, pieces.any { it.id == now }, Modifier.branch(from = 72.dp) { 1f })
            }
            groups.forEachIndexed { g, (name, long, short) ->
                val final = g == groups.lastIndex
                item(name) {
                    Quiet(name, Modifier.padding(start = 58.dp).branch(from = 0.dp) { 1f }.fillMaxWidth().padding(top = if (g == 0) 0.dp else 14.dp, bottom = 2.dp).semantics { heading() })
                }
                items(long, { it.id }) { piece ->
                    Twig("p${piece.id}", rows, final && short.isEmpty() && piece === long.last(), arriving(), { Brief(piece, spread(piece, today)) }) {
                        if (piece.now.isNotEmpty()) Text(piece.now, Modifier.padding(bottom = 4.dp), style = MaterialTheme.typography.bodyMedium)
                        if (piece.said == null) Quiet(where(piece.steps[0], rows))
                        else {
                            for (step in piece.steps.take(5)) Step(step, rows, at = at(step, today))
                            if (piece.steps.size > 5) More("All ${piece.steps.size} steps") { rows.all(piece) }
                        }
                    }
                }
                if (short.isNotEmpty()) item("short $name") {
                    Twig("short ${project.key} $name", rows, final, arriving(), {
                        Quiet(about("${short.size} short things", duration(spent(short.flatMap { it.steps }))), Modifier.padding(top = 2.dp, bottom = 6.dp))
                    }) { for (piece in short) Step(piece.steps[0], rows, at = at(piece.steps[0], today)) }
                }
            }
        }
    }
}

/** What the person can change about a project: its name, its picture and colour, and which names belong together. */
@Composable
fun Change(app: App, project: Project, record: Record, rows: Rows, close: () -> Unit) = Drawer(close, 16.dp, 12.dp) { _ ->
    var view by rememberSaveable { mutableStateOf("") }
    BackHandler(view.isNotEmpty()) { view = "" }
    val look = look(project)
    fun say(vararg labels: Label) = thread { app.store.label(*labels) }
    Row(Modifier.padding(horizontal = 8.dp), Arrangement.spacedBy(12.dp), Alignment.CenterVertically) {
        Mark(look, project, Modifier.size(42.dp), says = null)
        Text(project.name, Modifier.weight(1f).semantics { heading() }, style = MaterialTheme.typography.titleLargeEmphasized)
    }
    Grow(view, Modifier.fillMaxWidth()) {
        when (it) {
            "name" -> Rename(project) { name -> say(record.label(project.key).copy(name = name)); view = "" }
            "look" -> Looks(project) { label -> say(label(record.label(project.key))) }
            "others" -> Others(record, project) { other -> say(record.label(other.key).copy(same = project.key)); view = "" }
            else -> Choices(project, record, rows, { other -> say(record.label(other.key).copy(same = project.key)) }, { name -> say(record.label(name).copy(same = "")) }) { next -> view = next }
        }
    }
}

@Composable
private fun Rename(project: Project, done: (String) -> Unit) = Column(Modifier.fillMaxWidth(), Arrangement.spacedBy(12.dp)) {
    val text = rememberTextFieldState(project.name)
    val focus = remember { FocusRequester() }
    // The name that the computers use comes back when nothing else is written here.
    fun save() = done(text.text.trim().toString().let { if (it == project.key) "" else it })
    LaunchedEffect(Unit) { focus.requestFocus() }
    Field(text, project.key, Modifier.focusRequester(focus), TextFieldLineLimits.SingleLine, ::save)
    Wide("Save") { save() }
}

/** What a screen reader calls the colours. */
private val HUES = listOf("Peach", "Green", "Purple", "Yellow", "Teal")

/** All colours and pictures that a project can have. A tap shows right away. */

@Composable
private fun Looks(project: Project, say: ((Label) -> Label) -> Unit) = Column(Modifier.fillMaxWidth(), Arrangement.spacedBy(12.dp)) {
    val colors = MaterialTheme.colorScheme
    val look = look(project)
    Row(Modifier.fillMaxWidth(), Arrangement.SpaceEvenly) {
        for (i in 0..<COLORS) {
            val tint = look(project.copy(color = i)).tint
            val on = i == project.color
            Box(
                Modifier.size(44.dp).pressable(22.dp, 14.dp, tint.back, tint.on.copy(alpha = 0.3f), rim = on, label = "Take this colour") { say { it.copy(color = i) } }.semantics { contentDescription = HUES[i]; selected = on },
                Alignment.Center,
            ) { if (on) Symbol(R.drawable.ic_check, size = 20.dp, tint = tint.on) }
        }
    }
    FlowRow(Modifier.fillMaxWidth(), Arrangement.SpaceBetween, Arrangement.spacedBy(2.dp), maxItemsInEachRow = 7) {
        for ((word, icon) in ICONS) {
            val on = icon == look.icon
            Box(
                Modifier.size(44.dp).pressable(22.dp, 14.dp, if (on) look.tint.back else Color.Transparent, colors.surfaceContainerHighest, label = "Take this picture") { say { it.copy(icon = word) } }.semantics { contentDescription = word; selected = on },
                Alignment.Center,
            ) { Symbol(icon, tint = if (on) look.tint.on else colors.onSurfaceVariant) }
        }
        // Keeps the last row in line with the others.
        repeat((7 - ICONS.size % 7) % 7) { Spacer(Modifier.width(44.dp)) }
    }
}

/** Every other project, one of which is the same. */
@Composable
private fun Others(record: Record, project: Project, join: (Project) -> Unit) = Column(Modifier.fillMaxWidth(), Arrangement.spacedBy(2.dp)) {
    val others = record.recent.filter { it.key != project.key }
    Quiet("Which one is the same project?", Modifier.padding(start = 8.dp, bottom = 6.dp).semantics { heading() })
    others.forEachIndexed { i, other ->
        val look = look(other)
        Bar(i, others.size, 20.dp, MaterialTheme.extra.card, { join(other) }, "Put together", lead = { Symbol(look.icon, tint = look.ink) }) { Text(other.name, style = MaterialTheme.typography.titleMediumEmphasized) }
    }
}

@Composable
private fun Choices(project: Project, record: Record, rows: Rows, join: (Project) -> Unit, part: (String) -> Unit, go: (String) -> Unit) = Column(Modifier.fillMaxWidth()) {
    val type = MaterialTheme.typography
    val card = MaterialTheme.extra.card
    val muted = MaterialTheme.colorScheme.onSurfaceVariant
    Column(verticalArrangement = Arrangement.spacedBy(2.dp)) {
        Bar(0, 2, 20.dp, card, { go("name") }, lead = { Symbol(R.drawable.ic_edit_note, tint = muted) }) { Text("Rename", style = type.titleMediumEmphasized) }
        Bar(1, 2, 20.dp, card, { go("look") }, lead = { Symbol(R.drawable.ic_palette, tint = muted) }) { Text("Icon and colour", style = type.titleMediumEmphasized) }
    }
    val joined = record.joined(project)
    val alike = record.alike(project)
    if (record.recent.size < 2 && joined.isEmpty()) return@Column
    Quiet(if (alike.isNotEmpty()) "The same project?" else if (joined.isNotEmpty()) "The same project" else "Does it have another name?", Modifier.padding(start = 8.dp, top = 20.dp, bottom = 8.dp).semantics { heading() })
    Column(verticalArrangement = Arrangement.spacedBy(2.dp)) {
        val count = joined.size + alike.size + 1
        joined.forEachIndexed { i, name ->
            Bar(i, count, 20.dp, card, null, lead = { Symbol(R.drawable.ic_check, tint = muted) }, trail = { TextButton({ part(name) }) { Text("Undo", style = type.labelLargeEmphasized) } }, more = { Quiet("Part of this project") }) {
                Text(name, style = type.titleMediumEmphasized)
            }
        }
        alike.forEachIndexed { i, other ->
            val look = look(other)
            val steps = record.of(other).flatMap { it.steps }
            val at = steps.mapNotNull { rows.computers[it.host] }.distinct().joinToString(" and ")
            Bar(joined.size + i, count, 20.dp, card, null, lead = { Symbol(look.icon, tint = look.ink) }, trail = {
                Button({ join(other) }, contentPadding = PaddingValues(horizontal = 14.dp), colors = ButtonDefaults.buttonColors(MaterialTheme.colorScheme.primaryContainer, MaterialTheme.colorScheme.onPrimaryContainer)) {
                    Text("Put together", style = type.labelLargeEmphasized)
                }
            }, more = { Quiet(duration(spent(steps)) + if (at.isEmpty()) "" else " on $at") }) { Text(other.name, style = type.titleMediumEmphasized) }
        }
        Bar(count - 1, count, 20.dp, card, { go("others") }, lead = { Symbol(R.drawable.ic_add, tint = muted) }, trail = { Symbol(R.drawable.ic_chevron_right, size = 20.dp, tint = muted) }) { Text("Another project", style = type.titleMediumEmphasized) }
    }
}

/** Something to write in. The [hint] shows what it could be while it is empty. */
@Composable
fun Field(state: TextFieldState, hint: String, modifier: Modifier = Modifier, lines: TextFieldLineLimits = TextFieldLineLimits.Default, done: (() -> Unit)? = null) {
    val colors = MaterialTheme.colorScheme
    val muted = MaterialTheme.extra.muted
    val style = MaterialTheme.typography.bodyLarge
    BasicTextField(
        state, modifier.fillMaxWidth().background(MaterialTheme.extra.card, RoundedCornerShape(20.dp)).padding(16.dp, 14.dp),
        textStyle = style.copy(color = colors.onSurface), cursorBrush = SolidColor(colors.primary), lineLimits = lines,
        keyboardOptions = KeyboardOptions(KeyboardCapitalization.Sentences, imeAction = if (done == null) ImeAction.Default else ImeAction.Done),
        onKeyboardAction = done?.let { act -> KeyboardActionHandler { act() } },
        decorator = { field -> Box { if (state.text.isEmpty()) Text(hint, color = muted, style = style); field() } },
    )
}
