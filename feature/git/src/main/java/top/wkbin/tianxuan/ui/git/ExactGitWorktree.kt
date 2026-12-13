package top.wkbin.tianxuan.ui.git

import java.io.File
import org.eclipse.jgit.api.Git

/** The chooser grants this project, never an enclosing repository or an unrelated worktree. */
internal fun openExactGitWorktree(path: String): Git {
    val project = File(path).canonicalFile
    if (!project.isDirectory || !File(project, ".git").exists()) throw GitNotARepoException()
    val git = Git.open(project)
    if (git.repository.isBare || git.repository.workTree.canonicalFile != project) {
        git.close()
        throw GitNotARepoException()
    }
    return git
}
