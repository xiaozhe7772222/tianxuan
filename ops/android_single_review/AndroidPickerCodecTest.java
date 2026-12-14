// Offline test only. android.jar supplies inlined SDK constants, not an Activity.
import android.app.Activity;
import android.content.ContentResolver;
import android.content.Intent;
import android.provider.DocumentsContract;
import android.provider.OpenableColumns;
import io.flutter.plugin.common.MethodCall;
import io.flutter.plugin.common.StandardMethodCodec;
import java.nio.ByteBuffer;
import java.nio.ByteOrder;
import java.nio.charset.StandardCharsets;
import java.util.Arrays;
import java.util.HexFormat;

public final class AndroidPickerCodecTest {
    private static final StandardMethodCodec CODEC = StandardMethodCodec.INSTANCE;
    private static final String METHOD = "selectedText.read.v1";

    private static void check(boolean condition) {
        if (!condition) throw new AssertionError("Android picker contract mismatch");
    }

    private static byte[] bytes(ByteBuffer buffer) {
        byte[] data = new byte[buffer.position()];
        buffer.flip().get(data);
        return data;
    }

    // A single line is a complete lossless vector: the hex prefix followed
    // by exactly 'repeat' synthetic ASCII a bytes. Verify every omitted byte.
    private static void emit(String name, byte[] data, int repeat) {
        int end = data.length - repeat;
        for (int i = end; i < data.length; i++) check(data[i] == 0x61);
        System.out.printf("%s %s %d%n", name, HexFormat.of().formatHex(data, 0, end), repeat);
    }

    private static void reply(String name, int status, byte[] data, int repeat) {
        byte[] payload = ByteBuffer.allocate(8 + data.length)
            .put((byte) 1).putInt(0x01020304).putShort((short) 0x1234)
            .put((byte) status).put(data).array();
        byte[] wire = bytes(CODEC.encodeSuccessEnvelope(payload));
        check(Arrays.equals(payload, (byte[]) CODEC.decodeEnvelope(ByteBuffer.wrap(wire))));
        emit(name, wire, repeat);
    }

    public static void main(String[] args) {
        check(args.length == 0 && ByteOrder.nativeOrder() == ByteOrder.LITTLE_ENDIAN);
        check("android.intent.action.GET_CONTENT".equals(Intent.ACTION_GET_CONTENT));
        check("android.intent.category.OPENABLE".equals(Intent.CATEGORY_OPENABLE));
        check("android.intent.extra.LOCAL_ONLY".equals(Intent.EXTRA_LOCAL_ONLY));
        check("android.intent.extra.ALLOW_MULTIPLE".equals(Intent.EXTRA_ALLOW_MULTIPLE));
        check("android.intent.extra.STREAM".equals(Intent.EXTRA_STREAM));
        check("content".equals(ContentResolver.SCHEME_CONTENT));
        check("vnd.android.document/directory".equals(DocumentsContract.Document.MIME_TYPE_DIR));
        check("_size".equals(OpenableColumns.SIZE));
        check(Activity.RESULT_OK == -1 && Activity.RESULT_CANCELED == 0);
        check(Intent.FLAG_GRANT_READ_URI_PERMISSION == 1);
        check(Intent.FLAG_GRANT_WRITE_URI_PERMISSION == 2);
        check(Intent.FLAG_GRANT_PERSISTABLE_URI_PERMISSION == 64);
        check(Intent.FLAG_GRANT_PREFIX_URI_PERMISSION == 128);
        byte[] ticket = {1, 1, 2, 3, 4, 0x12, 0x34};
        byte[] request = bytes(CODEC.encodeMethodCall(new MethodCall(METHOD, ticket)));
        MethodCall decoded = CODEC.decodeMethodCall(ByteBuffer.wrap(request));
        check(decoded.method.equals(METHOD) && Arrays.equals(ticket, (byte[]) decoded.arguments));
        emit("request", request, 0);
        for (int code = 0; code <= 6; code++) reply("status" + code, code, new byte[0], 0);
        reply("utf8", 0, "\uFEFF甲🙂\r\n".getBytes(StandardCharsets.UTF_8), 0);
        for (int length : new int[] {245, 246, 65527, 65528, 4194304}) {
            byte[] fill = new byte[length];
            Arrays.fill(fill, (byte) 0x61);
            reply("fill" + length, 0, fill, length);
        }
    }
}
