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
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.History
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
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import java.util.Locale
import kotlin.math.roundToInt
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.withContext
import zx.azenith.R
import zx.azenith.ui.util.SessionHistoryStore
import zx.azenith.ui.util.SessionRecord

private const val VISIBLE_HISTORY = 10

/**
 * Rolling "Recent sessions" card for the expanded Game Space home wall.
 *
 * The daemon appends one record when a game closes; the list is re-read while
 * the card is visible so a session from just now shows up without leaving Game
 * Space. It is intentionally read-only apart from the explicit clear action.
 */
@Composable
internal fun SessionHistorySection(modifier: Modifier = Modifier) {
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
                Text(
                    text = stringResource(R.string.session_history_more, records.size - VISIBLE_HISTORY),
                    style = MaterialTheme.typography.labelMedium,
                    color = scheme.onSurfaceVariant,
                    modifier = Modifier.padding(start = 4.dp, bottom = 4.dp)
                )
            }
        }
    }

    if (confirmClear) {
        AlertDialog(
            onDismissRequest = { confirmClear = false },
            title = { Text(stringResource(R.string.session_history_clear_title)) },
            text = { Text(stringResource(R.string.session_history_clear_desc)) },
            confirmButton = {
                TextButton(
                    onClick = {
                        confirmClear = false
                        records = emptyList()
                        Thread {
                            SessionHistoryStore.clear()
                        }.start()
                    }
                ) {
                    Text(stringResource(R.string.session_history_clear))
                }
            },
            dismissButton = {
                TextButton(onClick = { confirmClear = false }) {
                    Text(stringResource(R.string.dialog_cancel))
                }
            }
        )
    }
}

@Composable
private fun SessionHistoryCard(record: SessionRecord) {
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
                        text = relativeTime(record.ended),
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
