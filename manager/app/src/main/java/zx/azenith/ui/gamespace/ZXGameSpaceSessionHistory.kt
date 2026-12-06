/*
 * Copyright (C) 2026-2027 Zexshia
 *
 * Licensed under the Apache License, Version 2.0 (the "License");
 * you may not use this file except in compliance with the License.
 * You may obtain a copy of the License at
 *
 *     http://www.apache.org/licenses/LICENSE-2.0
 *
 * Unless required by applicable law or agreed to in writing, software
 * distributed under the License is distributed on an "AS IS" BASIS,
 * WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
 * See the License for the specific language governing permissions and
 * limitations under the License.
 */

@file:OptIn(ExperimentalLayoutApi::class)

package zx.azenith.ui.gamespace

import android.text.format.DateUtils
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.Close
import androidx.compose.material.icons.rounded.History
import androidx.compose.material.icons.rounded.SportsEsports
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.focus.focusProperties
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import java.util.Locale
import kotlin.math.roundToInt
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import zx.azenith.R
import zx.azenith.ui.component.RegisterGamepadActions
import zx.azenith.ui.util.SessionHistoryStore
import zx.azenith.ui.util.SessionRecord

private const val VISIBLE_HISTORY = 10

private data class HistoryGame(
    val pkg: String,
    val label: String
)

/**
 * Rolling "Recent sessions" card for the expanded Game Space home wall.
 *
 * The daemon appends one record when a game closes; the list is re-read while
 * the card is visible so a session from just now shows up without leaving Game
 * Space. It is intentionally read-only apart from the explicit clear action.
 */
@Composable
internal fun SessionHistorySection(
    onOpenHistory: () -> Unit = {},
    modifier: Modifier = Modifier
) {
    val scheme = MaterialTheme.colorScheme
    var records by remember { mutableStateOf<List<SessionRecord>>(emptyList()) }
    var confirmClear by remember { mutableStateOf(false) }

    LaunchedEffect(Unit) {
        while (true) {
            val loaded = withContext(Dispatchers.IO) { SessionHistoryStore.load() }
            if (loaded != records) records = loaded
            delay(5_000)
        }
    }

    Column(
        modifier = modifier
            .fillMaxWidth()
            .padding(horizontal = 12.dp)
    ) {
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .padding(horizontal = 4.dp),
            verticalAlignment = Alignment.CenterVertically
        ) {
            Icon(
                imageVector = Icons.Rounded.History,
                contentDescription = null,
                tint = scheme.onSurfaceVariant
            )
            Spacer(Modifier.width(8.dp))
            Text(
                text = stringResource(R.string.session_history),
                style = MaterialTheme.typography.titleMedium,
                fontWeight = FontWeight.SemiBold,
                color = scheme.onSurface,
                modifier = Modifier.weight(1f)
            )
            if (records.isNotEmpty()) {
                TextButton(onClick = onOpenHistory) {
                    Text(stringResource(R.string.session_history_view_all))
                }
                TextButton(onClick = { confirmClear = true }) {
                    Text(stringResource(R.string.session_history_clear))
                }
            }
        }

        Spacer(Modifier.height(8.dp))

        if (records.isEmpty()) {
            Surface(
                shape = RoundedCornerShape(20.dp),
                color = scheme.surfaceContainerHigh,
                modifier = Modifier.fillMaxWidth()
            ) {
                Text(
                    text = stringResource(R.string.session_history_empty),
                    style = MaterialTheme.typography.bodyMedium,
                    color = scheme.onSurfaceVariant,
                    modifier = Modifier.padding(16.dp)
                )
            }
        } else {
            records.take(VISIBLE_HISTORY).forEach { record ->
                SessionHistoryCard(record)
                Spacer(Modifier.height(8.dp))
            }
            if (records.size > VISIBLE_HISTORY) {
                TextButton(
                    onClick = onOpenHistory,
                    modifier = Modifier.padding(start = 0.dp)
                ) {
                    Text(
                        text = stringResource(
                            R.string.session_history_more,
                            records.size - VISIBLE_HISTORY
                        )
                    )
                }
            }
        }
    }

    if (confirmClear) {
        ClearHistoryDialog(
            onDismiss = { confirmClear = false },
            onConfirm = {
                confirmClear = false
                records = emptyList()
                Thread {
                    SessionHistoryStore.clear()
                }.start()
            }
        )
    }
}

/**
 * Full-page history browser opened from the Recent sessions card.
 *
 * Shows every saved session (the daemon keeps the newest 50) and lets the
 * player narrow the list to one game. The list refreshes on the same 5s cadence
 * as the card so a session that just ended appears while the page is open.
 */
@Composable
internal fun ZXGameSpaceSessionHistoryOverlay(
    visible: Boolean,
    onClose: () -> Unit,
    modifier: Modifier = Modifier
) {
    val scheme = MaterialTheme.colorScheme
    var records by remember { mutableStateOf<List<SessionRecord>>(emptyList()) }
    var selectedPkg by remember { mutableStateOf<String?>(null) }
    var confirmClear by remember { mutableStateOf(false) }
    val listState = rememberLazyListState()
    val scope = rememberCoroutineScope()

    LaunchedEffect(visible) {
        if (!visible) {
            confirmClear = false
            return@LaunchedEffect
        }
        while (true) {
            val loaded = withContext(Dispatchers.IO) { SessionHistoryStore.load() }
            if (loaded != records) records = loaded
            delay(5_000)
        }
    }

    LaunchedEffect(records, selectedPkg) {
        if (selectedPkg != null && records.none { it.pkg == selectedPkg }) {
            selectedPkg = null
        }
    }

    GameSpacePopupContainer(
        visible = visible,
        name = "SessionHistory",
        modifier = modifier,
        seedFocusOnOpen = GameSpaceInputSource.isGamepadLast
    ) {
        if (!visible) return@GameSpacePopupContainer

        RegisterGamepadActions(enabled = true, scrollState = listState)

        val games = remember(records) {
            records.groupBy { it.pkg }.map { (pkg, list) ->
                HistoryGame(
                    pkg = pkg,
                    label = list.firstOrNull()?.label?.takeIf { it.isNotBlank() } ?: pkg
                )
            }
        }
        val filtered = remember(records, selectedPkg) {
            if (selectedPkg == null) records else records.filter { it.pkg == selectedPkg }
        }

        Surface(
            shape = RoundedCornerShape(28.dp),
            color = scheme.surfaceContainer,
            shadowElevation = 8.dp,
            tonalElevation = 4.dp,
            modifier = Modifier
                .fillMaxSize()
                .padding(top = 4.dp, bottom = 14.dp)
        ) {
            Column(
                modifier = Modifier
                    .fillMaxSize()
                    .padding(horizontal = 20.dp, vertical = 16.dp),
                verticalArrangement = Arrangement.spacedBy(12.dp)
            ) {
                Row(
                    modifier = Modifier.fillMaxWidth(),
                    verticalAlignment = Alignment.CenterVertically
                ) {
                    Icon(
                        imageVector = Icons.Rounded.History,
                        contentDescription = null,
                        tint = scheme.primary
                    )
                    Spacer(Modifier.width(10.dp))
                    Column(modifier = Modifier.weight(1f)) {
                        Text(
                            text = stringResource(R.string.session_history_title),
                            style = MaterialTheme.typography.titleLarge,
                            fontWeight = FontWeight.Bold,
                            color = scheme.onSurface
                        )
                        Text(
                            text = pluralStringResource(
                                R.plurals.session_history_count,
                                records.size,
                                records.size
                            ),
                            style = MaterialTheme.typography.labelSmall,
                            color = scheme.onSurfaceVariant
                        )
                    }
                    if (records.isNotEmpty()) {
                        TextButton(onClick = { confirmClear = true }) {
                            Text(stringResource(R.string.session_history_clear))
                        }
                    }
                    Spacer(Modifier.width(8.dp))
                    Surface(
                        shape = CircleShape,
                        color = scheme.surfaceContainerHighest,
                        modifier = Modifier
                            .size(36.dp)
                            .clip(CircleShape)
                            .focusProperties { canFocus = false }
                            .clickable(onClick = onClose)
                    ) {
                        Box(contentAlignment = Alignment.Center) {
                            Icon(
                                imageVector = Icons.Rounded.Close,
                                contentDescription = stringResource(R.string.session_history_close),
                                tint = scheme.onSurfaceVariant,
                                modifier = Modifier.size(18.dp)
                            )
                        }
                    }
                }

                if (records.isNotEmpty()) {
                    LazyRow(
                        horizontalArrangement = Arrangement.spacedBy(8.dp),
                        contentPadding = PaddingValues(horizontal = 2.dp)
                    ) {
                        item(key = "all_games") {
                            ExpressiveFilterChip(
                                selected = selectedPkg == null,
                                label = stringResource(R.string.session_history_filter_all),
                                leadingIcon = Icons.Rounded.SportsEsports,
                                onClick = { selectedPkg = null }
                            )
                        }
                        items(games, key = { it.pkg }) { game ->
                            ExpressiveFilterChip(
                                selected = selectedPkg == game.pkg,
                                label = game.label,
                                onClick = { selectedPkg = game.pkg }
                            )
                        }
                    }
                }

                LazyColumn(
                    state = listState,
                    modifier = Modifier
                        .fillMaxWidth()
                        .weight(1f),
                    verticalArrangement = Arrangement.spacedBy(10.dp),
                    contentPadding = PaddingValues(bottom = 16.dp)
                ) {
                    if (filtered.isEmpty()) {
                        item(key = "empty_history") {
                            Surface(
                                shape = RoundedCornerShape(20.dp),
                                color = scheme.surfaceContainerHigh,
                                modifier = Modifier.fillMaxWidth()
                            ) {
                                Text(
                                    text = stringResource(R.string.session_history_empty),
                                    style = MaterialTheme.typography.bodyMedium,
                                    color = scheme.onSurfaceVariant,
                                    modifier = Modifier.padding(16.dp)
                                )
                            }
                        }
                    } else {
                        items(
                            items = filtered,
                            key = { "${it.pkg}_${it.started}_${it.ended}" }
                        ) { record ->
                            SessionHistoryCard(record, detailed = true)
                        }
                    }
                }
            }
        }
    }

    if (visible && confirmClear) {
        ClearHistoryDialog(
            onDismiss = { confirmClear = false },
            onConfirm = {
                confirmClear = false
                records = emptyList()
                selectedPkg = null
                scope.launch {
                    withContext(Dispatchers.IO) { SessionHistoryStore.clear() }
                }
            }
        )
    }
}

@Composable
private fun ClearHistoryDialog(
    onDismiss: () -> Unit,
    onConfirm: () -> Unit
) {
    AlertDialog(
        onDismissRequest = onDismiss,
        title = { Text(stringResource(R.string.session_history_clear_title)) },
        text = { Text(stringResource(R.string.session_history_clear_desc)) },
        confirmButton = {
            TextButton(onClick = onConfirm) {
                Text(stringResource(R.string.session_history_clear))
            }
        },
        dismissButton = {
            TextButton(onClick = onDismiss) {
                Text(stringResource(R.string.dialog_cancel))
            }
        }
    )
}

@Composable
private fun SessionHistoryCard(record: SessionRecord, detailed: Boolean = false) {
    val scheme = MaterialTheme.colorScheme
    val label = record.label.takeIf { it.isNotBlank() && it != record.pkg }
        ?: record.pkg.ifBlank { stringResource(R.string.session_history_unknown_game) }
    val recentEnough = record.ended > 0 &&
        System.currentTimeMillis() / 1000 - record.ended < 60
    val timeText = if (recentEnough) {
        stringResource(R.string.session_history_just_now)
    } else {
        relativeTime(record.ended)
    }

    Surface(
        shape = RoundedCornerShape(20.dp),
        color = scheme.surfaceContainerHigh,
        modifier = Modifier.fillMaxWidth()
    ) {
        Column(modifier = Modifier.padding(14.dp)) {
            Row(verticalAlignment = Alignment.CenterVertically) {
                Column(modifier = Modifier.weight(1f)) {
                    Text(
                        text = label,
                        style = MaterialTheme.typography.titleMedium,
                        fontWeight = FontWeight.SemiBold,
                        color = scheme.onSurface,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis
                    )
                    Text(
                        text = timeText,
                        style = MaterialTheme.typography.labelSmall,
                        color = scheme.onSurfaceVariant
                    )
                }
                Text(
                    text = durationText(record.duration),
                    style = MaterialTheme.typography.titleSmall,
                    fontWeight = FontWeight.Bold,
                    color = scheme.primary
                )
            }

            Spacer(Modifier.height(10.dp))

            FlowRow(
                horizontalArrangement = Arrangement.spacedBy(6.dp),
                verticalArrangement = Arrangement.spacedBy(6.dp)
            ) {
                if (record.fpsAvg >= 0) {
                    StatPill(stringResource(R.string.session_history_avg_fps, record.fpsAvg))
                }
                record.low1?.let {
                    StatPill(stringResource(R.string.session_history_low1, it.roundToInt()))
                }
                if (detailed) {
                    record.low01?.let {
                        StatPill(stringResource(R.string.session_history_low01, it.roundToInt()))
                    }
                }
                if (record.cpuMax >= 0) {
                    StatPill(
                        stringResource(
                            R.string.session_history_temp,
                            String.format(Locale.US, "%.1f", record.cpuMax / 10.0)
                        )
                    )
                }
                record.batDelta?.let {
                    StatPill(
                        stringResource(
                            R.string.session_history_battery,
                            String.format(Locale.US, "%+d%%", it)
                        )
                    )
                }
                if (record.boostSecs > 0) {
                    StatPill(stringResource(R.string.session_history_boost, durationText(record.boostSecs)))
                }
                if (detailed) {
                    record.jank?.let {
                        StatPill(stringResource(R.string.session_history_jank, it))
                    }
                }
            }
        }
    }
}

@Composable
private fun StatPill(text: String) {
    val scheme = MaterialTheme.colorScheme
    Surface(
        shape = RoundedCornerShape(12.dp),
        color = scheme.secondaryContainer,
        contentColor = scheme.onSecondaryContainer
    ) {
        Text(
            text = text,
            style = MaterialTheme.typography.labelMedium,
            modifier = Modifier.padding(horizontal = 9.dp, vertical = 5.dp)
        )
    }
}

private fun relativeTime(epochSecs: Long): String {
    if (epochSecs <= 0) return ""
    val then = epochSecs * 1000
    return DateUtils.getRelativeTimeSpanString(
        then,
        System.currentTimeMillis(),
        DateUtils.MINUTE_IN_MILLIS
    ).toString()
}

private fun durationText(secs: Long): String = when {
    secs >= 3600 -> "%dh %02dm".format(secs / 3600, (secs % 3600) / 60)
    secs >= 60 -> "%dm %02ds".format(secs / 60, secs % 60)
    else -> "${secs}s"
}
