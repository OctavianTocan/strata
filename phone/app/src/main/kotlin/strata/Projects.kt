package strata

import androidx.activity.compose.BackHandler
import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.animateDpAsState
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.spring
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyListState
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.text.TextAutoSize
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
import androidx.compose.ui.semantics.stateDescription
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
        }.then(if (i > 0) Modifier.pointerInput(Unit) {} else Modifier).then(if (i == count) Modifier else Modifier.clearAndSetSemantics {}),
    ) {
        content()
        // A layer of its own: the page below doesn't have to be drawn again while it gets darker.
        Spacer(Modifier.matchParentSize().graphicsLayer { alpha = (depth.value - i).coerceIn(0f, 1f) }.background(scrim))
    }
    Layer(0, tabs)
    pages.forEachIndexed { i, it -> key(it) { Layer(i + 1) { page(it) } } }
}

/** A page over the tabs: a way back, its [name] as soon as the big one is gone, and a panel. */
@Composable
fun Sheet(name: String, list: LazyListState, side: Dp, back: () -> Unit, tap: (() -> Unit)? = null, trail: @Composable () -> Unit = {}, content: @Composable () -> Unit) {
    val top = WindowInsets.statusBars.asPaddingValues().calculateTopPadding()
    val gone by remember(list) { derivedStateOf { list.firstVisibleItemIndex > 0 } }
    val f by animateFloatAsState(if (gone) 1f else 0f, swift(200), label = "name")
    Box(Modifier.fillMaxSize().background(MaterialTheme.colorScheme.background)) {
        Row(Modifier.padding(start = side, top = top + 6.dp, end = side).height(44.dp), Arrangement.spacedBy(2.dp), Alignment.CenterVertically) {
            Round(R.drawable.ic_arrow_back, "Back", act = back)
            Box(Modifier.weight(1f).graphicsLayer { alpha = f; translationY = (1f - f) * 8.dp.toPx() }.clearAndSetSemantics {}) {
                Text(
                    name, Modifier.named(tap.takeIf { gone }).padding(horizontal = 10.dp, vertical = 8.dp),
                    maxLines = 1, overflow = TextOverflow.Ellipsis, style = MaterialTheme.typography.titleLargeEmphasized,
                )
            }
            trail()
        }
        Box(Modifier.padding(top = top + 28.dp + with(LocalDensity.current) { 28.sp.toDp() }).fillMaxSize().clip(RoundedCornerShape(topStart = 31.dp, topEnd = 31.dp)).background(MaterialTheme.extra.panel)) { content() }
    }
}

/** A name that can be tapped to change what it stands for. */
@Composable
private fun Modifier.named(tap: (() -> Unit)?) =
    if (tap == null) this else pressable(14.dp, 8.dp, Color.Transparent, MaterialTheme.colorScheme.surfaceContainerHighest, label = "Change", act = tap)

/** The big name at the start of a page, with its picture beside the first line and the AIs behind it that took part in all [steps]. The line that everything hangs on comes out of it. */
@Composable
private fun Top(look: Kind, project: Project?, name: String, more: String, about: String, going: Boolean = false, tap: (() -> Unit)? = null, steps: List<Entry> = emptyList()) = Row {
    val style = MaterialTheme.typography.headlineSmallEmphasized
    val y = 18.dp + beside(style, 40.dp)
    Mark(look, project, Modifier.padding(start = 4.dp, top = y).size(40.dp), going, says = null)
    Column(Modifier.padding(start = 14.dp).branch(from = y + 46.dp) { 1f }.fillMaxWidth().padding(vertical = 18.dp)) {
        Row(Modifier.fillMaxWidth(), Arrangement.SpaceBetween) {
            Text(name, Modifier.weight(1f, false).semantics { heading() }.wider(8.dp).named(tap).padding(horizontal = 8.dp), style = style)
            Logos(steps, Modifier.padding(horizontal = 12.dp).offset(y = beside(style, 16.dp)))
        }
        Quiet(more)
        if (about.isNotEmpty()) Text(about, Modifier.padding(top = 8.dp), style = MaterialTheme.typography.bodyMedium)
    }
}

/** When the things below were, on the line that they hang on. */
@Composable
private fun Since(name: String, first: Boolean) =
    Quiet(name, Modifier.padding(start = 58.dp).branch(from = 0.dp) { 1f }.fillMaxWidth().padding(top = if (first) 0.dp else 14.dp, bottom = 2.dp).semantics { heading() })

/** All of a piece of work, day by day. */
@Composable
fun History(piece: Piece, rows: Rows, list: LazyListState, side: Dp, bottom: Dp, back: () -> Unit) {
    val today = dayOf(clock())
    val days = remember(piece) { piece.moves.groupBy { dayOf(it.start) }.toList() }
    val differs = differs(piece)
    Sheet(piece.name, list, side, back) {
        LazyColumn(Modifier.fillMaxSize(), list, PaddingValues(start = side, end = side, bottom = bottom), cacheWindow = Ahead) {
            item("start") { Top(look(piece), piece.project, piece.name, about(piece.project?.name, "${duration(piece.time)} since ${dayOf(piece.start).dated()}"), piece.now, steps = if (differs) emptyList() else piece.steps) }
            days.forEachIndexed { d, (day, moves) ->
                item("day $day") { Since(if (day >= today.minusDays(1)) day.group(today) else day.dated(), d == 0) }
                items(moves, { it.key }) { Step(it, rows, arriving().padding(start = 58.dp).branch(end = d == days.lastIndex && it === moves.last()) { 1f }, who = differs) }
            }
        }
    }
}

// Projects.

/** How much time some pieces of work took since [from]. */
fun since(pieces: List<Piece>, from: Long) = spent(pieces.flatMap { it.steps }.filter { it.start >= from })

fun week(pieces: List<Piece>, today: LocalDate) = since(pieces, Reach.Week.from(today))

/** How far back the projects count their time. */
enum class Reach(val says: String, val title: String, private val days: Long, private val after: String) {
    Week("Week", "This week", 7, "this week"), Month("Month", "Last 30 days", 30, "in 30 days"), Always("All time", "All", 36500, "in all");

    fun from(today: LocalDate) = today.minusDays(days - 1).begin()
    fun total(time: Long) = "${if (time > 0) duration(time) else "Nothing"} $after"
}

/** What the person picked with a long press, to do something with all of it, and what was [done] just now. */
class Picked {
    val all = mutableStateListOf<String>()
    var done by mutableStateOf<Done?>(null)

    fun turn(id: String) {
        done = null
        if (!all.remove(id)) all += id
    }
}

class Done(val says: String, val undo: () -> Unit)

/** How many of so many rows are there already: some at once and more with every picture, so that opening something never waits for all of them. */
@Composable
fun filling(count: Int, first: Int): Int {
    var ready by remember { mutableIntStateOf(first) }
    LaunchedEffect(count) { while (ready < count) { withFrameNanos {}; ready++ } }
    return minOf(ready, count)
}

/** What a button shows, says and does. */
class Act(val icon: Int, val says: String, val act: () -> Unit)

/** Buttons that belong together: round outside, nearly square where they meet. The one under a finger gets wider, and the other one makes room. */
@Composable
fun Twins(vararg acts: Act) = ButtonGroup({}, horizontalArrangement = Arrangement.spacedBy(3.dp)) {
    acts.forEachIndexed { i, it ->
        customItem({
            val touch = remember { MutableInteractionSource() }
            val start = if (i == 0) 22.dp else 12.dp
            val end = if (i == acts.lastIndex) 22.dp else 12.dp
            FilledIconButton(
                it.act, IconButtonDefaults.shapes(RoundedCornerShape(start, end, end, start), RoundedCornerShape(12.dp)), Modifier.size(48.dp, 44.dp).animateWidth(touch),
                colors = IconButtonDefaults.filledIconButtonColors(MaterialTheme.extra.card, MaterialTheme.colorScheme.onSurface), interactionSource = touch,
            ) { Symbol(it.icon, it.says) }
        }, {})
    }
}

/** A project in a list, all in one line: its picture, its name, and how long it took since [from], or when something last happened. */
@Composable
fun Item(project: Project, record: Record, from: Long, modifier: Modifier = Modifier, picked: Boolean = false, hold: (() -> Unit)? = null, open: () -> Unit) {
    val look = look(project)
    val pieces = record.of(project)
    val time = remember(pieces, from) { since(pieces, from) }
    Row(
        modifier.fillMaxWidth().wider(8.dp).clip(RoundedCornerShape(16.dp)).background(if (picked) look.tint.back else Color.Transparent)
            .combinedClickable(onClickLabel = "Show the project", onLongClickLabel = if (hold == null) null else "Pick", onLongClick = hold, onClick = open)
            .semantics { if (picked) selected = true }.heightIn(min = 48.dp).padding(8.dp, 10.dp),
        Arrangement.spacedBy(16.dp), Alignment.CenterVertically,
    ) {
        Symbol(if (picked) R.drawable.ic_check else look.icon, tint = if (picked) look.tint.on else look.ink)
        Text(project.name, Modifier.weight(1f), style = MaterialTheme.typography.bodyLarge)
        Quiet(if (time > 0) duration(time) else dayOf(pieces[0].end).brief())
    }
}

/** The name of a group, which folds it away. How many are in it shows as long as they can't be seen. */
@Composable
fun Fold(name: String, count: Int, open: Boolean, modifier: Modifier = Modifier, turn: () -> Unit) {
    val turned = animateFloatAsState(if (open) 90f else 0f, MaterialTheme.motionScheme.fastSpatialSpec(), label = "fold")
    Row(
        modifier.fillMaxWidth().wider(8.dp).clip(RoundedCornerShape(16.dp)).clickable(onClickLabel = if (open) "Fold" else "Unfold", onClick = turn)
            .semantics(mergeDescendants = true) { heading(); stateDescription = if (open) "Unfolded" else "Folded" }.heightIn(min = 48.dp).padding(horizontal = 8.dp),
        Arrangement.spacedBy(6.dp), Alignment.CenterVertically,
    ) {
        Quiet(if (open) name else "$name · $count")
        Symbol(R.drawable.ic_chevron_right, size = 18.dp, tint = MaterialTheme.extra.muted, modifier = Modifier.graphicsLayer { rotationZ = turned.value })
    }
}

/** All projects: the pinned ones, those that something happened in lately, the others, and the ones put away. */
@Composable
fun Projects(record: Record, rows: Rows, picked: Picked, list: LazyListState, reach: Reach, turn: (Reach) -> Unit, side: Dp, bottom: Dp, drop: (Wanted) -> Unit, show: (Project) -> Unit) {
    val today = dayOf(clock())
    val from = reach.from(today)
    val groups = remember(record, from) {
        val (away, here) = record.recent.partition { it.hidden }
        val (pinned, others) = here.partition { it.pinned }
        val (lately, before) = others.partition { record.of(it)[0].end > from }
        listOf("Pinned" to pinned, reach.title to lately, "Earlier" to before, "Hidden" to away).filter { it.second.isNotEmpty() }
    }
    val ground = MaterialTheme.extra.panel
    LazyColumn(Modifier.fillMaxSize(), list, PaddingValues(start = side, end = side, bottom = bottom), cacheWindow = Ahead) {
        // Keeps the list at its start when a project comes first.
        item("start") { Spacer(Modifier.height(travel + 8.dp)) }
        if (record.recent.isEmpty()) item("none") {
            Text("Projects show up here by themselves once your computers know what you work on.", Modifier.padding(top = 12.dp), MaterialTheme.colorScheme.onSurfaceVariant, style = MaterialTheme.typography.bodyLarge)
        } else item("reach") { Reaches(reach, turn) }
        items(record.asked, { "asked ${it.first.id}" }) { (wanted, name) -> Asked(name.ifEmpty { wanted.about }, gliding(ground)) { drop(wanted) } }
        for ((name, projects) in groups) {
            // The first groups are open until somebody folds them, the others the other way round.
            val open = ("group $name" in rows.open.value) != (name != "Earlier" && name != "Hidden")
            item("group $name") { Fold(name, projects.size, open, gliding(ground).padding(top = 8.dp)) { rows.turn("group $name") } }
            if (open) items(projects, { it.key }) { project ->
                Item(project, record, from, gliding(ground), project.key in picked.all, { picked.turn(project.key) }) { if (picked.all.isEmpty()) show(project) else picked.turn(project.key) }
            }
        }
    }
}

@Composable
private fun Reaches(on: Reach, turn: (Reach) -> Unit) = Row(Modifier.fillMaxWidth().padding(vertical = 4.dp), Arrangement.spacedBy(ButtonGroupDefaults.ConnectedSpaceBetween)) {
    val colors = MaterialTheme.colorScheme
    for (reach in Reach.entries) ToggleButton(
        reach == on, { turn(reach) }, Modifier.weight(1f),
        shapes = when (reach) {
            Reach.entries.first() -> ButtonGroupDefaults.connectedLeadingButtonShapes()
            Reach.entries.last() -> ButtonGroupDefaults.connectedTrailingButtonShapes()
            else -> ButtonGroupDefaults.connectedMiddleButtonShapes()
        },
        colors = ToggleButtonDefaults.colors(colors.surfaceContainerHigh, colors.onSurfaceVariant, checkedContainerColor = colors.primaryContainer, checkedContentColor = colors.onPrimaryContainer),
        contentPadding = PaddingValues(horizontal = 8.dp),
    ) { MaterialTheme.typography.labelLargeEmphasized.let { Text(reach.says, maxLines = 1, autoSize = TextAutoSize.StepBased(maxFontSize = it.fontSize), style = it) } }
}

/** A project that the person asked for, as long as nothing belongs to it. */
@Composable
private fun Asked(name: String, modifier: Modifier, drop: () -> Unit) = Row(modifier.fillMaxWidth().padding(vertical = 4.dp), Arrangement.spacedBy(16.dp), Alignment.CenterVertically) {
    // It is larger than a picture and stands in the same column.
    LoadingIndicator(Modifier.size(24.dp).requiredSize(36.dp), MaterialTheme.colorScheme.primary, shapes)
    Column(Modifier.weight(1f)) {
        Text(name, maxLines = 2, overflow = TextOverflow.Ellipsis, style = MaterialTheme.typography.bodyLarge)
        Quiet("Your computers are looking for what belongs to it")
    }
    Round(R.drawable.ic_close, "Don't make this project", act = drop)
}

/** A new project is a few words about it. The computers find its name, its picture, and everything that belongs to it. */
@Composable
fun New(app: App, close: () -> Unit) = Drawer(close, 16.dp, 12.dp) { shut ->
    val text = rememberTextFieldState()
    val focus = remember { FocusRequester() }
    LaunchedEffect(Unit) { focus.requestFocus() }
    Column(Modifier.padding(horizontal = 8.dp)) {
        Text("New project", Modifier.semantics { heading() }, style = MaterialTheme.typography.titleLargeEmphasized)
        Quiet("Say what it is about. It gets its name, its icon and everything you already did for it.")
    }
    Field(text, "Everything about moving to a new flat", Modifier.focusRequester(focus), TextFieldLineLimits.MultiLine(2, 5))
    Wide("Create", on = text.text.isNotBlank()) {
        val about = text.text.trim().toString()
        thread { app.store.want(about) }
        shut()
    }
}

/** What can be done with everything that is picked, and a way back right after. It takes the place of the tabs. */
@Composable
fun Tools(app: App, record: Record, picked: Picked, pieces: Boolean, modifier: Modifier, move: () -> Unit) {
    // On its way out it still shows what it showed last.
    var shown by remember { mutableStateOf(picked.all.toList() to picked.done) }
    if (picked.all.isNotEmpty() || picked.done != null) shown = picked.all.toList() to picked.done
    val (ids, done) = shown
    fun act(says: String, act: () -> Unit, undo: () -> Unit) {
        thread(block = act)
        picked.all.clear()
        picked.done = Done(says) { thread(block = undo) }
    }
    fun say(says: String, some: List<String> = ids, change: Label.() -> Label) {
        val new = some.flatMap { record.label(it, change).asList() }.toTypedArray()
        val old = some.flatMap { record.label(it) { this }.asList() }.toTypedArray()
        act(says, { app.store.label(*new) }) { app.store.label(*old) }
    }
    fun join() {
        if (pieces) {
            val lead = ids.maxBy { id -> record.pieces.find { it.id == id }?.time ?: 0 }
            val old = (ids - lead).map { record.place(it) }.toTypedArray()
            act("Put together", { app.store.place(*old.map { it.copy(same = lead) }.toTypedArray()) }) { app.store.place(*old) }
        } else {
            val lead = ids.maxBy { id -> record.project(id)?.let { p -> record.of(p).sumOf { it.time } } ?: 0 }
            say("Put together", ids - lead) { copy(same = lead) }
        }
    }
    LaunchedEffect(done) { if (done != null) { kotlinx.coroutines.delay(6000); picked.done = null } }
    HorizontalFloatingToolbar(true, modifier.height(64.dp), FloatingToolbarDefaults.standardFloatingToolbarColors(Color.Transparent)) {
        if (ids.isEmpty() && done != null) {
            Text(done.says, Modifier.align(Alignment.CenterVertically).padding(start = 12.dp), style = MaterialTheme.typography.titleMediumEmphasized)
            TextButton({ done.undo(); picked.done = null }, Modifier.align(Alignment.CenterVertically)) { Text("Undo", style = MaterialTheme.typography.labelLargeEmphasized) }
            return@HorizontalFloatingToolbar
        }
        IconButton({ picked.all.clear() }) { Symbol(R.drawable.ic_close, "Let go") }
        Text("${ids.size}", Modifier.align(Alignment.CenterVertically).padding(start = 2.dp, end = 10.dp), style = MaterialTheme.typography.titleMediumEmphasized)
        if (pieces) IconButton(move) { Symbol(R.drawable.ic_drive_file_move, "Move to a project") }
        else {
            val pinned = ids.all { record.project(it)?.pinned == true }
            val hidden = ids.all { record.project(it)?.hidden == true }
            IconButton({ say(if (pinned) "Unpinned" else "Pinned") { copy(pinned = !pinned) } }) { Symbol(if (pinned) R.drawable.ic_keep_off else R.drawable.ic_keep, if (pinned) "Unpin" else "Pin") }
            IconButton({ say(if (hidden) "Back in the list" else "Hidden") { copy(hidden = !hidden) } }) { Symbol(if (hidden) R.drawable.ic_visibility else R.drawable.ic_visibility_off, if (hidden) "Show again" else "Hide") }
        }
        if (ids.size > 1) IconButton(::join) { Symbol(R.drawable.ic_merge, "Put together") }
    }
}

/** Where the picked pieces of work can go. */
@Composable
fun Goal(app: App, record: Record, picked: Picked, close: () -> Unit) = Drawer(close, 16.dp, 12.dp) { shut ->
    fun put(key: String, name: String) {
        val old = picked.all.map { record.place(it) }.toTypedArray()
        thread { app.store.place(*old.map { it.copy(project = key) }.toTypedArray()) }
        picked.all.clear()
        picked.done = Done(name) { thread { app.store.place(*old) } }
        shut()
    }
    val projects = record.recent
    Quiet("Which project is it a part of?", Modifier.padding(start = 8.dp, bottom = 6.dp).semantics { heading() })
    Column(Modifier.fillMaxWidth(), Arrangement.spacedBy(2.dp)) {
        projects.take(filling(projects.size, 12)).forEachIndexed { i, project ->
            val look = look(project)
            Bar(i, projects.size + 1, 20.dp, MaterialTheme.extra.card, { put(project.key, "Moved to ${project.name}") }, "Move it here", lead = { Symbol(look.icon, tint = look.ink) }) { Text(project.name, style = MaterialTheme.typography.titleMediumEmphasized) }
        }
        Bar(projects.size, projects.size + 1, 20.dp, MaterialTheme.extra.card, { put(NOWHERE, "Taken out") }, "Take it out") { Text("No project", style = MaterialTheme.typography.titleMediumEmphasized) }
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

/** When a piece of work was: at these times, or on these days ("Tue 22 – Wed 23", "4 – 11 Dec" or "6 Jul – 5 Aug"). */
@Composable
private fun spread(piece: Piece, today: LocalDate): String {
    val (from, to) = dayOf(piece.start) to dayOf(piece.steps[0].start)
    return when {
        from != to && from > today.minusDays(14) -> "${from.slim()} – ${to.slim()}"
        from != to -> "${if (YearMonth.from(from) == YearMonth.from(to)) "${from.dayOfMonth}" else from.brief()} – ${to.brief()}"
        to >= today.minusDays(1) -> span(piece.start, piece.end)
        else -> to.short(today)
    }
}

@Composable
private fun at(step: Move, today: LocalDate): String {
    val day = dayOf(step.start)
    return if (day == today) span(step.start) else day.short(today)
}

/** A row on the line of a project, which opens right where it is. */
@Composable
private fun Twig(id: String, rows: Rows, last: Boolean, modifier: Modifier, title: @Composable () -> Unit, picked: Boolean = false, picking: Boolean = false, pick: (() -> Unit)? = null, more: @Composable ColumnScope.() -> Unit) {
    val open = id in rows.open.value
    Column(
        modifier.padding(start = 58.dp).branch(end = last) { 1f }.fillMaxWidth().wider(8.dp).clip(RoundedCornerShape(16.dp)).background(if (picked) MaterialTheme.extra.card else Color.Transparent)
            .combinedClickable(onClickLabel = if (open) "Show less" else "Show more", onLongClickLabel = if (pick == null) null else "Pick", onLongClick = pick) { if (picking) pick?.invoke() else rows.turn(id) }
            .semantics { if (picked) selected = true }.padding(start = 8.dp, top = 10.dp, end = 8.dp, bottom = 4.dp),
    ) {
        title()
        Grow(open, Modifier.fillMaxWidth()) { if (it) Column(Modifier.fillMaxWidth().padding(top = 6.dp, bottom = 8.dp), content = more) else Spacer(Modifier.fillMaxWidth()) }
    }
}

/** A project over time: its pieces of work from the newest to the oldest, all on one line that comes out of its picture. */
@Composable
fun One(project: Project, record: Record, rows: Rows, picked: Picked, list: LazyListState, side: Dp, bottom: Dp, back: () -> Unit, pin: () -> Unit, change: () -> Unit) {
    val time = clock()
    val today = dayOf(time)
    val pieces = record.of(project)
    val now = record.current(time)
    val groups = remember(pieces, today) { pieces.groupBy { dayOf(it.steps[0].start).group(today) }.map { (name, some) -> part(some).let { (long, short) -> Triple(name, long, short) } } }
    val week = remember(pieces, today) { week(pieces, today) }
    val all = remember(pieces) { spent(pieces.flatMap { it.steps }) }
    Sheet(project.name, list, side, back, change, {
        Twins(Act(if (project.pinned) R.drawable.ic_keep_off else R.drawable.ic_keep, if (project.pinned) "Unpin" else "Pin", pin), Act(R.drawable.ic_more_horiz, "Change the project", change))
    }) {
        LazyColumn(Modifier.fillMaxSize(), list, PaddingValues(start = side, end = side, bottom = bottom), cacheWindow = Ahead) {
            item("start") {
                val more = if (week > 0) "${duration(week)} this week" else "${duration(all)} since ${dayOf(pieces.minOf { it.start }).dated()}"
                Top(look(project), project, project.name, more, project.about, pieces.any { it.id == now }, change)
            }
            groups.forEachIndexed { g, (name, long, short) ->
                val final = g == groups.lastIndex
                item(name) { Since(name, g == 0) }
                items(long, { it.id }) { piece ->
                    Twig(
                        "p${piece.id}", rows, final && short.isEmpty() && piece === long.last(), arriving(), { Brief(piece, at = spread(piece, today)) },
                        piece.id in picked.all, picked.all.isNotEmpty(), { picked.turn(piece.id) },
                    ) {
                        if (piece.now.isNotEmpty()) Text(piece.now, Modifier.padding(bottom = 4.dp), style = MaterialTheme.typography.bodyMedium)
                        if (piece.single) Quiet(where(piece.steps[0], rows))
                        else {
                            val differs = differs(piece)
                            for (step in piece.moves.take(5)) Step(step, rows, at = at(step, today), who = differs)
                            if (piece.moves.size > 5) More("All ${piece.moves.size} steps") { rows.all(piece) }
                        }
                    }
                }
                if (short.isNotEmpty()) item("short $name") {
                    Twig("short ${project.key} $name", rows, final, arriving(), {
                        Quiet(about("${short.size} short things", duration(spent(short.flatMap { it.steps }))), Modifier.padding(top = 2.dp, bottom = 6.dp))
                    }) { for (piece in short) Step(piece.moves[0], rows, at = at(piece.moves[0], today)) }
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
    fun say(key: String = project.key, change: Label.() -> Label) { val labels = record.label(key, change); thread { app.store.label(*labels) } }
    fun join(other: Project) = say(other.key) { copy(same = project.key) }
    Row(Modifier.padding(horizontal = 8.dp), Arrangement.spacedBy(12.dp), Alignment.CenterVertically) {
        Mark(look, project, Modifier.size(42.dp), says = null)
        Text(project.name, Modifier.weight(1f).semantics { heading() }, style = MaterialTheme.typography.titleLargeEmphasized)
    }
    Grow(view, Modifier.fillMaxWidth()) {
        when (it) {
            "name" -> Rename(project, record.plain(project)) { name -> say { copy(name = name) }; view = "" }
            "look" -> Looks(project) { change -> say(change = change) }
            "others" -> Others(record, project) { other -> join(other); view = "" }
            else -> Choices(project, record, rows, ::join, { key -> say(key) { copy(same = "") } }, { change -> say(change = change) }) { next -> view = next }
        }
    }
}

@Composable
private fun Rename(project: Project, plain: String, done: (String) -> Unit) = Column(Modifier.fillMaxWidth(), Arrangement.spacedBy(12.dp)) {
    val text = rememberTextFieldState(project.name)
    val focus = remember { FocusRequester() }
    // The name that the computers use comes back when nothing else is written here.
    fun save() = done(text.text.trim().toString().let { if (it == plain) "" else it })
    LaunchedEffect(Unit) { focus.requestFocus() }
    Field(text, plain, Modifier.focusRequester(focus), TextFieldLineLimits.SingleLine, ::save)
    Wide("Save", on = text.text.trim().toString() != project.name) { save() }
}

/** What a screen reader calls the colours. */
private val HUES = listOf("Peach", "Green", "Purple", "Yellow", "Teal", "Blue", "Red", "Olive", "Pink", "Grey")

/** All colours and pictures that a project can have. A tap shows right away. */

@Composable
private fun Looks(project: Project, say: ((Label) -> Label) -> Unit) = Column(Modifier.fillMaxWidth(), Arrangement.spacedBy(12.dp)) {
    val colors = MaterialTheme.colorScheme
    val look = look(project)
    for (row in (0..<COLORS).chunked(5)) Row(Modifier.fillMaxWidth(), Arrangement.SpaceBetween) {
        for (i in row) {
            val tint = look(project.copy(color = i)).tint
            val on = i == project.color
            Box(
                Modifier.size(44.dp).pressable(22.dp, 14.dp, Color.Transparent, tint.back, label = "Take this colour") { say { it.copy(color = i) } }.semantics { contentDescription = HUES[i]; selected = on },
                Alignment.Center,
            ) {
                val wide by animateDpAsState(if (on) 26.dp else 34.dp, MaterialTheme.motionScheme.fastSpatialSpec(), "dot")
                if (on) Box(Modifier.size(38.dp).border(2.dp, tint.line, CircleShape))
                Box(Modifier.size(wide).background(tint.line, CircleShape))
            }
        }
    }
    val lines = remember { ICONS.entries.chunked(7) }
    Column(Modifier.fillMaxWidth().height(46.dp * lines.size - 2.dp), Arrangement.spacedBy(2.dp)) {
        for (line in lines.take(filling(lines.size, 3))) Row(Modifier.fillMaxWidth(), Arrangement.SpaceBetween) {
            for ((word, icon) in line) {
                val on = icon == look.icon
                Box(
                    Modifier.size(44.dp).pressable(22.dp, 14.dp, if (on) look.tint.back else Color.Transparent, colors.surfaceContainerHighest, label = "Take this picture") { say { it.copy(icon = word) } }.semantics { contentDescription = word; selected = on },
                    Alignment.Center,
                ) { Symbol(icon, tint = if (on) look.tint.on else look.ink) }
            }
            // Keeps the last row in line with the others.
            repeat(7 - line.size) { Spacer(Modifier.width(44.dp)) }
        }
    }
}

/** Every other project, one of which is the same. */
@Composable
private fun Others(record: Record, project: Project, join: (Project) -> Unit) = Column(Modifier.fillMaxWidth(), Arrangement.spacedBy(2.dp)) {
    val others = record.recent.filter { it.key != project.key }
    Quiet("Which one is the same project?", Modifier.padding(start = 8.dp, bottom = 6.dp).semantics { heading() })
    others.take(filling(others.size, 12)).forEachIndexed { i, other ->
        val look = look(other)
        Bar(i, others.size, 20.dp, MaterialTheme.extra.card, { join(other) }, "Put together", lead = { Symbol(look.icon, tint = look.ink) }) { Text(other.name, style = MaterialTheme.typography.titleMediumEmphasized) }
    }
}

@Composable
private fun Choices(project: Project, record: Record, rows: Rows, join: (Project) -> Unit, part: (String) -> Unit, say: ((Label) -> Label) -> Unit, go: (String) -> Unit) = Column(Modifier.fillMaxWidth()) {
    val type = MaterialTheme.typography
    val card = MaterialTheme.extra.card
    val muted = MaterialTheme.colorScheme.onSurfaceVariant
    Column(verticalArrangement = Arrangement.spacedBy(2.dp)) {
        Bar(0, 4, 20.dp, card, { go("name") }, lead = { Symbol(R.drawable.ic_edit_note, tint = muted) }) { Text("Rename", style = type.titleMediumEmphasized) }
        Bar(1, 4, 20.dp, card, { go("look") }, lead = { Symbol(R.drawable.ic_palette, tint = muted) }) { Text("Icon and colour", style = type.titleMediumEmphasized) }
        Bar(2, 4, 20.dp, card, { say { it.copy(pinned = !project.pinned) } }, lead = { Symbol(R.drawable.ic_keep, tint = muted) }) { Text(if (project.pinned) "Unpin" else "Pin", style = type.titleMediumEmphasized) }
        Bar(3, 4, 20.dp, card, { say { it.copy(hidden = !project.hidden) } }, lead = { Symbol(R.drawable.ic_visibility_off, tint = muted) }) { Text(if (project.hidden) "Show in the list again" else "Hide", style = type.titleMediumEmphasized) }
    }
    val joined = record.joined(project)
    val alike = record.alike(project)
    if (record.recent.size < 2 && joined.isEmpty()) return@Column
    Quiet(if (alike.isNotEmpty()) "The same project?" else if (joined.isNotEmpty()) "The same project" else "Does it have another name?", Modifier.padding(start = 8.dp, top = 20.dp, bottom = 8.dp).semantics { heading() })
    Column(verticalArrangement = Arrangement.spacedBy(2.dp)) {
        val count = joined.size + alike.size + 1
        joined.forEachIndexed { i, name ->
            Bar(i, count, 20.dp, card, null, lead = { Symbol(R.drawable.ic_check, tint = muted) }, trail = { TextButton({ part(name) }) { Text("Undo", style = type.labelLargeEmphasized) } }, more = { Quiet("Part of this project") }) {
                Text(record.name(name), style = type.titleMediumEmphasized)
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
