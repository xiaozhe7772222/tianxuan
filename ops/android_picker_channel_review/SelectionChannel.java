package top.wkbin.tianxuan.review.picker;

import io.flutter.plugin.common.BinaryMessenger;
import io.flutter.plugin.common.BinaryMessenger.BinaryReply;
import io.flutter.plugin.common.MethodCall;
import io.flutter.plugin.common.StandardMethodCodec;
import java.io.IOException;
import java.io.InputStream;
import java.lang.ref.WeakReference;
import java.nio.ByteBuffer;
import java.nio.charset.CharacterCodingException;
import java.nio.charset.StandardCharsets;
import java.util.Arrays;
import java.util.concurrent.atomic.AtomicLong;
import java.util.concurrent.atomic.AtomicReference;

/** Detached review channel. All control and Flutter replies run on the owner thread. */
final class SelectionChannel implements AutoCloseable {
    static final String NAME = "top.wkbin.tianxuan.review/selectedText.v1";
    static final String BINDING = "selectedText.binding.v1";
    static final String READ = "selectedText.read.v1";
    static final String CANCEL = "selectedText.cancel.v1";
    static final int TEXT = 0, CANCELLED = 1, SCOPE = 2, LIMIT = 3;
    static final int NON_TEXT = 4, CHANGED = 5, FAILED = 6;
    static final int MAX = 4 * 1024 * 1024;
    private static final StandardMethodCodec CODEC = StandardMethodCodec.INSTANCE;
    private static final AtomicLong EPOCH = new AtomicLong();
    private static final AtomicLong NEXT_CODE = new AtomicLong(0x6000);
    private static final byte[] EMPTY = new byte[0];

    interface Host {
        boolean live();
        void confirm(Runnable accept, Runnable decline);
        void dismiss();
        void launch(int code);
        void post(Runnable callback);
        void arm(Runnable timeout);
        void disarm(Runnable timeout);
    }

    interface Source {
        Opened open() throws IOException;
        void cancel();
    }

    static final class Opened {
        final InputStream input;
        final long length; // -1 = unknown
        Opened(InputStream input, long length) {
            this.input = input;
            this.length = length;
        }
    }

    static final class Rejected extends IOException {
        private static final long serialVersionUID = 1L;
        final int status;
        Rejected(int status) {
            this.status = status >= CANCELLED && status <= FAILED ? status : FAILED;
        }
    }

    private enum Phase { CONFIRM, PICK, READ }
    private final class Pending {
        final byte[] ticket;
        final BinaryReply reply;
        final Runnable timeout = () -> stop(this);
        Phase phase = Phase.CONFIRM;
        int code;
        Reader reader;
        Pending(byte[] ticket, BinaryReply reply) {
            this.ticket = ticket;
            this.reply = reply;
        }
    }

    private final Thread main = Thread.currentThread();
    private final long epoch = EPOCH.incrementAndGet();
    private final Host host;
    private final BinaryMessenger messenger;
    private int lastRequest;
    private Pending pending;
    private boolean closed;

    SelectionChannel(BinaryMessenger messenger, Host host) {
        if (epoch <= 0 || epoch > 0xffffffffL) throw new IllegalStateException("Binding exhausted");
        this.host = host;
        this.messenger = messenger;
        messenger.setMessageHandler(NAME, this::message);
    }

    private void requireMain() {
        if (Thread.currentThread() != main) throw new IllegalStateException("Wrong owner thread");
    }

    // Never decode arbitrary maps, method arguments or nested lengths. Compare
    // against the codec's exact canonical call for each permitted operation.
    private static boolean matches(byte[] raw, String method, byte[] argument) {
        ByteBuffer expected = CODEC.encodeMethodCall(new MethodCall(method, argument));
        expected.flip();
        return expected.equals(ByteBuffer.wrap(raw));
    }

    private void message(ByteBuffer incoming, BinaryReply reply) {
        requireMain();
        if (closed || incoming == null || incoming.remaining() > 64 || incoming.remaining() < 7) {
            reply.reply(null);
            return;
        }
        byte[] raw = new byte[incoming.remaining()];
        incoming.duplicate().get(raw);
        if (matches(raw, BINDING, null)) {
            byte[] id = ByteBuffer.allocate(5).put((byte) 1).putInt((int) epoch).array();
            reply.reply(CODEC.encodeSuccessEnvelope(id));
            return;
        }
        byte[] ticket = Arrays.copyOfRange(raw, raw.length - 7, raw.length);
        ByteBuffer id = ByteBuffer.wrap(ticket);
        if (id.get() != 1 || id.getInt() != (int) epoch) {
            reply.reply(null);
            return;
        }
        int request = id.getShort() & 0xffff;
        if (matches(raw, CANCEL, ticket)) {
            boolean current = pending != null && Arrays.equals(ticket, pending.ticket);
            if (current) stop(pending);
            reply.reply(CODEC.encodeSuccessEnvelope(current));
            return;
        }
        if (!matches(raw, READ, ticket) || request <= lastRequest) {
            reply.reply(null);
            return;
        }
        lastRequest = request;
        Pending p = new Pending(ticket, reply);
        if (pending != null || !host.live()) {
            respond(p, FAILED, EMPTY);
            return;
        }
        pending = p;
        try {
            host.arm(p.timeout);
            host.confirm(() -> launch(p), () -> stop(p));
        } catch (RuntimeException ignored) {
            finish(p, FAILED, EMPTY);
        }
    }

    private void launch(Pending p) {
        requireMain();
        if (pending != p || p.phase != Phase.CONFIRM) return;
        if (!host.live()) { stop(p); return; }
        long code = NEXT_CODE.getAndIncrement();
        // Reserved review range only: no wrap/reuse across activity rebinds.
        if (code < 0x6000 || code > 0x6fff) { finish(p, FAILED, EMPTY); return; }
        p.code = (int) code;
        p.phase = Phase.PICK;
        try {
            host.dismiss();
            host.launch(p.code);
        } catch (RuntimeException ignored) {
            finish(p, FAILED, EMPTY);
        }
    }

    boolean onResult(int code, int resultCode, Source source) {
        requireMain();
        Pending p = pending;
        if (p == null || p.phase != Phase.PICK || p.code != code) return false;
        if (!host.live() || resultCode == 0) stop(p);
        else if (resultCode != -1 || source == null) finish(p, SCOPE, EMPTY);
        else {
            p.phase = Phase.READ;
            p.reader = new Reader(this, source);
            if (!p.reader.begin()) finish(p, FAILED, EMPTY);
        }
        return true;
    }

    private void stop(Pending p) {
        requireMain();
        if (pending != p) return;
        if (p.reader != null) p.reader.cancel();
        finish(p, CANCELLED, EMPTY);
    }

    private static void respond(Pending p, int status, byte[] body) {
        byte[] payload = ByteBuffer.allocate(8 + body.length)
                .put(p.ticket).put((byte) status).put(body).array();
        p.reply.reply(CODEC.encodeSuccessEnvelope(payload));
    }

    private void finish(Pending p, int status, byte[] body) {
        requireMain();
        if (pending != p) return;
        pending = null;
        host.disarm(p.timeout);
        host.dismiss();
        if (closed || !host.live()) respond(p, CANCELLED, EMPTY);
        else respond(p, status, body);
    }

    @Override public void close() {
        requireMain();
        if (closed) return;
        closed = true;
        messenger.setMessageHandler(NAME, null);
        if (pending != null) stop(pending);
    }

    // One worker and at most one canceller across bindings. If an external
    // provider blocks in spite of cancellation, fail busy rather than queue.
    private static final class Reader implements Runnable {
        private static final AtomicReference<Reader> SLOT = new AtomicReference<>();
        private final WeakReference<SelectionChannel> channel;
        private final Source source;
        private final AtomicReference<InputStream> stream = new AtomicReference<>();
        private final Thread worker = daemon("tx-review-read", this);
        private volatile boolean stopped;
        private boolean finished;
        private boolean cancelling;

        Reader(SelectionChannel owner, Source source) {
            this.channel = new WeakReference<>(owner);
            this.source = source;
        }

        private static Thread daemon(String name, Runnable task) {
            Thread thread = new Thread(task, name);
            thread.setDaemon(true);
            return thread;
        }

        boolean begin() {
            if (!SLOT.compareAndSet(null, this)) return false;
            try { worker.start(); return true; }
            catch (RuntimeException failed) { SLOT.compareAndSet(this, null); return false; }
        }

        private void closeStream() throws IOException {
            InputStream input = stream.getAndSet(null);
            if (input != null) input.close();
        }

        synchronized void cancel() {
            if (stopped || finished) return;
            stopped = true;
            worker.interrupt();
            cancelling = true;
            daemon("tx-review-cancel", () -> {
                try {
                    try { source.cancel(); } catch (RuntimeException ignored) {}
                    try { closeStream(); } catch (IOException | RuntimeException ignored) {}
                } finally {
                    synchronized (this) {
                        cancelling = false;
                        if (finished) SLOT.compareAndSet(this, null);
                    }
                }
            }).start();
        }

        private byte[] read() throws IOException {
            if (stopped) throw new Rejected(CANCELLED);
            Opened opened = source.open();
            if (opened == null || opened.input == null) throw new Rejected(FAILED);
            stream.set(opened.input);
            try {
                if (stopped) throw new Rejected(CANCELLED);
                long size = opened.length;
                if (size < -1) throw new Rejected(CHANGED);
                if (size > MAX) throw new Rejected(LIMIT);
                int cap = size < 0 ? MAX : (int) size;
                byte[] data = new byte[cap + 1];
                int used = 0;
                while (!stopped) {
                    int ask = Math.min(65536, data.length - used);
                    int got = opened.input.read(data, used, ask);
                    if (got == -1) break;
                    if (got <= 0 || got > ask) throw new Rejected(FAILED);
                    used += got;
                    if (used > MAX) throw new Rejected(LIMIT);
                    if (used > cap) throw new Rejected(CHANGED);
                }
                if (stopped) throw new Rejected(CANCELLED);
                if (size >= 0 && size != used) throw new Rejected(CHANGED);
                for (int i = 0; i < used; i++) if (data[i] == 0) throw new Rejected(NON_TEXT);
                // A new UTF-8 decoder reports invalid input. Return original bytes,
                // preserving BOM and line endings, and only after close succeeds.
                StandardCharsets.UTF_8.newDecoder().decode(ByteBuffer.wrap(data, 0, used));
                return Arrays.copyOf(data, used);
            } finally {
                closeStream();
            }
        }

        @Override public void run() {
            int status = TEXT;
            byte[] body = EMPTY;
            try { body = read(); }
            catch (Rejected bad) { status = bad.status; }
            catch (CharacterCodingException bad) { status = NON_TEXT; }
            catch (SecurityException denied) { status = SCOPE; }
            catch (IOException | RuntimeException error) { status = FAILED; }
            finally {
                synchronized (this) {
                    finished = true;
                    if (!cancelling) SLOT.compareAndSet(this, null);
                }
            }
            if (stopped) return;
            SelectionChannel owner = channel.get();
            if (owner == null) return;
            final int result = status;
            final byte[] bytes = body;
            owner.host.post(() -> {
                Pending p = owner.pending;
                if (p != null && p.reader == this) owner.finish(p, result, bytes);
            });
        }
    }
}
