package strata

import androidx.activity.compose.BackHandler
import androidx.compose.animation.*
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyListState
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.saveable.rememberSaveableStateHolder
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.dropShadow
import androidx.compose.ui.draw.rotate
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.rememberGraphicsLayer
import androidx.compose.ui.graphics.shadow.Shadow
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalWindowInfo
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.onClick
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.DpOffset
import androidx.compose.ui.unit.dp
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.compose.LifecycleResumeEffect
import androidx.lifecycle.compose.LocalLifecycleOwner
import androidx.lifecycle.repeatOnLifecycle
import kotlinx.coroutines.awaitCancellation
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import java.time.LocalDate

private enum class Screen { Empty, Invite, Home, Timeline }

/** What both screens need before they can show anything. */
private class Known(val hosts: List<Host>, val recent: List<Entry>, val week: List<Entry>)

@Composable
fun Strata(app: App, offered: Code?, answered: () -> Unit) = Look {
    var timeline by rememberSaveable { mutableStateOf(false) }
    var computers by rememberSaveable { mutableStateOf(false) }
    var days by rememberSaveable { mutableStateOf(false) }
    var scan by rememberSaveable { mutableStateOf(false) }
    var scanned by remember { mutableStateOf<Code?>(null) }
    var aim by remember { mutableStateOf<Entry?>(null) }
    val today = dayOf(clock())
    val known = app.store.read(today) { Known(hosts(), newest(5), between(today.minusDays(6).begin(), today.plusDays(1).begin())) }
    val lines = app.store.read(today) { schedule(all(), today) }
    val screen = when {
        known == null || lines == null -> Screen.Empty
        known.hosts.isEmpty() -> Screen.Invite
        timeline -> Screen.Timeline
        else -> Screen.Home
    }
    BackHandler(screen == Screen.Timeline) { timeline = false }

    val home = rememberLazyListState()
    val schedule = rememberLazyListState()
    // Lines stay short enough to read on a wide screen.
    val side = with(LocalDensity.current) { ((LocalWindowInfo.current.containerSize.width.toDp() - 640.dp) / 2).coerceAtLeast(16.dp) }
    val below = WindowInsets.navigationBars.asPaddingValues().calculateBottomPadding()
    val layer = rememberGraphicsLayer()
    val under = remember { Under(layer) { listOf(home, schedule).sumOf { it.firstVisibleItemIndex + it.firstVisibleItemScrollOffset } } }
    CompositionLocalProvider(LocalUnder provides under) {
        val covered = computers || days || scan || scanned != null || offered != null
        Box(Modifier.fillMaxSize().then(if (covered) Modifier.clearAndSetSemantics {} else Modifier)) {
            // Keeps the place in each screen while the other one is open.
            val places = rememberSaveableStateHolder()
            Box(Modifier.fillMaxSize().recorded(under.layer).background(MaterialTheme.colorScheme.background)) {
                Crossfade(screen, Modifier.fillMaxSize(), swift(), "screen") {
                    if (known != null && lines != null) places.SaveableStateProvider(it) {
                        val bottom = below + 60.dp + 28.dp
                        when (it) {
                            Screen.Empty -> Unit
                            Screen.Invite -> Invite { scan = true }
                            Screen.Home -> Home(app, known, today, home, side, bottom, { computers = true }) { entry -> aim = entry; timeline = true }
                            Screen.Timeline -> Timeline(lines, schedule, side, bottom, aim, { aim = null }, { days = true }) { computers = true }
                        }
                    }
                }
            }
            // Android's three buttons stay readable over the list. They are not there when the phone uses gestures.
            val buttons = WindowInsets.tappableElement.asPaddingValues().calculateBottomPadding()
            val panel = MaterialTheme.extra.panel
            if (known != null && screen != Screen.Invite) Box(Modifier.align(Alignment.BottomCenter).fillMaxWidth().height(buttons * 1.5f).background(Brush.verticalGradient(0f to panel.copy(alpha = 0f), 0.4f to panel.copy(alpha = 0.9f), 1f to panel)))
            if (screen == Screen.Home || screen == Screen.Timeline) Dock(Modifier.align(Alignment.BottomCenter).padding(bottom = below + 4.dp)) {
                val work = rememberCoroutineScope()
                Tab(!timeline, home, "Home", "Top", R.drawable.ic_home, R.drawable.ic_home_filled) { if (timeline) timeline = false else work.launch { home.animateScrollToItem(0) } }
                Tab(timeline, schedule, "Timeline", "Today", R.drawable.ic_view_agenda, R.drawable.ic_view_agenda_filled) { if (!timeline) timeline = true else work.launch { schedule.animateScrollToItem(0) } }
            }
        }
        if (computers) Computers(app, known?.hosts.orEmpty(), { scan = true }) { computers = false }
        if (days && lines != null) Days(lines, schedule) { days = false }
        AnimatedVisibility(scan, enter = fadeIn(swift()), exit = fadeOut(swift())) { Scan({ scan = false; scanned = it }) { scan = false } }
        (scanned ?: offered)?.let { code -> key(code) { Pair(app, code, agreed = scanned != null, { scan = true }) { scanned = null; answered() } } }
    }
}

// The pieces of every screen.

@Composable
fun Symbol(id: Int, says: String? = null, modifier: Modifier = Modifier, size: Dp = 24.dp, tint: Color = LocalContentColor.current) = Icon(painterResource(id), says, modifier.size(size), tint)

@Composable
fun Quiet(text: String, modifier: Modifier = Modifier) = Text(text, modifier, MaterialTheme.colorScheme.onSurfaceVariant, style = MaterialTheme.typography.bodyMedium)

/** What a row is about, in the order in which people look for it. */
fun about(vararg parts: String?) = parts.filterNot { it.isNullOrEmpty() }.joinToString(" · ")

@Composable
fun Round(icon: Int, says: String, modifier: Modifier = Modifier, act: () -> Unit) = Box(
    modifier.size(44.dp).clip(CircleShape).background(MaterialTheme.extra.card).border(1.dp, MaterialTheme.extra.rim, CircleShape).clickable(role = Role.Button, onClick = act), Alignment.Center,
) { Symbol(icon, says, size = 22.dp, tint = MaterialTheme.colorScheme.onSurface) }

@Composable
fun Badge(icon: Int, tint: Tint, modifier: Modifier = Modifier) =
    Box(modifier.size(42.dp).background(tint.back, RoundedCornerShape(14.dp)), Alignment.Center) { Symbol(icon, size = 20.dp, tint = tint.on) }

/** The shape of one row in a group of [count]. */
@Composable
fun part(i: Int, count: Int) = ListItemDefaults.segmentedShapes(i, count).shape

/** One row in a group of [count], as Material draws it. */
@Composable
fun Bar(
    i: Int, count: Int, color: Color = MaterialTheme.colorScheme.surfaceContainer, act: (() -> Unit)? = null, says: String? = null,
    lead: @Composable (() -> Unit)? = null, trail: @Composable (() -> Unit)? = null, more: @Composable (() -> Unit)? = null, content: @Composable () -> Unit,
) {
    val shape = part(i, count)
    val space = PaddingValues(start = 14.dp, top = 12.dp, end = 16.dp, bottom = 12.dp)
    val colors = ListItemDefaults.segmentedColors(containerColor = color, disabledContainerColor = color)
    if (act == null) SegmentedListItem(ListItemDefaults.segmentedShapes(i, count), Modifier, true, lead, trail, null, more, Alignment.CenterVertically, colors, contentPadding = space, content = content)
    else SegmentedListItem(act, ListItemDefaults.shapes(shape, shape, shape, shape, shape, shape), Modifier.semantics { if (says != null) onClick(says, null) }, true, lead, trail, null, more, Alignment.CenterVertically, null, null, colors, contentPadding = space, content = content)
}

/** The name of the screen. It leads to something when there is a [pick]. */
@Composable
fun Header(title: String, side: Dp, computers: () -> Unit, pick: (() -> Unit)? = null) = Row(
    Modifier.statusBarsPadding().padding(horizontal = side).height(64.dp), Arrangement.spacedBy(12.dp), Alignment.CenterVertically,
) {
    Box(Modifier.weight(1f)) {
        Row((if (pick == null) Modifier else Modifier.clip(CircleShape).clickable(onClickLabel = "Go to a day", role = Role.Button, onClick = pick)).heightIn(min = 48.dp), Arrangement.spacedBy(4.dp), Alignment.CenterVertically) {
            Swap(title) { Text(it, Modifier.semantics { heading() }, maxLines = 1, overflow = TextOverflow.Ellipsis, style = MaterialTheme.typography.titleLargeEmphasized) }
            if (pick != null) Symbol(R.drawable.ic_keyboard_arrow_down)
        }
    }
    Round(R.drawable.ic_devices, "Computers", act = computers)
}

@Composable
fun Panel(content: @Composable () -> Unit) =
    Box(Modifier.fillMaxSize().clip(RoundedCornerShape(topStart = 31.dp, topEnd = 31.dp)).background(MaterialTheme.extra.panel)) { content() }

@Composable
private fun Dock(modifier: Modifier, tabs: @Composable RowScope.() -> Unit) = Row(
    modifier.glass(RoundedCornerShape(30.dp), MaterialTheme.extra.dock, 18.dp, Shadow(18.dp, MaterialTheme.extra.lift, offset = DpOffset(0.dp, 6.dp))).padding(6.dp),
    Arrangement.spacedBy(4.dp), content = tabs,
)

/** Leads to a screen. Once that is open and has been scrolled, it leads [back] to its start. */
@Composable
private fun Tab(active: Boolean, list: LazyListState, name: String, back: String, icon: Int, filled: Int, go: () -> Unit) {
    val away by remember(list) { derivedStateOf { list.firstVisibleItemIndex > 1 } }
    val colors = MaterialTheme.colorScheme
    val fill by animateColorAsState(if (active) colors.primaryContainer else colors.primaryContainer.copy(alpha = 0f), swift(), label = "tab")
    val motion = MaterialTheme.motionScheme
    AnimatedContent(
        if (!active) null else if (away) back else name,
        Modifier.height(48.dp).clip(CircleShape).background(fill).selectable(active, role = Role.Tab, onClick = go),
        { fadeIn(motion.fastEffectsSpec()) togetherWith fadeOut(motion.fastEffectsSpec()) using SizeTransform(clip = false) { _, _ -> motion.fastSpatialSpec() } },
        Alignment.Center, "tab",
    ) { label ->
        if (label == null) Box(Modifier.size(48.dp), Alignment.Center) { Symbol(icon, name, size = 22.dp, tint = colors.onSurface) }
        else Row(Modifier.fillMaxHeight().padding(start = 12.dp, end = 16.dp), Arrangement.spacedBy(8.dp), Alignment.CenterVertically) {
            Symbol(if (label == back) R.drawable.ic_arrow_upward else filled, size = 20.dp, tint = colors.onPrimaryContainer)
            Text(label, color = colors.onPrimaryContainer, maxLines = 1, softWrap = false, style = MaterialTheme.typography.labelLargeEmphasized)
        }
    }
}

// The first screen, before a computer is known.

@Composable
private fun Invite(scan: () -> Unit) {
    val colors = MaterialTheme.colorScheme
    BoxWithConstraints(Modifier.fillMaxSize().background(Brush.verticalGradient(listOf(colors.background, colors.primaryContainer)))) {
        val high = maxHeight
        Column(Modifier.verticalScroll(rememberScrollState()).heightIn(min = high).fillMaxWidth().safeDrawingPadding().padding(start = 24.dp, end = 24.dp, bottom = 32.dp), Arrangement.SpaceBetween, Alignment.CenterHorizontally) {
            Column(Modifier.padding(top = high * 0.13f, bottom = 24.dp).widthIn(max = 480.dp), Arrangement.spacedBy(12.dp), Alignment.CenterHorizontally) {
                Emblem()
                Text("See what you did today", Modifier.semantics { heading() }, textAlign = TextAlign.Center, style = MaterialTheme.typography.headlineLargeEmphasized)
                Text("Run strata pair on your computer, then scan the code it shows.", color = colors.onSurfaceVariant, textAlign = TextAlign.Center, style = MaterialTheme.typography.bodyLarge)
            }
            Box(Modifier.widthIn(max = 480.dp)) { Wide("Scan the code", act = scan) }
        }
    }
}

@Composable
private fun Emblem() = Box(Modifier.size(200.dp)) {
    val shape = RoundedCornerShape(40.dp)
    val colors = MaterialTheme.colorScheme
    Box(Modifier.offset(58.dp, 20.dp).size(128.dp).rotate(16f).background(MaterialTheme.extra.sage.back, shape))
    Box(Modifier.offset(14.dp, 48.dp).size(128.dp).rotate(-16f).background(colors.secondaryContainer, shape))
    Box(Modifier.offset(36.dp, 38.dp).size(128.dp).dropShadow(shape, Shadow(26.dp, MaterialTheme.extra.lift, offset = DpOffset(0.dp, 12.dp))).background(colors.primary, shape), Alignment.Center) {
        // The mark fills the middle of its picture only, because Android cuts icons at the edges.
        Icon(painterResource(R.drawable.logo), null, Modifier.requiredSize(184.dp), colors.onPrimary)
    }
}

/** Where entries will be: three cards that wait for them. */
@Composable
fun Empty() = Column(Modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(horizontal = 32.dp).padding(top = 150.dp, bottom = 120.dp), Arrangement.spacedBy(12.dp), Alignment.CenterHorizontally) {
    val extra = MaterialTheme.extra
    val colors = MaterialTheme.colorScheme
    @Composable
    fun Card(x: Dp, y: Dp, wide: Dp, high: Dp, turn: Float, back: Color, first: Color, bars: List<Dp>) = Column(
        Modifier.offset(x, y).size(wide, high).rotate(turn).dropShadow(RoundedCornerShape(20.dp), Shadow(20.dp, extra.lift, offset = DpOffset(0.dp, 8.dp))).background(back, RoundedCornerShape(20.dp)).padding(16.dp),
        Arrangement.spacedBy(10.dp),
    ) { bars.forEachIndexed { i, bar -> Box(Modifier.size(bar, if (i == 0) 8.dp else 6.dp).background(if (i == 0) first else colors.outlineVariant, CircleShape)) } }
    Box(Modifier.size(240.dp, 150.dp)) {
        Card(5.dp, 44.dp, 104.dp, 92.dp, -10f, extra.peach.back, colors.primary.copy(alpha = 0.6f), listOf(40.dp, 65.dp, 50.dp))
        Card(133.dp, 26.dp, 104.dp, 92.dp, 10f, extra.sage.back, colors.tertiary, listOf(40.dp, 65.dp, 50.dp))
        Card(60.dp, 20.dp, 120.dp, 104.dp, 0f, extra.card, colors.primary, listOf(48.dp, 79.dp, 62.dp))
    }
    Text("Your day will show up here", Modifier.padding(top = 12.dp).semantics { heading() }, textAlign = TextAlign.Center, style = MaterialTheme.typography.titleLargeEmphasized)
    Text("The first entry arrives after a few minutes at the computer.", color = colors.onSurfaceVariant, textAlign = TextAlign.Center, style = MaterialTheme.typography.bodyLarge)
}

// Home.

@Composable
private fun Home(app: App, known: Known, today: LocalDate, list: LazyListState, side: Dp, bottom: Dp, computers: () -> Unit, open: (Entry) -> Unit) = Column {
    val (recent, week) = known.recent to known.week
    // The first thing from each computer, then the second. More would hide the rest of the screen.
    val steps = remember(known) { (0..3).flatMap { i -> known.hosts.mapNotNull { it.next.getOrNull(i) } }.take(3) }
    val notes = notes(app, known.hosts, computers)
    val projects = remember(week) { week.filter { it.project.isNotEmpty() }.groupBy { it.project.lowercase() }.values.sortedByDescending { p -> p.maxOf { it.end } }.take(6).map { p -> p.maxBy { it.end }.project to spent(p) } }
    val kinds = remember(week) { week.filter { it.category != "Idle" }.groupBy { it.category }.map { it.key to spent(it.value) }.sortedByDescending { it.second } }
    Header(today.title(), side, computers)
    Panel {
        if (recent.isEmpty() && notes.isEmpty() && steps.isEmpty()) return@Panel Empty()
        LazyColumn(Modifier.fillMaxSize(), list, PaddingValues(start = side, end = side, bottom = bottom)) {
            // Keeps the list at its start when something arrives above.
            item("start") { Spacer(Modifier.height(8.dp)) }
            items(notes.size, { "note ${notes[it].key}" }) { Box(arriving().padding(top = 12.dp)) { Notice(notes[it]) } }
            fun section(title: String) = item(title) {
                Text(title, arriving().padding(start = 4.dp, end = 4.dp, top = if (notes.isEmpty() && title == (if (steps.isEmpty()) "Recent" else "Pick up next")) 12.dp else 24.dp, bottom = 12.dp).semantics { heading() },
                    MaterialTheme.colorScheme.onSurfaceVariant, style = MaterialTheme.typography.titleMediumEmphasized)
            }
            if (steps.isNotEmpty()) {
                section("Pick up next")
                items(steps.size, { "next $it" }) { Box(arriving().padding(top = if (it == 0) 0.dp else 12.dp)) { Next(steps[it]) } }
            }
            if (recent.isNotEmpty()) {
                section("Recent")
                items(recent.size, { "recent ${recent[it].host} ${recent[it].id}" }) { i ->
                    val entry = recent[i]
                    val kind = kind(entry.category)
                    Box(arriving().padding(top = if (i == 0) 0.dp else 2.dp)) {
                        Bar(i, recent.size, act = { open(entry) }, says = "Show on the timeline", lead = { Badge(kind.icon, kind.tint) }, more = {
                            Quiet(about(dayOf(entry.start).before(today) + span(entry), entry.project))
                        }) { Text(entry.title, style = MaterialTheme.typography.titleMediumEmphasized) }
                    }
                }
            }
            if (projects.isNotEmpty()) {
                section("Projects this week")
                items(projects.size, { "project ${projects[it].first.lowercase()}" }) { i ->
                    Box(arriving().padding(top = if (i == 0) 0.dp else 2.dp)) {
                        Bar(i, projects.size, trail = {
                            Text(duration(projects[i].second), color = MaterialTheme.colorScheme.onSurfaceVariant, style = MaterialTheme.typography.labelLargeEmphasized)
                        }) { Text(projects[i].first, style = MaterialTheme.typography.titleMediumEmphasized) }
                    }
                }
            }
            if (kinds.isNotEmpty()) {
                section("Where the week went")
                item("kinds") { Box(arriving()) { Shares(kinds) } }
            }
        }
    }
}

@Composable
private fun Next(step: Step) = Column(Modifier.fillMaxWidth().card().padding(16.dp), Arrangement.spacedBy(4.dp)) {
    Text(step.title, style = MaterialTheme.typography.titleMediumEmphasized)
    if (step.why.isNotEmpty()) Quiet(step.why)
    if (step.project.isNotEmpty()) Text(step.project, color = MaterialTheme.colorScheme.primary, style = MaterialTheme.typography.labelMediumEmphasized)
}

@Composable
private fun Shares(kinds: List<Pair<String, Long>>) = Column(Modifier.fillMaxWidth().card().padding(start = 16.dp, top = 16.dp, end = 16.dp, bottom = 20.dp), Arrangement.spacedBy(16.dp)) {
    for ((kind, time) in kinds) Column(Modifier.semantics(mergeDescendants = true) {}, Arrangement.spacedBy(8.dp)) {
        Row {
            Text(kind, Modifier.weight(1f), style = MaterialTheme.typography.labelLargeEmphasized)
            Quiet(duration(time))
        }
        Box(Modifier.fillMaxWidth().height(8.dp).background(MaterialTheme.colorScheme.surfaceContainerHigh, CircleShape)) {
            Box(Modifier.fillMaxWidth((time.toFloat() / kinds[0].second.coerceAtLeast(1)).coerceAtLeast(0.03f)).fillMaxHeight().background(MaterialTheme.colorScheme.primary, CircleShape))
        }
    }
}

/** Something the person should know. [act] is what a tap on it does, and [button] what stands at its end. */
private class Note(val key: String, val icon: Int, val tint: Tint, val title: String, val text: String, val act: (() -> Unit)? = null, val button: @Composable (() -> Unit)? = null)

/** Says what is wrong, so that an old timeline never looks like a quiet day. */
@Composable
private fun notes(app: App, hosts: List<Host>, computers: () -> Unit): List<Note> {
    val refused by app.link.refused.collectAsState()
    val connected by app.link.connected.collectAsState()
    val update by app.updates.state.collectAsState()
    val time = clock()
    // Every connection starts anew when the app opens. That takes a moment and is nothing to warn about.
    val life = LocalLifecycleOwner.current
    val waited by produceState(false, life) {
        life.repeatOnLifecycle(Lifecycle.State.STARTED) { try { delay(6000); value = true; awaitCancellation() } finally { value = false } }
    }
    val extra = MaterialTheme.extra
    val red = MaterialTheme.colorScheme.run { Tint(errorContainer, onErrorContainer) }
    return listOfNotNull(update).map { new -> Note("update", R.drawable.ic_system_update, extra.peach, new.title(), new.text()) { Go(app, new) } } + hosts.flatMap { host ->
        when {
            host.id in refused -> listOf(Note(host.id, R.drawable.ic_sync_problem, extra.amber, "${host.name} no longer knows this phone", "Add it again to see its new entries.", computers))
            waited && host.id !in connected && host.seen in 1..<time - 3600 ->
                listOf(Note(host.id, R.drawable.ic_sync_problem, extra.amber, "${host.name} is out of reach", "Last connected ${ago(host.seen, time)}. New entries arrive when it is awake.", computers))
            else -> host.trouble.mapIndexed { i, it -> Note("${host.id} $i", R.drawable.ic_warning, red, "${host.name} needs a look", it, computers) }
        }
    }
}

@Composable
private fun Notice(note: Note) = Row(
    Modifier.fillMaxWidth().card().then(note.act?.let { Modifier.clickable(onClickLabel = "Show the computers", onClick = it) } ?: Modifier).padding(14.dp),
    Arrangement.spacedBy(14.dp), Alignment.CenterVertically,
) {
    Badge(note.icon, note.tint)
    Swap(note.title to note.text, Modifier.weight(1f), Alignment.CenterStart) { (title, text) ->
        Column(verticalArrangement = Arrangement.spacedBy(2.dp)) {
            Text(title, style = MaterialTheme.typography.titleMediumEmphasized)
            Quiet(text)
        }
    }
    note.button?.invoke()
}

fun Update.title() = when (phase) {
    Phase.Ready -> "A new version is ready"
    Phase.Asking -> "Allow updates first"
    Phase.Installing -> "Installing"
    Phase.Failed -> "The update did not install"
}

private fun Update.text() = when (phase) {
    Phase.Ready -> "It takes a few seconds and keeps everything."
    Phase.Asking -> "Android asks once before Strata may update itself."
    Phase.Installing -> "Strata restarts when it is done."
    Phase.Failed -> "The current version keeps working."
}

/** The button that brings the new version one step further. */
@Composable
fun Go(app: App, new: Update) {
    val work = rememberCoroutineScope()
    LifecycleResumeEffect(Unit) {
        work.launch { app.updates.resume() }
        onPauseOrDispose { }
    }
    val text = when (new.phase) { Phase.Ready -> "Install"; Phase.Asking -> "Open"; Phase.Installing -> return; Phase.Failed -> "Retry" }
    Button({ if (new.phase == Phase.Asking) app.updates.allow() else work.launch { app.updates.install() } }, Modifier.heightIn(min = 44.dp), shape = CircleShape) {
        Text(text, maxLines = 1, softWrap = false, style = MaterialTheme.typography.labelLargeEmphasized)
    }
}
