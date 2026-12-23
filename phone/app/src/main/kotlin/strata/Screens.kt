package strata

import android.animation.ValueAnimator
import androidx.activity.compose.BackHandler
import androidx.activity.compose.PredictiveBackHandler
import androidx.compose.animation.*
import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.LinearEasing
import androidx.compose.animation.core.animate
import androidx.compose.animation.core.animateFloat
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.infiniteRepeatable
import androidx.compose.animation.core.rememberInfiniteTransition
import androidx.compose.animation.core.spring
import androidx.compose.animation.core.tween
import androidx.compose.animation.core.updateTransition
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.animateScrollBy
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyListState
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.pager.HorizontalPager
import androidx.compose.foundation.pager.rememberPagerState
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.GenericShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.saveable.Saver
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.draw.dropShadow
import androidx.compose.ui.draw.rotate
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.RoundRect
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.CompositingStrategy
import androidx.compose.ui.graphics.Shape
import androidx.compose.ui.graphics.TransformOrigin
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.graphics.lerp
import androidx.compose.ui.graphics.rememberGraphicsLayer
import androidx.compose.ui.graphics.shadow.Shadow
import androidx.compose.ui.input.nestedscroll.nestedScroll
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.layout.FirstBaseline
import androidx.compose.ui.layout.Layout
import androidx.compose.ui.layout.LayoutCoordinates
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalWindowInfo
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.onClick
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Constraints
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.DpOffset
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.lerp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.util.lerp
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.compose.LocalLifecycleOwner
import androidx.lifecycle.repeatOnLifecycle
import java.time.LocalDate
import java.time.YearMonth
import kotlin.concurrent.thread
import kotlin.math.abs
import kotlin.math.roundToInt
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.awaitCancellation
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.filter
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.launch

private enum class Screen { Invite, App }

/** What all screens need before they can show anything. */
private class Known(val hosts: List<Host>, val record: Record, val wish: Wish?)

/** A newer version comes before everything else, from the first picture on. */
@Composable
fun Strata(app: App, offered: Code?, ready: () -> Unit, answered: () -> Unit) = Look {
    val update by app.updates.state.collectAsState()
    updateTransition(update, "update").Crossfade(Modifier.fillMaxSize(), swift(), { it != null }) { if (it != null) Gate(app, it, ready) else Everything(app, offered, ready, answered) }
}

@Composable
private fun Everything(app: App, offered: Code?, ready: () -> Unit, answered: () -> Unit) {
    var words by rememberSaveable { mutableStateOf(false) }
    var days by rememberSaveable { mutableStateOf(false) }
    var scan by rememberSaveable { mutableStateOf(false) }
    var scanned by remember { mutableStateOf<Code?>(null) }
    // The project that the person changes right now.
    var change by rememberSaveable { mutableStateOf<String?>(null) }
    // What the person picked, whether they choose where it goes, and whether they describe a new project.
    val picked = remember { Picked() }
    var goal by rememberSaveable { mutableStateOf(false) }
    var fresh by rememberSaveable { mutableStateOf(false) }
    var reach by rememberSaveable { mutableStateOf(Reach.Week) }
    // The piece of work that travels from Home to the timeline right now, whether it has left, how far it is, and everything that is open.
    var aim by remember { mutableStateOf<String?>(null) }
    var left by remember { mutableStateOf(false) }
    val gone = remember { Animatable(0f) }
    val open = rememberSaveable { mutableStateOf(emptySet<String>()) }
    val pile = rememberSaveable(saver = Pile.Saver) { Pile() }
    var added by remember { mutableStateOf<Offset?>(null) }
    var button by remember { mutableStateOf<LayoutCoordinates?>(null) }
    val time = clock()
    val today = dayOf(time)
    val known = app.store.read { Known(hosts(), record(), wish()) }
    val record = known?.record
    val painted = remember { HashSet<String>() }
    LaunchedEffect(record) {
        val new = record?.painted.orEmpty().filter { painted.add(it.project) }
        if (new.isNotEmpty()) thread { app.store.label(*new.toTypedArray()) }
    }
    val now = record?.current(time)
    val lines = remember(record, today, now) { record?.let { all -> schedule(if (all.days.any { it.day == today }) all.days else listOf(Day(today)) + all.days, YearMonth.from(today), now) } }
    val screen = when {
        known == null || lines == null -> null
        known.hosts.isEmpty() -> Screen.Invite
        else -> Screen.App
    }
    // Home, the timeline and the projects lie side by side.
    val pages = rememberPagerState { 3 }
    // While a piece of work travels, the first two lie over each other and fade. The pager follows once it is there.
    val over by remember { derivedStateOf { left || aim != null } }
    /** How far the app is along the pages, whichever way it goes there. */
    fun along() = if (over) gone.value else pages.place
    val here by remember { derivedStateOf { if (left) 1 else pages.currentPage } }
    val work = rememberCoroutineScope()
    // The sidebar waits to the left of everything.
    val wide = with(LocalDensity.current) { (LocalWindowInfo.current.containerSize.width.toDp() * 0.87f).coerceAtMost(360.dp) }
    // Quick and without a bounce, because it ends at the edge of the screen.
    val swing = spring<Float>(stiffness = 700f)
    val shelf = rememberSaveable(saver = Saver<Shelf, Boolean>({ it.there }, { Shelf(work, swing, it) })) { Shelf(work, swing) }
    shelf.far = with(LocalDensity.current) { wide.toPx() }
    Ticks { here }

    val home = rememberLazyListState()
    val schedule = rememberLazyListState()
    val projects = rememberLazyListState()
    val places = remember { listOf(
        Spot("Home", "Top", R.drawable.ic_home, R.drawable.ic_home_filled, home), Spot("Timeline", "Today", R.drawable.ic_view_agenda, R.drawable.ic_view_agenda_filled, schedule),
        Spot("Projects", "Top", R.drawable.ic_stacks, R.drawable.ic_stacks_filled, projects),
    ) }
    val reading = with(LocalDensity.current) { 10.dp.toPx() }.let { remember { Reading(it) } }
    val small by remember { derivedStateOf { reading.on && (pile.top?.list ?: places[here].list).firstVisibleItemIndex > 0 } }
    LaunchedEffect(here, pile.count) {
        reading.on = false
        picked.all.clear()
    }
    fun go(page: Int) = work.launch {
        reading.on = false
        snapshotFlow { over }.first { !it }
        // What lies over the pages goes first.
        val covered = pile.count > 0
        if (page != pages.targetPage) launch { pages.glide(page) } else if (!covered) places[page].list.rise()
        if (covered) pile.clear()
    }
    fun visit(project: Project) { work.launch { pile.open("p${project.key}") } }
    fun computers() { work.launch { pile.open("c") } }
    val rows = remember(known) { Rows(open, known?.hosts.orEmpty().associate { it.id to it.name }, { work.launch { pile.open("w${it.id}") } }, ::visit) }
    BackHandler(screen == Screen.App && here > 0) { go(0) }
    // The page on top follows the finger that goes back.
    PredictiveBackHandler(pile.count > 0) { moves ->
        try {
            moves.collect { pile.depth.snapTo(pile.count - it.progress * 0.35f) }
            work.launch { pile.back() }
        } catch (stopped: CancellationException) {
            work.launch { pile.stay() }
            throw stopped
        }
    }
    BackHandler(picked.all.isNotEmpty()) { picked.all.clear() }
    // Lines stay short enough to read on a wide screen.
    val side = with(LocalDensity.current) { ((LocalWindowInfo.current.containerSize.width.toDp() - 640.dp) / 2).coerceAtLeast(16.dp) }
    val below = WindowInsets.navigationBars.asPaddingValues().calculateBottomPadding()
    val layer = rememberGraphicsLayer()
    val under = remember { Under(layer) { listOf((places.map { it.list } + pile.pages.map { it.list }).map { it.firstVisibleItemIndex to it.firstVisibleItemScrollOffset }, pages.place, gone.value, pile.depth.value) } }
    CompositionLocalProvider(LocalUnder provides under) {
        val brought by app.updates.brought.collectAsState()
        val covered = shelf.there || words || change != null || goal || fresh || days || scan || scanned != null || offered != null || brought.isNotEmpty()
        val scrim = MaterialTheme.extra.scrim
        val back = MaterialTheme.colorScheme.background
        // The whole page steps back a little while a drawer comes up, as far as the drawer is up.
        Box(Modifier.fillMaxSize().drawBehind { drawRect(back); drawRect(scrim.copy(alpha = scrim.alpha * under.up)) }.graphicsLayer {
            val up = under.up
            scaleX = 1f - 0.06f * up
            scaleY = scaleX
            clip = up > 0f
            shape = RoundedCornerShape(31.dp * up)
            // Meanwhile it is one still picture. Otherwise every letter on it would be drawn anew in every size on the way.
            compositingStrategy = if (up > 0f) CompositingStrategy.Offscreen else CompositingStrategy.Auto
        }.then(if (covered) Modifier.clearAndSetSemantics {} else Modifier).nestedScroll(reading)) {
            Box(Modifier.fillMaxSize().recorded(under).background(back)) {
                if (screen != null) LaunchedEffect(Unit) { ready() }
                if (screen != null) Crossfade(screen, Modifier.fillMaxSize(), swift(), "screen") {
                    if (it == Screen.Invite) Invite { scan = true }
                    if (it != Screen.App || known == null || record == null || lines == null) return@Crossfade
                    val bottom = below + 60.dp + 28.dp
                    val month by remember(lines) { derivedStateOf { YearMonth.from(lines.dayAt(schedule.firstVisibleItemIndex - 1) ?: LocalDate.now()) } }
                    val motion = MaterialTheme.motionScheme
                    val edge = with(LocalDensity.current) { 8.dp.roundToPx() }
                    val total = remember(record, today, reach) { reach.total(since(record.pieces.filter { it.project != null }, reach.from(today))) }
                    val faces = listOf(
                        Face(today.weekday(), today.dated(), home, brief = today.brief()), Face(month.name(), "${month.year}", schedule, month.year * 12 + month.monthValue, days) { days = true },
                        Face("Projects", total, projects, brief = ""),
                    )
                    pile.Layers({
                        Page(faces, here, side, ::along, { Round(R.drawable.ic_menu, "Menu", Modifier.onGloballyPositioned { button = it }, shelf.there || added != null) { shelf.open() } }) {
                            SharedTransitionLayout {
                                // A piece of work travels between its place on Home and its place on the timeline.
                                @Composable
                                fun trip(page: Int, away: EnterExitState): Trip = remember(motion) { { id, shape ->
                                    if (id != aim) Modifier else {
                                        val stay = updateTransition(if (here == page) EnterExitState.Visible else away, "trip")
                                        Modifier.sharedBounds(
                                            rememberSharedContentState(id), remember(stay) { object : AnimatedVisibilityScope { override val transition = stay } }, fadeIn(swift()), fadeOut(swift()), { _, _ -> motion.defaultSpatialSpec() },
                                            SharedTransitionScope.ResizeMode.scaleToBounds(ContentScale.FillWidth, Alignment.TopStart), clipInOverlayDuringTransition = OverlayClip(shape),
                                        )
                                    }
                                } }
                                fun show(piece: Piece) {
                                    if (over) return
                                    val row = lines.indexOfFirst { it is Line.Work && it.piece.line == piece.line }
                                    if (row > 0) {
                                        schedule.requestScrollToItem(row + 1, if (lines[row - 1] is Line.Day) 0 else -edge)
                                        open.value = if ((lines[row] as Line.Work).now) open.value - "-${piece.line}" else open.value + piece.line
                                    }
                                    aim = piece.line
                                    work.launch {
                                        // Both places must be known before it leaves the first.
                                        gone.snapTo(0f)
                                        repeat(2) { withFrameNanos { } }
                                        left = true
                                        gone.animateTo(1f, swift())
                                        snapshotFlow { isTransitionActive }.first { !it }
                                        aim = null
                                        pages.requestScrollToPage(1)
                                        snapshotFlow { pages.currentPage }.first { it == 1 }
                                        left = false
                                    }
                                }
                                // The other two are put together soon after the first shows, so that no swipe has to wait for them.
                                var near by remember { mutableIntStateOf(0) }
                                LaunchedEffect(Unit) { repeat(2) { delay(350); near++ } }
                                HorizontalPager(pages, Modifier.fillMaxSize().nestedScroll(shelf), pageSpacing = GAP, beyondViewportPageCount = near, flingBehavior = pages.fling()) { page ->
                                    Box(Modifier.offset { IntOffset(if (over) ((pages.place - page) * (pages.layoutInfo.pageSize + GAP.toPx())).roundToInt() else 0, 0) }.fillMaxSize().graphicsLayer {
                                        // Everything on the two pages fades by itself while they take turns: far less work than two see-through pictures of the whole screen.
                                        if (over) { alpha = when (page) { 0 -> 1f - gone.value; 1 -> gone.value; else -> 0f }; compositingStrategy = CompositingStrategy.ModulateAlpha }
                                    }.then(if (page == here) Modifier else Modifier.clearAndSetSemantics {})) {
                                        when (page) {
                                            0 -> Home(app, known, today, home, side, bottom, trip(0, EnterExitState.PostExit), ::computers, ::visit) { show(it) }
                                            1 -> if (record.steps.isEmpty()) Empty() else Timeline(lines, rows, schedule, side, bottom, trip(1, EnterExitState.PreEnter))
                                            else -> Projects(record, rows, picked, projects, reach, { reach = it }, side, bottom, { gone -> thread { app.store.drop(gone.id) } }, ::visit)
                                        }
                                    }
                                }
                            }
                        }
                    }) { page ->
                        val id = page.id.drop(1)
                        val leave: () -> Unit = { work.launch { pile.back() } }
                        val piece = remember(record, id) { if (page.id[0] == 'w') record.pieces.find { it.id == id } else null }
                        val project = if (page.id[0] == 'p') record.project(id) else null
                        if (page.id == "c") Computers(app, known.hosts, page.list, side, bottom, { scan = true }, leave)
                        else if (piece != null) History(piece, rows, page.list, side, bottom, leave)
                        else if (project != null) One(project, record, rows, picked, page.list, side, bottom, leave, {
                            val labels = record.label(project.key) { copy(pinned = !project.pinned) }
                            thread { app.store.label(*labels) }
                        }) { change = project.key }
                        else LaunchedEffect(Unit) { pile.clear() }
                    }
                }
            }
            // Android's three buttons stay readable over the list. They are not there when the phone uses gestures.
            val buttons = WindowInsets.tappableElement.asPaddingValues().calculateBottomPadding()
            val panel = MaterialTheme.extra.panel
            if (known != null && screen != Screen.Invite) Box(Modifier.align(Alignment.BottomCenter).fillMaxWidth().height(buttons * 1.5f).background(Brush.verticalGradient(0f to panel.copy(alpha = 0f), 0.4f to panel.copy(alpha = 0.9f), 1f to panel)))
            if (screen == Screen.App && record != null) {
                // What is picked takes the place of the tabs.
                val picking = picked.all.isNotEmpty() || picked.done != null
                val foot = Modifier.align(Alignment.BottomCenter).padding(bottom = below + 4.dp)
                Rises(!picking, foot) { Dock(places, here, ::along, { small }, pile.count > 0, Modifier) { go(it) } }
                Rises(picking, foot) { Tools(app, record, picked, pile.count > 0, Modifier.glass(RoundedCornerShape(32.dp), MaterialTheme.extra.dock, 12.dp, Shadow(18.dp, MaterialTheme.extra.lift, offset = DpOffset(0.dp, 6.dp)), depth = 12.dp)) { goal = true } }
                Fresh({ small }, Modifier.align(Alignment.BottomEnd).padding(end = side, bottom = below + 60.dp + 20.dp), { if (picking || pile.count > 0) 0f else 1f - abs(along() - 2f).coerceAtMost(1f) }) { fresh = true }
            }
        }
        if (shelf.there && record != null) Sidebar(shelf, wide, record, rows, { words = true }, ::computers, { fresh = true }, ::visit) { piece -> work.launch { pile.open("w${piece.id}") } }
        if (words && known != null) Words(app, known.hosts, known.wish) { words = false }
        if (goal && record != null) Goal(app, record, picked) { goal = false }
        if (fresh) New(app) { fresh = false }
        change?.let { name -> record?.project(name)?.let { Change(app, it, record, rows) { change = null } } }
        if (brought.isNotEmpty() && screen == Screen.App) Drawer(app.updates::seen, 20.dp, 24.dp) {
            Text("What's new", Modifier.fillMaxWidth().semantics { heading() }, textAlign = TextAlign.Center, style = MaterialTheme.typography.titleLargeEmphasized)
            Brought(brought)
        }
        if (days && lines != null) Days(lines, schedule, side) { days = false }
        AnimatedVisibility(scan, enter = fadeIn(swift()), exit = fadeOut(swift())) { Scan({ scan = false; scanned = it }) { scan = false } }
        (scanned ?: offered)?.let { code -> key(code) { Pair(app, code, agreed = scanned != null, { scan = true }, { added = it }) { scanned = null; answered() } } }
        added?.let { Arrival(it, { button }) { added = null } }
    }
}

/** What lies at the foot of the screen comes up from below it, and goes down again. */
@Composable
private fun Rises(shown: Boolean, modifier: Modifier, content: @Composable () -> Unit) {
    val spring = MaterialTheme.motionScheme.defaultSpatialSpec<IntOffset>()
    AnimatedVisibility(shown, modifier, slideInVertically(spring) { it * 2 }, slideOutVertically(swift()) { it * 2 }) { content() }
}

/** The one strong button of a page: it starts a project. Only its sign is left while the person reads on, and [near] tells how much of its page is there. */
@Composable
private fun Fresh(small: () -> Boolean, modifier: Modifier, near: () -> Float, act: () -> Unit) {
    val near by rememberUpdatedState(near)
    val there by remember { derivedStateOf { near() > 0.5f } }
    val shown = animateFloatAsState(if (there) 1f else 0f, MaterialTheme.motionScheme.fastSpatialSpec(), label = "fresh")
    if (!there && shown.value <= 0f) return
    SmallExtendedFloatingActionButton({ Text("New project", style = MaterialTheme.typography.titleMediumEmphasized) }, { Symbol(R.drawable.ic_add, null) }, act, modifier.graphicsLayer {
        alpha = shown.value.coerceIn(0f, 1f)
        scaleX = 0.6f + 0.4f * shown.value
        scaleY = scaleX
        transformOrigin = TransformOrigin(1f, 1f)
    }, !small(), containerColor = MaterialTheme.colorScheme.primary, contentColor = MaterialTheme.colorScheme.onPrimary)
}

// The pieces of every screen.

@Composable
fun Symbol(id: Int, says: String? = null, modifier: Modifier = Modifier, size: Dp = 24.dp, tint: Color = LocalContentColor.current) = Icon(painterResource(id), says, modifier.size(size), tint)

@Composable
fun Quiet(text: String, modifier: Modifier = Modifier) = Text(text, modifier, MaterialTheme.colorScheme.onSurfaceVariant, style = MaterialTheme.typography.bodyMedium)

/** What a row is about, in the order in which people look for it. */
fun about(vararg parts: String?) = parts.filterNot { it.isNullOrEmpty() }.joinToString(" · ")

/** It stays [held] while what it opened is there. */
@Composable
fun Round(icon: Int, says: String, modifier: Modifier = Modifier, held: Boolean = false, act: () -> Unit) = Box(
    modifier.size(44.dp).pressable(22.dp, 14.dp, MaterialTheme.extra.card, MaterialTheme.colorScheme.surfaceContainerHighest, rim = true, held = held, act = act), Alignment.Center,
) { Symbol(icon, says, size = 22.dp, tint = MaterialTheme.colorScheme.onSurface) }

/**
 * The main button of its place. It has no [text] while the phone works. When it is known how far it [got], the button flattens into a line, and the line becomes a wave.
 * Otherwise it draws together and goes through the shapes of the projects. It is off as long as there is nothing to do.
 */
@Composable
fun Wide(text: String?, modifier: Modifier = Modifier, icon: Int? = null, high: Dp = 56.dp, got: Float? = null, on: Boolean = true, act: () -> Unit) {
    val colors = MaterialTheme.colorScheme
    val ink by animateColorAsState(if (on) colors.onPrimary else colors.onSurface.copy(alpha = 0.38f), label = "ink")
    val flat by animateFloatAsState(if (text == null) 1f else 0f, swift(320), label = "flat")
    val line = got != null
    Box(modifier.fillMaxWidth(), Alignment.Center) {
        if (flat < 1f) Box(
            Modifier.fillMaxWidth().heightIn(min = high).graphicsLayer {
                clip = flat > 0f
                shape = GenericShape { size, _ ->
                    val tall = if (line) 4.dp.toPx() else high.toPx() * (LoadingIndicatorDefaults.IndicatorSize / LoadingIndicatorDefaults.ContainerWidth)
                    val cut = (size.height - tall) / 2 * flat
                    val side = if (line) 0f else (size.width - tall) / 2 * flat
                    addRoundRect(RoundRect(side, cut, size.width - side, size.height - cut, CornerRadius(size.height / 2)))
                }
            }.pressable(high / 2, if (high < 56.dp) 14.dp else 16.dp, if (on) colors.primary else colors.onSurface.copy(alpha = 0.1f), MaterialTheme.extra.deep, on = on && text != null, act = act).padding(horizontal = 16.dp, vertical = 8.dp), Alignment.Center,
        ) {
            Swap(text, align = Alignment.Center) {
                if (it != null) Row(horizontalArrangement = Arrangement.spacedBy(10.dp), verticalAlignment = Alignment.CenterVertically) {
                    if (icon != null) Symbol(icon, size = 22.dp, tint = ink)
                    Text(it, color = ink, textAlign = TextAlign.Center, style = if (high < 56.dp) MaterialTheme.typography.titleSmallEmphasized else MaterialTheme.typography.titleMediumEmphasized)
                }
            }
        } else Box(Modifier.fillMaxWidth().height(high), Alignment.Center) {
            if (got == null) return@Box LoadingIndicator(Modifier.size(high), colors.primary, shapes)
            var moving by remember { mutableStateOf(false) }
            LaunchedEffect(Unit) { moving = true }
            val high by animateFloatAsState(if (moving) 1f else 0f, swift(400), label = "wave")
            val far by animateFloatAsState(got, WavyProgressIndicatorDefaults.ProgressAnimationSpec, label = "far")
            LinearWavyProgressIndicator({ far }, Modifier.fillMaxWidth(), amplitude = { high })
        }
    }
}

@Composable
fun Badge(tint: Tint, shape: Shape = RoundedCornerShape(14.dp), content: @Composable () -> Unit) = Box(Modifier.size(42.dp).background(tint.back, shape), Alignment.Center) { content() }

/** The picture of a piece of work or a project. As far as it is [open], it stands in the shape of its project, which turns slowly while the work is [going] on. */
@Composable
fun Mark(look: Kind, project: Project?, modifier: Modifier = Modifier, going: Boolean = false, says: String? = project?.name, open: () -> Float = { 1f }) = Box(modifier, Alignment.Center) {
    val seen by remember(open) { derivedStateOf { open() > 0f } }
    val turn = if (going && seen && ValueAnimator.areAnimatorsEnabled()) rememberInfiniteTransition("turn").animateFloat(0f, 360f, infiniteRepeatable(tween(24_000, easing = LinearEasing)), "turn") else null
    if (seen) Box(Modifier.matchParentSize().graphicsLayer {
        alpha = open(); rotationZ = turn?.value ?: 0f
        scaleX = lerp(0.6f, 1f, open()); scaleY = scaleX
    }.background(look.tint.back, shape(project)))
    Icon(painterResource(look.icon), { lerp(look.ink, look.tint.on, open()) }, says, Modifier.size(24.dp))
}

/** The shape of one row in a group of [count]. */
fun part(i: Int, count: Int, round: Dp): RoundedCornerShape {
    val (top, bottom) = (if (i == 0) round else 4.dp) to (if (i == count - 1) round else 4.dp)
    return RoundedCornerShape(top, top, bottom, bottom)
}

/** One row in a group of [count], as Material draws it. It comes loose from the others and darkens while the finger is on it. */
@Composable
fun Bar(
    i: Int, count: Int, round: Dp = 24.dp, color: Color = MaterialTheme.colorScheme.surfaceContainer, act: (() -> Unit)? = null, says: String? = null,
    lead: @Composable (() -> Unit)? = null, trail: @Composable (() -> Unit)? = null, more: @Composable (() -> Unit)? = null, content: @Composable () -> Unit,
) {
    val shape = part(i, count, round)
    val loose = if (ValueAnimator.areAnimatorsEnabled()) RoundedCornerShape(20.dp) else shape
    val shapes = ListItemDefaults.shapes(shape, shape, loose, loose, shape, shape)
    val space = PaddingValues(start = 14.dp, top = 13.dp, end = 16.dp, bottom = 13.dp)
    val touch = remember { MutableInteractionSource() }
    // The list item fades from one colour to the next by itself.
    val tint = MaterialTheme.colorScheme.surfaceContainerHighest
    val colors = ListItemDefaults.segmentedColors(containerColor = if (touch.touched()) tint else color.orClear(tint), disabledContainerColor = color)
    if (act == null) SegmentedListItem(shapes, Modifier, true, lead, trail, null, more, Alignment.CenterVertically, colors, contentPadding = space, content = content)
    else CompositionLocalProvider(LocalRippleConfiguration provides null) {
        SegmentedListItem(act, shapes, Modifier.semantics { if (says != null) onClick(says, null) }, true, lead, trail, null, more, Alignment.CenterVertically, null, null, colors, interactionSource = touch, contentPadding = space, content = content)
    }
}

/** How far a page scrolls until its header is small. */
val travel: Dp @Composable get() = with(LocalDensity.current) { 36.sp.toDp() - 4.dp }

/** How small the header is, from 0 to 1. It is as small as it gets once the list has scrolled as [far] as [travel]. */
fun LazyListState.fold(far: Float) = if (firstVisibleItemIndex > 0) 1f else (firstVisibleItemScrollOffset / far).coerceAtMost(1f)

/** Glides back to the start and slows down before it gets there. */
private suspend fun LazyListState.rise() {
    if (firstVisibleItemIndex > 12) scrollToItem(12)
    scroll {
        var gone = 0f
        animate(0f, 1f, animationSpec = swift(500)) { f, _ ->
            // Only what is on screen has a height, so the way back is a guess that gets better.
            val seen = layoutInfo.visibleItemsInfo
            val rest = firstVisibleItemIndex * seen.sumOf { it.size } / seen.size.coerceAtLeast(1) + firstVisibleItemScrollOffset
            if (gone < 1f) scrollBy(-rest * (f - gone) / (1f - gone))
            gone = f
        }
    }
    scrollToItem(0)
}

/** What the header says on one page, in one line also [brief], and what a tap on that does. The page scrolls its [list]. Of two titles the one with the higher [order] is the later one. It is [away] while something else shows it. */
private class Face(val title: String, val more: String, val list: LazyListState, val order: Int = 0, val away: Boolean = false, val brief: String = more, val pick: (() -> Unit)? = null)

/**
 * The header of the [open] page over a panel with all of them. Between two pages one header leaves and the next one comes, as far as the app is [along].
 * A header shrinks into one line, exactly as far as its list scrolls. The first thing in every list must leave [travel] free.
 */
@Composable
private fun Page(faces: List<Face>, open: Int, side: Dp, along: () -> Float, lead: @Composable () -> Unit, content: @Composable () -> Unit) {
    val top = WindowInsets.statusBars.asPaddingValues().calculateTopPadding()
    val far = with(LocalDensity.current) { travel.toPx() }
    val panel = MaterialTheme.extra.panel
    fun fold(): Float {
        val i = along().toInt().coerceIn(0, faces.lastIndex - 1)
        return lerp(faces[i].list.fold(far), faces[i + 1].list.fold(far), along() - i)
    }
    faces.forEachIndexed { i, face ->
        face.list.Settle(far)
        Header(
            face.title, face.more, Modifier.padding(top = top).graphicsLayer {
                val off = along() - i
                alpha = (1f - 2f * abs(off)).coerceAtLeast(0f)
                translationX = -off * 72.dp.toPx()
            }.then(if (i == open) Modifier else Modifier.clearAndSetSemantics {}), side, { face.list.fold(far) }, face.pick, brief = face.brief, away = face.away, on = i == open, order = face.order,
        ) { Spacer(Modifier.size(0.dp, 44.dp)) }
    }
    Box(Modifier.padding(start = side, top = top + 6.dp)) { lead() }
    Box(Modifier.fillMaxSize().padding(top = top + 28.dp + with(LocalDensity.current) { 28.sp.toDp() }).graphicsLayer {
        translationY = far * (1f - fold())
        clip = true
        shape = RoundedCornerShape(topStart = 31.dp, topEnd = 31.dp)
    }.background(panel)) { Box(Modifier.fillMaxSize().graphicsLayer { translationY = far * (fold() - 1f) }) { content() } }
}

/** Its header never stops halfway. It goes on to the nearer end. */
@Composable
private fun LazyListState.Settle(far: Float) = LaunchedEffect(this, far) {
    snapshotFlow { isScrollInProgress }.filter { !it }.collect {
        val at = firstVisibleItemScrollOffset
        if (firstVisibleItemIndex == 0 && at > 0 && at < far - 1f) launch { animateScrollBy(if (at < far / 2) -at.toFloat() else far - at, spring(1f, 500f)) }
    }
}

/** [fold] goes from 0, where the second line stands below the title, to 1, where both are one line. A tap on the title [does] what [pick] does. */
@Composable
fun Header(title: String, more: String, modifier: Modifier, side: Dp, fold: () -> Float, pick: (() -> Unit)?, does: String = "Go to a day", turn: () -> Float = { 0f }, away: Boolean = false, on: Boolean = true, order: Int = 0, brief: String = more, trail: @Composable () -> Unit) {
    val colors = MaterialTheme.colorScheme
    val type = MaterialTheme.typography
    val quiet = if (pick == null) Modifier else Modifier.clearAndSetSemantics {}
    val seen = if (away) 0f else 1f
    val leads by animateFloatAsState(if (pick == null) 0f else 1f, swift(), label = "leads")
    Layout({
        Box(if (pick == null || !on) Modifier else Modifier.pressable(16.dp, 16.dp, Color.Transparent, colors.onSurface.copy(alpha = 0.1f), label = does, on = !away, act = pick).semantics { contentDescription = "$title $more"; heading() })
        Swap(title, Modifier.graphicsLayer { alpha = seen }, order = order) {
            Text(it, quiet.semantics { heading() }, maxLines = 1, overflow = TextOverflow.Ellipsis, style = type.headlineLargeEmphasized)
        }
        Swap(more, Modifier.graphicsLayer { alpha = seen * (1f - fold() / 0.75f).coerceAtLeast(0f) }) { Text(it, quiet, colors.onSurfaceVariant, maxLines = 1, style = type.bodyLarge) }
        Swap(brief, Modifier.graphicsLayer { alpha = seen * (fold() * 2f - 1f).coerceAtLeast(0f) }.clearAndSetSemantics {}) { Text(it, maxLines = 1, overflow = TextOverflow.Ellipsis, style = type.titleLargeEmphasized) }
        Symbol(R.drawable.ic_keyboard_arrow_down, size = 28.dp, modifier = Modifier.graphicsLayer { val size = lerp(1f, 24f / 28f, fold()); scaleX = size; scaleY = size; rotationZ = turn(); alpha = seen * leads })
        trail()
    }, modifier) { (area, name, below, beside, arrow, last), space ->
        val f = fold()
        val x = (side + LEAD).toPx()
        val free = Constraints()
        val button = last.measure(free)
        val sign = arrow.measure(free)
        val gap = 4.dp.toPx()
        val end = space.maxWidth - side.toPx() - button.width - 12.dp.toPx() - if (pick == null) 0f else gap + sign.width
        // A long title gets smaller before it is cut off.
        val full = lerp(1f, SMALL, f)
        val size = minOf(full, (end - x) / name.maxIntrinsicWidth(Constraints.Infinity).coerceAtLeast(1)).coerceAtLeast(0.6f)
        val line = 40.sp.toPx() * size
        val y = lerp(8.dp, 14.dp, f).toPx() + 40.sp.toPx() * (full - size) / 2
        val first = name.measure(Constraints(maxWidth = ((end - x) / size).roundToInt().coerceAtLeast(0)))
        val second = below.measure(Constraints(maxWidth = (end - x).toInt().coerceAtLeast(0)))
        val after = x + first.width * size + 6.dp.toPx()
        // The second line joins the title only if all of it fits.
        val fits = beside.maxIntrinsicWidth(Constraints.Infinity) <= end - after
        val third = beside.measure(Constraints(maxWidth = if (fits) (end - after).toInt() else 0))
        val tip = lerp(x + first.width * size, after + third.width, f) + gap
        val reach = 12.dp.toPx()
        val press = area.measure(if (pick == null) Constraints.fixed(0, 0) else Constraints.fixed((tip + sign.width + 2 * reach - x).toInt(), (line + lerp(8.dp, 20.dp, f).toPx()).toInt()))
        layout(space.maxWidth, (24.dp + 64.sp.toDp()).roundToPx()) {
            press.place((x - reach).toInt(), 4.dp.roundToPx())
            first.placeWithLayer(x.toInt(), y.toInt()) {
                scaleX = size
                scaleY = size
                transformOrigin = TransformOrigin(0f, 0f)
            }
            second.place(x.toInt(), (8.dp.toPx() + 40.sp.toPx() - 25.dp.toPx() * f).toInt())
            // Both stand on one line, whatever their sizes are.
            if (fits) third.place(after.toInt(), (y + first[FirstBaseline] * size - third[FirstBaseline]).roundToInt())
            sign.place(tip.toInt(), (y + (line - sign.height) / 2).toInt())
            button.place((space.maxWidth - side.toPx() - button.width).toInt(), 6.dp.roundToPx())
        }
    }
}
private const val SMALL = 22f / 32f
/** The button before a title, and the room between them. */
private val LEAD = 56.dp
/** Between two pages, which shows only while they pass by. */
private val GAP = 16.dp
private operator fun <T> List<T>.component6() = this[5]

/** Lets an entry with this key and shape travel to the other screen, where the same key stands. */
typealias Trip = @Composable (String, Shape) -> Modifier

// The first screen, before a computer is known.

@Composable
private fun Invite(scan: () -> Unit) {
    val colors = MaterialTheme.colorScheme
    BoxWithConstraints(Modifier.fillMaxSize().background(Brush.verticalGradient(listOf(colors.background, colors.primaryContainer)))) {
        val high = maxHeight
        Column(Modifier.verticalScroll(rememberScrollState()).heightIn(min = high).fillMaxWidth().safeDrawingPadding().padding(start = 24.dp, top = high * 0.08f, end = 24.dp, bottom = 40.dp), Arrangement.SpaceBetween, Alignment.CenterHorizontally) {
            Emblem()
            Column(Modifier.widthIn(max = 480.dp).fillMaxWidth().padding(vertical = 24.dp), Arrangement.spacedBy(14.dp)) {
                Text("See what you did today", Modifier.semantics { heading() }, style = MaterialTheme.typography.displayMediumEmphasized)
                Text("Run strata pair on your computer, then scan the code it shows.", Modifier.widthIn(max = 340.dp), colors.onSurfaceVariant, style = MaterialTheme.typography.bodyLarge)
            }
            Wide("Scan the code", Modifier.widthIn(max = 480.dp), R.drawable.ic_qr_code_scanner, act = scan)
        }
    }
}

/** Goes from 0 to 1 with a spring when a picture appears, whose cards lie on one pile until then. */
@Composable
private fun fanning(): State<Float> {
    var out by remember { mutableStateOf(false) }
    LaunchedEffect(Unit) { out = true }
    return animateFloatAsState(if (out) 1f else 0f, MaterialTheme.motionScheme.slowSpatialSpec(), label = "fan")
}

@Composable
private fun Emblem() = Box(Modifier.size(270.dp)) {
    val f by fanning()
    val shape = RoundedCornerShape(54.dp)
    val colors = MaterialTheme.colorScheme
    Box(Modifier.offset(lerp(49.dp, 87.dp, f), lerp(51.dp, 44.dp, f)).size(173.dp).rotate(16f * f).background(MaterialTheme.extra.sage.back, shape))
    Box(Modifier.offset(lerp(49.dp, 11.dp, f), lerp(51.dp, 43.dp, f)).size(173.dp).rotate(-16f * f).background(colors.secondaryContainer, shape))
    Box(Modifier.offset(49.dp, 51.dp).size(173.dp).dropShadow(shape, Shadow(26.dp, MaterialTheme.extra.lift, offset = DpOffset(0.dp, 12.dp))).background(colors.primary, shape), Alignment.Center) {
        // The mark fills the middle of its picture only, because Android cuts icons at the edges.
        Icon(painterResource(R.drawable.logo), null, Modifier.requiredSize(248.dp), colors.onPrimary)
    }
}

/** Where entries will be: three cards that wait for them. */
@Composable
fun Empty() = Column(Modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(horizontal = 32.dp).padding(top = 110.dp + travel, bottom = 120.dp), Arrangement.spacedBy(10.dp), Alignment.CenterHorizontally) {
    val extra = MaterialTheme.extra
    val colors = MaterialTheme.colorScheme
    val shape = RoundedCornerShape(25.dp)
    val f by fanning()
    @Composable
    fun Card(x: Dp, y: Dp, wide: Dp, high: Dp, turn: Float, back: Color, first: Color, bars: List<Dp>) = Column(
        Modifier.offset(x, y).size(wide, high).rotate(turn).dropShadow(shape, Shadow(25.dp, extra.lift, offset = DpOffset(0.dp, 10.dp))).background(back, shape).padding(20.dp),
        Arrangement.spacedBy(12.dp),
    ) { bars.forEachIndexed { i, bar -> Box(Modifier.size(bar, if (i == 0) 10.dp else 8.dp).background(if (i == 0) first else colors.outlineVariant, CircleShape)) } }
    Box(Modifier.size(300.dp, 188.dp)) {
        Card(lerp(85.dp, 6.dp, f), lerp(32.dp, 55.dp, f), 130.dp, 115.dp, -10f * f, extra.peach.back, colors.primary.copy(alpha = 0.6f), listOf(50.dp, 81.dp, 62.dp))
        Card(lerp(85.dp, 166.dp, f), 32.dp, 130.dp, 115.dp, 10f * f, extra.sage.back, colors.tertiary, listOf(50.dp, 81.dp, 62.dp))
        Card(75.dp, 25.dp, 150.dp, 130.dp, 0f, extra.card, colors.primary, listOf(60.dp, 99.dp, 78.dp))
    }
    Text("Your day will show up here", Modifier.padding(top = 14.dp).semantics { heading() }, textAlign = TextAlign.Center, style = MaterialTheme.typography.headlineSmallEmphasized)
    Text("The first entry arrives after a few minutes at the computer.", color = colors.onSurfaceVariant, textAlign = TextAlign.Center, style = MaterialTheme.typography.bodyLarge)
}

// Home.

@Composable
private fun Home(app: App, known: Known, today: LocalDate, list: LazyListState, side: Dp, bottom: Dp, trip: Trip, computers: () -> Unit, visit: (Project) -> Unit, open: (Piece) -> Unit) {
    val record = known.record
    val from = today.minusDays(6).begin()
    // The first thing from each computer, then the second. More would hide the rest of the screen.
    val steps = remember(known) { (0..3).flatMap { i -> known.hosts.mapNotNull { it.next.getOrNull(i) } }.take(3) }
    val notes = notes(app, known.hosts)
    val recent = remember(record) { record.days.asSequence().flatMap { it.pieces }.distinctBy { it.id }.take(5).toList() }
    val projects = remember(record, today) { record.recent.filter { record.of(it)[0].end > from }.take(6) }
    val kinds = remember(record, today) { record.steps.filter { it.start >= from }.groupBy { it.category }.map { it.key to spent(it.value) }.sortedByDescending { it.second } }
    if (recent.isEmpty() && notes.isEmpty() && steps.isEmpty()) return Empty()
    LazyColumn(Modifier.fillMaxSize(), list, PaddingValues(bottom = bottom), cacheWindow = Ahead) {
        // Keeps the list at its start when something arrives above.
        item("start") { Spacer(Modifier.height(travel)) }
        item("notes") {
            Grow(notes, Modifier.fillMaxWidth(), { all -> all.map { it.key } }) { all ->
                Column(Modifier.padding(horizontal = side).padding(top = if (all.isEmpty()) 0.dp else 16.dp), Arrangement.spacedBy(12.dp)) { all.forEach { Notice(it, computers) } }
            }
        }
        fun section(title: String, first: Boolean = false) = item(title) {
            Text(title, arriving().padding(start = side + 4.dp, end = side + 4.dp, top = if (first && notes.isEmpty()) 20.dp else 28.dp, bottom = 10.dp).semantics { heading() },
                MaterialTheme.colorScheme.onSurfaceVariant, style = MaterialTheme.typography.bodyMedium)
        }
        if (steps.isNotEmpty()) {
            section("Pick up next", true)
            items(steps.size, { "next $it" }) { Next(steps[it], record.project(steps[it].project), arriving().padding(horizontal = side + 4.dp), visit) }
        }
        if (recent.isNotEmpty()) {
            section("Recent", steps.isEmpty())
            items(recent.size, { "recent ${recent[it].line}" }) { i ->
                val piece = recent[i]
                val look = look(piece)
                Box(arriving().padding(start = side, end = side, top = if (i == 0) 0.dp else 2.dp).then(trip(piece.line, part(i, recent.size, 24.dp)))) {
                    Bar(i, recent.size, act = { open(piece) }, says = "Show on the timeline", lead = { Badge(look.tint) { Symbol(look.icon, size = 20.dp, tint = look.tint.on) } }, more = {
                        Quiet(about(dayOf(piece.start).before(today) + span(piece.start, piece.end), piece.project?.name))
                    }) { Text(piece.name, style = MaterialTheme.typography.titleMediumEmphasized) }
                }
            }
        }
        if (projects.isNotEmpty()) {
            section("Projects this week")
            items(projects.size, { "project ${projects[it].key}" }) { i -> Item(projects[i], record, from, arriving().padding(horizontal = side + 4.dp)) { visit(projects[i]) } }
        }
        if (kinds.isNotEmpty()) {
            section("Where the week went")
            item("kinds") { Box(arriving().padding(horizontal = side)) { Shares(kinds) } }
        }
    }
}

@Composable
private fun Next(step: Step, project: Project?, modifier: Modifier, visit: (Project) -> Unit) = Row(
    modifier.fillMaxWidth().wider(8.dp).clip(RoundedCornerShape(16.dp)).clickable(project != null, "Show the project") { visit(project!!) }.padding(8.dp, 10.dp), Arrangement.spacedBy(16.dp),
) {
    val look = project?.let { look(it) }
    val style = MaterialTheme.typography.titleMediumEmphasized
    Symbol(look?.icon ?: R.drawable.ic_flag, modifier = Modifier.padding(top = beside(style, 24.dp)), tint = look?.ink ?: MaterialTheme.colorScheme.onSurfaceVariant)
    Column(verticalArrangement = Arrangement.spacedBy(4.dp)) {
        Text(step.title, style = style)
        if (step.why.isNotEmpty()) Quiet(step.why)
        val name = project?.name ?: step.project
        if (name.isNotEmpty()) Text(name, color = MaterialTheme.colorScheme.onSurfaceVariant, style = MaterialTheme.typography.labelMediumEmphasized)
    }
}

@Composable
private fun Shares(kinds: List<Pair<String, Long>>) = Column(Modifier.fillMaxWidth().card(RoundedCornerShape(28.dp)).padding(start = 20.dp, top = 18.dp, end = 20.dp, bottom = 22.dp), Arrangement.spacedBy(18.dp)) {
    for ((name, time) in kinds) Column(Modifier.semantics(mergeDescendants = true) {}, Arrangement.spacedBy(8.dp)) {
        val kind = kind(name)
        Row {
            Text(name, Modifier.weight(1f), style = MaterialTheme.typography.bodyMedium)
            Quiet(duration(time))
        }
        val part = (time.toFloat() / kinds[0].second.coerceAtLeast(1)).coerceAtLeast(0.04f)
        Row(Modifier.height(12.dp), Arrangement.spacedBy(4.dp)) {
            Box(Modifier.weight(part).fillMaxHeight().background(kind.ink, CircleShape))
            if (part < 0.97f) Box(Modifier.weight(1f - part).fillMaxHeight().background(kind.tint.back, CircleShape))
        }
    }
}

/** Something the person should know. */
private class Note(val key: String, val title: String, val text: String)

/** Says what is wrong, so that an old timeline never looks like a quiet day. */
@Composable
private fun notes(app: App, hosts: List<Host>): List<Note> {
    val refused by app.link.refused.collectAsState()
    val connected by app.link.connected.collectAsState()
    val time = clock()
    // Every connection starts anew when the app opens. That takes a moment and is nothing to warn about.
    val life = LocalLifecycleOwner.current
    val waited by produceState(false, life) {
        life.repeatOnLifecycle(Lifecycle.State.STARTED) { try { delay(6000); value = true; awaitCancellation() } finally { value = false } }
    }
    return hosts.flatMap { host ->
        when {
            host.id in refused -> listOf(Note(host.id, "${host.name} no longer knows this phone", "Add it again to see its new entries."))
            waited && host.id !in connected && host.seen in 1..<time - 3600 ->
                listOf(Note(host.id, "${host.name} is out of reach", "Last connected ${ago(host.seen, time)}. New entries arrive when it is awake."))
            else -> host.trouble.mapIndexed { i, it -> Note("${host.id} $i", "${host.name} needs a look", it) }
        }
    }
}

@Composable
private fun Notice(note: Note, computers: () -> Unit) = Swap(
    note.title to note.text, Modifier.fillMaxWidth().card(RoundedCornerShape(28.dp)).clickable(onClickLabel = "Show the computers", onClick = computers).padding(20.dp),
) { (title, text) ->
    Column(verticalArrangement = Arrangement.spacedBy(2.dp)) {
        Text(title, style = MaterialTheme.typography.titleMediumEmphasized)
        Quiet(text)
    }
}
