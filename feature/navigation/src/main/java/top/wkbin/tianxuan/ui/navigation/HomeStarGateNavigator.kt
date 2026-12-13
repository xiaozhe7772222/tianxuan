package top.wkbin.tianxuan.ui.navigation

import top.wkbin.tianxuan.ui.components.MainDestination

/** Connect the star chart to existing screens; Git always starts with choosing a project. */
internal fun homeStarGateNavigator(
    navigateMain: (MainDestination) -> Unit,
    pushFromHome: (AppDestination) -> Unit,
): (String) -> Unit = { gate ->
    when (gate) {
        "agent" -> navigateMain(MainDestination.Agent)
        "workspace" -> navigateMain(MainDestination.Workspace)
        "git" -> pushFromHome(GitProjectChooserDestination)
        "terminal" -> pushFromHome(TerminalDestination())
        "workflow" -> pushFromHome(WorkflowDestination())
        "browser" -> pushFromHome(BrowserDestination)
        "settings" -> navigateMain(MainDestination.Settings)
        else -> Unit
    }
}
