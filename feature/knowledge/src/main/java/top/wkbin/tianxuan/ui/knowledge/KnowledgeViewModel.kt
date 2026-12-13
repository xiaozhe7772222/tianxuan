package top.wkbin.tianxuan.ui.knowledge

import android.content.ContentResolver
import android.net.Uri
import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.SharingStarted
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.stateIn
import kotlinx.coroutines.launch
import top.wkbin.tianxuan.core.database.KbDocumentEntity
import top.wkbin.tianxuan.core.datastore.SettingsDataStore
import top.wkbin.tianxuan.harness.knowledge.KnowledgeHit
import top.wkbin.tianxuan.harness.knowledge.KnowledgeManager
import top.wkbin.tianxuan.harness.knowledge.importDocument

class KnowledgeViewModel(
    private val knowledgeManager: KnowledgeManager,
    private val settingsDataStore: SettingsDataStore,
) : ViewModel() {
    private val sharing = SharingStarted.WhileSubscribed(5_000)
    val embeddingModel = settingsDataStore.embeddingModel
        .stateIn(viewModelScope, sharing, SettingsDataStore.DEFAULT_EMBEDDING_MODEL)
    val embeddingEndpointSuffix = settingsDataStore.embeddingEndpointSuffix
        .stateIn(viewModelScope, sharing, SettingsDataStore.DEFAULT_EMBEDDING_ENDPOINT_SUFFIX)

    fun setEmbeddingModel(value: String) {
        viewModelScope.launch { settingsDataStore.setEmbeddingModel(value) }
    }

    fun setEmbeddingEndpointSuffix(value: String) {
        viewModelScope.launch { settingsDataStore.setEmbeddingEndpointSuffix(value) }
    }

    val documents: StateFlow<List<KbDocumentEntity>> =
        knowledgeManager.documents.stateIn(viewModelScope, sharing, emptyList())

    private val _searchQuery = MutableStateFlow("")
    val searchQuery: StateFlow<String> = _searchQuery
    private val _searchResults = MutableStateFlow<List<KnowledgeHit>>(emptyList())
    val searchResults: StateFlow<List<KnowledgeHit>> = _searchResults
    private val _searching = MutableStateFlow(false)
    val searching: StateFlow<Boolean> = _searching
    private val _error = MutableStateFlow<String?>(null)
    val error: StateFlow<String?> = _error
    private val _adding = MutableStateFlow(false)
    val adding: StateFlow<Boolean> = _adding
    private val _reEmbedding = MutableStateFlow<String?>(null)
    val reEmbedding: StateFlow<String?> = _reEmbedding

    fun addDocument(name: String, content: String) = add { knowledgeManager.addDocument(name, content) }

    fun importDocument(resolver: ContentResolver, uri: Uri) = add { knowledgeManager.importDocument(resolver, uri) }

    private fun add(action: suspend () -> String) {
        if (_adding.value) return
        _adding.value = true
        _error.value = null
        viewModelScope.launch {
            try {
                action()
                search(_searchQuery.value)
            } catch (cancel: CancellationException) {
                throw cancel
            } catch (invalid: IllegalArgumentException) {
                _error.value = invalid.message ?: "文档内容不符合要求"
            } catch (_: Exception) {
                _error.value = "无法导入，请检查文件读取权限和可用空间"
            } finally {
                _adding.value = false
            }
        }
    }

    fun removeDocument(docId: String) {
        viewModelScope.launch {
            try {
                knowledgeManager.removeDocument(docId)
                search(_searchQuery.value)
            } catch (cancel: CancellationException) {
                throw cancel
            } catch (_: Exception) {
                _error.value = "删除失败，请重试"
            }
        }
    }

    fun reEmbed(docId: String) {
        if (_reEmbedding.value != null) return
        _reEmbedding.value = docId
        viewModelScope.launch {
            try {
                knowledgeManager.reEmbed(docId)
            } catch (cancel: CancellationException) {
                throw cancel
            } catch (_: Exception) {
                _error.value = "向量生成失败。仍可本地检索，请检查嵌入模型和端点。"
            } finally {
                _reEmbedding.value = null
            }
        }
    }

    private var searchJob: Job? = null

    fun search(query: String, semantic: Boolean = false) {
        searchJob?.cancel()
        _searchQuery.value = query
        _searchResults.value = emptyList()
        _searching.value = query.isNotBlank()
        if (query.isBlank()) return
        searchJob = viewModelScope.launch {
            try {
                if (!semantic) delay(250)
                _searchResults.value = if (semantic) knowledgeManager.searchSemantic(query) else knowledgeManager.search(query)
            } catch (cancel: CancellationException) {
                throw cancel
            } catch (_: Exception) {
                _error.value = "检索失败，请重试"
            } finally {
                if (searchJob == coroutineContext[Job]) _searching.value = false
            }
        }
    }

    fun clearError() {
        _error.value = null
    }
}
