package top.wkbin.tianxuan.review.picker;

import static top.wkbin.tianxuan.review.picker.SelectionChannel.*;
import io.flutter.plugin.common.BinaryMessenger;
import io.flutter.plugin.common.MethodCall;
import io.flutter.plugin.common.StandardMethodCodec;
import java.io.IOException;
import java.io.InputStream;
import java.nio.ByteBuffer;
import java.nio.charset.StandardCharsets;
import java.util.Arrays;
import java.util.concurrent.BlockingQueue;
import java.util.concurrent.CountDownLatch;
import java.util.concurrent.LinkedBlockingQueue;
import java.util.concurrent.TimeUnit;
import java.util.concurrent.atomic.AtomicInteger;

/** Run without android.jar. Same channel code as the compile-only plugin. */
public final class SelectionChannelTest {
    private static final StandardMethodCodec CODEC = StandardMethodCodec.INSTANCE;
    private static final Thread MAIN = Thread.currentThread();
    private static int passed;

    private interface Case { void run() throws Exception; }
    private static void check(boolean condition) {
        if (!condition) throw new AssertionError("Review invariant failed");
    }
    private static void test(String title, Case body) throws Exception {
        body.run();
        System.out.println("ok " + ++passed + " " + title);
    }
    private static byte[] utf(String text) { return text.getBytes(StandardCharsets.UTF_8); }
    private static byte[] fill(int size) {
        byte[] data = new byte[size];
        Arrays.fill(data, (byte) 'a');
        return data;
    }
    private static byte[] call(String method, Object value) {
        ByteBuffer output = CODEC.encodeMethodCall(new MethodCall(method, value));
        byte[] data = new byte[output.position()];
        output.flip().get(data);
        return data;
    }
    private static void await(CountDownLatch latch) throws InterruptedException {
        check(latch.await(5, TimeUnit.SECONDS));
    }
    private static void blockUntil(CountDownLatch latch) throws IOException {
        for (;;) {
            try {
                if (latch.await(5, TimeUnit.SECONDS)) return;
                throw new IOException("test timeout");
            } catch (InterruptedException ignored) {
                // Model a provider that only responds to cancellation or close.
            }
        }
    }

    private static final class Reply implements BinaryMessenger.BinaryReply {
        int count;
        Object value;
        @Override public void reply(ByteBuffer frame) {
            check(Thread.currentThread() == MAIN && ++count == 1);
            value = frame == null ? null : CODEC.decodeEnvelope(frame.flip());
        }
        void empty() { check(count == 1 && value == null); }
        void expect(byte[] ticket, int status, byte... data) {
            check(count == 1);
            byte[] expected = ByteBuffer.allocate(8 + data.length)
                    .put(ticket).put((byte) status).put(data).array();
            check(Arrays.equals(expected, (byte[]) value));
        }
    }

    private static final class Rig implements BinaryMessenger, SelectionChannel.Host, AutoCloseable {
        BinaryMessageHandler handler;
        final BlockingQueue<Runnable> posted = new LinkedBlockingQueue<>();
        final SelectionChannel channel = new SelectionChannel(this, this);
        final byte[] id = (byte[]) sendCall(BINDING, null).value;
        Runnable accept, decline, timeout;
        int code, prompts, launches;
        boolean live = true;
        boolean rejectLaunch;

        @Override public void setMessageHandler(String name, BinaryMessageHandler next) {
            check(NAME.equals(name) && Thread.currentThread() == MAIN);
            check(handler == null || next == null);
            handler = next;
        }
        @Override public void send(String name, ByteBuffer frame) { throw new AssertionError(); }
        @Override public void send(String name, ByteBuffer frame, BinaryReply r) { throw new AssertionError(); }
        @Override public boolean live() { return live; }
        @Override public void confirm(Runnable yes, Runnable no) {
            check(Thread.currentThread() == MAIN);
            prompts++;
            accept = yes;
            decline = no;
        }
        @Override public void dismiss() { accept = null; decline = null; }
        @Override public void launch(int request) {
            check(Thread.currentThread() == MAIN);
            if (rejectLaunch) throw new IllegalStateException("must not be exposed");
            code = request;
            launches++;
        }
        @Override public void post(Runnable task) {
            check(Thread.currentThread() != MAIN);
            posted.add(task);
        }
        @Override public void arm(Runnable task) { check(timeout == null); timeout = task; }
        @Override public void disarm(Runnable task) { check(timeout == task); timeout = null; }
        byte[] ticket(int n) { return ByteBuffer.allocate(7).put(id).putShort((short) n).array(); }
        Reply sendCall(String method, Object value) { return raw(call(method, value)); }
        Reply raw(byte[] data) {
            Reply response = new Reply();
            ByteBuffer view = ByteBuffer.allocate(data.length + 3);
            view.position(3).put(data).flip().position(3);
            handler.onMessage(view, response);
            return response;
        }
        Reply choose(int number) {
            Reply r = sendCall(READ, ticket(number));
            check(r.count == 0 && accept != null);
            accept.run();
            return r;
        }
        Runnable receive() throws Exception {
            Runnable postedTask = posted.poll(5, TimeUnit.SECONDS);
            check(postedTask != null);
            return postedTask;
        }
        @Override public void close() {
            channel.close();
            check(handler == null && timeout == null && posted.isEmpty());
        }
    }

    private static class Bytes extends InputStream implements SelectionChannel.Source {
        final byte[] data;
        long length = -1;
        int at, reads, lastAsk;
        final AtomicInteger opens = new AtomicInteger();
        final AtomicInteger closes = new AtomicInteger();
        final AtomicInteger cancels = new AtomicInteger();
        final CountDownLatch closed = new CountDownLatch(1);
        final CountDownLatch cancelled = new CountDownLatch(1);
        volatile Thread worker, closer;
        Bytes(byte[] data) { this.data = data; }
        @Override public Opened open() throws IOException {
            check(Thread.currentThread() != MAIN && opens.incrementAndGet() == 1);
            worker = Thread.currentThread();
            return new Opened(this, length);
        }
        @Override public int read() { throw new AssertionError("Use bounded block reads"); }
        @Override public int read(byte[] out, int off, int count) throws IOException {
            check(Thread.currentThread() != MAIN && count > 0 && count <= 65536);
            reads++;
            lastAsk = count;
            if (at == data.length) return -1;
            int size = Math.min(data.length - at, count);
            System.arraycopy(data, at, out, off, size);
            at += size;
            return size;
        }
        @Override public void close() throws IOException {
            check(Thread.currentThread() != MAIN && closes.incrementAndGet() == 1);
            closed.countDown();
        }
        @Override public void cancel() {
            check(Thread.currentThread() != MAIN && cancels.incrementAndGet() == 1);
            closer = Thread.currentThread();
            cancelled.countDown();
        }
        void drained() throws Exception {
            await(closed);
            await(cancelled);
            worker.join(5000);
            closer.join(5000);
            check(!worker.isAlive() && !closer.isAlive());
            check(closes.get() == 1 && cancels.get() == 1);
        }
    }

    private static void readCase(Bytes source, int status) throws Exception {
        try (Rig rig = new Rig()) {
            Reply reply = rig.choose(1);
            check(rig.channel.onResult(rig.code, -1, source));
            check(!rig.channel.onResult(rig.code, -1, source));
            Runnable done = rig.receive();
            check(source.closes.get() == 1 && reply.count == 0);
            done.run();
            reply.expect(rig.ticket(1), status, status == TEXT ? source.data : new byte[0]);
            check(rig.timeout == null && source.opens.get() == 1 && source.cancels.get() == 0);
        }
    }

    public static void main(String[] args) throws Exception {
        check(args.length == 0);
        test("native grant policy accepts only single read, no clip/stream/extra grants", () -> {
            check(AndroidSelectionPlugin.Gate.grant(1, false, false));
            for (int flags : new int[]{0, 2, 3, 5, 65, 129, -1}) {
                check(!AndroidSelectionPlugin.Gate.grant(flags, false, false));
            }
            check(!AndroidSelectionPlugin.Gate.grant(1, true, false));
            check(!AndroidSelectionPlugin.Gate.grant(1, false, true));
        });
        test("native URI policy requires the exact authority and one document", () -> {
            String pin = "test.invalid";
            java.util.List<String> path = Arrays.asList("document", "one");
            check(AndroidSelectionPlugin.Gate.document(pin, "content", pin, null, -1, null, null, path));
            check(!AndroidSelectionPlugin.Gate.document(pin, "file", pin, null, -1, null, null, path));
            check(!AndroidSelectionPlugin.Gate.document(pin, "content", "other", null, -1, null, null, path));
            check(!AndroidSelectionPlugin.Gate.document(pin, "content", pin, "user", -1, null, null, path));
            check(!AndroidSelectionPlugin.Gate.document(pin, "content", pin, null, 80, null, null, path));
            check(!AndroidSelectionPlugin.Gate.document(pin, "content", pin, null, -1, "q", null, path));
            check(!AndroidSelectionPlugin.Gate.document(pin, "content", pin, null, -1, null, "x", path));
            for (String[] parts : new String[][]{{}, {"tree","one"}, {"document", ""},
                    {"document", "."}, {"document", ".."}, {"document", "one", "children"}}) {
                check(!AndroidSelectionPlugin.Gate.document(pin, "content", pin, null, -1, null, null,
                        Arrays.asList(parts)));
            }
        });
        test("native package pin forbids self, mismatch and unmatched system signature", () -> {
            check(AndroidSelectionPlugin.Gate.provider("local", "local", "self", 0));
            check(!AndroidSelectionPlugin.Gate.provider("local", "other", "self", 0));
            check(!AndroidSelectionPlugin.Gate.provider("local", "local", "local", 0));
            check(!AndroidSelectionPlugin.Gate.provider("local", "local", "self", -3));
        });
        test("native MIME and virtual flags gate rejects unknown, directories and virtual data", () -> {
            check(AndroidSelectionPlugin.Gate.metadata("text/plain", 0));
            check(AndroidSelectionPlugin.Gate.metadata("text/x-rust", 1));
            for (String type : new String[]{null, "text/*", "application/octet-stream",
                    "vnd.android.document/directory", "text/plain; other"}) {
                check(!AndroidSelectionPlugin.Gate.metadata(type, 0));
            }
            check(!AndroidSelectionPlugin.Gate.metadata("text/plain", 512));
            check(!AndroidSelectionPlugin.Gate.metadata("text/plain", -1));
        });
        test("binding and rejected messages never launch or prompt", () -> {
            try (Rig r = new Rig()) {
                check(r.id.length == 5 && r.id[0] == 1);
                r.sendCall("wrong", r.ticket(1)).empty();
                r.sendCall(READ, "not a typed ticket").empty();
                r.sendCall(READ, r.ticket(0)).empty();
                byte[] stale = r.ticket(1);
                stale[4] ^= 1;
                r.sendCall(READ, stale).empty();
                byte[] version = r.ticket(1);
                version[0] = 2;
                r.sendCall(READ, version).empty();
                r.raw(new byte[65]).empty();
                r.raw(new byte[]{12, -1, -1, -1, -1, -1, 0, 0}).empty();
                byte[] normal = call(READ, r.ticket(1));
                r.raw(Arrays.copyOf(normal, normal.length + 1)).empty();
                check(r.launches == 0 && r.prompts == 0);
            }
        });
        test("only explicit confirmation launches; stale click cannot revive", () -> {
            try (Rig r = new Rig()) {
                Reply reply = r.sendCall(READ, r.ticket(1));
                check(r.prompts == 1 && r.launches == 0);
                check(!r.channel.onResult(0, -1, new Bytes(utf("late"))));
                Runnable old = r.accept;
                r.decline.run();
                reply.expect(r.ticket(1), CANCELLED);
                old.run();
                r.sendCall(READ, r.ticket(1)).empty();
                check(r.launches == 0);
            }
        });
        test("overlap, stale cancel and wrong callback do not consume a live choice", () -> {
            try (Rig r = new Rig()) {
                Reply first = r.choose(1);
                r.sendCall(READ, r.ticket(2)).expect(r.ticket(2), FAILED);
                check(Boolean.FALSE.equals(r.sendCall(CANCEL, r.ticket(2)).value));
                Bytes unused = new Bytes(utf("no"));
                check(!r.channel.onResult(r.code + 1, -1, unused));
                check(r.channel.onResult(r.code, 0, unused));
                first.expect(r.ticket(1), CANCELLED);
                check(unused.opens.get() == 0 && r.launches == 1);
            }
        });
        test("user cancellation leaves late result unopened", () -> {
            try (Rig r = new Rig()) {
                Reply first = r.choose(1);
                int old = r.code;
                check(Boolean.TRUE.equals(r.sendCall(CANCEL, r.ticket(1)).value));
                first.expect(r.ticket(1), CANCELLED);
                Reply next = r.choose(2);
                Bytes stale = new Bytes(utf("no"));
                check(r.code != old && !r.channel.onResult(old, -1, stale));
                check(stale.opens.get() == 0);
                check(r.channel.onResult(r.code, -1, null));
                next.expect(r.ticket(2), SCOPE);
            }
        });
        test("detach, timeout and new binding all disallow old results", () -> {
            try (Rig old = new Rig()) {
                Reply first = old.choose(1);
                old.close();
                first.expect(old.ticket(1), CANCELLED);
                try (Rig next = new Rig()) {
                    check(!Arrays.equals(old.id, next.id));
                    next.sendCall(READ, old.ticket(1)).empty();
                    Reply second = next.choose(1);
                    check(!next.channel.onResult(old.code, -1, new Bytes(utf("no"))));
                    next.timeout.run();
                    second.expect(next.ticket(1), CANCELLED);
                }
            }
        });
        test("native launch failure and inactive owner return fixed status only", () -> {
            try (Rig r = new Rig()) {
                r.rejectLaunch = true;
                r.choose(1).expect(r.ticket(1), FAILED);
                r.live = false;
                r.sendCall(READ, r.ticket(2)).expect(r.ticket(2), FAILED);
            }
        });
        test("BOM, CRLF, supplementary UTF-8 preserved", () ->
                readCase(new Bytes(utf("\uFEFF甲🙂\r\n")), TEXT));
        test("empty input succeeds", () -> readCase(new Bytes(new byte[0]), TEXT));
        test("4 MiB exactly still checks EOF with one byte", () -> {
            Bytes src = new Bytes(fill(MAX));
            readCase(src, TEXT);
            check(src.at == MAX && src.lastAsk == 1 && src.reads == 65);
        });
        test("growth stops at 4 MiB plus one", () -> {
            Bytes src = new Bytes(fill(MAX + 30));
            readCase(src, LIMIT);
            check(src.at == MAX + 1 && src.lastAsk == 1 && src.reads == 65);
        });
        test("invalid or oversized declared lengths close without reading", () -> {
            for (long n : new long[]{-2, MAX + 1L}) {
                Bytes src = new Bytes(utf("ignore"));
                src.length = n;
                readCase(src, n < 0 ? CHANGED : LIMIT);
                check(src.reads == 0);
            }
        });
        test("incorrect announced size rejects both growth and truncation", () -> {
            for (long n : new long[]{1, 3}) {
                Bytes src = new Bytes(utf("aa"));
                src.length = n;
                readCase(src, CHANGED);
            }
        });
        test("NUL, truncated, overlong and surrogate encodings fail closed", () -> {
            for (byte[] data : new byte[][]{{0}, {-30, -126}, {-64, -128}, {-19, -96, -128}}) {
                readCase(new Bytes(data), NON_TEXT);
            }
        });
        test("empty block and invalid count cannot loop or publish", () -> {
            for (int count : new int[]{0, -2, 65537}) {
                readCase(new Bytes(utf("no")) {
                    @Override public int read(byte[] b, int off, int len) { return count; }
                }, FAILED);
            }
        });
        test("read or close error cannot send bytes or provider details", () -> {
            readCase(new Bytes(utf("no")) {
                @Override public int read(byte[] b, int off, int len) throws IOException {
                    throw new IOException("hidden");
                }
            }, FAILED);
            readCase(new Bytes(utf("no")) {
                @Override public void close() throws IOException {
                    super.close();
                    throw new IOException("hidden");
                }
            }, FAILED);
        });
        test("denial never discloses provider identity", () -> {
            try (Rig r = new Rig()) {
                Reply reply = r.choose(1);
                check(r.channel.onResult(r.code, -1, new Bytes(utf("no")) {
                    @Override public Opened open() { throw new SecurityException("no private details"); }
                }));
                r.receive().run();
                reply.expect(r.ticket(1), SCOPE);
            }
        });
        test("late open is closed without reading after cancellation", () -> {
            CountDownLatch entered = new CountDownLatch(1);
            Bytes src = new Bytes(utf("no")) {
                @Override public Opened open() throws IOException {
                    Opened opened = super.open();
                    entered.countDown();
                    blockUntil(cancelled);
                    return opened;
                }
            };
            try (Rig r = new Rig()) {
                Reply reply = r.choose(1);
                check(r.channel.onResult(r.code, -1, src));
                await(entered);
                check(Boolean.TRUE.equals(r.sendCall(CANCEL, r.ticket(1)).value));
                reply.expect(r.ticket(1), CANCELLED);
                src.drained();
                check(src.reads == 0);
            }
        });
        test("detachment interrupts blocked input and closes once off the UI thread", () -> {
            CountDownLatch entered = new CountDownLatch(1);
            Bytes src = new Bytes(utf("no")) {
                @Override public int read(byte[] b, int off, int len) throws IOException {
                    entered.countDown();
                    blockUntil(closed);
                    return -1;
                }
            };
            try (Rig r = new Rig()) {
                Reply reply = r.choose(1);
                check(r.channel.onResult(r.code, -1, src));
                await(entered);
                r.close();
                reply.expect(r.ticket(1), CANCELLED);
                src.drained();
            }
        });
        test("an uncooperative source cannot enqueue a second reader", () -> {
            CountDownLatch entered = new CountDownLatch(1);
            CountDownLatch release = new CountDownLatch(1);
            Bytes src = new Bytes(utf("no")) {
                @Override public int read(byte[] b, int off, int len) throws IOException {
                    entered.countDown();
                    blockUntil(release);
                    return -1;
                }
            };
            try (Rig r = new Rig()) {
                Reply reply = r.choose(1);
                check(r.channel.onResult(r.code, -1, src));
                await(entered);
                r.timeout.run();
                reply.expect(r.ticket(1), CANCELLED);
                await(src.closed);
                Reply second = r.choose(2);
                Bytes other = new Bytes(utf("no"));
                check(r.channel.onResult(r.code, -1, other));
                second.expect(r.ticket(2), FAILED);
                check(other.opens.get() == 0);
                release.countDown();
                src.drained();
            } finally { release.countDown(); }
        });
        test("late main-thread delivery cannot replace a newer result", () -> {
            try (Rig r = new Rig()) {
                Reply old = r.choose(1);
                check(r.channel.onResult(r.code, -1, new Bytes(utf("old"))));
                Runnable queued = r.receive();
                r.sendCall(CANCEL, r.ticket(1));
                old.expect(r.ticket(1), CANCELLED);
                Reply next = r.choose(2);
                queued.run();
                check(next.count == 0);
                check(r.channel.onResult(r.code, -1, new Bytes(utf("new"))));
                r.receive().run();
                next.expect(r.ticket(2), TEXT, utf("new"));
            }
        });
        test("lost owner at final delivery never receives text", () -> {
            try (Rig r = new Rig()) {
                Reply reply = r.choose(1);
                check(r.channel.onResult(r.code, -1, new Bytes(utf("secret"))));
                Runnable queued = r.receive();
                r.live = false;
                queued.run();
                reply.expect(r.ticket(1), CANCELLED);
            }
        });
        System.out.println("passed " + passed);
    }
}
