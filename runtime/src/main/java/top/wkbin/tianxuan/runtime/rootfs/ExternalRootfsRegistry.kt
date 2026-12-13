package top.wkbin.tianxuan.runtime.rootfs

import android.content.Context
import java.io.File

/** Records a user-authorized rootfs path owned by another local Linux environment. */
class ExternalRootfsRegistry(context: Context) {
    private val preferences = context.getSharedPreferences(PREFERENCES, Context.MODE_PRIVATE)

    fun path(distroId: String): File? = preferences.getString(key(distroId), null)
        ?.takeIf(String::isNotBlank)
        ?.let(::File)

    fun register(distroId: String, path: File) {
        val id = distroId.lowercase().trim()
        require(id.matches(Regex("[a-z0-9][a-z0-9_-]{0,31}"))) { "Linux 发行版 ID 无效" }
        require(path.isAbsolute) { "外部 RootFS 路径必须是绝对路径" }
        preferences.edit().putString(key(id), path.toPath().normalize().toFile().path).commit()
        check(path(id) != null) { "无法保存外部 RootFS 登记" }
    }

    fun unregister(distroId: String) {
        preferences.edit().remove(key(distroId)).commit()
    }

    fun isRegistered(distroId: String): Boolean = path(distroId) != null

    private fun key(distroId: String) = PREFIX + distroId.lowercase().trim()

    private companion object {
        const val PREFERENCES = "external_rootfs"
        const val PREFIX = "path."
    }
}
