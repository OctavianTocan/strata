package strata

import android.animation.ValueAnimator
import androidx.activity.compose.BackHandler
import androidx.compose.animation.*
import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.animate
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.updateTransition
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyListState
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.pager.HorizontalPager
import androidx.compose.foundation.pager.rememberPagerState
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.GenericShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.*
import androidx.compose.runtime.*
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
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Shape
import androidx.compose.ui.graphics.TransformOrigin
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.graphics.lerp
import androidx.compose.ui.graphics.rememberGraphicsLayer
import androidx.compose.ui.graphics.shadow.Shadow
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.layout.Layout
import androidx.compose.ui.layout.LayoutCoordinates
import androidx.compose.ui.layout.onGloballyPositioned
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
import androidx.compose.ui.unit.Constraints
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.DpOffset
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.lerp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.util.lerp
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.compose.LifecycleResumeEffect
import androidx.lifecycle.compose.LocalLifecycleOwner
import androidx.lifecycle.repeatOnLifecycle
import kotlinx.coroutines.awaitCancellation
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.launch
import java.time.LocalDate
import java.time.YearMonth
import kotlin.math.abs
import kotlin.math.roundToInt

private enum class Screen { Invite, App }

/** What both screens need before they can show anything. */
private class Known(val hosts: List<Host>, val recent: List<Entry>, val week: List<Entry>)

@Composable
fun Strata(app: App, offered: Code?, ready: () -> Unit, answered: () -> Unit) = Look {
    var computers by rememberSaveable { mutableStateOf(false) }
    var days by rememberSaveable { mutableStateOf(false) }
    var scan by rememberSaveable { mutableStateOf(false) }
    var scanned by remember { mutableStateOf<Code?>(null) }
    // The entry that travels from Home to the timeline right now, whether it has left, how far it is, and the entries that show everything.
    var aim by remember { mutableStateOf<String?>(null) }
    var left by remember { mutableStateOf(false) }
    val gone = remember { Animatable(0f) }
    var open by rememberSaveable { mutableStateOf(emptySet<String>()) }
    var added by remember { mutableStateOf<Offset?>(null) }
    var button by remember { mutableStateOf<LayoutCoordinates?>(null) }
    val today = dayOf(clock())
    val known = app.store.read(today) { Known(hosts(), newest(5), between(today.minusDays(6).begin(), today.plusDays(1).begin())) }
    val lines = app.store.read(today) { schedule(all(), today) }
    val screen = when {
        known == null || lines == null -> null
        known.hosts.isEmpty() -> Screen.Invite
        else -> Screen.App
    }
    // Home and the timeline lie side by side.
    val pages = rememberPagerState { 2 }
    // While an entry travels, the pages lie over each other and fade. The pager follows once the entry is there.
    val over by remember { derivedStateOf { left || aim != null } }
    /** How far the app is from Home to the timeline, whichever way it goes there. */
    fun along() = if (over) gone.value else pages.place
    val timeline by remember { derivedStateOf { left || pages.currentPage == 1 } }
    val work = rememberCoroutineScope()
    Ticks { timeline }

    val home = rememberLazyListState()
    val schedule = rememberLazyListState()
    fun go(page: Int) = work.launch {
        snapshotFlow { over }.first { !it }
        if (page != pages.targetPage) pages.glide(page) else (if (page == 0) home else schedule).rise()
    }
    BackHandler(screen == Screen.App && timeline) { go(0) }
    // Lines stay short enough to read on a wide screen.
    val side = with(LocalDensity.current) { ((LocalWindowInfo.current.containerSize.width.toDp() - 640.dp) / 2).coerceAtLeast(16.dp) }
    val below = WindowInsets.navigationBars.asPaddingValues().calculateBottomPadding()
    val layer = rememberGraphicsLayer()
    val under = remember { Under(layer) { listOf(home, schedule).map { it.firstVisibleItemIndex to it.firstVisibleItemScrollOffset } to pages.place + gone.value } }
    CompositionLocalProvider(LocalUnder provides under) {
        val covered = computers || days || scan || scanned != null || offered != null
        val scrim = MaterialTheme.extra.scrim
        val back = MaterialTheme.colorScheme.background
        // The whole page steps back a little while a drawer comes up, as far as the drawer is up.
        Box(Modifier.fillMaxSize().drawBehind { drawRect(back); drawRect(scrim.copy(alpha = scrim.alpha * under.up)) }.graphicsLayer {
            val up = under.up
            scaleX = 1f - 0.06f * up
            scaleY = scaleX
            clip = up > 0f
            shape = RoundedCornerShape(31.dp * up)
        }.then(if (covered) Modifier.clearAndSetSemantics {} else Modifier)) {
            Box(Modifier.fillMaxSize().recorded(under).background(back)) {
                if (screen != null) LaunchedEffect(Unit) { ready() }
                if (screen != null) Crossfade(screen, Modifier.fillMaxSize(), swift(), "screen") {
                    if (it == Screen.Invite) Invite { scan = true }
                    if (it != Screen.App || known == null || lines == null) return@Crossfade
                    val bottom = below + 60.dp + 28.dp
                    val month by remember(lines) { derivedStateOf { YearMonth.from(lines.dayAt(schedule.firstVisibleItemIndex - 1) ?: LocalDate.now()) } }
                    val motion = MaterialTheme.motionScheme
                    val edge = with(LocalDensity.current) { 8.dp.roundToPx() }
                    // Both screens share one header and one panel, so only what differs between them changes.
                    Page(
                        if (timeline) month.name() else today.weekday(), if (timeline) "${month.year}" else today.dated(), side, { far -> lerp(home.fold(far), schedule.fold(far), along()) },
                        if (timeline) ({ days = true }) else null, days, { Round(R.drawable.ic_devices, "Computers", Modifier.onGloballyPositioned { button = it }, computers || added != null) { computers = true } },
                    ) {
                        SharedTransitionLayout {
                            // An entry travels between its place on Home and its place on the timeline.
                            @Composable
                            fun trip(here: Boolean, away: EnterExitState): Trip = { id, shape ->
                                if (id != aim) Modifier else {
                                    val stay = updateTransition(if (here) EnterExitState.Visible else away, "trip")
                                    Modifier.sharedBounds(
                                        rememberSharedContentState(id), remember(stay) { object : AnimatedVisibilityScope { override val transition = stay } }, fadeIn(swift()), fadeOut(swift()), { _, _ -> motion.defaultSpatialSpec() },
                                        SharedTransitionScope.ResizeMode.scaleToBounds(ContentScale.FillWidth, Alignment.TopStart), clipInOverlayDuringTransition = OverlayClip(shape),
                                    )
                                }
                            }
                            fun show(entry: Entry) {
                                if (over) return
                                val row = lines.indexOfFirst { it is Line.Work && it.entry.key == entry.key }
                                if (row > 0) schedule.requestScrollToItem(row + 1, if (lines[row - 1] is Line.Day) 0 else -edge)
                                aim = entry.key
                                open += entry.key
                                work.launch {
                                    // Both places must be known before the entry leaves the first.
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
                            HorizontalPager(pages, Modifier.fillMaxSize(), pageSpacing = GAP, beyondViewportPageCount = 1, flingBehavior = pages.fling()) { page ->
                                Box(Modifier.offset { IntOffset(if (over) ((pages.place - page) * (pages.layoutInfo.pageSize + GAP.toPx())).roundToInt() else 0, 0) }.fillMaxSize().graphicsLayer {
                                    if (over) alpha = if (page == 0) 1f - gone.value else gone.value
                                }.then(if ((page == 1) == timeline) Modifier else Modifier.clearAndSetSemantics {})) {
                                    if (page == 1) Timeline(lines, schedule, side, bottom, open, { open = if (it in open) open - it else open + it }, trip(timeline, EnterExitState.PreEnter))
                                    else Home(app, known, today, home, side, bottom, trip(!timeline, EnterExitState.PostExit), { computers = true }) { show(it) }
                                }
                            }
                        }
                    }
                }
            }
            // Android's three buttons stay readable over the list. They are not there when the phone uses gestures.
            val buttons = WindowInsets.tappableElement.asPaddingValues().calculateBottomPadding()
            val panel = MaterialTheme.extra.panel
            if (known != null && screen != Screen.Invite) Box(Modifier.align(Alignment.BottomCenter).fillMaxWidth().height(buttons * 1.5f).background(Brush.verticalGradient(0f to panel.copy(alpha = 0f), 0.4f to panel.copy(alpha = 0.9f), 1f to panel)))
            if (screen == Screen.App) Dock(if (timeline) 1 else 0, ::along, Modifier.align(Alignment.BottomCenter).padding(horizontal = 16.dp).padding(bottom = below + 4.dp)) { go(it) }
        }
        if (computers) Computers(app, known?.hosts.orEmpty(), { scan = true }) { computers = false }
        if (days && lines != null) Days(lines, schedule, side) { days = false }
        AnimatedVisibility(scan, enter = fadeIn(swift()), exit = fadeOut(swift())) { Scan({ scan = false; scanned = it }) { scan = false } }
        (scanned ?: offered)?.let { code -> key(code) { Pair(app, code, agreed = scanned != null, { scan = true }, { added = it }) { scanned = null; answered() } } }
        added?.let { Arrival(it, { button }) { added = null } }
    }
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

/** The main button of its place. It has no [text] while the phone works, and is then a wave: it flattens into a line, and the line starts to move. */
@Composable
fun Wide(text: String?, modifier: Modifier = Modifier, icon: Int? = null, high: Dp = 56.dp, act: () -> Unit) {
    val colors = MaterialTheme.colorScheme
    val flat by animateFloatAsState(if (text == null) 1f else 0f, swift(320), label = "flat")
    Box(modifier.fillMaxWidth(), Alignment.Center) {
        if (flat < 1f) Box(
            Modifier.fillMaxWidth().heightIn(min = high).graphicsLayer {
                clip = flat > 0f
                shape = GenericShape { size, _ ->
                    val cut = (size.height - 4.dp.toPx()) / 2 * flat
                    addRoundRect(RoundRect(0f, cut, size.width, size.height - cut, CornerRadius(size.height / 2)))
                }
            }.pressable(high / 2, if (high < 56.dp) 14.dp else 16.dp, colors.primary, MaterialTheme.extra.deep, on = text != null, act = act).padding(horizontal = 16.dp, vertical = 8.dp), Alignment.Center,
        ) {
            Swap(text, align = Alignment.Center) {
                if (it != null) Row(horizontalArrangement = Arrangement.spacedBy(10.dp), verticalAlignment = Alignment.CenterVertically) {
                    if (icon != null) Symbol(icon, size = 22.dp, tint = colors.onPrimary)
                    Text(it, color = colors.onPrimary, textAlign = TextAlign.Center, style = if (high < 56.dp) MaterialTheme.typography.titleSmallEmphasized else MaterialTheme.typography.titleMediumEmphasized)
                }
            }
        } else Box(Modifier.fillMaxWidth().height(high), Alignment.Center) {
            var moving by remember { mutableStateOf(false) }
            LaunchedEffect(Unit) { moving = true }
            LinearWavyProgressIndicator(Modifier.fillMaxWidth(), amplitude = animateFloatAsState(if (moving) 1f else 0f, swift(400), label = "wave").value)
        }
    }
}

@Composable
fun Badge(tint: Tint, shape: Shape = RoundedCornerShape(14.dp), content: @Composable () -> Unit) = Box(Modifier.size(42.dp).background(tint.back, shape), Alignment.Center) { content() }

/** What stands in front of an entry: the icon of its category, or for a conversation the logo of the AI. */
@Composable
private fun Mark(entry: Entry) {
    val kind = kind(entry.category)
    val ais = ais(entry)
    Badge(kind.tint) {
        if (ais.isEmpty()) Symbol(kind.icon, size = 20.dp, tint = kind.tint.on)
        else Row(horizontalArrangement = Arrangement.spacedBy(3.dp)) { ais.take(2).forEach { Symbol(it.logo, it.name, size = if (ais.size == 1) 20.dp else 15.dp, tint = it.color) } }
    }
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

/**
 * A large [title] with a second line over a panel. The header shrinks into one line, exactly as far as the list scrolls, which [fold] tells. The first thing in the list must leave [travel] free.
 * The title leads to something when there is a [pick]. It is [away] while something else shows it.
 */
@Composable
private fun Page(title: String, more: String, side: Dp, fold: (Float) -> Float, pick: (() -> Unit)?, away: Boolean, trail: @Composable () -> Unit, content: @Composable () -> Unit) {
    val top = WindowInsets.statusBars.asPaddingValues().calculateTopPadding()
    val far = with(LocalDensity.current) { travel.toPx() }
    val panel = MaterialTheme.extra.panel
    Header(title, more, Modifier.padding(top = top), side, { fold(far) }, pick, away = away, trail = trail)
    Box(Modifier.fillMaxSize().padding(top = top + 28.dp + with(LocalDensity.current) { 28.sp.toDp() }).graphicsLayer {
        translationY = far * (1f - fold(far))
        clip = true
        shape = RoundedCornerShape(topStart = 31.dp, topEnd = 31.dp)
    }.background(panel)) { Box(Modifier.fillMaxSize().graphicsLayer { translationY = far * (fold(far) - 1f) }) { content() } }
}

/** [fold] goes from 0, where the second line stands below the title, to 1, where both are one line. A tap on the title [does] what [pick] does. */
@Composable
fun Header(title: String, more: String, modifier: Modifier, side: Dp, fold: () -> Float, pick: (() -> Unit)?, does: String = "Go to a day", turn: Float = 0f, away: Boolean = false, trail: @Composable () -> Unit) {
    val colors = MaterialTheme.colorScheme
    val type = MaterialTheme.typography
    val quiet = if (pick == null) Modifier else Modifier.clearAndSetSemantics {}
    val seen = if (away) 0f else 1f
    val leads by animateFloatAsState(if (pick == null) 0f else 1f, swift(), label = "leads")
    Layout({
        Box(if (pick == null) Modifier else Modifier.pressable(16.dp, 16.dp, Color.Transparent, colors.onSurface.copy(alpha = 0.1f), label = does, on = !away, act = pick).semantics { contentDescription = "$title $more"; heading() })
        Swap(title, Modifier.graphicsLayer { val size = lerp(1f, SMALL, fold()); scaleX = size; scaleY = size; transformOrigin = TransformOrigin(0f, 0f); alpha = seen }) {
            Text(it, quiet.semantics { heading() }, maxLines = 1, overflow = TextOverflow.Ellipsis, style = type.headlineLargeEmphasized)
        }
        Swap(more, Modifier.graphicsLayer { alpha = seen * (1f - fold() / 0.75f).coerceAtLeast(0f) }) { Text(it, quiet, colors.onSurfaceVariant, maxLines = 1, style = type.bodyLarge) }
        Swap(more, Modifier.graphicsLayer { alpha = seen * (fold() * 2f - 1f).coerceAtLeast(0f) }.clearAndSetSemantics {}) { Text(it, maxLines = 1, overflow = TextOverflow.Ellipsis, style = type.titleLargeEmphasized) }
        Symbol(R.drawable.ic_keyboard_arrow_down, size = 28.dp, modifier = Modifier.graphicsLayer { val size = lerp(1f, 24f / 28f, fold()); scaleX = size; scaleY = size; rotationZ = turn; alpha = seen * leads })
        trail()
    }, modifier) { (area, name, below, beside, arrow, last), space ->
        val f = fold()
        val size = lerp(1f, SMALL, f)
        val x = (side + 4.dp * (1f - f)).toPx()
        val y = lerp(8.dp, 14.dp, f).toPx()
        val line = 40.sp.toPx() * size
        val free = Constraints()
        val button = last.measure(free)
        val sign = arrow.measure(free)
        val end = space.maxWidth - side.toPx() - button.width - 12.dp.toPx()
        val gap = 4.dp.toPx()
        val first = name.measure(Constraints(maxWidth = (end - (side + 4.dp).toPx() - gap - sign.width).toInt().coerceAtLeast(0)))
        val second = below.measure(Constraints(maxWidth = (end - x).toInt().coerceAtLeast(0)))
        val after = x + first.width * size + 6.dp.toPx()
        val third = beside.measure(Constraints(maxWidth = (end - after - gap - sign.width).toInt().coerceAtLeast(0)))
        val tip = lerp(x + first.width * size, after + third.width, f) + gap
        val reach = 12.dp.toPx()
        val press = area.measure(if (pick == null) Constraints.fixed(0, 0) else Constraints.fixed((tip + sign.width + 2 * reach - x).toInt(), (line + lerp(8.dp, 20.dp, f).toPx()).toInt()))
        layout(space.maxWidth, (24.dp + 64.sp.toDp()).roundToPx()) {
            press.place((x - reach).toInt(), 4.dp.roundToPx())
            first.placeWithLayer(x.toInt(), y.toInt())
            second.place(x.toInt(), (8.dp.toPx() + 40.sp.toPx() - 25.dp.toPx() * f).toInt())
            third.place(after.toInt(), (y + (line - third.height) / 2).toInt())
            sign.place(tip.toInt(), (y + (line - sign.height) / 2).toInt())
            button.place((space.maxWidth - side.toPx() - button.width).toInt(), 6.dp.roundToPx())
        }
    }
}
private const val SMALL = 22f / 32f
/** Between two pages, which shows only while they pass by. */
private val GAP = 16.dp
private operator fun <T> List<T>.component6() = this[5]

/** Lets an entry with this key and shape travel to the other screen, where the same key stands. */
typealias Trip = @Composable (String, Shape) -> Modifier

/** Leads through the app. One pill lies below the names and goes with the pages, also while a finger moves them. */
@Composable
private fun Dock(open: Int, along: () -> Float, modifier: Modifier, go: (Int) -> Unit) {
    val pill = MaterialTheme.colorScheme.primaryContainer
    Box(modifier.glass(RoundedCornerShape(30.dp), MaterialTheme.extra.dock, 12.dp, Shadow(18.dp, MaterialTheme.extra.lift, offset = DpOffset(0.dp, 6.dp)), depth = 12.dp).padding(6.dp)) {
        Row(Modifier.width(IntrinsicSize.Max).selectableGroup().drawBehind {
            val wide = size.width / 2
            drawRoundRect(pill, Offset(wide * along(), 0f), Size(wide, size.height), CornerRadius(size.height / 2))
        }) {
            Tab(0, open, along, "Home", R.drawable.ic_home, R.drawable.ic_home_filled, go)
            Tab(1, open, along, "Timeline", R.drawable.ic_view_agenda, R.drawable.ic_view_agenda_filled, go)
        }
    }
}

/** Leads to a [page]. Once that is open, it leads back to its start. */
@Composable
private fun RowScope.Tab(page: Int, open: Int, along: () -> Float, name: String, icon: Int, filled: Int, go: (Int) -> Unit) {
    val colors = MaterialTheme.colorScheme
    val near = 1f - abs(along() - page).coerceAtMost(1f)
    val ink = lerp(colors.onSurfaceVariant, colors.onPrimaryContainer, near)
    Row(
        Modifier.weight(1f).height(48.dp).clip(CircleShape).selectable(open == page, role = Role.Tab) { go(page) }.padding(start = 16.dp, end = 20.dp),
        Arrangement.spacedBy(8.dp, Alignment.CenterHorizontally), Alignment.CenterVertically,
    ) {
        Box {
            Symbol(icon, size = 22.dp, tint = ink)
            Symbol(filled, size = 22.dp, tint = ink, modifier = Modifier.graphicsLayer { alpha = near })
        }
        Snug { Text(name, color = ink, maxLines = 1, overflow = TextOverflow.Ellipsis, style = MaterialTheme.typography.labelLargeEmphasized) }
    }
}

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

/** A project of this week: its name, the category that took most of it, and its time. */
private class Project(val name: String, val category: String, val time: Long)

@Composable
private fun Home(app: App, known: Known, today: LocalDate, list: LazyListState, side: Dp, bottom: Dp, trip: Trip, computers: () -> Unit, open: (Entry) -> Unit) {
    val (recent, week) = known.recent to known.week
    // The first thing from each computer, then the second. More would hide the rest of the screen.
    val steps = remember(known) { (0..3).flatMap { i -> known.hosts.mapNotNull { it.next.getOrNull(i) } }.take(3) }
    val notes = notes(app, known.hosts, computers)
    val projects = remember(week) { week.filter { it.project.isNotEmpty() }.groupBy { it.project.lowercase() }.values.sortedByDescending { p -> p.maxOf { it.end } }.take(6).map { p ->
        Project(p.maxBy { it.end }.project, p.groupBy { it.category }.maxBy { spent(it.value) }.key, spent(p))
    } }
    val kinds = remember(week) { week.filter { it.category != "Idle" }.groupBy { it.category }.map { it.key to spent(it.value) }.sortedByDescending { it.second } }
    if (recent.isEmpty() && notes.isEmpty() && steps.isEmpty()) return Empty()
    LazyColumn(Modifier.fillMaxSize(), list, PaddingValues(bottom = bottom)) {
        // Keeps the list at its start when something arrives above.
        item("start") { Spacer(Modifier.height(travel)) }
        item("notes") {
            Grow(notes, Modifier.fillMaxWidth(), { all -> all.map { it.key } }) { all ->
                Column(Modifier.padding(horizontal = side).padding(top = if (all.isEmpty()) 0.dp else 16.dp), Arrangement.spacedBy(12.dp)) { all.forEach { Notice(it) } }
            }
        }
        fun section(title: String, first: Boolean = false) = item(title) {
            Text(title, arriving().padding(start = side + 4.dp, end = side + 4.dp, top = if (first && notes.isEmpty()) 20.dp else 28.dp, bottom = 10.dp).semantics { heading() },
                MaterialTheme.colorScheme.onSurfaceVariant, style = MaterialTheme.typography.bodyMedium)
        }
        if (steps.isNotEmpty()) {
            section("Pick up next", true)
            items(steps.size, { "next $it" }) { Next(steps[it], arriving().padding(start = side + 4.dp, end = side + 4.dp, top = if (it == 0) 0.dp else 20.dp)) }
        }
        if (recent.isNotEmpty()) {
            section("Recent", steps.isEmpty())
            items(recent.size, { "recent ${recent[it].key}" }) { i ->
                val entry = recent[i]
                Box(arriving().padding(start = side, end = side, top = if (i == 0) 0.dp else 2.dp).then(trip(entry.key, part(i, recent.size, 24.dp)))) {
                    Bar(i, recent.size, act = { open(entry) }, says = "Show on the timeline", lead = { Mark(entry) }, more = {
                        Quiet(about(dayOf(entry.start).before(today) + span(entry), entry.project))
                    }) { Text(entry.title, style = MaterialTheme.typography.titleMediumEmphasized) }
                }
            }
        }
        if (projects.isNotEmpty()) {
            section("Projects this week")
            items(projects.size, { "project ${projects[it].name.lowercase()}" }) { i ->
                val kind = kind(projects[i].category)
                Row(arriving().fillMaxWidth().padding(horizontal = side + 4.dp).heightIn(min = 52.dp).semantics(mergeDescendants = true) {}, Arrangement.spacedBy(16.dp), Alignment.CenterVertically) {
                    Symbol(kind.icon, tint = kind.ink)
                    Text(projects[i].name, Modifier.weight(1f), style = MaterialTheme.typography.titleMedium)
                    Quiet(duration(projects[i].time))
                }
            }
        }
        if (kinds.isNotEmpty()) {
            section("Where the week went")
            item("kinds") { Box(arriving().padding(horizontal = side)) { Shares(kinds) } }
        }
    }
}

@Composable
private fun Next(step: Step, modifier: Modifier) = Column(modifier.fillMaxWidth().semantics(mergeDescendants = true) {}, Arrangement.spacedBy(4.dp)) {
    Text(step.title, style = MaterialTheme.typography.titleMediumEmphasized)
    if (step.why.isNotEmpty()) Quiet(step.why)
    if (step.project.isNotEmpty()) Text(step.project, color = MaterialTheme.colorScheme.onSurfaceVariant, style = MaterialTheme.typography.labelMediumEmphasized)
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

/** Something the person should know. [act] is what a tap on it does, and [button] what stands below it. */
private class Note(val key: String, val title: String, val text: String, val act: (() -> Unit)? = null, val button: @Composable (() -> Unit)? = null)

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
    return listOfNotNull(update).map { new -> Note("update", new.title(), new.text()) { Go(app, new) } } + hosts.flatMap { host ->
        when {
            host.id in refused -> listOf(Note(host.id, "${host.name} no longer knows this phone", "Add it again to see its new entries.", computers))
            waited && host.id !in connected && host.seen in 1..<time - 3600 ->
                listOf(Note(host.id, "${host.name} is out of reach", "Last connected ${ago(host.seen, time)}. New entries arrive when it is awake.", computers))
            else -> host.trouble.mapIndexed { i, it -> Note("${host.id} $i", "${host.name} needs a look", it, computers) }
        }
    }
}

@Composable
private fun Notice(note: Note) = Column(
    Modifier.fillMaxWidth().card(RoundedCornerShape(28.dp)).then(note.act?.let { Modifier.clickable(onClickLabel = "Show the computers", onClick = it) } ?: Modifier).padding(20.dp),
    Arrangement.spacedBy(16.dp),
) {
    Swap(note.title to note.text, Modifier.fillMaxWidth()) { (title, text) ->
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
    Phase.Installing -> "Strata closes when it is done. Open it again then."
    Phase.Failed -> "The current version keeps working."
}

/** The button that brings the new version one step further. */
@Composable
fun Go(app: App, new: Update, modifier: Modifier = Modifier) {
    val work = rememberCoroutineScope()
    LifecycleResumeEffect(Unit) {
        work.launch { app.updates.resume() }
        onPauseOrDispose { }
    }
    val text = when (new.phase) { Phase.Ready -> "Install"; Phase.Asking -> "Open"; Phase.Installing -> null; Phase.Failed -> "Retry" }
    Wide(text, modifier, high = 44.dp) { if (new.phase == Phase.Asking) app.updates.allow() else work.launch { app.updates.install() } }
}
