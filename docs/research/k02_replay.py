"""K02 跨版本复验。仅在新建的临时数据根运行两个 CLI，所有写入均走业务 RPC。"""
from contextlib import contextmanager
import json
import os
from pathlib import Path
import sqlite3
import subprocess
import sys
import tempfile
import time


@contextmanager
def kernel(exe, root):
    data = root / 'data'
    env = dict(os.environ, APIARIST_CONFIG=str(root / 'offline.toml'), APIARIST_DATA_DIR=str(data))

    def rpc(method, **args):
        reply = subprocess.run([exe, 'rpc', method, json.dumps(args)], cwd=root, env=env,
                               capture_output=True, encoding='utf8', timeout=30)
        if reply.returncode:
            raise RuntimeError(reply.stderr.strip())
        return json.loads(reply.stdout)

    with subprocess.Popen([exe, 'serve'], cwd=root, env=env) as process:
        try:
            for _ in range(200):
                if process.poll() is not None:
                    raise RuntimeError('内核启动失败')
                if (data / 'endpoint.json').exists():
                    try:
                        rpc('project/list')
                        break
                    except RuntimeError:
                        pass  # 重启时旧连接信息可能尚未替换
                time.sleep(0.05)
            else:
                raise TimeoutError('隔离内核未就绪')
            yield rpc
            rpc('kernel/shutdown')
            process.wait(timeout=10)
        finally:
            if process.poll() is None:
                process.terminate()


def rejection(rpc, method, reason, **args):
    try:
        rpc(method, **args)
    except RuntimeError as error:
        assert reason in str(error), error
    else:
        raise AssertionError(f'{method} 应拒绝')


def exercise(root, old, new):
    with kernel(old, root) as rpc:
        project = root / 'project'
        project.mkdir()
        pid = rpc('project/create', name='K02', rootDir=str(project))['project']['id']
        spec = rpc('knowledge/spec/create', projectId=pid, name='T')['spec']['id']
        source = rpc('knowledge/source/create', projectId=pid, specId=spec, name='D', body='中A')['source']
        sid = rpc('knowledge/snapshot/lock', projectId=pid, specId=spec)['snapshot']['id']
        evidence = project / 'evidence.txt'
        evidence.write_bytes(b'observed')
        asset = rpc('asset/register', projectId=pid, path=str(evidence))['asset']['id']
        rpc('asset/preserve', projectId=pid, assetId=asset)
        quote = dict(refId=source['id'], docHash=source['content_hash'], quoteText='中', quoteOffset=0)
        base = dict(snapshotId=sid, body='claim', status='finalized')
        ids = {}
        for kind in ('source', 'snapshot_doc', 'display'):
            value = {'source': 'D', 'seq': 1} if kind == 'display' else {'anchors': [dict(quote, kind=kind)]}
            card = rpc('knowledge/card/create', projectId=pid, title=kind, provenance=value, **base)['card']
            ids[kind] = card['id']
            rpc('knowledge/verdict/decide', projectId=pid, cardId=card['id'], status='confirmed', evidenceAsset=asset)
        original = rpc('knowledge/snapshot/get', projectId=pid, snapshotId=sid)
        decisions = rpc('knowledge/verdict/list', projectId=pid)['items']

    with kernel(new, root) as rpc:
        assert rpc('knowledge/snapshot/get', projectId=pid, snapshotId=sid) == original
        assert rpc('knowledge/verdict/list', projectId=pid)['items'] == decisions
        rejection(rpc, 'knowledge/card/create', '不属于该项目', projectId='default', title='x', **base)
        rejection(rpc, 'knowledge/verdict/decide', '不属于该项目', projectId='default',
                  cardId=ids['source'], status='unverified')
        rejection(rpc, 'knowledge/card/create', '无法核验', projectId=pid, title='bad',
                  provenance={'anchors': [dict(quote, kind='source', quoteOffset=1)]}, **base)
        assert rpc('knowledge/snapshot/get', projectId=pid, snapshotId=sid) == original
        created = rpc('knowledge/card/create', projectId=pid, title='new',
                      provenance={'anchors': [dict(quote, kind='source')]}, **base)['card']
        ids['new'] = created['id']
        rpc('knowledge/verdict/decide', projectId=pid, cardId=created['id'], status='rejected', evidenceAsset=asset)
        rpc('knowledge/source/update', projectId=pid, sourceId=source['id'], body='updated')

    with kernel(new, root) as rpc:
        items = {v['card_id']: v for v in rpc('knowledge/verdict/list', projectId=pid)['items']}
        for name, status in [('source', 'confirmed'), ('new', 'rejected')]:
            row = items[ids[name]]
            assert (row['status'], row['effectiveStatus'], row['reason']) == (status, 'Stale', 'source_changed')
        for name in ('snapshot_doc', 'display'):
            assert items[ids[name]]['effectiveStatus'] == 'Confirmed'
        assert rpc('knowledge/snapshot/get', projectId=pid, snapshotId=sid)['deepLink'] == original['deepLink']

    backup, = (root / 'data').rglob('apiarist-backup-v32-*.db')
    live, = [p for p in backup.parent.glob('*.db') if not p.name.startswith('apiarist-backup-')]
    current = sqlite3.connect(live.as_uri() + '?mode=ro', uri=True)
    try:
        assert current.execute('SELECT max(version) FROM schema_version').fetchone() == (33,)
        inventory = current.execute('''SELECT count(DISTINCT s.id), count(c.id), count(v.card_id),
            count(o.card_id), sum(o.anchor_count), sum(o.outcome='gap'), sum(o.outcome='invalid')
            FROM kn_snapshots s JOIN kn_cards c ON c.snapshot_id=s.id
            LEFT JOIN kn_verdicts v ON v.card_id=c.id LEFT JOIN kn_origin_checks o ON o.card_id=c.id
            WHERE s.project_id=?''', (pid,)).fetchone()
        assert inventory == (1, 4, 4, 4, 3, 1, 0), inventory
        assert current.execute('SELECT count(*) FROM kn_provenance').fetchone() == (3,)
    finally:
        current.close()
    conn = sqlite3.connect(backup.as_uri() + '?mode=ro', uri=True)
    try:
        assert conn.execute('PRAGMA integrity_check').fetchone() == ('ok',)
        assert conn.execute('SELECT max(version) FROM schema_version').fetchone() == (32,)
        assert conn.execute('SELECT count(*) FROM kn_cards').fetchone() == (3,)
    finally:
        conn.close()
    print('K02 v32 -> v33 -> reopen OK')


if __name__ == '__main__':
    if not __debug__ or len(sys.argv) != 3:
        raise SystemExit('python k02_replay.py <v32-cli> <v33-cli>')
    with tempfile.TemporaryDirectory(prefix='k02-') as directory:
        folder = Path(directory)
        (folder / 'offline.toml').write_text('[[provider]]\nname="k02offline"\nbase_url="http://127.0.0.1:1/v1"\n'
                                             'default=true\nmodels=["offline"]\n', encoding='utf8')
        exercise(folder, *(str(Path(arg).resolve(strict=True)) for arg in sys.argv[1:]))
