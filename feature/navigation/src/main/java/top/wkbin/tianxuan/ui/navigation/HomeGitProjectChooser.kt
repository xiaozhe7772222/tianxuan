package top.wkbin.tianxuan.ui.navigation

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import org.koin.compose.viewmodel.koinViewModel
import top.wkbin.tianxuan.feature.navigation.R
import top.wkbin.tianxuan.ui.components.RuntimeCard
import top.wkbin.tianxuan.ui.components.RuntimeLinearProgressIndicator
import top.wkbin.tianxuan.ui.components.RuntimeFilledTonalButton
import top.wkbin.tianxuan.ui.components.RuntimeTopBar
import top.wkbin.tianxuan.ui.workspace.WorkspaceViewModel

@Composable
internal fun HomeGitProjectChooser(
    onBack: () -> Unit,
    onOpenProject: (String) -> Unit,
    onOpenProjects: () -> Unit,
    viewModel: WorkspaceViewModel = koinViewModel(),
) {
    val projects by viewModel.projectNames.collectAsStateWithLifecycle(initialValue = emptyList())
    val loading by viewModel.loadingProjects.collectAsStateWithLifecycle()
    LaunchedEffect(viewModel) { viewModel.refresh() }

    Scaffold(topBar = {
        RuntimeTopBar(title = stringResource(R.string.navigation_yuheng_title), onBack = onBack)
    }) { padding ->
        LazyColumn(
            modifier = Modifier.fillMaxSize().padding(padding),
            contentPadding = PaddingValues(16.dp),
            verticalArrangement = Arrangement.spacedBy(12.dp),
        ) {
            if (loading && projects.isEmpty()) {
                item { RuntimeLinearProgressIndicator(modifier = Modifier.fillMaxWidth()) }
                return@LazyColumn
            }
            item {
                Text(
                    stringResource(
                        if (projects.isEmpty()) R.string.navigation_yuheng_empty
                        else R.string.navigation_yuheng_choose,
                    ),
                    style = MaterialTheme.typography.bodyMedium,
                )
            }
            if (projects.isEmpty()) {
                item {
                    RuntimeFilledTonalButton(onClick = onOpenProjects) {
                        Text(stringResource(R.string.navigation_yuheng_open_projects))
                    }
                }
            }
            items(projects, key = { it }) { project ->
                RuntimeCard(modifier = Modifier.fillMaxWidth(), onClick = { onOpenProject(project) }) {
                    Text(project, style = MaterialTheme.typography.titleMedium)
                }
            }
        }
    }
}
