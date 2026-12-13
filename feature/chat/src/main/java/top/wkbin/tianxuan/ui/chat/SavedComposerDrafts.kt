// SPDX-License-Identifier: GPL-3.0
// TianXuan, 2026-12-13; bounded text state inspired by TaiXu v1.18.0 ComposerDraftTextState.
package top.wkbin.tianxuan.ui.chat

import android.os.Bundle
import androidx.lifecycle.SavedStateHandle

internal class SavedComposerDrafts(private val handle: SavedStateHandle) {
    fun restore(): DraftSnapshot {
        val legacy = handle.remove<Any>("chat_input_draft") as? String
        val bundle = handle.get<Any>(KEY) as? Bundle
            ?: return DraftSnapshot(texts = legacy?.let { mapOf("" to it) }.orEmpty())
        return runCatching {
            val owner = bundle.getString("owner").orEmpty()
            val ids: List<*> = bundle.getStringArrayList("ids").orEmpty()
            val texts: List<*> = bundle.getStringArrayList("texts").orEmpty()
            DraftSnapshot(owner, ids.zip(texts).mapNotNull { (id, text) ->
                if (id is String && text is String) id to text else null
            }.toMap())
        }.getOrDefault(DraftSnapshot())
    }

    fun save(snapshot: DraftSnapshot) {
        handle[KEY] = Bundle().apply {
            putString("owner", snapshot.selected)
            putStringArrayList("ids", ArrayList(snapshot.texts.keys))
            putStringArrayList("texts", ArrayList(snapshot.texts.values))
        }
    }

    companion object {
        const val KEY = "chat_session_drafts_v1"
    }
}
