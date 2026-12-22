package strata

import androidx.compose.animation.animateContentSize
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.pager.HorizontalPager
import androidx.compose.foundation.pager.rememberPagerState
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.lerp
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.launch
import java.time.LocalDate
import java.time.temporal.ChronoUnit

@Composable
fun Timeline(app: App, hosts: List<Host>, day: LocalDate, computers: () -> Unit, show: (LocalDate) -> Unit) {
    val today = dayOf(clock())
    val first = app.store.read { firstStart() ?: now() }?.let(::dayOf) ?: return
    val count = (ChronoUnit.DAYS.between(minOf(first, today), today) + 1).toInt()
    // Counted back from today, so that a day keeps its page when older entries arrive.
    val pages = rememberPagerState(ChronoUnit.DAYS.between(day, today).toInt().coerceIn(0, count - 1)) { count }
    val work = rememberCoroutineScope()
    LaunchedEffect(day) { pages.animateScrollToPage(ChronoUnit.DAYS.between(day, today).toInt().coerceIn(0, count - 1)) }
    LaunchedEffect(pages.settledPage) { show(today.minusDays(pages.settledPage.toLong())) }
    Column {
        Row(Modifier.statusBarsPadding().padding(start = 20.dp, end = 8.dp, top = 12.dp, bottom = 8.dp), verticalAlignment = Alignment.Top) {
            Text(today.minusDays(pages.targetPage.toLong()).brief(), Modifier.weight(1f).padding(top = 7.dp).semantics { heading() }, style = MaterialTheme.typography.headlineMedium)
            fun go(by: Int) { work.launch { pages.animateScrollToPage(pages.targetPage + by) } }
            IconButton({ go(1) }, Modifier.size(48.dp), pages.targetPage < count - 1) { Symbol(R.drawable.ic_chevron_left, "Earlier day") }
            IconButton({ go(-1) }, Modifier.size(48.dp), pages.targetPage > 0) { Symbol(R.drawable.ic_chevron_right, "Later day") }
            ComputersButton(computers)
        }
        HorizontalPager(pages, Modifier.weight(1f), reverseLayout = true, key = { it }) { Day(app, hosts, today.minusDays(it.toLong())) }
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
private fun Day(app: App, hosts: List<Host>, day: LocalDate) {
    val entries = app.store.read(day) { between(day.begin(), day.plusDays(1).begin()).sortedByDescending { it.start } } ?: return
    val lanes = remember(entries) { lanes(entries) }
    val wide = (lanes.values.maxOrNull() ?: 0) + 1
    val names = hosts.associate { it.id to it.name }
    if (entries.isEmpty()) {
        Text(if (day == dayOf(clock())) "Nothing yet today." else "Nothing was recorded on this day.", Modifier.fillMaxSize().padding(20.dp), MaterialTheme.colorScheme.onSurfaceVariant, style = MaterialTheme.typography.bodyLarge)
        return
    }
    LazyColumn(Modifier.fillMaxSize(), contentPadding = PaddingValues(bottom = 28.dp)) {
        items(entries.size, { entries[it].host + entries[it].id }) { i ->
            val e = entries[i]
            // The list runs from late to early. An entry shows in its own row and in every row above it that began before it ended.
            val passing = entries.subList(i, entries.size).filter { it === e || it.end > e.start }
            val above = entries.getOrNull(i - 1)
            var open by rememberSaveable { mutableStateOf(false) }
            val (strong, soft) = MaterialTheme.colorScheme.run { primary to lerp(background, primary, 0.28f) }
            Row(Modifier.animateItem().fillMaxWidth().clickable { open = !open }.padding(horizontal = 20.dp).height(IntrinsicSize.Min)) {
                Quiet(hour(e.start), Modifier.widthIn(min = 44.dp).padding(top = 13.dp))
                Spacer(Modifier.padding(start = 12.dp, end = 14.dp).width((wide * 9 - 5).dp).fillMaxHeight().drawBehind {
                    for (p in passing) {
                        val x = (lanes.getValue(p) * 9 + 2).dp.toPx()
                        val top = if (above != null && p.end > above.start) 0f else 16.dp.toPx()
                        val bottom = if (p === e) size.height - 10.dp.toPx() else size.height
                        drawLine(if (p === e) strong else soft, Offset(x, top), Offset(x, bottom), 4.dp.toPx(), if (p === e || top > 0) StrokeCap.Round else StrokeCap.Butt)
                    }
                })
                Column(Modifier.weight(1f).padding(vertical = 12.dp).animateContentSize()) {
                    Text(e.title, style = MaterialTheme.typography.name)
                    Text(e.summary, Modifier.padding(top = 2.dp), MaterialTheme.colorScheme.onSurfaceVariant, style = MaterialTheme.typography.bodyLarge, maxLines = if (open) Int.MAX_VALUE else 2, overflow = TextOverflow.Ellipsis)
                    Quiet(about(duration(e.end - e.start), e.project, e.source, names[e.host].takeIf { hosts.size > 1 }), Modifier.padding(top = 4.dp))
                }
            }
        }
    }
}
