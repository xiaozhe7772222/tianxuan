package top.wkbin.tianxuan.ui.navigation

import org.junit.Assert.assertEquals
import org.junit.Test
import top.wkbin.tianxuan.ui.components.MainDestination

class HomeStarGateNavigatorTest {
    @Test fun sevenGatesReachExistingDestinations() {
        val events = mutableListOf<Any>()
        val open = homeStarGateNavigator({ events.add(it) }, { events.add(it) })
        listOf("agent", "workspace", "terminal", "workflow", "git", "browser", "settings").forEach(open)
        assertEquals(
            listOf(
                MainDestination.Agent,
                MainDestination.Workspace,
                TerminalDestination(),
                WorkflowDestination(),
                GitProjectChooserDestination,
                BrowserDestination,
                MainDestination.Settings,
            ),
            events,
        )
    }

    @Test fun unknownGateDoesNotChangeTheCurrentScreen() {
        val events = mutableListOf<Any>()
        val open = homeStarGateNavigator({ events.add(it) }, { events.add(it) })
        open("")
        open("other")
        assertEquals(emptyList<Any>(), events)
    }
}
