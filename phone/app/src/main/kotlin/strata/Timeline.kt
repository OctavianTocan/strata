package strata

import androidx.activity.compose.BackHandler
import androidx.compose.animation.core.animateDpAsState
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyListState
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.rotate
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Shape
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.graphics.shadow.Shadow
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.layout
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.Constraints
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.DpOffset
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.lerp
import kotlinx.coroutines.launch
import java.time.LocalDate
import java.time.YearMonth
import java.time.format.TextStyle
import java.time.temporal.WeekFields
import java.util.Locale

/** One row of the schedule. */
sealed interface Line {
    data class Month(val month: YearMonth) : Line
    /** Stands beside the rows of its day, which end at the row with the number [last]. */
    data class Day(val day: LocalDate, val last: Int) : Line
    data class Work(val entry: Entry) : Line
    data class Idle(val id: String, val seconds: Long) : Line
    /** Today, before anything was recorded. */
    data object Nothing : Line
}

/** Every recorded day from the newest to the oldest. Times when the computers were idle next to each other become one row. */
fun schedule(entries: List<Entry>, today: LocalDate): List<Line> = buildList {
    val days = entries.groupBy { dayOf(it.start) }
    var month = YearMonth.from(today)
    for (day in (days.keys + today).sortedDescending()) {
        if (YearMonth.from(day) != month) add(Line.Month(YearMonth.from(day).also { month = it }))
        val rows = buildList {
            var idle = emptyList<Entry>()
            fun rest() { if (idle.isNotEmpty()) add(Line.Idle(idle.last().run { host + id }, spent(idle))); idle = emptyList() }
            for (entry in days[day].orEmpty()) if (entry.category == "Idle") idle += entry else { rest(); add(Line.Work(entry)) }
            rest()
            if (isEmpty()) add(Line.Nothing)
        }
        add(Line.Day(day, size + rows.size))
        addAll(rows)
    }
}

/** The day that stands at a row, or the first one after it. */
private fun List<Line>.dayAt(row: Int): LocalDate? {
    val at = row.coerceIn(indices)
    return ((at downTo 0).takeIf { this[at] !is Line.Month }?.firstNotNullOfOrNull { this[it] as? Line.Day } ?: (at..lastIndex).firstNotNullOfOrNull { this[it] as? Line.Day })?.day
}

/** All days in one list, like the schedule of a calendar. */
@Composable
fun Timeline(lines: List<Line>, list: LazyListState, side: Dp, bottom: Dp, aim: Entry?, reached: () -> Unit, picking: Boolean, pick: () -> Unit, computers: () -> Unit) {
    val today = dayOf(clock())
    val month by remember(lines) { derivedStateOf { YearMonth.from(lines.dayAt(list.firstVisibleItemIndex - 1) ?: LocalDate.now()) } }
    var open by rememberSaveable { mutableStateOf(emptySet<String>()) }
    val found = if (aim == null) -1 else lines.indexOfFirst { it is Line.Work && it.entry.host == aim.host && it.entry.id == aim.id }
    val edge = with(LocalDensity.current) { 8.dp.roundToPx() }
    LaunchedEffect(found) {
        if (found < 0 || aim == null) return@LaunchedEffect
        open = open + (aim.host + aim.id)
        list.scrollToItem(found + 1, if (lines[found - 1] is Line.Day) 0 else -edge)
        reached()
    }
    Page(month.name(), "${month.year}", side, list, computers, pick, picking) {
        if (lines.size == 2 && lines[1] == Line.Nothing) return@Page Empty()
        LazyColumn(Modifier.fillMaxSize(), list, PaddingValues(start = side - 8.dp, end = side, bottom = bottom)) {
            // Keeps the list at its start when a new entry arrives above.
            item("start") { Spacer(Modifier.height(travel + 16.dp)) }
            lines.forEachIndexed { i, line ->
                val alone = lines.getOrNull(i - 1) is Line.Day && (i == lines.lastIndex || lines[i + 1] !is Line.Work && lines[i + 1] !is Line.Idle)
                val place = Modifier.padding(start = 64.dp, bottom = 6.dp).heightIn(min = if (alone) 62.dp else 0.dp)
                when (line) {
                    is Line.Day -> stickyHeader(line.day.toEpochDay(), "day") { Date(line, line.day == today, list) }
                    is Line.Month -> item(line.month.toString(), "month") { Month(line.month) }
                    is Line.Work -> line.entry.run { host + id }.let { id ->
                        item(id, "work") { Box(arriving().then(place)) { Work(line.entry, id in open) { open = if (id in open) open - id else open + id } } }
                    }
                    is Line.Idle -> item(line.id, "idle") { Box(arriving().then(place), contentAlignment = Alignment.CenterStart) { Idle(line.seconds) } }
                    Line.Nothing -> item("nothing", "nothing") {
                        Box(arriving().then(place), contentAlignment = Alignment.CenterStart) { Text("Nothing yet today.", Modifier.padding(horizontal = 16.dp), MaterialTheme.colorScheme.onSurfaceVariant, style = MaterialTheme.typography.bodyLarge) }
                    }
                }
            }
        }
    }
}

@Composable
private fun Month(month: YearMonth) = Row(Modifier.padding(start = 12.dp, top = 14.dp, bottom = 6.dp).semantics(mergeDescendants = true) { heading() }, Arrangement.spacedBy(8.dp)) {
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
                translationY = (end.offset + end.size - 6.dp.toPx() - 62.dp.toPx()).coerceAtMost(0f)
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

/** One entry. A conversation with an AI looks like a speech bubble and names the AI. */
@Composable
private fun Work(entry: Entry, open: Boolean, turn: () -> Unit) {
    val tint = kind(entry.category).tint
    val ais = ais(entry)
    val talk = ais.isNotEmpty()
    val type = MaterialTheme.typography
    val f by animateFloatAsState(if (open) 1f else 0f, MaterialTheme.motionScheme.defaultSpatialSpec(), label = "open")
    val round = lerp(if (talk) 24.dp else 16.dp, 28.dp, f)
    CompositionLocalProvider(LocalContentColor provides tint.on) {
        Box(
            Modifier.fillMaxWidth().clip(RoundedCornerShape(round, round, round, if (talk) lerp(4.dp, 6.dp, f) else round)).background(tint.back)
                .clickable(onClickLabel = if (open) "Show less" else "Show more", onClick = turn)
                .padding(lerp(16.dp, 20.dp, f), lerp(if (talk) 13.dp else 12.dp, 18.dp, f), lerp(16.dp, 20.dp, f), lerp(if (talk) 13.dp else 12.dp, 20.dp, f)),
        ) {
            Grow(open, Modifier.fillMaxWidth()) { open ->
                Column(verticalArrangement = Arrangement.spacedBy(if (open) 6.dp else 2.dp)) {
                    Text(entry.title, style = if (open) type.titleLargeEmphasized else type.titleMediumEmphasized)
                    FlowRow(horizontalArrangement = Arrangement.spacedBy(6.dp), itemVerticalAlignment = Alignment.CenterVertically) {
                        Text(if (talk) "${span(entry)} ·" else span(entry), style = type.bodyMedium)
                        for (ai in ais) Row(horizontalArrangement = Arrangement.spacedBy(6.dp), verticalAlignment = Alignment.CenterVertically) {
                            Symbol(ai.logo, size = 16.dp, tint = ai.color)
                            Text(ai.name, style = type.bodyMedium)
                        }
                    }
                    if (!open) return@Column
                    if (entry.summary.isNotEmpty()) Text(entry.summary, style = type.bodyLarge)
                    FlowRow(Modifier.padding(top = 8.dp), Arrangement.spacedBy(6.dp), Arrangement.spacedBy(6.dp)) {
                        for (fact in listOf(duration(entry.end - entry.start), entry.project, if (talk) "" else entry.source)) if (fact.isNotEmpty())
                            Text(fact, Modifier.background(MaterialTheme.extra.card, RoundedCornerShape(14.dp)).padding(horizontal = 12.dp, vertical = 6.dp), style = type.labelMediumEmphasized)
                    }
                }
            }
        }
    }
}

@Composable
private fun Idle(seconds: Long) = Row(Modifier.padding(horizontal = 16.dp, vertical = 8.dp), Arrangement.spacedBy(8.dp), Alignment.CenterVertically) {
    Symbol(R.drawable.ic_bedtime, size = 18.dp, tint = MaterialTheme.extra.muted)
    Text("Idle · ${duration(seconds)}", color = MaterialTheme.extra.muted, style = MaterialTheme.typography.bodyMedium)
}

/** A month to pick a day from. It grows out of the title of the timeline and shrinks back into it. Days without entries cannot be chosen. */
@Composable
fun Days(lines: List<Line>, list: LazyListState, side: Dp, close: () -> Unit) {
    val rows = remember(lines) { lines.withIndex().mapNotNull { (i, line) -> (line as? Line.Day)?.let { it.day to i } }.toMap() }
    val here = remember { lines.dayAt(list.firstVisibleItemIndex - 1) ?: rows.keys.max() }
    var month by rememberSaveable { mutableStateOf(YearMonth.from(here)) }
    var open by remember { mutableStateOf(false) }
    val f by animateFloatAsState(if (open) 1f else 0f, MaterialTheme.motionScheme.defaultSpatialSpec(), label = "days") { if (!open) close() }
    LaunchedEffect(Unit) { open = true }
    BackHandler { open = false }
    val extra = MaterialTheme.extra
    val colors = MaterialTheme.colorScheme
    val work = rememberCoroutineScope()
    val top = WindowInsets.statusBars.asPaddingValues().calculateTopPadding()
    val far = with(LocalDensity.current) { travel.toPx() }
    val first = WeekFields.of(Locale.getDefault()).firstDayOfWeek
    val before = (month.atDay(1).dayOfWeek.value - first.value + 7) % 7
    BoxWithConstraints(Modifier.fillMaxSize()) {
        Box(Modifier.fillMaxSize().pointerInput(Unit) { detectTapGestures { open = false } })
        val wide = minOf(396.dp, maxWidth - (side - 8.dp) * 2)
        val high by animateDpAsState(minOf(144.dp + 48.dp * ((before + month.lengthOfMonth() + 6) / 7), maxHeight - top - 4.dp), MaterialTheme.motionScheme.defaultSpatialSpec(), label = "weeks")
        Box(
            Modifier.padding(start = side - 8.dp).offset(y = top + lerp(4.dp, -4.dp, f)).size(lerp(220.dp, wide, f), lerp(48.dp, high, f)).graphicsLayer { alpha = (f * 5f).coerceIn(0f, 1f) }
                .glass(RoundedCornerShape(lerp(16.dp, 31.dp, f)), extra.sheet, 40.dp, Shadow(26.dp, extra.lift, offset = DpOffset(0.dp, 10.dp))).pointerInput(Unit) {},
        ) {
            Swap(month, Modifier.padding(top = 92.dp).wrapContentWidth(Alignment.Start, unbounded = true).width(wide).graphicsLayer { alpha = (f * 1.5f - 0.5f).coerceIn(0f, 1f) }) { month ->
                Column(Modifier.verticalScroll(rememberScrollState()).padding(start = 16.dp, end = 16.dp, bottom = 20.dp), Arrangement.spacedBy(4.dp)) {
                    Row(Modifier.padding(top = 8.dp, bottom = 8.dp).clearAndSetSemantics {}) {
                        for (i in 0L..6L) Text(first.plus(i).getDisplayName(TextStyle.NARROW, Locale.ENGLISH), Modifier.weight(1f), colors.onSurfaceVariant, textAlign = TextAlign.Center, style = MaterialTheme.typography.labelMedium)
                    }
                    val shift = (month.atDay(1).dayOfWeek.value - first.value + 7) % 7
                    for (week in (1 - shift)..month.lengthOfMonth() step 7) Row {
                        for (date in week until week + 7) Box(Modifier.weight(1f), Alignment.Center) {
                            if (date !in 1..month.lengthOfMonth()) return@Box
                            val day = month.atDay(date)
                            val row = rows[day]
                            Box(Modifier.size(44.dp).pressable(
                                22.dp, 14.dp, if (day == here) colors.primary else Color.Transparent, if (day == here) extra.deep else colors.surfaceContainerHighest, on = row != null,
                            ) {
                                work.launch { list.scrollToItem(if (day == rows.keys.max()) 0 else row!! + 1) }
                                open = false
                            }.semantics { contentDescription = day.title(); selected = day == here }, Alignment.Center) {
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
                fun Step(by: Long, says: String, shape: Shape, on: Boolean) = Box(
                    Modifier.size(44.dp).clip(shape).pressable(8.dp, 16.dp, extra.card, colors.surfaceContainerHighest, on = on) { month = month.plusMonths(by) }, Alignment.Center,
                ) { Symbol(R.drawable.ic_keyboard_arrow_down, says, Modifier.rotate(if (by < 0) 90f else -90f), tint = colors.onSurface.copy(alpha = if (on) 1f else 0.38f)) }
                Step(-1, "Month before", RoundedCornerShape(topStart = 22.dp, bottomStart = 22.dp), month > YearMonth.from(rows.keys.min()))
                Step(1, "Next month", RoundedCornerShape(topEnd = 22.dp, bottomEnd = 22.dp), month < YearMonth.from(rows.keys.max()))
            }
        }
    }
}
