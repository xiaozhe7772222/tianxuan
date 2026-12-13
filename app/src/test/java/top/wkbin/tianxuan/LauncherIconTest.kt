package top.wkbin.tianxuan

import android.app.Application
import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.Color
import android.graphics.drawable.AdaptiveIconDrawable
import android.graphics.drawable.Drawable
import android.os.Build
import androidx.test.core.app.ApplicationProvider
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode

@RunWith(RobolectricTestRunner::class)
@Config(sdk = [29, 35], application = Application::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
class LauncherIconTest {
    @Test
    fun launcherResolvesTheUnclippedSeal() {
        val app = ApplicationProvider.getApplicationContext<Application>()
        val pm = app.packageManager
        val launch = requireNotNull(pm.getLaunchIntentForPackage(app.packageName))
        val info = requireNotNull(launch.resolveActivityInfo(pm, 0))
        assertEquals(app.applicationInfo.icon, info.iconResource)
        assertEquals("tianxuan_launcher", app.resources.getResourceEntryName(info.iconResource))

        // Read the packaged resource: Robolectric's getApplicationIcon can return a placeholder.
        val icon = app.getDrawable(info.iconResource) as AdaptiveIconDrawable
        checkSeal(icon.foreground)
        if (Build.VERSION.SDK_INT >= 33) checkSeal(requireNotNull(icon.monochrome))
    }

    private fun checkSeal(layer: Drawable) {
        // 108 dp at 2 px/dp. Ignore fringe pixels from antialiasing at the 66 dp safe circle.
        val bitmap = Bitmap.createBitmap(216, 216, Bitmap.Config.ARGB_8888)
        layer.setBounds(0, 0, bitmap.width, bitmap.height)
        layer.draw(Canvas(bitmap))
        var visible = 0
        for (y in 0 until bitmap.height) for (x in 0 until bitmap.width) {
            if (Color.alpha(bitmap.getPixel(x, y)) < 128) continue
            visible++
            val dx = x + 0.5 - 108
            val dy = y + 0.5 - 108
            assertTrue("Mark outside the adaptive safe circle", dx * dx + dy * dy <= 66 * 66)
        }
        assertTrue("Missing or undersized launcher mark", visible > 1_000)
    }
}
