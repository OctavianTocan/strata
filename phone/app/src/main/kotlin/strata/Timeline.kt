package strata

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyListState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.layout.layout
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.Constraints
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.launch
import java.time.LocalDate
import java.time.YearMonth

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
fun Timeline(lines: List<Line>, list: LazyListState, side: Dp, bottom: Dp, aim: Entry?, reached: () -> Unit, pick: () -> Unit, computers: () -> Unit) {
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
    Column {
        Header(month.title(), side, computers, pick)
        Panel {
            if (lines.size == 2 && lines[1] == Line.Nothing) return@Panel Empty()
            LazyColumn(Modifier.fillMaxSize(), list, PaddingValues(start = side - 8.dp, end = side, bottom = bottom)) {
                // Keeps the list at its start when a new entry arrives above.
                item("start") { Spacer(Modifier.height(12.dp)) }
                lines.forEachIndexed { i, line ->
                    val first = lines.getOrNull(i - 1) is Line.Day
                    val last = i == lines.lastIndex || lines[i + 1] is Line.Month || lines[i + 1] is Line.Day
                    val place = Modifier.padding(start = 64.dp, top = if (first) 8.dp else 0.dp, bottom = if (last) 12.dp else 6.dp)
                        .heightIn(min = if (first && last) 62.dp else 0.dp)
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
}

@Composable
private fun Month(month: YearMonth) = Row(Modifier.padding(start = 16.dp, top = 8.dp, bottom = 8.dp), Arrangement.spacedBy(16.dp), Alignment.CenterVertically) {
    Text(month.title(), Modifier.semantics { heading() }, MaterialTheme.colorScheme.onSurfaceVariant, style = MaterialTheme.typography.titleMediumEmphasized)
    HorizontalDivider(color = MaterialTheme.colorScheme.outlineVariant)
}

/** Takes no height of its own, so the rows of the day stand beside it. It stays at the top while they pass and leaves with the last of them. */
@Composable
private fun Date(line: Line.Day, today: Boolean, list: LazyListState) {
    val colors = MaterialTheme.colorScheme
    Column(
        Modifier.layout { date, _ -> date.measure(Constraints()).run { layout(width, 0) { place(0, 0) } } }
            .graphicsLayer {
                val end = list.layoutInfo.visibleItemsInfo.find { it.index == line.last + 1 } ?: return@graphicsLayer
                translationY = (end.offset + end.size - 12.dp.toPx() - 70.dp.toPx()).coerceAtMost(0f)
            }
            .padding(top = 12.dp).width(56.dp).clearAndSetSemantics { contentDescription = line.day.title(); heading() },
        Arrangement.spacedBy(2.dp), Alignment.CenterHorizontally,
    ) {
        Text(line.day.weekday().take(3), color = if (today) colors.primary else colors.onSurfaceVariant, style = MaterialTheme.typography.labelMediumEmphasized)
        Box(Modifier.size(40.dp).background(if (today) colors.primary else Color.Transparent, CircleShape), Alignment.Center) {
            Text("${line.day.dayOfMonth}", color = if (today) colors.onPrimary else colors.onSurface, style = MaterialTheme.typography.titleLargeEmphasized)
        }
    }
}

@Composable
private fun Work(entry: Entry, open: Boolean, turn: () -> Unit) {
    val tint = kind(entry.category).tint
    CompositionLocalProvider(LocalContentColor provides tint.on) {
        Column(
            Modifier.fillMaxWidth().clip(RoundedCornerShape(16.dp)).background(tint.back).clickable(onClickLabel = if (open) "Show less" else "Show more", onClick = turn)
                .padding(horizontal = 16.dp, vertical = 12.dp),
        ) {
            Text(entry.title, style = MaterialTheme.typography.titleMediumEmphasized)
            Text(span(entry), Modifier.padding(top = 2.dp), style = MaterialTheme.typography.bodyMedium)
            Unfold(open) {
                Column(Modifier.padding(top = 10.dp, bottom = 4.dp), Arrangement.spacedBy(8.dp)) {
                    if (entry.summary.isNotEmpty()) Text(entry.summary, style = MaterialTheme.typography.bodyMedium)
                    Text(about(duration(entry.end - entry.start), entry.project, entry.source), style = MaterialTheme.typography.labelMediumEmphasized)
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

/** A month to pick from. Days without entries cannot be chosen. */
@Composable
fun Days(lines: List<Line>, list: LazyListState, close: () -> Unit) = Drawer("Go to a day", close, 0.dp, 0.dp) { shut ->
    val days = remember(lines) { lines.withIndex().mapNotNull { (i, line) -> (line as? Line.Day)?.let { it.day.toEpochDay() to i } }.toMap() }
    val years = days.keys.map { LocalDate.ofEpochDay(it).year }
    val start = remember { lines.dayAt(list.firstVisibleItemIndex - 1) }
    val state = rememberDatePickerState(start, start?.let(YearMonth::from), yearRange = years.min()..years.max(), selectableDates = object : SelectableDates {
        override fun isSelectableDate(utcTimeMillis: Long) = utcTimeMillis / 86_400_000 in days
        override fun isSelectableYear(year: Int) = year in years
    })
    val work = rememberCoroutineScope()
    LaunchedEffect(state.selectedDateMillis) {
        val day = (state.selectedDateMillis ?: return@LaunchedEffect) / 86_400_000
        if (day == start?.toEpochDay()) return@LaunchedEffect
        work.launch { list.scrollToItem(if (day == days.keys.max()) 0 else days.getValue(day) + 1) }
        shut()
    }
    DatePicker(state, Modifier.align(Alignment.CenterHorizontally).requiredWidth(360.dp), title = null, headline = null, showModeToggle = false, colors = DatePickerDefaults.colors(containerColor = Color.Transparent))
}
