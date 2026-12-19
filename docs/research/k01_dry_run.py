"""K01 迁移预演。临时内核造样，迁移判定仅处理内存副本。"""
import copy
import hashlib
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import time


def classify(detail, card, reference):
    """仅演示整份冻结原文的身份核对，不解析或替代生产出处协议。"""
    if reference is None:
        return 'gap'
    snap = detail['snapshot']
    if (reference['project'], reference['spec'], reference['snapshot']) != (
            snap['project_id'], snap['spec_id'], card['snapshot_id']):
        return 'mismatch'
    if snap['id'] != card['snapshot_id'] or card not in detail['cards']:
        return 'mismatch'
    docs = [d for d in detail['docs'] if d['source_id'] == reference['source']]
    if len(docs) != 1:
        return 'gap'
    doc = docs[0]
    digest = hashlib.sha256(doc['body'].encode('utf8')).hexdigest()
    if digest != doc['content_hash'] or digest != reference['digest']:
        return 'mismatch'
    return 'review'


def exercise(rpc):
    project = 'default'

    def kn(method, **args):
        return rpc('knowledge/' + method, projectId=project, **args)

    spec = kn('spec/create', name='K01')['spec']['id']
    first = kn('source/create', specId=spec, name='same', body='page one')['source']
    try:
        kn('source/create', specId=spec, name='same', body='page two')
    except RuntimeError as error:
        assert 'kn_sources.spec_id, kn_sources.name' in str(error)
    else:
        raise AssertionError('同 Spec 重名约束变化，请复查基线')
    other = kn('spec/create', name='other')['spec']['id']
    second = kn('source/create', specId=other, name='same', body='page two')['source']
    sid = kn('snapshot/lock', specId=spec)['snapshot']['id']
    kn('card/create', snapshotId=sid, title='same', body='page one', status='finalized')

    def read():
        return (kn('snapshot/get', snapshotId=sid), kn('summary'),
                kn('pending/list'), kn('verdict/list'))

    before = read()
    detail = copy.deepcopy(before[0])
    card, = detail['cards']
    assert card['provenance'] is None and not before[3]['items']
    assert len(detail['docs']) == 1 and detail['docs'][0]['name'] == second['name']
    assert first['id'] != second['id']
    ref = dict(project=project, spec=spec, snapshot=sid, source=first['id'],
               digest=first['content_hash'])
    cases = [
        ('no-reference', card['provenance'], 'gap'),
        ('unknown-source', dict(ref, source='missing'), 'gap'),
        ('homonym', dict(ref, source=second['id']), 'gap'),
        ('foreign-project', dict(ref, project='other'), 'mismatch'),
        ('foreign-spec', dict(ref, spec='other'), 'mismatch'),
        ('wrong-snapshot', dict(ref, snapshot='other'), 'mismatch'),
        ('wrong-digest', dict(ref, digest='0' * 64), 'mismatch'),
        ('verified-reference', ref, 'review'),
    ]
    for name, candidate, expected in cases:
        result = classify(detail, card, candidate)
        assert result == expected, (name, result)
        print(name, result)
    assert read() == before
    print('K01 dry run OK')


def main():
    if not __debug__:
        raise RuntimeError('请启用 Python 断言')
    exe = str(Path(sys.argv[1]).resolve(strict=True))
    with tempfile.TemporaryDirectory(prefix='k01-') as directory:
        root = Path(directory)
        config = root / 'offline.toml'
        config.write_text('[[provider]]\nname="k01offline"\nbase_url="http://127.0.0.1:1/v1"\n'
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
                exercise(rpc)
                rpc('kernel/shutdown')
                server.wait(timeout=10)
            finally:
                if server.poll() is None:
                    server.terminate()


if __name__ == '__main__':
    main()
