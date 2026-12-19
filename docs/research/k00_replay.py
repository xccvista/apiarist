"""K00 离线复验。只对新建临时内核调用业务 RPC，退出后清理合成数据。"""
import hashlib
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import time


def replay(rpc, root, missing):
    folder = root / ('missing' if missing else 'positive')
    folder.mkdir()
    project = rpc('project/create', name=folder.name, rootDir=str(folder))['project']['id']

    def kn(method, **args):
        return rpc('knowledge/' + method, projectId=project, **args)

    spec = kn('spec/create', name='Export')['spec']['id']
    source = kn('source/create', specId=spec, name='scope', body='P1,P2 eligible')['source']
    first = kn('snapshot/lock', specId=spec)['snapshot']['id']
    ids = [first]

    def read(label):
        details = [kn('snapshot/get', snapshotId=i) for i in ids]
        pending = kn('pending/list')['items']
        verdicts = kn('verdict/list')['items']
        summary = kn('summary')['summary']
        assert pending == kn('pending/list', specId=spec)['items']
        assert verdicts == kn('verdict/list', specId=spec)['items']
        assert summary['project_id'] == project and summary['pending_count'] == len(pending)
        assert summary['locked_count'] == 1 and summary['dirty_count'] == summary['revoked_count'] == 0
        overview, = summary['specs']
        assert overview['locked_seq'] == len(ids) and overview['id'] == spec
        assert overview['card_count'] == sum(len(d['cards']) for d in details)
        for n, detail in enumerate(details, 1):
            snap, cards = detail['snapshot'], detail['cards']
            assert snap['id'] == ids[n-1] and snap['seq'] == n
            assert snap['status'] == ('locked' if n == len(ids) else 'superseded')
            doc, = detail['docs']
            assert (doc['source_id'], doc['body'], doc['content_hash']) == (
                source['id'], source['body'], source['content_hash'])
            assert snap['card_count'] == len(cards)
            assert snap['confirmed_count'] == sum(c['status'] == 'finalized' for c in cards)
            effective = {v['card_id'] for v in verdicts if v['effectiveStatus'] == 'Confirmed'}
            count = sum(c['id'] in effective for c in cards)
            print(folder.name, label, n, snap['status'], len(cards), snap['confirmed_count'],
                  count, len(pending), [v['effectiveStatus'] for v in verdicts], summary['specs'][0]['card_count'])
            assert count == int(label == 'control')
        return details, pending, verdicts, summary

    initial, pending, verdicts, _ = read('lock')
    assert not initial[0]['cards'] and not pending and not verdicts
    a = kn('card/create', snapshotId=first, title='A', body='both exported', status='finalized')['card']['id']
    one, pending, verdicts, _ = read('A')
    assert [(c['id'], c['status']) for c in one[0]['cards']] == [(a, 'finalized')]
    assert not pending and not verdicts
    b = kn('card/create', snapshotId=first, title='B', body='check P2', status='draft')['card']['id']
    before = read('B')
    assert not before[2] and len(before[0][0]['cards']) == 2
    assert [(c['id'], c['snapshot_id']) for c in before[1]] == [(b, first)]
    decision = dict(cardId=a, status='rejected')
    if missing:
        try:
            kn('verdict/decide', **decision)
        except RuntimeError as error:
            print('missing evidence refused')
            assert '证据' in str(error) and 'rejected' in str(error)
        else:
            raise AssertionError('缺证却成功')
        assert read('refused') == before

    evidence = folder / 'observed.txt'
    evidence.write_bytes(b'observed=P1,P2' if missing else b'observed=P1; missing=P2')
    digest = hashlib.sha256(evidence.read_bytes()).hexdigest()
    asset = rpc('asset/register', projectId=project, path=str(evidence))['asset']
    assert asset['state'] == 'scratch'
    saved = rpc('asset/preserve', projectId=project, assetId=asset['id'])['asset']
    assert saved['state'] == 'artifact' and saved['content_hash'] == digest
    if missing:
        kn('verdict/decide', cardId=a, status='confirmed', evidenceAsset=saved['id'])
        control, = read('control')[2]
        assert control['status'] == 'confirmed' and control['evidence_hash'] == digest
        return
    kn('verdict/decide', evidenceAsset=saved['id'], **decision)
    rejected = read('reject')
    verdict, = rejected[2]
    assert verdict['card_id'] == a and verdict['status'] == 'rejected' and verdict['effectiveStatus'] == 'Rejected'
    assert verdict['decided_by'] == 'user' and verdict['evidence_asset'] == saved['id']
    assert verdict['evidence_hash'] == digest
    ids.append(kn('snapshot/lock', specId=spec, regenerate=True)['snapshot']['id'])
    after = read('regenerate')
    assert after[1][0]['snapshot_status'] == 'superseded'
    old, new = after[0]
    assert first != ids[1] and not new['cards'] and old['docs'] == new['docs']
    assert old['snapshot']['content_hash'] == new['snapshot']['content_hash']
    assert not before[2] and rejected[2] == after[2]
    for details, pending, _, summary in (before, rejected, after):
        assert {c['id']: c['status'] for c in details[0]['cards']} == {a: 'finalized', b: 'draft'}
        assert [(c['id'], c['snapshot_id']) for c in pending] == [(b, first)]
        assert summary['specs'][0]['pending_count'] == 1


def main():
    if not __debug__:
        raise RuntimeError('请启用 Python 断言')
    exe = str(Path(sys.argv[1]).resolve(strict=True))
    with tempfile.TemporaryDirectory(prefix='k00-') as directory:
        root = Path(directory)
        config = root / 'offline.toml'
        config.write_text('[[provider]]\nname="k00offline"\nbase_url="http://127.0.0.1:1/v1"\n'
                          'default=true\nmodels=["offline"]\n', encoding='utf8')
        data = root / 'data'
        env = dict(os.environ, APIARIST_CONFIG=str(config), APIARIST_DATA_DIR=str(data))

        def rpc(method, **args):
            result = subprocess.run([exe, 'rpc', method, json.dumps(args)], cwd=root, env=env,
                                    capture_output=True, encoding='utf8', timeout=30)
            if result.returncode:
                raise RuntimeError(result.stderr.strip())
            return json.loads(result.stdout)

        with subprocess.Popen([exe, 'serve'], cwd=root, env=env) as server:
            try:
                for _ in range(200):
                    if server.poll() is not None:
                        raise RuntimeError('内核启动失败')
                    if (data / 'endpoint.json').exists():
                        break
                    time.sleep(0.05)
                else:
                    raise TimeoutError('隔离内核未就绪')
                assert [p['id'] for p in rpc('project/list')['projects']] == ['default']
                for missing in (False, True):
                    replay(rpc, root, missing)
                rpc('kernel/shutdown')
                server.wait(timeout=10)
            finally:
                if server.poll() is None:
                    server.terminate()
    print('K00 OK')


if __name__ == '__main__':
    main()
