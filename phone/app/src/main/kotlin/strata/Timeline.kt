package strata

import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.pager.HorizontalPager
import androidx.compose.foundation.pager.PagerState
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.lerp
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalHapticFeedback
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.drop
import kotlinx.coroutines.launch
import java.time.LocalDate
import java.time.temporal.ChronoUnit

@Composable
fun Timeline(app: App, hosts: List<Host>, first: LocalDate, day: LocalDate, aim: Entry?, again: Flow<Unit>, computers: () -> Unit, reached: () -> Unit, show: (LocalDate) -> Unit) {
    val today = dayOf(clock())
    val count by rememberUpdatedState((ChronoUnit.DAYS.between(minOf(first, today), today) + 1).toInt())
    // Counted back from today, so that a day keeps its page when older entries arrive.
    fun page(day: LocalDate) = ChronoUnit.DAYS.between(day, today).toInt().coerceIn(0, count - 1)
    val pages = remember { PagerState(page(day)) { count } }
    val work = rememberCoroutineScope()
    val haptics = LocalHapticFeedback.current
    LaunchedEffect(day) { pages.animateScrollToPage(page(day)) }
    LaunchedEffect(pages.settledPage) { show(today.minusDays(pages.settledPage.toLong())) }
    LaunchedEffect(pages) { snapshotFlow { pages.targetPage }.drop(1).collect { haptics.performHapticFeedback(HapticFeedbackType.SegmentTick) } }
    Column {
        Row(Modifier.statusBarsPadding().padding(start = 20.dp, end = 8.dp, top = 12.dp), verticalAlignment = Alignment.Top) {
            Swap(today.minusDays(pages.targetPage.toLong()), Modifier.weight(1f).padding(top = 7.dp)) {
                Text(it.brief(), Modifier.semantics { heading() }, style = MaterialTheme.typography.headlineMedium)
            }
            fun go(by: Int) { work.launch { pages.animateScrollToPage(pages.targetPage + by) } }
            IconButton({ go(1) }, Modifier.size(48.dp), pages.targetPage < count - 1) { Symbol(R.drawable.ic_chevron_left, "Earlier day") }
            IconButton({ go(-1) }, Modifier.size(48.dp), pages.targetPage > 0) { Symbol(R.drawable.ic_chevron_right, "Later day") }
            ComputersButton(computers)
        }
        // The days next to this one are ready before a finger pulls them in.
        HorizontalPager(pages, Modifier.weight(1f), reverseLayout = true, beyondViewportPageCount = 1, key = { today.minusDays(it.toLong()).toEpochDay() }) {
            Day(app, hosts, today.minusDays(it.toLong()), aim, again, reached)
        }
    }
}

/** Entries that ran at the same time stand in different lanes, like branches in a history of code. */
private fun lanes(entries: List<Entry>): Map<Entry, Int> {
    val free = mutableListOf<Long>()
    return entries.sortedBy { it.start }.associateWith { e ->
        val lane = free.indexOfFirst { it <= e.start }.let { if (it < 0) free.size.also { free.add(0) } else it }
        free[lane] = e.end
        lane
    }
}

@Composable
private fun Day(app: App, hosts: List<Host>, day: LocalDate, aim: Entry?, again: Flow<Unit>, reached: () -> Unit) {
    val entries = app.store.read(day) { between(day.begin(), day.plusDays(1).begin()).sortedByDescending { it.start } } ?: return
    val lanes = remember(entries) { lanes(entries) }
    val wide = (lanes.values.maxOrNull() ?: 0) + 1
    val names = hosts.associate { it.id to it.name }
    if (entries.isEmpty()) {
        Text(if (day == dayOf(clock())) "Nothing yet today." else "Nothing was recorded on this day.", Modifier.fillMaxSize().padding(20.dp), MaterialTheme.colorScheme.onSurfaceVariant, style = MaterialTheme.typography.bodyLarge)
        return
    }
    val list = rememberLazyListState()
    var open by rememberSaveable { mutableStateOf(emptySet<String>()) }
    val edge = with(LocalDensity.current) { 8.dp.roundToPx() }
    LaunchedEffect(again) { again.collect { list.animateScrollToItem(0) } }
    val found = entries.indexOfFirst { it.host == aim?.host && it.id == aim.id }
    LaunchedEffect(aim, found >= 0) {
        if (found < 0) return@LaunchedEffect
        open = open + entries[found].let { it.host + it.id }
        list.scrollToItem(found + 1, -edge)
        reached()
    }
    Box {
        LazyColumn(Modifier.fillMaxSize(), list, contentPadding = PaddingValues(bottom = 28.dp)) {
            // The list stays at this item, so that a new entry shows itself to a person who is at the top.
            item("top") { Spacer(Modifier.height(8.dp)) }
            items(entries.size, { entries[it].host + entries[it].id }) { i ->
                val e = entries[i]
                val id = e.host + e.id
                // The list runs from late to early. An entry shows in its own row and in every row above it that began before it ended.
                val passing = entries.subList(i, entries.size).filter { it === e || it.end > e.start }
                val above = entries.getOrNull(i - 1)
                var more by remember { mutableStateOf(false) }
                val (strong, soft) = MaterialTheme.colorScheme.run { primary to lerp(background, primary, 0.28f) }
                // The unfolding text is the answer to a tap. A touch ripple would grow with the row.
                Row(arriving().fillMaxWidth().clickable(null, null, more, if (id in open) "Show less" else "Show more") { open = if (id in open) open - id else open + id }
                    .padding(horizontal = 20.dp).height(IntrinsicSize.Min)) {
                    Quiet(hour(e.start), Modifier.widthIn(min = 44.dp).padding(top = 13.dp))
                    Spacer(Modifier.padding(start = 12.dp, end = 14.dp).width((wide * 9 - 5).dp).fillMaxHeight().drawBehind {
                        for (p in passing) {
                            val x = (lanes.getValue(p) * 9 + 2).dp.toPx()
                            val top = if (above != null && p.end > above.start) 0f else 16.dp.toPx()
                            val bottom = if (p === e) size.height - 10.dp.toPx() else size.height
                            drawLine(if (p === e) strong else soft, Offset(x, top), Offset(x, bottom), 4.dp.toPx(), if (p === e || top > 0) StrokeCap.Round else StrokeCap.Butt)
                        }
                    })
                    Column(Modifier.weight(1f).padding(vertical = 12.dp)) {
                        Text(e.title, style = MaterialTheme.typography.name)
                        Prose(e.summary, id in open, Modifier.padding(top = 2.dp)) { more = it }
                        Quiet(about(duration(e.end - e.start), e.project, e.source, names[e.host].takeIf { hosts.size > 1 }), Modifier.padding(top = 4.dp))
                    }
                }
            }
        }
        EdgeFade(list)
    }
}
