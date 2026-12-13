#!/usr/bin/env python3
"""Verify the pinned 0.43 source-boundary ledger. Does not fetch or execute reference projects."""
from __future__ import annotations

import argparse
from collections import Counter, defaultdict
import csv
from hashlib import sha256
import os
from pathlib import Path
import re
import subprocess as sp

PINNED = {
    'tianxuan': ('0afbcaee59d52f667ce68db2a28cc8091da07b58', 1793, 56),
    'operit2': ('2e09e63497e2d86964e77a6b4e2189f8a2eaced9', 7851, 338),
    'dsh-go': ('c38c48e12ca8f44ff39259394892c1704d144048', 11271, 300),
    'deepseek-harness': ('bb6cdc38265d7e445b9ae6e18ff025cc918a9b87', 26028, 519),
}
DISPOSITIONS = {
    'changed-slice', 'reviewed-slice', 'pending', 'scope-gap', 'platform-gap',
    'rights-hold', 'exclusion', 'support-only', 'separate-surface',
}
DEPTHS = {
    'tree-only', 'auto-symbol', 'auto-declaration', 'auto-entry', 'auto-metadata',
    'metadata-reference', 'source-reference',
}
ENV = {**os.environ, 'GIT_TERMINAL_PROMPT': '0', 'GIT_OPTIONAL_LOCKS': '0', 'GIT_NO_LAZY_FETCH': '1'}


def check(ok, message):
    if not ok:
        raise ValueError(message)


def read(path, allow_blank=False):
    with path.open(encoding='utf-8', newline='') as f:
        rows = list(csv.DictReader(f, delimiter='\t'))
    check(all(None not in row and None not in row.values() and (allow_blank or all(row.values())) for row in rows), f'{path.name}: invalid fields')
    return rows


def git(repo, *args, data=None):
    return sp.check_output(
        ['git', '--no-lazy-fetch', '-C', str(repo), *args],
        input=data, env=ENV,
    )


def group(path, boundaries):
    components = path.split('/')
    for n in range(len(components), 0, -1):
        prefix = '/'.join(components[:n])
        if prefix in boundaries:
            return prefix
    return '(root)'


def verify_tree(repo, commit, table, line_check):
    actual = {}
    counts = Counter()
    for item in git(repo, 'ls-tree', '-rz', commit).split(b'\0'):
        if not item:
            continue
        meta, path = item.split(b'\t', 1)
        path = path.decode('utf-8')
        check(path not in actual, f'duplicate Git entry: {path}')
        actual[path] = meta.decode().split()[-1]
        counts[group(path, table)] += 1
    check(counts == Counter({m: int(r['paths']) for m, r in table.items()}), 'group counts differ from Git tree')
    needed = defaultdict(list)
    for row in table.values():
        path = row['anchor_path']
        oid = row['git_object']
        check(actual.get(path) == oid, f'{path}: Git object mismatch')
        if row['line'] != '-':
            needed[oid].append(row)
    if not line_check:
        return
    ids = sorted(needed)
    raw = git(repo, 'cat-file', '--batch', data=''.join(i+'\n' for i in ids).encode('ascii'))
    pos = 0
    for oid in ids:
        end = raw.index(b'\n', pos)
        parts = raw[pos:end].split()
        check(len(parts) == 3 and parts[0].decode() == oid and parts[1] == b'blob', f'blob unavailable: {oid}')
        start = end + 1
        pos = start + int(parts[2]) + 1
        lines = raw[start:pos-1].decode('utf-8', 'replace').splitlines()
        for row in needed[oid]:
            index = int(row['line']) - 1
            check(0 <= index < len(lines), f'{oid}: bad anchor line')
            check(sha256(lines[index].encode()).hexdigest()[:16] == row['anchor_hash16'], f'{oid}: anchor hash mismatch')


def verify_references(folder, rows):
    expected = {
        'operit2': {'v0.43-operit-modules.tsv', 'v0.43-operit-declarations.tsv'},
        'dsh-go': {'v0.43-dsh-go-samples.tsv'},
        'deepseek-harness': {'v0.43-harness-anchors.tsv'},
    }
    tables = {}
    for row in rows:
        if row['evidence'] == '-':
            check(not row['depth'].endswith('-reference'), f"{row['path_group']}: missing reference")
            continue
        name, line = row['evidence'].rsplit(':', 1)
        check(re.fullmatch(r'v0\.43-[a-z0-9-]+\.tsv', name), f'bad reference name: {name}')
        check(name in expected[row['repository']], f'{name}: reference repository mismatch')
        if name not in tables:
            tables[name] = read(folder / name, allow_blank=True)
        index = int(line) - 2
        check(0 <= index < len(tables[name]), f'{name}: row outside table')
        anchor = tables[name][index]
        level = anchor.get('coverage') or anchor.get('review_depth') or anchor.get('depth')
        metadata = {'metadata', 'declaration-anchor'}
        source = {'source-anchor', 'source-sample', 'reviewed', 'interface', 'mechanism', 'patch-tested'}
        check(level in source | metadata, f'{name}:{line}: unsupported evidence')
        depth = 'source-reference' if level in source else 'metadata-reference'
        check(depth == row['depth'], f'{name}:{line}: incorrect review depth')
        check((anchor.get('upstream_path') or anchor.get('path')) == row['anchor_path'], f'{name}:{line}: anchor mismatch')
        cited = anchor.get('upstream_line') or anchor.get('upstream_lines') or anchor.get('lines')
        check(cited is not None and re.search(r'\d+', cited) and re.search(r'\d+', cited)[0] == row['line'], f'{name}:{line}: line mismatch')
        check(anchor.get('git_blob', row['git_object']) == row['git_object'], f'{name}:{line}: object mismatch')


def main():
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument('--docs', type=Path, default=Path(__file__).resolve().parents[1] / 'docs/engineering')
    for name in PINNED:
        cli.add_argument('--' + name, type=Path, help='local Git checkout containing the pinned object')
    cli.add_argument('--lines', action='store_true', help='also check line hashes; requires all four local checkouts including the blobs')
    opt = cli.parse_args()
    snapshots = read(opt.docs / 'v0.43-snapshots.tsv')
    local = read(opt.docs / 'v0.43-tianxuan-targets.tsv')
    refs = read(opt.docs / 'v0.43-coverage.tsv')
    check(len(snapshots) == len(PINNED) and {r['repository'] for r in snapshots} == PINNED.keys(), 'snapshot set mismatch')
    check({r['repository'] for r in refs} == PINNED.keys() - {'tianxuan'}, 'unknown source repository')
    check(len(local) == len(set(r['tianxuan'] for r in local)), 'duplicate target')
    modules = {r['tianxuan'] for r in local if r['surface'] == 'gradle'}
    check(len(modules) == 32 and all(s.startswith(':') for s in modules), 'bad Gradle boundary')
    targets = {r['tianxuan'] for r in local}
    for row in refs:
        check(row['disposition'] != 'pending' or row['depth'] != 'source-reference', 'ambiguous review depth')
        check(row['boundary'] in targets | {'-'}, f"bad boundary: {row['boundary']}")
        check(row['disposition'] in DISPOSITIONS, 'unknown disposition')
        if row['disposition'] in {'changed-slice', 'reviewed-slice'}:
            check(row['depth'] == 'source-reference' and row['boundary'] != '-', 'unsupported code-review claim')
    verify_references(opt.docs, refs)
    for pin in snapshots:
        repo = pin['repository']
        commit, total, expected = PINNED[repo]
        check((pin['commit'], int(pin['tree_paths']), int(pin['path_groups'])) == PINNED[repo], f'{repo}: snapshot changed')
        rows = local if repo == 'tianxuan' else [r for r in refs if r['repository'] == repo]
        table = {r['path_group']: r for r in rows}
        check(len(table) == len(rows) == expected, f'{repo}: missing or duplicate group')
        check(sum(int(r['paths']) for r in rows) == total, f'{repo}: incomplete path total')
        for m, row in table.items():
            check(0 <= int(row['source_candidates']) <= int(row['paths']) and 0 <= int(row['test_paths']) <= int(row['paths']), f'{m}: bad subtotals')
            check(group(row['anchor_path'], table) == m, f'{m}: misplaced anchor')
            check(re.fullmatch('[0-9a-f]{40}', row['git_object']), f'{m}: invalid object')
            check(row['depth'] in DEPTHS, f'{m}: unknown review depth')
            if row['depth'] == 'tree-only':
                check(row['line'] == row['anchor_hash16'] == '-', f'{m}: unexpected content claim')
            else:
                check(re.fullmatch(r'[1-9][0-9]*', row['line']) and re.fullmatch('[0-9a-f]{16}', row['anchor_hash16']), f'{m}: invalid anchor')
        path = getattr(opt, repo.replace('-', '_'))
        check(path is not None or not opt.lines, f'{repo}: --lines requires all checkout paths')
        if path:
            verify_tree(path, commit, table, opt.lines)
            if repo == 'tianxuan' and opt.lines:
                config = git(path, 'show', commit + ':settings.gradle.kts').decode()
                check(set(re.findall(r'(?m)^include\("([^"]+)"\)', config)) == modules, 'misidentified Gradle modules')
        mode = 'git+lines' if opt.lines else ('git-tree' if path else 'table-only')
        print(repo, total, 'paths,', len(table), 'groups,', mode, dict(Counter(r['depth'] for r in rows)))
    print('PASS: machine-readable boundaries; no inference of full review, functional equivalence or runtime coverage.')


if __name__ == '__main__':
    main()
