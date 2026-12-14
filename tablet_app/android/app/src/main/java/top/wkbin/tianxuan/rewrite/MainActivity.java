package top.wkbin.tianxuan.rewrite;

import io.flutter.embedding.android.FlutterActivity;
import io.flutter.embedding.engine.FlutterEngine;
import io.flutter.plugin.common.MethodChannel;

public final class MainActivity extends FlutterActivity {
    @Override
    public void configureFlutterEngine(FlutterEngine engine) {
        super.configureFlutterEngine(engine);
        new MethodChannel(
                engine.getDartExecutor().getBinaryMessenger(),
                "top.wkbin.tianxuan.rewrite/workspace"
        ).setMethodCallHandler((call, result) -> {
            if ("appFilesDirectory".equals(call.method)) {
                result.success(getFilesDir().getAbsolutePath());
            } else {
                result.notImplemented();
            }
        });
    }
}
