package top.wkbin.tianxuan.review.picker;

import static top.wkbin.tianxuan.review.picker.SelectionChannel.*;
import io.flutter.plugin.common.BinaryMessenger;
import io.flutter.plugin.common.MethodCall;
import io.flutter.plugin.common.StandardMethodCodec;
import java.io.ByteArrayInputStream;
import java.io.DataInputStream;
import java.io.DataOutputStream;
import java.io.IOException;
import java.io.UncheckedIOException;
import java.nio.ByteBuffer;
import java.nio.charset.StandardCharsets;
import java.util.Arrays;
import java.util.concurrent.ArrayBlockingQueue;
import java.util.concurrent.TimeUnit;

/**
 * Test-only, deterministic pipe peer. No Android runtime, command dispatcher,
 * arbitrary inputs, file access or network. Every call must match the next
 * step of one fixed script. The real SelectionChannel handles the actual bytes.
 */
public final class PickerLoopback implements BinaryMessenger, SelectionChannel.Host, AutoCloseable {
    private static final StandardMethodCodec CODEC = StandardMethodCodec.INSTANCE;
    private static final Thread MAIN = Thread.currentThread();
    private static final DataInputStream INPUT = new DataInputStream(System.in);
    private static final DataOutputStream OUTPUT = new DataOutputStream(System.out);
    private static int sent, replied;
    private final ArrayBlockingQueue<Runnable> posted = new ArrayBlockingQueue<>(1);
    private final int epoch;
    private final SelectionChannel channel;
    private BinaryMessageHandler handler;
    private Runnable confirm, timeout;
    private int code;

    private PickerLoopback(int epoch) {
        this.epoch = epoch;
        channel = new SelectionChannel(this, this);
    }

    private static void check(boolean condition) {
        if (!condition) throw new AssertionError("Unexpected loopback state");
    }

    private static void mainThread() { check(Thread.currentThread() == MAIN); }

    @Override public void setMessageHandler(String name, BinaryMessageHandler next) {
        mainThread();
        check(NAME.equals(name) && (handler == null) != (next == null));
        handler = next;
    }
    @Override public void send(String name, ByteBuffer data) { throw new AssertionError(); }
    @Override public void send(String name, ByteBuffer data, BinaryReply reply) { throw new AssertionError(); }
    @Override public boolean live() { mainThread(); return handler != null; }
    @Override public void confirm(Runnable accept, Runnable decline) {
        mainThread();
        check(confirm == null && timeout != null);
        confirm = accept;
    }
    @Override public void dismiss() { mainThread(); confirm = null; }
    @Override public void launch(int request) {
        mainThread();
        check(confirm == null && request > code && timeout != null);
        code = request;
    }
    @Override public void post(Runnable callback) {
        check(Thread.currentThread() != MAIN);
        posted.add(callback);
    }
    @Override public void arm(Runnable task) { mainThread(); check(timeout == null); timeout = task; }
    @Override public void disarm(Runnable task) { mainThread(); check(timeout == task); timeout = null; }

    @Override public void close() {
        channel.close();
        check(handler == null && confirm == null && timeout == null && posted.isEmpty() && sent == replied);
    }

    private static void emit(int tag, byte[] body) {
        mainThread();
        check(tag >= 0 && tag <= 28 && (tag == 0) == (body.length == 0) && body.length <= MAX + 15);
        try {
            OUTPUT.writeByte(tag);
            OUTPUT.writeInt(body.length);
            OUTPUT.write(body);
            OUTPUT.flush();
        } catch (IOException bad) {
            throw new UncheckedIOException(bad);
        }
    }

    private static final class Reply implements BinaryReply {
        final int tag = ++sent;
        boolean done;
        @Override public void reply(ByteBuffer frame) {
            mainThread();
            check(!done && frame != null && frame.position() > 0 && frame.position() <= MAX + 15);
            done = true;
            replied++;
            byte[] data = new byte[frame.position()];
            frame.duplicate().flip().get(data);
            emit(tag, data);
        }
    }

    private Reply call(String method, int request) throws IOException {
        int length = INPUT.readUnsignedByte();
        check(sent < 28 && length > 0 && length <= 64);
        byte[] raw = new byte[length];
        INPUT.readFully(raw);
        byte[] ticket = request == 0 ? null :
                ByteBuffer.allocate(7).put((byte) 1).putInt(epoch).putShort((short) request).array();
        ByteBuffer expected = CODEC.encodeMethodCall(new MethodCall(method, ticket));
        check(expected.flip().equals(ByteBuffer.wrap(raw)));
        Reply reply = new Reply();
        handler.onMessage(ByteBuffer.wrap(raw), reply);
        return reply;
    }

    private Reply start(int request) throws IOException {
        int old = code;
        check(call(BINDING, 0).done && code == old && confirm == null && timeout == null);
        Reply result = call(READ, request);
        check(!result.done && confirm != null && code == old);
        confirm.run(); // Simulated explicit confirmation, never a real Activity.
        check(confirm == null && code > old && !result.done);
        return result;
    }

    private static final class Bytes extends ByteArrayInputStream implements Source {
        long length = -1;
        boolean failClose;
        int opens, closes, reads, lastAsk;

        Bytes(byte[] body) { super(body); }
        Bytes(String text) { this(text.getBytes(StandardCharsets.UTF_8)); }
        Bytes(int count) { super(new byte[count]); Arrays.fill(buf, (byte) 'a'); }

        @Override public Opened open() {
            check(Thread.currentThread() != MAIN && ++opens == 1);
            return new Opened(this, length);
        }
        @Override public synchronized int read(byte[] b, int off, int count) {
            check(Thread.currentThread() != MAIN && count > 0 && count <= 65536 && closes == 0);
            reads++;
            lastAsk = count;
            return super.read(b, off, count);
        }
        @Override public void close() throws IOException {
            check(Thread.currentThread() != MAIN && ++closes == 1);
            super.close();
            if (failClose) throw new IOException("synthetic close failure");
        }
        @Override public void cancel() { throw new AssertionError("Already completed"); }
        void boundary(int count) { check(pos == count && lastAsk == 1 && reads == 65); }
    }

    private Runnable queue(Reply reply, Bytes bytes) throws Exception {
        check(channel.onResult(code, -1, bytes));
        check(!channel.onResult(code, -1, bytes));
        Runnable deliver = posted.poll(5, TimeUnit.SECONDS);
        check(deliver != null && !reply.done && bytes.opens == 1 && bytes.closes == 1);
        return deliver;
    }

    private void deliver(Reply reply, Bytes bytes) throws Exception {
        queue(reply, bytes).run();
        check(reply.done && timeout == null);
    }

    private void firstBinding() throws Exception {
        Reply first = start(1);
        int oldCode = code;
        Runnable late = queue(first, new Bytes("obsolete"));
        emit(0, new byte[0]); // Test barrier only: result is queued but not delivered.
        check(call(CANCEL, 1).done && first.done && timeout == null);
        Reply fresh = start(2);
        late.run();
        Bytes never = new Bytes("wrong activity result");
        check(!channel.onResult(oldCode, -1, never) && never.opens == 0 && !fresh.done);
        deliver(fresh, new Bytes("\uFEFF甲🙂\r\n"));
        deliver(start(3), new Bytes("already sent"));
        check(call(CANCEL, 3).done); // Sent but held on the Dart side: false ACK.

        Reply systemCancel = start(4);
        check(channel.onResult(code, 0, never) && systemCancel.done && never.opens == 0);
        Reply scope = start(5);
        check(channel.onResult(code, -1, null) && scope.done);
        Bytes over = new Bytes(MAX + 1);
        deliver(start(6), over);
        over.boundary(MAX + 1);
        deliver(start(7), new Bytes(new byte[]{-19, -96, -128}));
        Bytes changed = new Bytes("ab");
        changed.length = 1;
        deliver(start(8), changed);
        Bytes broken = new Bytes("no body on close failure");
        broken.failClose = true;
        deliver(start(9), broken);
        Bytes exact = new Bytes(MAX);
        deliver(start(10), exact);
        exact.boundary(MAX);

        Reply lost = start(11);
        close();
        check(lost.done);
    }

    public static void main(String[] args) throws Exception {
        check(args.length == 0);
        int oldCode;
        try (PickerLoopback first = new PickerLoopback(1)) {
            first.firstBinding();
            oldCode = first.code;
        }
        try (PickerLoopback next = new PickerLoopback(2)) {
            Reply fresh = next.start(1);
            Bytes old = new Bytes("old binding");
            check(next.code != oldCode && !next.channel.onResult(oldCode, -1, old) && old.opens == 0);
            next.deliver(fresh, new Bytes(""));
            next.deliver(next.start(2), new Bytes("next"));
        }
        check(sent == 28 && replied == 28 && INPUT.read() == -1);
    }
}
