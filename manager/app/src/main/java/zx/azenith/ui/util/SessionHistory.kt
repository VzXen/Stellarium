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

package zx.azenith.ui.util

import com.topjohnwu.superuser.io.SuFile
import java.io.File
import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.json.Json

/**
 * One completed game session written by the daemon's in-memory summary
 * sampler. Values that could not be read are negative/null and are omitted by
 * the UI instead of being rendered as bogus numbers.
 */
@Serializable
data class SessionRecord(
    val pkg: String = "",
    val label: String = "",
    val started: Long = 0,
    val ended: Long = 0,
    val duration: Long = 0,
    val profile: String = "",
    @SerialName("fps_avg") val fpsAvg: Int = -1,
    @SerialName("fps_min") val fpsMin: Int = -1,
    val low1: Double? = null,
    val low01: Double? = null,
    val jank: Long? = null,
    @SerialName("cpu_max") val cpuMax: Int = -1,
    @SerialName("bat_start") val batStart: Int? = null,
    @SerialName("bat_end") val batEnd: Int? = null,
    @SerialName("bat_delta") val batDelta: Int? = null,
    @SerialName("boost_secs") val boostSecs: Long = 0
)

/**
 * Reads the daemon-owned session history. The app mirror is tried first so
 * opening Game Space never forks a root shell; the daemon path is only read
 * through root when the mirror is missing.
 */
object SessionHistoryStore {
    const val MIRROR_PATH = "/data/data/zx.azenith/API/session_history.json"
    const val DAEMON_PATH = "/data/adb/.config/AZenith/API/session_history.json"

    private val json = Json { ignoreUnknownKeys = true }

    fun load(): List<SessionRecord> {
        val raw = readMirror() ?: RootUtils.readRootFile(DAEMON_PATH) ?: return emptyList()
        return runCatching {
            json.decodeFromString<List<SessionRecord>>(raw)
        }.getOrElse { emptyList() }
            .sortedByDescending { it.ended }
    }

    /** Clear both copies so the next game starts a fresh history. */
    fun clear() {
        runCatching {
            RootUtils.writeRootFile(MIRROR_PATH, "[]")
            RootUtils.writeRootFile(DAEMON_PATH, "[]")
            // The daemon owns these files as root; keep the mirror readable so
            // the card can go back to zero-root reads afterwards.
            runCatching { SuFile(MIRROR_PATH).setReadable(true, false) }
            runCatching { SuFile(DAEMON_PATH).setReadable(true, false) }
        }
    }

    private fun readMirror(): String? = try {
        val file = File(MIRROR_PATH)
        if (file.exists()) file.readText().trim().takeIf { it.isNotEmpty() } else null
    } catch (_: Exception) {
        null
    }
}
