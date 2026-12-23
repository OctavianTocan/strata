package strata

import androidx.activity.compose.BackHandler
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyListState
import androidx.compose.foundation.pager.HorizontalPager
import androidx.compose.foundation.pager.rememberPagerState
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.draw.rotate
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.CompositingStrategy
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.Shape
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.graphics.shadow.Shadow
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.layout
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalHapticFeedback
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.withStyle
import androidx.compose.ui.unit.Constraints
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.DpOffset
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.lerp
import androidx.compose.ui.util.lerp
import kotlinx.coroutines.launch
import java.time.LocalDate
import java.time.YearMonth
import java.time.format.TextStyle
import java.time.temporal.ChronoUnit
import java.time.temporal.WeekFields
import java.util.Locale
import kotlin.math.ceil
import kotlin.math.floor

/** One row of the schedule. */
sealed interface Line {
    data class Month(val month: YearMonth) : Line
    /** Stands beside the rows of its day, which end at the row with the number [last]. */
    data class Day(val day: LocalDate, val last: Int) : Line
    /** What a day has of a piece of work. It is open by itself while that is going on [now]. */
    class Work(val piece: Piece, val now: Boolean) : Line
    /** Things that took a moment. */
    class Short(val id: String, val pieces: List<Piece>) : Line
    class Idle(val id: String, val seconds: Long) : Line
    /** Today, before anything was recorded. */
    data object Nothing : Line
}

/** The rows for some [days], which go from the newest to the oldest. The [month] that is going on needs no name, and the piece of work that is going on [now] comes first. */
fun schedule(days: List<Day>, month: YearMonth, now: String? = null): List<Line> = buildList {
    var last = month
    for (day in days) {
        if (YearMonth.from(day.day) != last) add(Line.Month(YearMonth.from(day.day).also { last = it }))
        val rows = buildList<Line> {
            addAll(day.pieces.map { Line.Work(it, day === days[0] && it.id == now) }.sortedByDescending { it.now })
            if (day.short.isNotEmpty()) add(Line.Short("short ${day.day}", day.short))
            if (day.idle > 0) add(Line.Idle("idle ${day.day}", day.idle))
            if (isEmpty()) add(Line.Nothing)
        }
        add(Line.Day(day.day, size + rows.size))
        addAll(rows)
    }
}

/** The day that stands at a row, or the first one after it. */
fun List<Line>.dayAt(row: Int): LocalDate? {
    val at = row.coerceIn(indices)
    return ((at downTo 0).takeIf { this[at] !is Line.Month }?.firstNotNullOfOrNull { this[it] as? Line.Day } ?: (at..lastIndex).firstNotNullOfOrNull { this[it] as? Line.Day })?.day
}

/** What all rows share: what is [open], the names of the computers, and the ways to [all] of a piece of work and to its [project]. */
class Rows(val open: MutableState<Set<String>>, val computers: Map<String, String>, val all: (Piece) -> Unit, val project: (Project) -> Unit) {
    fun turn(id: String) = open.run { value = if (id in value) value - id else value + id }
}

/** Some room below the last row of a day, and hardly any below the others. */
private val ROOM = 16.dp

/** Days in one list, like the schedule of a calendar. Something else may come [first]. Rows that are [bare] have no icons. */
@Composable
fun Timeline(lines: List<Line>, rows: Rows, list: LazyListState, side: Dp, bottom: Dp, trip: Trip = { _, _ -> Modifier }, bare: Boolean = false, first: @Composable () -> Unit = { Spacer(Modifier.height(travel + 14.dp)) }) {
    val today = dayOf(clock())
    LazyColumn(Modifier.fillMaxSize(), list, PaddingValues(start = side - 8.dp, end = side, bottom = bottom)) {
        // Keeps the list at its start when a new entry arrives above.
        item("start") { first() }
        lines.forEachIndexed { i, line ->
            val last = i == lines.lastIndex || lines[i + 1].let { it is Line.Day || it is Line.Month }
            val place = Modifier.padding(start = 56.dp, bottom = if (last) ROOM else 2.dp).heightIn(min = if (last && lines.getOrNull(i - 1) is Line.Day) 62.dp else 0.dp)
            when (line) {
                is Line.Day -> stickyHeader(line.day.toEpochDay(), "day") { Snug { Date(line, line.day == today, list) } }
                is Line.Month -> item(line.month.toString(), "month") { Month(line.month) }
                is Line.Work -> item(line.piece.line, "work") { Box(arriving().then(place)) { Work(line.piece, rows, trip(line.piece.line, RoundedCornerShape(28.dp)), line.now, bare) } }
                is Line.Short -> item(line.id, "short") { Box(arriving().then(place)) { Short(line, rows) } }
                is Line.Idle -> item(line.id, "idle") { Box(arriving().then(place)) { Idle(line.seconds) } }
                Line.Nothing -> item("nothing", "nothing") { Box(arriving().then(place)) { Text("Nothing yet today.", Modifier.padding(top = 18.dp), MaterialTheme.colorScheme.onSurfaceVariant, style = MaterialTheme.typography.bodyLarge) } }
            }
        }
    }
}

@Composable
private fun Month(month: YearMonth) = Row(Modifier.padding(start = 12.dp, top = 14.dp, bottom = 10.dp).semantics(mergeDescendants = true) { heading() }, Arrangement.spacedBy(8.dp)) {
    Text(month.name(), Modifier.alignByBaseline(), style = MaterialTheme.typography.headlineLargeEmphasized)
    Text("${month.year}", Modifier.alignByBaseline(), MaterialTheme.colorScheme.onSurfaceVariant, style = MaterialTheme.typography.bodyLarge)
}

/** Takes no height of its own, so the rows of the day stand beside it. It stays at the top while they pass and leaves with the last of them. */
@Composable
private fun Date(line: Line.Day, today: Boolean, list: LazyListState) {
    val colors = MaterialTheme.colorScheme
    Column(
        Modifier.layout { date, _ -> date.measure(Constraints()).run { layout(width, 0) { place(0, 0) } } }
            .graphicsLayer {
                val end = list.layoutInfo.visibleItemsInfo.find { it.index == line.last + 1 } ?: return@graphicsLayer
                translationY = (end.offset + end.size - ROOM.toPx() - 62.dp.toPx()).coerceAtMost(0f)
            }
            .padding(top = 4.dp).width(56.dp).clearAndSetSemantics { contentDescription = line.day.title(); heading() },
        Arrangement.spacedBy(2.dp), Alignment.CenterHorizontally,
    ) {
        Text(line.day.weekday().take(3), color = if (today) colors.primary else colors.onSurfaceVariant, style = MaterialTheme.typography.labelMediumEmphasized)
        Box(Modifier.size(40.dp).background(if (today) colors.primary else Color.Transparent, CircleShape), Alignment.Center) {
            Text("${line.day.dayOfMonth}", color = if (today) colors.onPrimary else colors.onSurface, style = MaterialTheme.typography.titleLargeEmphasized)
        }
    }
}

/** Where the text of a piece of work starts, when it is closed and when it is open. */
private val CLOSED = 34.dp
private val OPEN = 69.dp

/**
 * A piece of work. It opens in place: its icon grows into the shape of its project, a card appears around it, and lines lead from the icon to the steps.
 * Without an icon it is [bare].
 */
@Composable
fun Work(piece: Piece, rows: Rows, modifier: Modifier = Modifier, now: Boolean = false, bare: Boolean = false) {
    val id = if (now) "-${piece.line}" else piece.line
    val open = id in rows.open.value != now
    val f by animateFloatAsState(if (open) 1f else 0f, MaterialTheme.motionScheme.defaultSpatialSpec(), label = "open")
    val shown = f.coerceIn(0f, 1f)
    val start = if (bare) 0.dp else CLOSED
    val more = (if (bare) 18.dp else OPEN) - start
    val over = 8.dp * (1f - shown)
    Box(modifier.fillMaxWidth().padding(vertical = 6.dp * shown)) {
        if (shown > 0f) Box(Modifier.matchParentSize().graphicsLayer { alpha = shown; compositingStrategy = CompositingStrategy.ModulateAlpha }.card(RoundedCornerShape(28.dp)))
        Box(Modifier.wider(over).clip(RoundedCornerShape(lerp(16.dp, 28.dp, shown))).clickable(onClickLabel = if (open) "Show less" else "Show more") { rows.turn(id) }.padding(horizontal = over)) {
            if (!bare) Mark(look(piece), piece.project, Modifier.offset(lerp(0.dp, 14.dp, f), lerp(6.dp + beside(MaterialTheme.typography.titleMediumEmphasized, 24.dp), 14.dp, f)).size(lerp(24.dp, 42.dp, f)), now, shown)
            // The text is as wide as it will be in the end from the beginning, so its lines don't break anew on the way.
            Grow(open, Modifier.padding(start = start + more * shown, end = 16.dp * shown).offset(y = lerp(6.dp, 11.dp, f)).padding(bottom = lerp(12.dp, 24.dp, shown)).fillMaxWidth()) { open ->
                Box(Modifier.steady((more + 16.dp) * (if (open) shown - 1f else shown))) { if (open) Whole(piece, rows, now, bare) { f } else Brief(piece) }
            }
        }
    }
}

/** Reaches [by] further on both sides than its place, so a touch has some room around the text. */
fun Modifier.wider(by: Dp) = layout { it, space ->
    val more = by.roundToPx()
    val wide = it.measure(space.copy(minWidth = (space.minWidth + 2 * more).coerceAtMost(space.maxWidth + 2 * more), maxWidth = space.maxWidth + 2 * more))
    layout(wide.width - 2 * more, wide.height) { wide.place(-more, 0) }
}

/** Measures a text as if its place were [more] wider, so its lines stay the same while the place changes. */
private fun Modifier.steady(more: Dp) = layout { it, space ->
    val wide = (space.maxWidth + more.roundToPx()).coerceAtLeast(0)
    val text = it.measure(space.copy(minWidth = wide, maxWidth = wide))
    layout(space.maxWidth, text.height) { text.place(0, 0) }
}

/** What a closed piece of work says: when it was, and with which AIs. */
@Composable
fun Brief(piece: Piece, at: String = span(piece.start, piece.end)) = Column(Modifier.fillMaxWidth()) {
    Text(piece.name, style = MaterialTheme.typography.titleMediumEmphasized)
    FlowRow(horizontalArrangement = Arrangement.spacedBy(6.dp), itemVerticalAlignment = Alignment.CenterVertically) {
        Quiet(about(at, if (piece.steps.size > 1) "${piece.steps.size}\u00A0steps" else ""))
        Logos(piece.steps)
    }
}

/** The AIs that took part in some steps. */
@Composable
fun Logos(steps: List<Entry>) = Row(horizontalArrangement = Arrangement.spacedBy(4.dp)) {
    for (ai in steps.flatMap { ais(it) }.distinctBy { it.name }) Symbol(ai.logo, ai.name, size = 16.dp, tint = ai.color)
}

/** What an open one says: where it stands, its steps from the newest to the oldest, and where the rest of it is. The steps appear one after the other while [f] goes to 1. */
@Composable
private fun Whole(piece: Piece, rows: Rows, now: Boolean, bare: Boolean, f: () -> Float) = Column(Modifier.fillMaxWidth()) {
    val type = MaterialTheme.typography
    val colors = MaterialTheme.colorScheme
    val today = dayOf(clock())
    val day = dayOf(piece.start)
    val rest = piece.whole.steps.size > piece.steps.size
    Column(if (piece.said == null) Modifier else Modifier.branch(from = 51.dp, f = f)) {
        Text(piece.name, style = type.titleLargeEmphasized)
        Text(buildAnnotatedString {
            if (now) {
                withStyle(SpanStyle(colors.primary, fontWeight = FontWeight.Bold)) { append("Now") }
                append(" · since ${span(piece.start)}")
            } else append(about(piece.project?.name, if (piece.said == null) span(piece.start, piece.end) else duration(piece.time) + if (day == today) " today" else ""))
        }, color = colors.onSurfaceVariant, style = type.bodyMedium)
        if (piece.now.isNotEmpty()) Text(piece.now, Modifier.padding(top = 6.dp), style = type.bodyMedium)
        if (piece.said == null) Quiet(where(piece.steps[0], rows), Modifier.padding(top = 6.dp))
        else Spacer(Modifier.height(4.dp))
    }
    if (piece.said == null) {
        piece.project?.let { More("All of ${it.name}") { rows.project(it) } }
        return@Column
    }
    val all = "${piece.line}+"
    val steps = if (piece.steps.size < 6 || all in rows.open.value) piece.steps else piece.steps.take(4)
    val hidden = piece.steps.size - steps.size
    fun part(i: Int): () -> Float = { (f() * (steps.size + 2) - i - 1).coerceIn(0f, 1f) }
    steps.forEachIndexed { i, step ->
        val f = part(i)
        Step(step, rows, Modifier.branch(end = hidden == 0 && i == steps.lastIndex, f = f).graphicsLayer { alpha = f(); translationY = (f() - 1f) * 8.dp.toPx() })
    }
    if (hidden > 0) Row(
        Modifier.branch(end = true, f = part(steps.size)).wider(8.dp).clip(RoundedCornerShape(14.dp)).clickable { rows.turn(all) }.padding(horizontal = 8.dp).heightIn(min = 44.dp),
        Arrangement.spacedBy(4.dp), Alignment.CenterVertically,
    ) { Quiet(if (hidden == 1) "1 earlier step" else "$hidden earlier steps"); Symbol(R.drawable.ic_keyboard_arrow_down, size = 18.dp, tint = colors.onSurfaceVariant) }
    if (rest) More(about("Since ${dayOf(piece.whole.start).brief()}", duration(piece.whole.time))) { rows.all(piece) }
    else piece.project?.let { More("All of ${it.name}") { rows.project(it) } }
}

/** Leads to a page with all of something. */
@Composable
fun More(text: String, act: () -> Unit) = Row(
    Modifier.padding(top = 4.dp).wider(8.dp).clip(RoundedCornerShape(14.dp)).clickable(onClick = act).padding(horizontal = 8.dp).heightIn(min = 44.dp).fillMaxWidth(), verticalAlignment = Alignment.CenterVertically,
) {
    Text(text, Modifier.weight(1f), style = MaterialTheme.typography.labelLargeEmphasized)
    Symbol(R.drawable.ic_chevron_right, size = 20.dp)
}

/** A step of an open piece of work. What was seen or done in it unfolds below. [at] says when it was. */
@Composable
fun Step(step: Entry, rows: Rows, modifier: Modifier = Modifier, at: String = span(step.start)) {
    val type = MaterialTheme.typography
    val open = step.key in rows.open.value
    Column(
        modifier.wider(8.dp).clip(RoundedCornerShape(14.dp))
            .clickable(onClickLabel = if (open) "Show less" else "Show more") { rows.turn(step.key) }.padding(8.dp, BEND - 10.dp),
    ) {
        Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(6.dp)) {
            Text(step.title, Modifier.weight(1f), style = type.labelLargeEmphasized)
            for (ai in ais(step).take(2)) Symbol(ai.logo, ai.name, Modifier.offset(y = beside(type.bodyMedium, 16.dp)), 16.dp, ai.color)
            Quiet(at)
        }
        Grow(open, Modifier.fillMaxWidth()) {
            if (it) Column(Modifier.fillMaxWidth().padding(top = 4.dp), Arrangement.spacedBy(4.dp)) {
                if (step.summary.isNotEmpty()) Text(step.summary, style = type.bodyMedium)
                Quiet(where(step, rows))
            } else Spacer(Modifier.fillMaxWidth())
        }
    }
}

/** How far down a step its first line is, and the line that leads there. */
private val BEND = 22.dp

/** A line comes down on the left, starting [from] some height. If there is a step here, it bends towards it, and it goes on below unless this is the [end]. Without a step it only passes. */
@Composable
fun Modifier.branch(from: Dp? = null, end: Boolean = false, f: () -> Float): Modifier {
    val color = MaterialTheme.colorScheme.outlineVariant
    return drawBehind {
        val x = CLOSED.toPx() * -1
        val line = Stroke(1.5.dp.toPx(), cap = StrokeCap.Round)
        val part = f().coerceIn(0f, 1f)
        if (from != null) return@drawBehind drawLine(color, Offset(x, from.toPx()), Offset(x, lerp(from.toPx(), size.height, part)), line.width)
        val (y, r) = BEND.toPx() to 9.dp.toPx()
        drawPath(Path().apply {
            moveTo(x, 0f)
            lineTo(x, (y - r) * part)
            if (part == 1f || part > 0.5f) { quadraticTo(x, y, x + r, y); lineTo(lerp(x + r, -6.dp.toPx(), part * 2 - 1), y) }
        }, color, style = line)
        if (!end) drawLine(color, Offset(x, (y - r) * part), Offset(x, lerp(y - r, size.height, part)), line.width)
    }
}

/** "Codex on Linux, 18 min" */
@Composable
fun where(entry: Entry, rows: Rows): String {
    val who = ais(entry).joinToString(" and ") { it.name }
    val at = rows.computers[entry.host].orEmpty()
    return listOf(if (who.isEmpty()) at else if (at.isEmpty()) who else "$who on $at", duration(entry.end - entry.start)).filter { it.isNotEmpty() }.joinToString()
}

/** Things that belong to nothing bigger and took a moment share a row, which opens in place. */
@Composable
private fun Short(line: Line.Short, rows: Rows) {
    val open = line.id in rows.open.value
    val turn by animateFloatAsState(if (open) 180f else 0f, MaterialTheme.motionScheme.defaultSpatialSpec(), label = "turn")
    Column {
        Row(
            Modifier.padding(start = CLOSED - 8.dp).clip(RoundedCornerShape(16.dp)).clickable(onClickLabel = if (open) "Show less" else "Show more") { rows.turn(line.id) }.padding(horizontal = 8.dp).heightIn(min = 44.dp),
            Arrangement.spacedBy(4.dp), Alignment.CenterVertically,
        ) {
            Quiet(about("${line.pieces.size} short things", duration(spent(line.pieces.flatMap { it.steps }))))
            Symbol(R.drawable.ic_keyboard_arrow_down, null, Modifier.rotate(turn), 18.dp, MaterialTheme.colorScheme.onSurfaceVariant)
        }
        Grow(open, Modifier.fillMaxWidth()) { if (it) Column(Modifier.fillMaxWidth(), Arrangement.spacedBy(2.dp)) { for (piece in line.pieces) Work(piece, rows) } else Spacer(Modifier.fillMaxWidth()) }
    }
}

@Composable
private fun Idle(seconds: Long) = Row(Modifier.heightIn(min = 40.dp), Arrangement.spacedBy(CLOSED - 24.dp), Alignment.CenterVertically) {
    Box(Modifier.width(24.dp), Alignment.Center) { Symbol(R.drawable.ic_bedtime, size = 18.dp, tint = MaterialTheme.extra.muted) }
    Text("Idle · ${duration(seconds)}", color = MaterialTheme.extra.muted, style = MaterialTheme.typography.bodyMedium)
}

/** A month to pick a day from. It grows out of the title of the timeline and shrinks back into it. Days without entries cannot be chosen. */
@Composable
fun Days(lines: List<Line>, list: LazyListState, side: Dp, close: () -> Unit) {
    val rows = remember(lines) { lines.withIndex().mapNotNull { (i, line) -> (line as? Line.Day)?.let { it.day to i } }.toMap() }
    val here = remember { lines.dayAt(list.firstVisibleItemIndex - 1) ?: rows.keys.max() }
    val oldest = YearMonth.from(rows.keys.min())
    fun month(page: Int) = oldest.plusMonths(page.toLong())
    fun page(month: YearMonth) = ChronoUnit.MONTHS.between(oldest, month).toInt()
    val months = rememberPagerState(page(YearMonth.from(here))) { page(YearMonth.from(rows.keys.max())) + 1 }
    val month = month(months.currentPage)
    Ticks { months.currentPage }
    var open by remember { mutableStateOf(false) }
    val f by animateFloatAsState(if (open) 1f else 0f, MaterialTheme.motionScheme.defaultSpatialSpec(), label = "days") { if (!open) close() }
    val haptics = LocalHapticFeedback.current
    LaunchedEffect(Unit) {
        open = true
        haptics.performHapticFeedback(HapticFeedbackType.ContextClick)
    }
    BackHandler { open = false }
    val extra = MaterialTheme.extra
    val colors = MaterialTheme.colorScheme
    val work = rememberCoroutineScope()
    val top = WindowInsets.statusBars.asPaddingValues().calculateTopPadding()
    val far = with(LocalDensity.current) { travel.toPx() }
    val first = WeekFields.of(Locale.getDefault()).firstDayOfWeek
    /** How many days of the first week belong to the month before. */
    fun before(month: YearMonth) = (month.atDay(1).dayOfWeek.value - first.value + 7) % 7
    fun weeks(page: Int) = month(page).let { (before(it) + it.lengthOfMonth() + 6) / 7 }
    BoxWithConstraints(Modifier.fillMaxSize()) {
        Box(Modifier.fillMaxSize().pointerInput(Unit) { detectTapGestures { open = false } })
        val wide = minOf(396.dp, maxWidth - (side - 8.dp) * 2)
        // A month with more weeks is higher, and the sheet grows as far as the finger brought it in.
        val place = months.place
        val high = minOf(144.dp + 48.dp * lerp(weeks(floor(place).toInt()).toFloat(), weeks(ceil(place).toInt()).toFloat(), place - floor(place)), maxHeight - top - 4.dp)
        Box(
            Modifier.padding(start = side - 8.dp).offset(y = top + lerp(4.dp, -4.dp, f)).size(lerp(220.dp, wide, f), lerp(48.dp, high, f)).graphicsLayer { alpha = (f * 5f).coerceIn(0f, 1f) }
                .glass(RoundedCornerShape(lerp(16.dp, 31.dp, f)), extra.sheet, 40.dp, Shadow(26.dp, extra.lift, offset = DpOffset(0.dp, 10.dp))).pointerInput(Unit) {},
        ) {
            HorizontalPager(
                months, Modifier.padding(top = 92.dp).wrapContentWidth(Alignment.Start, unbounded = true).width(wide).graphicsLayer { alpha = (f * 1.5f - 0.5f).coerceIn(0f, 1f) },
                verticalAlignment = Alignment.Top, flingBehavior = months.fling(),
            ) { page ->
                val month = month(page)
                Column(Modifier.verticalScroll(rememberScrollState()).padding(start = 16.dp, end = 16.dp, bottom = 20.dp), Arrangement.spacedBy(4.dp)) {
                    Row(Modifier.padding(top = 8.dp, bottom = 8.dp).clearAndSetSemantics {}) {
                        for (i in 0L..6L) Text(first.plus(i).getDisplayName(TextStyle.NARROW, Locale.ENGLISH), Modifier.weight(1f), colors.onSurfaceVariant, textAlign = TextAlign.Center, style = MaterialTheme.typography.labelMedium)
                    }
                    for (week in (1 - before(month))..month.lengthOfMonth() step 7) Row {
                        for (date in week until week + 7) Box(Modifier.weight(1f), Alignment.Center) {
                            if (date !in 1..month.lengthOfMonth()) return@Box
                            val day = month.atDay(date)
                            val row = rows[day]
                            Box(Modifier.size(44.dp).pressable(
                                22.dp, 14.dp, if (day == here) colors.primary else Color.Transparent, if (day == here) extra.deep else colors.surfaceContainerHighest, on = row != null,
                            ) {
                                haptics.performHapticFeedback(HapticFeedbackType.SegmentTick)
                                work.launch { list.scrollToItem(if (day == rows.keys.max()) 0 else row!! + 1) }
                                open = false
                            }.semantics { contentDescription = day.title(); if (day == here) selected = true }, Alignment.Center) {
                                Text("$date", Modifier.clearAndSetSemantics {}, (if (day == here) colors.onPrimary else colors.onSurface).copy(alpha = if (row == null) 0.38f else 1f), style = MaterialTheme.typography.labelLargeEmphasized)
                            }
                        }
                    }
                }
            }
        }
        Header(month.name(), "${month.year}", Modifier.padding(top = top), side, { list.fold(far) * (1f - f).coerceIn(0f, 1f) }, { open = false }, "Close", 180f * f) {
            Row(Modifier.padding(end = 4.dp).graphicsLayer { alpha = (f * 1.5f - 0.5f).coerceIn(0f, 1f) }, Arrangement.spacedBy(2.dp)) {
                @Composable
                fun Step(by: Int, says: String, shape: Shape, on: Boolean) = Box(
                    Modifier.size(44.dp).clip(shape).pressable(8.dp, 16.dp, extra.card, colors.surfaceContainerHighest, on = on) { work.launch { months.glide(months.targetPage + by) } }, Alignment.Center,
                ) { Symbol(R.drawable.ic_keyboard_arrow_down, says, Modifier.rotate(if (by < 0) 90f else -90f), tint = colors.onSurface.copy(alpha = if (on) 1f else 0.38f)) }
                Step(-1, "Month before", RoundedCornerShape(topStart = 22.dp, bottomStart = 22.dp), months.targetPage > 0)
                Step(1, "Next month", RoundedCornerShape(topEnd = 22.dp, bottomEnd = 22.dp), months.targetPage < months.pageCount - 1)
            }
        }
    }
}
