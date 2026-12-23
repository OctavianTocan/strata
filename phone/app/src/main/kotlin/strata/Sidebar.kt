package strata

import androidx.activity.compose.BackHandler
import androidx.activity.compose.PredictiveBackHandler
import androidx.compose.animation.*
import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.AnimationSpec
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.Orientation
import androidx.compose.foundation.gestures.draggable
import androidx.compose.foundation.gestures.rememberDraggableState
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.text.input.TextFieldLineLimits
import androidx.compose.foundation.text.input.clearText
import androidx.compose.foundation.text.input.rememberTextFieldState
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.draw.rotate
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.graphics.rememberGraphicsLayer
import androidx.compose.ui.graphics.shadow.Shadow
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import androidx.compose.ui.input.nestedscroll.NestedScrollConnection
import androidx.compose.ui.input.nestedscroll.NestedScrollSource
import androidx.compose.ui.platform.LocalHapticFeedback
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.onClick
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.DpOffset
import androidx.compose.ui.unit.Velocity
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.flow.collectLatest
import kotlinx.coroutines.flow.filter
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

/** The sidebar, which waits to the left of the app. [up] is how much of it shows, from 0 to 1. */
class Shelf(private val work: CoroutineScope, private val swing: AnimationSpec<Float>, there: Boolean = false) : NestedScrollConnection {
    val up = Animatable(if (there) 1f else 0f)

    /** Whether it is there at all, also while it comes or goes. */
    var there by mutableStateOf(there)
        private set

    /** How wide it is, in pixels. */
    var far = 1f

    fun open() {
        there = true
        work.launch { up.animateTo(1f, swing) }
    }

    fun close() {
        work.launch {
            up.animateTo(0f, swift())
            there = false
        }
    }

    fun move(by: Float) {
        if (by > 0f) there = true
        work.launch { up.snapTo((up.value + by / far).coerceIn(0f, 1f)) }
    }

    /** The finger let go. A quick one says where to, a slow one goes to the nearer end. */
    fun settle(speed: Float) = if (speed > 800f || speed > -800f && up.value > 0.5f) open() else close()

    // Home has nothing to its left. A finger that goes on there pulls the sidebar in, and can push it back.
    override fun onPreScroll(available: Offset, source: NestedScrollSource) = if (source == NestedScrollSource.UserInput && available.x < 0f && up.value > 0f) take(available.x) else Offset.Zero

    override fun onPostScroll(consumed: Offset, available: Offset, source: NestedScrollSource) = if (source == NestedScrollSource.UserInput && available.x > 0f) take(available.x) else Offset.Zero

    override suspend fun onPreFling(available: Velocity): Velocity {
        if (!there) return Velocity.Zero
        settle(available.x)
        return available
    }

    private fun take(x: Float): Offset {
        move(x)
        return Offset(x, 0f)
    }
}

/** A panel from the left, which pushes the page aside. A swipe to the left, a tap beside it and the back key send it away. */
@Composable
private fun Side(shelf: Shelf, wide: Dp, content: @Composable BoxScope.() -> Unit) {
    val scrim = MaterialTheme.extra.scrim
    val back = MaterialTheme.colorScheme.background
    val haptics = LocalHapticFeedback.current
    val under = LocalUnder.current
    val seen = remember(shelf) { { shelf.up.value.coerceIn(0f, 1f) } }
    DisposableEffect(under, seen) {
        under.drawers += seen
        onDispose { under.drawers -= seen }
    }
    LaunchedEffect(Unit) { haptics.performHapticFeedback(HapticFeedbackType.ContextClick) }
    PredictiveBackHandler { moves ->
        try {
            moves.collect { shelf.up.snapTo(1f - it.progress * 0.2f) }
            shelf.close()
        } catch (stopped: CancellationException) {
            shelf.open()
            throw stopped
        }
    }
    Box(Modifier.fillMaxSize().draggable(rememberDraggableState { shelf.move(it) }, Orientation.Horizontal, onDragStopped = { shelf.settle(it) })) {
        Scrim("Close", onClick = { shelf.close() }, alpha = seen, color = scrim)
        // It goes on to the left, for the moment in which it swings a little too far.
        Box(
            Modifier.width(wide).fillMaxHeight().graphicsLayer { translationX = (shelf.up.value - 1f) * size.width }
                .drawBehind { drawRect(back, Offset(-40.dp.toPx(), 0f), Size(80.dp.toPx(), size.height)) }
                .clip(RoundedCornerShape(topEnd = 31.dp, bottomEnd = 31.dp)).background(back),
            content = content,
        )
    }
}

/** What there is to go to: the pinned projects and the latest work. Below them wait the computers, the search and a new project. */
@Composable
fun Sidebar(shelf: Shelf, wide: Dp, record: Record, rows: Rows, words: () -> Unit, computers: () -> Unit, fresh: () -> Unit, show: (Project) -> Unit, open: (Piece) -> Unit) = Side(shelf, wide) {
    val colors = MaterialTheme.colorScheme
    val type = MaterialTheme.typography
    val from = Reach.Week.from(dayOf(clock()))
    val list = rememberLazyListState()
    val text = rememberTextFieldState()
    var asking by rememberSaveable { mutableStateOf(false) }
    var many by rememberSaveable { mutableIntStateOf(12) }
    val (title, projects) = remember(record, from) {
        val here = record.recent.filter { !it.hidden }
        val pinned = here.filter { it.pinned }
        if (pinned.isNotEmpty()) "Pinned" to pinned else Reach.Week.title to here.filter { record.of(it)[0].end > from }.take(6)
    }
    val latest = remember(record) { record.pieces.filter { it.said != null }.sortedByDescending { it.end } }
    val found by produceState<Found?>(null, record) {
        snapshotFlow { text.text.trim().toString() }.collectLatest { value = if (it.isEmpty()) null else withContext(Dispatchers.Default) { find(record, it) } }
    }
    fun leave(to: () -> Unit) {
        shelf.close()
        to()
    }
    fun stop() {
        asking = false
        text.clearText()
    }
    BackHandler(asking) { stop() }
    val layer = rememberGraphicsLayer()
    val below = remember { Under(layer) { list.layoutInfo } }
    val top = WindowInsets.statusBars.asPaddingValues().calculateTopPadding()
    val foot = WindowInsets.navigationBars.asPaddingValues().calculateBottomPadding()
    LazyColumn(Modifier.fillMaxSize().recorded(below).background(colors.background), list, PaddingValues(start = 20.dp, top = top + 6.dp, end = 20.dp, bottom = foot + 96.dp)) {
        item("top") {
            Row(Modifier.fillMaxWidth().padding(bottom = 12.dp), verticalAlignment = Alignment.CenterVertically) {
                Text("Strata", Modifier.weight(1f).semantics { heading() }, style = type.headlineLargeEmphasized)
                Round(R.drawable.ic_tune, "Your own words") { leave(words) }
            }
        }
        val some = found
        if (some != null) {
            items(some.projects, { "found ${it.key}" }) { Way(it.name, look(it), "", gliding(colors.background)) { leave { show(it) } } }
            items(some.pieces, { "found ${it.first.id}" }) { (piece, by) -> Way(piece.name, piece.project?.let { look(it) }, by, gliding(colors.background)) { leave { open(piece) } } }
            if (some.projects.isEmpty() && some.pieces.isEmpty()) item("nothing") { Quiet("Nothing with these words", Modifier.padding(vertical = 14.dp)) }
            return@LazyColumn
        }
        if (projects.isNotEmpty()) {
            val on = "side projects" !in rows.open.value
            item("projects") { Group(title, on, gliding(colors.background)) { rows.turn("side projects") } }
            if (on) items(projects, { it.key }) { Way(it.name, look(it), "", gliding(colors.background)) { leave { show(it) } } }
        }
        if (latest.isNotEmpty()) {
            val on = "side latest" !in rows.open.value
            item("latest") { Group("Recent", on, gliding(colors.background).padding(top = 12.dp)) { rows.turn("side latest") } }
            if (on) items(latest.take(many), { "piece ${it.id}" }) { Way(it.name, null, "", gliding(colors.background)) { leave { open(it) } } }
            if (on && latest.size > many) item("more") {
                Box(gliding(colors.background).fillMaxWidth().wider(8.dp).clip(RoundedCornerShape(16.dp)).clickable { many += 24 }.heightIn(min = 48.dp).padding(horizontal = 8.dp), Alignment.CenterStart) { Quiet("Show more") }
            }
        }
    }
    // The list ends softly behind the buttons.
    Box(Modifier.align(Alignment.BottomCenter).fillMaxWidth().height(foot + 92.dp).drawBehind {
        drawRect(Brush.verticalGradient(0f to colors.background.copy(alpha = 0f), 0.5f to colors.background.copy(alpha = 0.9f), 1f to colors.background))
    })
    CompositionLocalProvider(LocalUnder provides below) {
        val focus = remember { FocusRequester() }
        LaunchedEffect(asking) { if (asking) focus.requestFocus() }
        Row(
            Modifier.align(Alignment.BottomCenter).fillMaxWidth().windowInsetsPadding(WindowInsets.navigationBars.union(WindowInsets.ime)).padding(horizontal = 16.dp, vertical = 12.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            AnimatedVisibility(!asking, enter = fadeIn(swift()) + expandHorizontally(swift()), exit = fadeOut(swift()) + shrinkHorizontally(swift())) {
                Box(Modifier.padding(end = 8.dp).size(HIGH).floats().clickable { leave(computers) }, Alignment.Center) { Symbol(R.drawable.ic_laptop_mac, "Computers", tint = colors.onSurface) }
            }
            Row(Modifier.weight(1f).height(HIGH).floats().clickable(!asking, "Search") { asking = true }.padding(start = 20.dp, end = 4.dp), Arrangement.spacedBy(10.dp), Alignment.CenterVertically) {
                Box(Modifier.weight(1f)) {
                    if (text.text.isEmpty()) Text("Search", color = colors.onSurfaceVariant, style = type.bodyLarge)
                    if (asking) BasicTextField(
                        text, Modifier.fillMaxWidth().focusRequester(focus), textStyle = type.bodyLarge.copy(color = colors.onSurface), cursorBrush = SolidColor(colors.primary),
                        lineLimits = TextFieldLineLimits.SingleLine, keyboardOptions = KeyboardOptions(imeAction = ImeAction.Search),
                    )
                }
                if (asking) IconButton(::stop) { Symbol(R.drawable.ic_close, "Stop searching", size = 20.dp) }
            }
            AnimatedVisibility(!asking, enter = fadeIn(swift()) + expandHorizontally(swift()), exit = fadeOut(swift()) + shrinkHorizontally(swift())) {
                FilledIconButton({ leave(fresh) }, shapes = IconButtonDefaults.shapes(), modifier = Modifier.padding(start = 8.dp).size(HIGH)) { Symbol(R.drawable.ic_add, "New project", tint = colors.onPrimary) }
            }
        }
    }
}

private val HIGH = 48.dp

/** Glass over the list, like the bar of the app. */
@Composable
private fun Modifier.floats() = glass(RoundedCornerShape(24.dp), MaterialTheme.extra.card.copy(alpha = 0.8f), 12.dp, Shadow(14.dp, MaterialTheme.extra.lift, offset = DpOffset(0.dp, 4.dp)))

/** The name of a group. A tap folds it, and the arrow at the edge shows which way. */
@Composable
private fun Group(name: String, open: Boolean, modifier: Modifier, turn: () -> Unit) {
    val spin by animateFloatAsState(if (open) -90f else 90f, MaterialTheme.motionScheme.fastSpatialSpec(), label = "group")
    Row(
        modifier.fillMaxWidth().wider(8.dp).clip(RoundedCornerShape(16.dp)).clickable(onClickLabel = if (open) "Fold" else "Unfold", onClick = turn).heightIn(min = 48.dp).padding(horizontal = 8.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Text(name, Modifier.weight(1f).semantics { heading() }, MaterialTheme.colorScheme.onSurfaceVariant, style = MaterialTheme.typography.bodyMedium)
        Box(Modifier.rotate(spin)) { Symbol(R.drawable.ic_chevron_right, size = 20.dp, tint = MaterialTheme.colorScheme.onSurfaceVariant) }
    }
}

/** One line of the sidebar: a project with its picture, or a piece of work. [by] says what a search found it by. */
@Composable
private fun Way(name: String, look: Kind?, by: String, modifier: Modifier, open: () -> Unit) = Row(
    modifier.fillMaxWidth().wider(8.dp).clip(RoundedCornerShape(16.dp)).clickable(onClick = open).heightIn(min = 48.dp).padding(8.dp, 10.dp),
    Arrangement.spacedBy(16.dp), Alignment.CenterVertically,
) {
    if (look != null) Symbol(look.icon, tint = look.ink)
    Column(Modifier.weight(1f)) {
        Text(name, maxLines = 2, overflow = TextOverflow.Ellipsis, style = MaterialTheme.typography.bodyLarge)
        if (by.isNotEmpty()) Quiet(by)
    }
}

/** Projects, and pieces of work with the recording that has the words if their name doesn't. */
private class Found(val projects: List<Project>, val pieces: List<Pair<Piece, String>>)

private fun find(record: Record, words: String): Found {
    val parts = words.lowercase().split(' ').filter { it.isNotEmpty() }
    fun String.has() = lowercase().let { all -> parts.all { it in all } }
    return Found(record.recent.filter { it.name.has() || it.about.has() }, record.pieces.sortedByDescending { it.end }.mapNotNull { piece ->
        if (piece.name.has()) piece to "" else piece.steps.firstOrNull { it.title.has() || it.summary.has() }?.let { piece to it.title }
    })
}
