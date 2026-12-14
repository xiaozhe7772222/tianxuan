package top.wkbin.tianxuan.review.picker;

import android.app.Activity;
import android.app.AlertDialog;
import android.content.ContentResolver;
import android.content.Context;
import android.content.Intent;
import android.content.pm.PackageManager;
import android.content.pm.ProviderInfo;
import android.database.Cursor;
import android.net.Uri;
import android.os.Bundle;
import android.os.CancellationSignal;
import android.os.Handler;
import android.os.Looper;
import android.os.ParcelFileDescriptor;
import android.os.Process;
import android.provider.DocumentsContract;
import android.provider.DocumentsContract.Document;
import android.provider.OpenableColumns;
import io.flutter.embedding.engine.plugins.FlutterPlugin;
import io.flutter.embedding.engine.plugins.activity.ActivityAware;
import io.flutter.embedding.engine.plugins.activity.ActivityPluginBinding;
import io.flutter.plugin.common.BinaryMessenger;
import io.flutter.plugin.common.PluginRegistry.ActivityResultListener;
import java.io.IOException;
import java.util.List;

/**
 * Compile-only Android review adapter. NOT registered in the preview.
 * A future host must independently approve a local provider before construction.
 * Neither provider identity nor URI can be supplied by the Flutter method.
 */
public final class AndroidSelectionPlugin implements FlutterPlugin, ActivityAware {
    private final String authority;
    private final String providerPackage;
    private BinaryMessenger messenger;
    private Attachment attached;

    public AndroidSelectionPlugin(String authority, String providerPackage) {
        if (authority == null || !authority.matches("[A-Za-z0-9][A-Za-z0-9_.-]*") ||
                providerPackage == null || !providerPackage.matches("[A-Za-z0-9_]+(\\.[A-Za-z0-9_]+)+")) {
            throw new IllegalArgumentException("A verified local provider pin is required");
        }
        this.authority = authority;
        this.providerPackage = providerPackage;
    }

    @Override public void onAttachedToEngine(FlutterPluginBinding engine) {
        messenger = engine.getBinaryMessenger();
    }

    @Override public void onDetachedFromEngine(FlutterPluginBinding engine) {
        onDetachedFromActivity();
        messenger = null;
    }

    @Override public void onAttachedToActivity(ActivityPluginBinding binding) {
        onDetachedFromActivity();
        if (messenger == null) throw new IllegalStateException("No engine");
        attached = new Attachment(binding, messenger, authority, providerPackage);
    }

    @Override public void onDetachedFromActivity() {
        Attachment old = attached;
        attached = null;
        if (old != null) old.close();
    }

    @Override public void onDetachedFromActivityForConfigChanges() { onDetachedFromActivity(); }
    @Override public void onReattachedToActivityForConfigChanges(ActivityPluginBinding binding) {
        onAttachedToActivity(binding);
    }

    // Shared with the no-Android JVM tests. These methods consume observations;
    // only the Android caller below performs the actual permission checks.
    static final class Gate {
        static boolean grant(int flags, boolean clip, boolean stream) {
            return flags == Intent.FLAG_GRANT_READ_URI_PERMISSION && !clip && !stream;
        }

        static boolean document(String pin, String scheme, String authority, String user,
                                int port, String query, String fragment, List<String> path) {
            return ContentResolver.SCHEME_CONTENT.equals(scheme) && pin.equals(authority) &&
                    user == null && port == -1 && query == null && fragment == null &&
                    path.size() == 2 && "document".equals(path.get(0)) && !path.get(1).isEmpty() &&
                    !".".equals(path.get(1)) && !"..".equals(path.get(1));
        }

        static boolean provider(String pin, String actual, String caller, int signature) {
            return pin.equals(actual) && !pin.equals(caller) &&
                    signature == PackageManager.SIGNATURE_MATCH;
        }

        static boolean metadata(String mime, long flags) {
            return mime != null && mime.matches("text/[A-Za-z0-9][A-Za-z0-9.+_-]*") &&
                    flags >= 0 && (flags & Document.FLAG_VIRTUAL_DOCUMENT) == 0;
        }
    }

    private static final class Attachment implements SelectionChannel.Host, ActivityResultListener {
        private final ActivityPluginBinding binding;
        private final Activity activity;
        private final Handler main = new Handler(Looper.getMainLooper());
        private final String authority;
        private final String providerPackage;
        private final SelectionChannel channel;
        private AlertDialog dialog;
        private boolean closed;

        Attachment(ActivityPluginBinding binding, BinaryMessenger messenger,
                   String authority, String providerPackage) {
            if (Looper.myLooper() != Looper.getMainLooper()) throw new IllegalStateException("Not UI thread");
            this.binding = binding;
            this.activity = binding.getActivity();
            this.authority = authority;
            this.providerPackage = providerPackage;
            channel = new SelectionChannel(messenger, this);
            try { binding.addActivityResultListener(this); }
            catch (RuntimeException failed) {
                closed = true;
                channel.close();
                throw failed;
            }
        }

        @Override public boolean live() {
            return !closed && !activity.isFinishing() && !activity.isDestroyed();
        }

        @Override public void confirm(Runnable accept, Runnable decline) {
            if (!live() || !activity.hasWindowFocus()) { decline.run(); return; }
            dialog = new AlertDialog.Builder(activity)
                    .setTitle("只读打开一个文本文件")
                    .setMessage("只读取这次选择的单个本地文件，最多 4 MiB。不会保存修改或保留访问授权。")
                    .setPositiveButton("选择文件", (d, which) -> accept.run())
                    .setNegativeButton("取消", (d, which) -> decline.run())
                    .setOnCancelListener(d -> decline.run())
                    .create();
            dialog.show();
        }

        @Override public void dismiss() {
            AlertDialog prior = dialog;
            dialog = null;
            if (prior != null) {
                try { prior.dismiss(); } catch (RuntimeException detachedWindow) { /* Already retired. */ }
            }
        }

        @Override public void launch(int code) {
            Intent select = new Intent(Intent.ACTION_GET_CONTENT)
                    .setType("text/*")
                    .addCategory(Intent.CATEGORY_OPENABLE)
                    .putExtra(Intent.EXTRA_ALLOW_MULTIPLE, false)
                    .putExtra(Intent.EXTRA_LOCAL_ONLY, true);
            activity.startActivityForResult(select, code);
        }

        @Override public boolean onActivityResult(int code, int result, Intent data) {
            if (closed) return false;
            // Only the current, correlated RESULT_OK callback can invoke open().
            return channel.onResult(code, result, data == null ? null :
                    new DocumentSource(activity.getApplicationContext(), data, authority, providerPackage));
        }

        @Override public void post(Runnable action) { main.post(action); }
        @Override public void arm(Runnable timeout) {
            if (!main.postDelayed(timeout, 120_000L)) throw new IllegalStateException("No UI loop");
        }
        @Override public void disarm(Runnable timeout) { main.removeCallbacks(timeout); }

        void close() {
            closed = true;
            try { binding.removeActivityResultListener(this); }
            finally { channel.close(); }
        }
    }

    private static final class DocumentSource implements SelectionChannel.Source {
        private final Context context;
        private final Intent result;
        private final String authority;
        private final String providerPackage;
        private final CancellationSignal signal = new CancellationSignal();

        DocumentSource(Context context, Intent result, String authority, String providerPackage) {
            this.context = context;
            this.result = result;
            this.authority = authority;
            this.providerPackage = providerPackage;
        }

        @Override public void cancel() { signal.cancel(); }

        private void requireScope(boolean allowed) throws SelectionChannel.Rejected {
            if (!allowed) throw new SelectionChannel.Rejected(SelectionChannel.SCOPE);
        }

        @SuppressWarnings("deprecation") // minSdk 29: avoid the API 33-only flags overload.
        private void verifyProvider(Uri uri) throws SelectionChannel.Rejected {
            signal.throwIfCanceled();
            PackageManager pm = context.getPackageManager();
            ProviderInfo provider = pm.resolveContentProvider(authority, 0);
            requireScope(provider != null && Gate.provider(providerPackage, provider.packageName,
                    context.getPackageName(), pm.checkSignatures("android", providerPackage)));
            requireScope(context.checkUriPermission(uri, Process.myPid(), Process.myUid(),
                    Intent.FLAG_GRANT_READ_URI_PERMISSION) == PackageManager.PERMISSION_GRANTED);
        }

        @Override public SelectionChannel.Opened open() throws IOException {
            signal.throwIfCanceled();
            requireScope(Gate.grant(result.getFlags(), result.getClipData() != null,
                    result.hasExtra(Intent.EXTRA_STREAM)));
            Uri uri = result.getData();
            requireScope(uri != null && Gate.document(authority, uri.getScheme(), uri.getEncodedAuthority(),
                    uri.getUserInfo(), uri.getPort(), uri.getEncodedQuery(), uri.getEncodedFragment(),
                    uri.getPathSegments()));
            verifyProvider(uri);
            requireScope(!DocumentsContract.isTreeUri(uri) && DocumentsContract.isDocumentUri(context, uri));
            ContentResolver resolver = context.getContentResolver();
            String[] columns = {Document.COLUMN_MIME_TYPE, Document.COLUMN_FLAGS, OpenableColumns.SIZE};
            long length = -1;
            try (Cursor row = resolver.query(uri, columns, (Bundle) null, signal)) {
                requireScope(row != null && row.moveToFirst());
                int mime = row.getColumnIndexOrThrow(Document.COLUMN_MIME_TYPE);
                int flags = row.getColumnIndexOrThrow(Document.COLUMN_FLAGS);
                int size = row.getColumnIndex(OpenableColumns.SIZE);
                requireScope(row.getType(mime) == Cursor.FIELD_TYPE_STRING &&
                        row.getType(flags) == Cursor.FIELD_TYPE_INTEGER &&
                        Gate.metadata(row.getString(mime), row.getLong(flags)));
                if (size >= 0 && !row.isNull(size)) {
                    requireScope(row.getType(size) == Cursor.FIELD_TYPE_INTEGER);
                    length = row.getLong(size);
                    if (length < 0) throw new SelectionChannel.Rejected(SelectionChannel.CHANGED);
                    if (length > SelectionChannel.MAX) throw new SelectionChannel.Rejected(SelectionChannel.LIMIT);
                }
                requireScope(!row.moveToNext());
            }
            verifyProvider(uri);
            signal.throwIfCanceled();
            ParcelFileDescriptor fd = resolver.openFileDescriptor(uri, "r", signal);
            if (fd == null) throw new SelectionChannel.Rejected(SelectionChannel.FAILED);
            try {
                signal.throwIfCanceled();
                long stat = fd.getStatSize();
                if (stat > SelectionChannel.MAX) throw new SelectionChannel.Rejected(SelectionChannel.LIMIT);
                if (stat >= 0 && length >= 0 && stat != length) {
                    throw new SelectionChannel.Rejected(SelectionChannel.CHANGED);
                }
                return new SelectionChannel.Opened(new ParcelFileDescriptor.AutoCloseInputStream(fd),
                        length >= 0 ? length : stat);
            } catch (IOException | RuntimeException failure) {
                fd.close();
                throw failure;
            }
        }
    }
}
