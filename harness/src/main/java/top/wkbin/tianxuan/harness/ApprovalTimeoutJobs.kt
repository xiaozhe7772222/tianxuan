package top.wkbin.tianxuan.harness

import java.util.concurrent.ConcurrentHashMap
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.CoroutineStart
import kotlinx.coroutines.Job
import kotlinx.coroutines.launch

/** 先登记再启动；到期后在会话锁内认领，旧任务不能消费替代它的新定时器。 */
internal class ApprovalTimeoutJobs {
    private val timers = ConcurrentHashMap<String, Job>()
    fun cancel(id: String) { timers.remove(id)?.cancel() }
    fun schedule(scope: CoroutineScope, id: String, block: suspend (claim: () -> Boolean) -> Unit) {
        val job = scope.launch(start = CoroutineStart.LAZY) {
            val self = requireNotNull(coroutineContext[Job])
            block { self.isActive && timers.remove(id, self) }
        }
        timers.put(id, job)?.cancel()
        job.invokeOnCompletion { timers.remove(id, job) }
        job.start()
    }
}
