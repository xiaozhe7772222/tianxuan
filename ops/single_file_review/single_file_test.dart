// All choices, source bytes, controllers and clipboard data are test-owned.
import 'dart:async';
import 'dart:convert';

import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:tianxuan_flutter_ui/tianxuan_flutter_ui.dart';

import 'single_file.dart';
import 'support/memory_files.dart';

const _name = SingleFileSnapshot.name;
const _project = SingleFileSnapshot.project;

final class _Input implements SelectedInput {
  _Input(List<int> data) : data = Uint8List.fromList(data);
  _Input.text(String value) : this(utf8.encode(value));
  final Uint8List data;
  int stride = 65536;
  int offset = 0;
  int closes = 0;
  final asks = <int>[];
  Future<Uint8List?> Function(int)? onRead;
  Future<void> Function()? onClose;

  @override
  Future<Uint8List?> next(int maxBytes) async {
    asks.add(maxBytes);
    if (onRead != null) return onRead!(maxBytes);
    if (offset == data.length) return null;
    final from = offset;
    offset += (data.length - offset).clamp(1, maxBytes.clamp(1, stride));
    return Uint8List.sublistView(data, from, offset);
  }

  @override
  Future<void> close() async {
    closes++;
    await onClose?.call();
  }
}

SelectionFacts _facts({
  int? count = 1,
  String? scheme = 'content',
  bool? authority = true,
  bool? openable = true,
  bool? directory = false,
  bool? tree = false,
  bool? clip = false,
  bool? read = true,
  bool? write = false,
  bool? persist = false,
}) => SelectionFacts(
  uriCount: count,
  scheme: scheme,
  hasAuthority: authority,
  openable: openable,
  directory: directory,
  tree: tree,
  hasClipData: clip,
  transientRead: read,
  writeRequested: write,
  persistenceRequested: persist,
);

final class _Choice {
  _Choice(this.ticket);
  final SelectionTicket ticket;
  final reply = Completer<PickedFile?>();
  int opens = 0;
  void accept(
    _Input input, {
    SelectionTicket? from,
    SelectionFacts? facts,
    int? length,
    Future<SelectedInput> Function()? onOpen,
  }) {
    reply.complete(
      PickedFile(
        ticket: from ?? ticket,
        facts: facts ?? _facts(),
        declaredBytes: length,
        open: () async {
          opens++;
          if (onOpen != null) return await onOpen();
          return input;
        },
      ),
    );
  }
}

final class _Picker implements SingleFilePicker {
  final calls = <_Choice>[];
  @override
  Future<PickedFile?> choose(SelectionTicket ticket) {
    final choice = _Choice(ticket);
    calls.add(choice);
    return choice.reply.future;
  }
}

Future<SingleFileSnapshot?> _load(_Input input, {int? length}) {
  final picker = _Picker();
  final result = SelectionRound().receive(picker, current: () => true);
  picker.calls.single.accept(input, length: length);
  return result;
}

Future<WorkspaceDocument> _document(_Input input, {int? length}) async {
  final snapshot = (await _load(input, length: length))!;
  return snapshot.open(_project, _name);
}

void main() {
  test('no active owner, cancelled or repeated round cannot prompt', () async {
    final picker = _Picker();
    final expired = SelectionRound();
    expect(await expired.receive(picker, current: () => false), isNull);
    expect(await expired.receive(picker, current: () => true), isNull);
    final round = SelectionRound();
    expect(picker.calls, isEmpty);
    final pending = round.receive(picker, current: () => true);
    expect(await round.receive(picker, current: () => true), isNull);
    final c = picker.calls.single;
    round.cancel();
    c.accept(_Input.text('late'));
    expect(await pending, isNull);
    expect(c.opens, 0);
    expect(await round.receive(picker, current: () => true), isNull);
    expect(picker.calls, hasLength(1));
  });

  test(
    'wrong request ticket returned to a newer gesture never opens',
    () async {
      final picker = _Picker();
      final first = SelectionRound().receive(picker, current: () => true);
      picker.calls.first.reply.complete(null);
      expect(await first, isNull);
      final second = SelectionRound().receive(picker, current: () => true);
      picker.calls.last.accept(
        _Input.text('old'),
        from: picker.calls.first.ticket,
      );
      await expectLater(second, throwsA(SelectionFault.scope));
      expect(picker.calls.last.opens, 0);
    },
  );

  for (final entry in {
    'no URI': _facts(count: 0),
    'multiple URIs': _facts(count: 2),
    'file scheme': _facts(scheme: 'file'),
    'external scheme': _facts(scheme: 'https'),
    'no authority': _facts(authority: false),
    'not openable': _facts(openable: false),
    'directory': _facts(directory: true),
    'document tree': _facts(tree: true),
    'extra ClipData': _facts(clip: true),
    'no temporary read': _facts(read: false),
    'write requested': _facts(write: true),
    'persistence requested': _facts(persist: true),
    'unknown count': _facts(count: null),
    'unknown scheme': _facts(scheme: null),
    'unknown authority': _facts(authority: null),
    'unknown openability': _facts(openable: null),
    'unknown directory': _facts(directory: null),
    'unknown tree': _facts(tree: null),
    'unknown ClipData': _facts(clip: null),
    'unknown read': _facts(read: null),
    'unknown write': _facts(write: null),
    'unknown persistence': _facts(persist: null),
  }.entries) {
    test('reject before opening: ' + entry.key, () async {
      final picker = _Picker();
      final result = SelectionRound().receive(picker, current: () => true);
      picker.calls.single.accept(_Input.text('wrong'), facts: entry.value);
      await expectLater(result, throwsA(SelectionFault.scope));
      expect(picker.calls.single.opens, 0);
    });
  }

  test(
    'invalid or excessive advertised length cannot trigger a read',
    () async {
      for (final size in [-1, singleFileLimit + 1]) {
        final picker = _Picker();
        final result = SelectionRound().receive(picker, current: () => true);
        picker.calls.single.accept(_Input.text('a'), length: size);
        await expectLater(
          result,
          throwsA(size < 0 ? SelectionFault.changed : SelectionFault.limit),
        );
        expect(picker.calls.single.opens, 0);
      }
    },
  );

  test(
    'empty, split scalars, CRLF and each leading UTF-8 BOM survive',
    () async {
      for (final body in ['', '\uFEFF', '\uFEFF\uFEFFa🙂\r\nβ', '甲\r乙\n']) {
        final input = _Input.text(body)..stride = 1;
        final document = await _document(input, length: input.data.length);
        expect(document.text, body);
        expect(input.offset, input.data.length);
        expect(input.closes, 1);
      }
    },
  );

  test(
    'malformed UTF-8, truncated scalar, surrogate, NUL all fail closed',
    () async {
      for (final data in [
        [0xc0, 0x80],
        [0xe2, 0x82],
        [0xed, 0xa0, 0x80],
        [65, 0, 66],
      ]) {
        final input = _Input(data)..stride = 1;
        await expectLater(_load(input), throwsA(SelectionFault.nonText));
        expect(input.closes, 1);
      }
    },
  );

  test('exact 4 MiB accepted only after one-byte EOF probe', () async {
    final input = _Input.text('🙂' * (singleFileLimit ~/ 4));
    final doc = await _document(input, length: singleFileLimit);
    expect(doc.text.length, singleFileLimit ~/ 2);
    expect(checkWorkspaceText(doc.text), isNull);
    expect(input.offset, singleFileLimit);
    expect(input.asks, [...List.filled(64, 65536), 1]);
    expect(input.closes, 1);
  });

  test('unknown or deceptive size cannot bypass 4 MiB + 1 sentinel', () async {
    for (final declared in [null, singleFileLimit]) {
      final input = _Input.text('x' * (singleFileLimit + 50));
      await expectLater(
        _load(input, length: declared),
        throwsA(SelectionFault.limit),
      );
      expect(input.offset, singleFileLimit + 1);
      expect(input.asks.last, 1);
      expect(input.closes, 1);
    }
  });

  test('short or grown data relative to declared bytes is rejected', () async {
    for (final declared in [0, 1, 3]) {
      final input = _Input.text('é');
      await expectLater(
        _load(input, length: declared),
        throwsA(SelectionFault.changed),
      );
      expect(input.closes, 1);
    }
  });

  test('refuse empty/non-EOF and over-request chunks with one close', () async {
    for (final amount in [0, 65537]) {
      final input = _Input.text('unused')
        ..onRead = (_) async => Uint8List(amount);
      await expectLater(_load(input), throwsA(SelectionFault.failed));
      expect(input.asks, [65536]);
      expect(input.closes, 1);
    }
  });

  test('provider failures are redacted, including a failed close', () async {
    for (final stage in ['choose', 'open', 'read', 'close']) {
      final picker = _Picker();
      final input = _Input.text('not visible');
      final result = SelectionRound().receive(picker, current: () => true);
      final c = picker.calls.single;
      final error = StateError('synthetic-disallowed-message');
      switch (stage) {
        case 'choose':
          c.reply.completeError(error);
        case 'open':
          c.accept(input, onOpen: () => throw error);
        case 'read':
          input.onRead = (_) => throw error;
          c.accept(input);
        case 'close':
          input.onClose = () => throw error;
          c.accept(input);
      }
      await expectLater(result, throwsA(SelectionFault.failed));
      expect(input.closes, stage == 'read' || stage == 'close' ? 1 : 0);
    }
  });

  test('cancel in open closes the late input before its first read', () async {
    final delayed = Completer<SelectedInput>();
    final opened = Completer<void>();
    final input = _Input.text('late');
    final picker = _Picker();
    final round = SelectionRound();
    final result = round.receive(picker, current: () => true);
    picker.calls.single.accept(
      input,
      onOpen: () {
        opened.complete();
        return delayed.future;
      },
    );
    await opened.future;
    round.cancel();
    delayed.complete(input);
    expect(await result, isNull);
    expect(input.asks, isEmpty);
    expect(input.closes, 1);
  });

  test('cancel during a read closes once, ignores even a late error', () async {
    final read = Completer<Uint8List?>();
    final entered = Completer<void>();
    final closed = Completer<void>();
    final input = _Input.text('late')
      ..onRead = (_) {
        entered.complete();
        return read.future;
      }
      ..onClose = () async {
        closed.complete();
        throw StateError('late close');
      };
    final picker = _Picker();
    final round = SelectionRound();
    final result = round.receive(picker, current: () => true);
    picker.calls.single.accept(input);
    await entered.future;
    round.cancel();
    round.cancel();
    await closed.future;
    read.completeError(StateError('late read'));
    expect(await result, isNull);
    expect(input.closes, 1);
    expect(input.asks, [65536]);
  });

  test(
    'a stale round while closing cannot publish an otherwise valid file',
    () async {
      final picker = _Picker();
      final round = SelectionRound();
      final input = _Input.text('valid')..onClose = () async => round.cancel();
      final result = round.receive(picker, current: () => true);
      picker.calls.single.accept(input);
      expect(await result, isNull);
      expect(input.closes, 1);
    },
  );

  test(
    'virtual scope has one immutable alias, no directory or host reopening',
    () async {
      final input = _Input.text('captured');
      final snapshot = (await _load(input))!;
      final entries = (await snapshot.list(_project, '')).entries;
      expect(entries.single.name, _name);
      expect(entries.single.isDirectory, isFalse);
      for (final path in ['', '../a.txt', 'a.txt', '$_name/a', '/$_name']) {
        await expectLater(
          snapshot.open(_project, path),
          throwsA(WorkspaceFault.invalidPath),
        );
      }
      await expectLater(
        snapshot.list(_project, 'sub'),
        throwsA(WorkspaceFault.invalidPath),
      );
      await expectLater(
        snapshot.list('other', ''),
        throwsA(WorkspaceFault.invalidPath),
      );
      await expectLater(
        snapshot.open('other', _name),
        throwsA(WorkspaceFault.invalidPath),
      );
      final doc = await snapshot.open(_project, _name);
      expect(doc, isA<ReadOnlyWorkspaceDocument>());
      await expectLater(doc.save('no'), throwsA(WorkspaceFault.denied));
      input.data[0] = 0;
      expect((await snapshot.open(_project, _name)).text, 'captured');
      expect(input.asks, [65536, 65536]);
      expect(input.closes, 1);
    },
  );

  test(
    'controller guards even clean save and programmatic edits, not selection',
    () async {
      final files = (await _load(_Input.text('alpha')))!;
      final work = WorkspaceController(project: _project, files: files);
      addTearDown(work.dispose);
      await work.open(_name);
      final b = work.current!;
      expect(b.readOnly, isTrue);
      expect(await work.save(b), isFalse);
      b.text.selection = const TextSelection(baseOffset: 0, extentOffset: 3);
      b.text.text = 'replace';
      b.text.value = const TextEditingValue(text: 'replace');
      b.text.clear();
      expect(b.text.text, 'alpha');
      expect(b.text.selection.textInside(b.text.text), 'alp');
      expect(b.dirty || b.saving || work.hasUnsaved, isFalse);
      expect(await work.save(b), isFalse);
      expect(work.close(b), isTrue);
    },
  );

  _widgetCases();
}

Finder _key(String name) => find.byKey(ValueKey(name));

void _widgetCases() {
  late _Picker picker;
  late MemoryFiles files;
  late WorkspaceController original;
  late EditorBuffer draft;
  late TextEditingValue before;
  late List<String> copied;

  Widget app(WorkspaceController owner, _Picker port) => MaterialApp(
    home: Scaffold(
      body: Column(
        children: [
          SingleFileButton(owner: owner, picker: port),
          Expanded(child: IdeShell(controller: owner)),
        ],
      ),
    ),
  );

  Future<void> mount(WidgetTester tester, {double width = 1000}) async {
    tester.view.devicePixelRatio = 1;
    tester.view.physicalSize = Size(width, 640);
    copied = [];
    final messenger = tester.binding.defaultBinaryMessenger;
    messenger.setMockMethodCallHandler(SystemChannels.platform, (call) async {
      switch (call.method) {
        case 'Clipboard.setData':
          copied.add((call.arguments as Map)['text'] as String);
        case 'Clipboard.hasStrings':
          return {'value': true};
        case 'Clipboard.getData':
          return {'text': 'synthetic paste'};
      }
      return null;
    });
    picker = _Picker();
    files = MemoryFiles();
    original = WorkspaceController(project: 'sample', files: files);
    addTearDown(() {
      messenger.setMockMethodCallHandler(SystemChannels.platform, null);
      tester.view.resetDevicePixelRatio();
      tester.view.resetPhysicalSize();
      if (!original.disposed) original.dispose();
    });
    await original.open('a.txt');
    draft = original.current!;
    before = const TextEditingValue(
      text: 'unsaved sample',
      selection: TextSelection(baseOffset: 1, extentOffset: 4),
    );
    draft.text.value = before;
    await tester.pumpWidget(app(original, picker));
    await tester.pumpAndSettle();
    expect(picker.calls, isEmpty);
  }

  Future<void> tap(WidgetTester tester, String name) async {
    expect(_key(name).hitTestable(), findsOneWidget);
    await tester.tap(_key(name));
    await tester.pumpAndSettle();
    expect(tester.takeException(), isNull);
  }

  Future<void> press(
    WidgetTester tester,
    LogicalKeyboardKey key, {
    LogicalKeyboardKey? mod,
  }) async {
    if (mod != null) await tester.sendKeyDownEvent(mod);
    await tester.sendKeyEvent(key);
    if (mod != null) await tester.sendKeyUpEvent(mod);
    await tester.pumpAndSettle();
    expect(tester.takeException(), isNull);
  }

  Future<_Choice> begin(WidgetTester tester) async {
    final count = picker.calls.length;
    await tap(tester, 'single.choose');
    expect(picker.calls, hasLength(count + 1));
    expect(find.text('取消选择'), findsOneWidget);
    return picker.calls.last;
  }

  void unchanged({int reads = 1}) {
    expect(original.current, same(draft));
    expect(draft.text.value, before);
    expect(draft.dirty, isTrue);
    expect(draft.readOnly, isFalse);
    expect(files.writes, 0);
    expect(files.reads, reads);
    expect(files.data['a.txt'], 'alpha');
    expect(files.projects, {'sample'});
  }

  void here() {
    expect(find.text(_project), findsNothing);
    expect(_key('ide.save'), findsOneWidget);
    expect(_key('single.choose'), findsOneWidget);
  }

  Future<WorkspaceController> view(WidgetTester tester, String text) async {
    final call = await begin(tester);
    final input = _Input.text(text);
    call.accept(input);
    await tester.pumpAndSettle();
    expect(call.opens, 1);
    expect(input.closes, 1);
    expect(find.text(_project), findsOneWidget);
    expect(_key('ide.save'), findsNothing);
    expect(_key('single.choose'), findsNothing);
    final ide = tester.widget<IdeShell>(find.byType(IdeShell));
    expect(ide.controller, isNot(same(original)));
    expect(ide.runtime, isNull);
    expect(ide.controller.current!.text.text, text);
    expect(ide.controller.current!.readOnly, isTrue);
    expect(copied, isEmpty);
    unchanged();
    return ide.controller;
  }

  testWidgets(
    'mount/rebuild do not prompt, system cancellation keeps the draft',
    (tester) async {
      await mount(tester);
      await tester.pumpWidget(app(original, picker));
      await tester.pumpAndSettle();
      expect(picker.calls, isEmpty);
      final first = await begin(tester);
      first.reply.complete(null);
      await tester.pumpAndSettle();
      here();
      expect(find.text('取消选择'), findsNothing);
      expect(copied, isEmpty);
      unchanged();
    },
  );

  testWidgets('explicit cancellation and a later success do not race', (
    tester,
  ) async {
    await mount(tester);
    final first = await begin(tester);
    await tap(tester, 'single.choose');
    final second = await begin(tester);
    first.accept(_Input.text('too late'));
    await tester.pumpAndSettle();
    expect(first.opens, 0);
    expect(find.text('取消选择'), findsOneWidget);
    second.accept(_Input.text('new'));
    await tester.pumpAndSettle();
    expect(tester.widget<TextField>(_key('ide.text')).controller!.text, 'new');
    await tap(tester, 'ide.close');
    here();
    unchanged();
  });

  testWidgets('a prior pending read cannot cover a later selected document', (
    tester,
  ) async {
    await mount(tester);
    final first = await begin(tester);
    final late = Completer<Uint8List?>();
    final input = _Input.text('old')..onRead = (_) => late.future;
    first.accept(input);
    await tester.pumpAndSettle();
    expect(input.asks, hasLength(1));
    await tap(tester, 'single.choose');
    expect(input.closes, 1);
    final selected = await view(tester, 'new');
    late.complete(input.data);
    await tester.pumpAndSettle();
    expect(input.closes, 1);
    expect(selected.current!.text.text, 'new');
    expect(
      tester.widget<IdeShell>(find.byType(IdeShell)).controller,
      same(selected),
    );
    await tap(tester, 'ide.close');
    expect(selected.disposed, isTrue);
    unchanged();
  });

  testWidgets(
    'edits to a dirty draft revoke a pending selection even after ABA',
    (tester) async {
      await mount(tester);
      final c = await begin(tester);
      draft.text.text = 'changed while waiting';
      draft.text.value = before;
      c.accept(_Input.text('old'));
      await tester.pumpAndSettle();
      expect(c.opens, 0);
      here();
      unchanged();
    },
  );

  testWidgets('tab switch back to the same buffer cannot revive a ticket', (
    tester,
  ) async {
    await mount(tester);
    final c = await begin(tester);
    await original.open('b.txt');
    original.select(draft);
    c.accept(_Input.text('old'));
    await tester.pumpAndSettle();
    expect(c.opens, 0);
    here();
    unchanged(reads: 2);
  });

  for (final change in ['owner', 'picker', 'dispose']) {
    testWidgets('late result ignored after $change replacement or teardown', (
      tester,
    ) async {
      await mount(tester);
      final c = await begin(tester);
      final other = WorkspaceController(
        project: 'sample',
        files: MemoryFiles(),
      );
      addTearDown(other.dispose);
      await other.open('a.txt');
      switch (change) {
        case 'owner':
          await tester.pumpWidget(app(other, picker));
        case 'picker':
          await tester.pumpWidget(app(original, _Picker()));
        case 'dispose':
          await tester.pumpWidget(const SizedBox());
      }
      c.accept(_Input.text('old'));
      await tester.pumpAndSettle();
      expect(c.opens, 0);
      expect(tester.takeException(), isNull);
      expect(other.current!.text.text, 'alpha');
      expect(find.text(_project), findsNothing);
      unchanged();
    });
  }

  testWidgets(
    'a covering route invalidates a pending result after it returns',
    (tester) async {
      await mount(tester);
      final c = await begin(tester);
      final nav = tester.state<NavigatorState>(find.byType(Navigator));
      unawaited(
        nav.push(
          MaterialPageRoute<void>(builder: (_) => const Text('overlay')),
        ),
      );
      await tester.pumpAndSettle();
      nav.pop();
      await tester.pumpAndSettle();
      c.accept(_Input.text('late'));
      await tester.pumpAndSettle();
      expect(c.opens, 0);
      here();
      unchanged();
    },
  );

  testWidgets(
    'invalid bytes/length and redacted read errors keep the current tab',
    (tester) async {
      await mount(tester);
      for (final fault in [
        SelectionFault.nonText,
        SelectionFault.limit,
        SelectionFault.failed,
      ]) {
        final c = await begin(tester);
        switch (fault) {
          case SelectionFault.nonText:
            c.accept(_Input([0xff]));
          case SelectionFault.limit:
            c.accept(_Input.text('x'), length: singleFileLimit + 1);
          default:
            c.reply.completeError(StateError('redact-this-provider'));
        }
        await tester.pumpAndSettle();
        expect(find.text(fault.label), findsOneWidget);
        expect(find.textContaining('redact-this-provider'), findsNothing);
        here();
        unchanged();
      }
    },
  );

  testWidgets(
    'real IDE refuses touch/keyboard mutations and Ctrl/Cmd+S; original still saves',
    (tester) async {
      await mount(tester);
      const body = 'unchanged selection';
      final selected = await view(tester, body);
      final text = tester.widget<TextField>(_key('ide.text'));
      expect(text.readOnly, isTrue);
      expect(text.enableInteractiveSelection, isTrue);
      expect(find.text('只读 · UTF-8'), findsOneWidget);
      expect(find.byTooltip('保存（Ctrl+S / ⌘S）'), findsNothing);
      final shortcuts = tester.widgetList<CallbackShortcuts>(
        find.ancestor(
          of: _key('ide.text'),
          matching: find.byType(CallbackShortcuts),
        ),
      );
      expect(shortcuts, isNotEmpty);
      for (final wrapper in shortcuts) {
        expect(
          wrapper.bindings.keys.whereType<SingleActivator>().any(
            (b) => b.trigger == LogicalKeyboardKey.keyS,
          ),
          isFalse,
        );
      }
      await tap(tester, 'ide.text');
      expect(text.focusNode!.hasFocus, isTrue);
      expect(tester.testTextInput.isVisible, isFalse);
      final b = selected.current!;
      b.text.selection = const TextSelection(baseOffset: 0, extentOffset: 9);
      for (final modifier in [
        LogicalKeyboardKey.controlLeft,
        LogicalKeyboardKey.metaLeft,
      ]) {
        for (final key in [
          LogicalKeyboardKey.keyS,
          LogicalKeyboardKey.keyV,
          LogicalKeyboardKey.keyX,
          LogicalKeyboardKey.keyZ,
        ]) {
          await press(tester, key, mod: modifier);
          expect(b.text.text, body);
        }
      }
      for (final k in [
        LogicalKeyboardKey.backspace,
        LogicalKeyboardKey.delete,
        LogicalKeyboardKey.keyJ,
      ]) {
        await press(tester, k);
        expect(b.text.text, body);
      }
      expect(await selected.save(b), isFalse);
      expect(selected.hasUnsaved, isFalse);
      await tap(tester, 'ide.close');
      expect(selected.disposed, isTrue);
      here();
      unchanged();
      expect(tester.widget<TextField>(_key('ide.text')).readOnly, isFalse);
      await tap(tester, 'ide.save');
      expect(files.writes, 1);
      expect(files.data['a.txt'], before.text);
    },
  );

  testWidgets(
    'readonly selection, explicit copy, touch find, keyboard find and Back work',
    (tester) async {
      await mount(tester);
      const body = 'one two one';
      final selected = await view(tester, body);
      final b = selected.current!;
      await tap(tester, 'ide.text');
      b.text.selection = const TextSelection(baseOffset: 4, extentOffset: 7);
      await tester.pumpAndSettle();
      await press(
        tester,
        LogicalKeyboardKey.keyC,
        mod: LogicalKeyboardKey.controlLeft,
      );
      expect(copied, ['two']);
      await tester.tap(find.byTooltip('复制全文'));
      await tester.pumpAndSettle();
      expect(copied, ['two', body]);
      await tap(tester, 'ide.inFile');
      await tester.enterText(_key('ide.inFile.query'), 'one');
      await tester.pumpAndSettle();
      expect(find.text('1/2'), findsOneWidget);
      await tap(tester, 'ide.inFile.next');
      expect(find.text('2/2'), findsOneWidget);
      await tap(tester, 'ide.inFile.close');
      expect(
        b.text.selection,
        const TextSelection(baseOffset: 8, extentOffset: 11),
      );
      await tap(tester, 'ide.text');
      await press(
        tester,
        LogicalKeyboardKey.keyF,
        mod: LogicalKeyboardKey.controlLeft,
      );
      expect(_key('ide.inFile.query'), findsOneWidget);
      await tester.binding.handlePopRoute();
      await tester.pumpAndSettle();
      expect(_key('ide.inFile.query'), findsNothing);
      expect(selected.current!.text.text, body);
      await tester.binding.handlePopRoute();
      await tester.pumpAndSettle();
      expect(selected.disposed, isTrue);
      here();
      unchanged();
    },
  );

  testWidgets('narrow screen copy menu remains available without touch save', (
    tester,
  ) async {
    await mount(tester, width: 390);
    await view(tester, 'copy me');
    await tap(tester, 'ide.options');
    await tester.tap(find.text('复制全文'));
    await tester.pumpAndSettle();
    expect(copied, ['copy me']);
    await tap(tester, 'ide.close');
    unchanged();
  });

  testWidgets('selected text toolbar exposes only copy and select-all', (
    tester,
  ) async {
    await mount(tester);
    final selected = await view(tester, 'local copy');
    await tap(tester, 'ide.text');
    final field = tester.widget<TextField>(_key('ide.text'));
    selected.current!.text.selection = const TextSelection(
      baseOffset: 0,
      extentOffset: 5,
    );
    await tester.pumpAndSettle();
    final element = find.descendant(
      of: _key('ide.text'),
      matching: find.byType(EditableText),
    );
    final state = tester.state<EditableTextState>(element);
    final toolbar = field.contextMenuBuilder!(
      state.context,
      state,
    ) as AdaptiveTextSelectionToolbar;
    final buttons = toolbar.buttonItems!;
    expect(
      buttons.map((i) => i.kind),
      unorderedEquals([
        ContextMenuButtonKind.copy,
        ContextMenuButtonKind.selectAll,
      ]),
    );
    buttons
        .firstWhere((i) => i.kind == ContextMenuButtonKind.copy)
        .onPressed!();
    await tester.pumpAndSettle();
    expect(copied, ['local']);
    expect(selected.current!.text.text, 'local copy');
    await tap(tester, 'ide.close');
    expect(
      tester.widget<TextField>(_key('ide.text')).contextMenuBuilder,
      const TextField().contextMenuBuilder,
    );
    unchanged();
  });

  testWidgets(
    'empty initial IDE opens a snapshot without creating a sample editor',
    (tester) async {
      await mount(tester);
      final data = MemoryFiles();
      final empty = WorkspaceController(project: 'sample', files: data);
      addTearDown(empty.dispose);
      await tester.pumpWidget(app(empty, picker));
      await tester.pumpAndSettle();
      expect(picker.calls, isEmpty);
      final c = await begin(tester);
      c.accept(_Input.text(''));
      await tester.pumpAndSettle();
      final field = tester.widget<TextField>(_key('ide.text'));
      expect(field.readOnly, isTrue);
      expect(field.controller!.text, isEmpty);
      await tap(tester, 'ide.close');
      expect(empty.current, isNull);
      expect(empty.tabs, isEmpty);
      expect(data.reads, 0);
      expect(data.writes, 0);
      expect(copied, isEmpty);
    },
  );

  testWidgets(
    'disposed owner without an active buffer cannot receive a result',
    (tester) async {
      await mount(tester);
      final owner = WorkspaceController(project: 'empty', files: MemoryFiles());
      await tester.pumpWidget(
        MaterialApp(
          home: Scaffold(
            body: SingleFileButton(owner: owner, picker: picker),
          ),
        ),
      );
      await tester.pumpAndSettle();
      final c = await begin(tester);
      owner.dispose();
      c.accept(_Input.text('late'));
      await tester.pumpAndSettle();
      expect(c.opens, 0);
      expect(find.text(_project), findsNothing);
      await tap(tester, 'single.choose');
      expect(picker.calls, hasLength(1));
      expect(tester.takeException(), isNull);
    },
  );

  testWidgets(
    'owner replacement drops only its viewer, not an unrelated route above',
    (tester) async {
      await mount(tester);
      final selected = await view(tester, 'ephemeral');
      final nav = tester.state<NavigatorState>(find.byType(Navigator));
      unawaited(
        nav.push(
          MaterialPageRoute<void>(builder: (_) => const Text('overlay')),
        ),
      );
      await tester.pumpAndSettle();
      final other = WorkspaceController(
        project: 'sample',
        files: MemoryFiles(),
      );
      addTearDown(other.dispose);
      await other.open('a.txt');
      await tester.pumpWidget(app(other, picker));
      await tester.pumpAndSettle();
      expect(find.text('overlay'), findsOneWidget);
      expect(selected.disposed, isTrue);
      nav.pop();
      await tester.pumpAndSettle();
      here();
      expect(
        tester.widget<TextField>(_key('ide.text')).controller!.text,
        'alpha',
      );
      unchanged();
    },
  );
}
