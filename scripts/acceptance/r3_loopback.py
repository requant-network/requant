#!/usr/bin/env python3
"""Bounded real-node regtest sync, partition, rejoin, restart and backup smoke.

No keys, public endpoints or production data. See the adjacent dated protocol.
The supplied binaries must match the pinned, previously qualified hashes.
"""
import argparse
import hashlib
import json
import os
from pathlib import Path
import resource
import select
import shutil
import signal
import socket
import subprocess
import threading
import time
import urllib.request

NODE_SHA = '3d0e3477733a17bd6099b141a4f70f629cb4d7aec9964035d7de4a8d67aa1fb6'
MINER_SHA = '345de0934980672105b8849ec8c41148965036796395126f2465b01dd2e24283'
PAYEES = {'a': '11' * 32, 'c': '22' * 32}
LIMITS = {'wall_seconds': 240, 'phase_seconds': 30, 'miner_seconds': 10,
          'rss_bytes': 768 * 1024**2, 'disk_bytes': 128 * 1024**2,
          'max_height': 32, 'sample_seconds': 0.25}


def digest(path):
    return hashlib.sha256(Path(path).read_bytes()).hexdigest()


def inventory(path):
    return {str(p.relative_to(path)): digest(p) for p in sorted(path.rglob('*')) if p.is_file()}


def process_limits():
    os.nice(10)
    resource.setrlimit(resource.RLIMIT_CPU, (60, 60))
    resource.setrlimit(resource.RLIMIT_FSIZE, (32 * 1024**2, 32 * 1024**2))


class CutProxy:
    """Opaque byte forwarding; cutting closes existing and refuses new sockets."""
    def __init__(self, target):
        self.target = target
        self.listener = socket.socket()
        self.listener.bind(('127.0.0.1', 0))
        self.listener.listen(4)
        self.listener.settimeout(0.2)
        self.address = '%s:%d' % self.listener.getsockname()
        self.enabled = True
        self.done = False
        self.sockets = set()
        self.lock = threading.Lock()
        self.thread = threading.Thread(target=self.accept, daemon=True)
        self.thread.start()

    def accept(self):
        while not self.done:
            try:
                left, _ = self.listener.accept()
            except (TimeoutError, socket.timeout):
                continue
            except OSError:
                return
            with self.lock:
                if not self.enabled:
                    left.close()
                    continue
                try:
                    right = socket.create_connection(self.target, timeout=1)
                except OSError:
                    left.close()
                    continue
                left.settimeout(1)
                self.sockets.update((left, right))
            threading.Thread(target=self.forward, args=(left, right), daemon=True).start()

    def forward(self, left, right):
        try:
            while not self.done:
                readable, _, _ = select.select([left, right], [], [], 0.2)
                for src in readable:
                    data = src.recv(65536)
                    if not data:
                        return
                    (right if src is left else left).sendall(data)
        except (OSError, ValueError):
            pass
        finally:
            with self.lock:
                self.sockets.difference_update((left, right))
            for sock in (left, right):
                sock.close()

    def cut(self):
        with self.lock:
            self.enabled = False
            for sock in self.sockets:
                try:
                    sock.shutdown(socket.SHUT_RDWR)
                except OSError:
                    pass
                sock.close()

    def restore(self):
        with self.lock:
            self.enabled = True

    def close(self):
        self.cut()
        self.done = True
        self.listener.close()
        self.thread.join(timeout=1)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--node', type=Path, required=True)
    parser.add_argument('--miner', type=Path, required=True)
    parser.add_argument('--output', type=Path, required=True)
    args = parser.parse_args()
    if digest(args.node) != NODE_SHA or digest(args.miner) != MINER_SHA:
        raise SystemExit('Binary identity mismatch; refuse to run')
    args.output.mkdir(mode=0o700, parents=True, exist_ok=False)
    data = args.output / 'state'
    data.mkdir(mode=0o700)
    started = time.monotonic()
    processes, handles, nodes, samples = [], [], {}, []
    monitor_done = threading.Event()
    results = {'complete': False, 'started_utc': time.strftime('%Y-%m-%dT%H:%M:%SZ', time.gmtime()),
               'limits': LIMITS, 'checks': [], 'phases': [], 'commands': [], 'payees': PAYEES,
               'binary_sha256': {'node': NODE_SHA, 'miner': MINER_SHA},
               'harness_sha256': digest(__file__), 'resource_violation': None}
    proxy = None
    opener = urllib.request.build_opener(urllib.request.ProxyHandler({}))

    def save(name, value):
        (args.output / (name + '.json')).write_text(json.dumps(value, indent=2) + '\n')

    def check(label, condition, **detail):
        if not condition:
            raise AssertionError(label + ': ' + str(detail))
        results['checks'].append({'check': label, **detail})
        save('results', results)
        print('PASS:', label, flush=True)

    def timeout(signum, frame):
        raise TimeoutError(results['resource_violation'] or 'Whole-run deadline exceeded')

    def monitor_samples():
        while not monitor_done.wait(LIMITS['sample_seconds']):
            pids = [os.getpid()] + [p.pid for p in processes if p.poll() is None]
            status = subprocess.run(['/bin/ps', '-o', 'rss=', '-p', ','.join(map(str, pids))],
                                    text=True, capture_output=True, timeout=2)
            if status.returncode:
                results['resource_violation'] = 'Cannot sample owned-process RSS'
            rss = sum(int(s) * 1024 for s in status.stdout.split())
            size = sum(p.stat().st_size for p in args.output.rglob('*') if p.is_file())
            samples.append({'elapsed_s': round(time.monotonic() - started, 3), 'rss_bytes': rss, 'disk_bytes': size})
            if rss > LIMITS['rss_bytes'] or size > LIMITS['disk_bytes']:
                results['resource_violation'] = 'RSS or run-directory size exceeded abort threshold'
            if results['resource_violation']:
                os.kill(os.getpid(), signal.SIGUSR1)
                return

    def monitor():
        try:
            monitor_samples()
        except Exception as exc:
            results['resource_violation'] = 'Resource watchdog failed: ' + str(exc)
            os.kill(os.getpid(), signal.SIGUSR1)

    def spawn(argv, label):
        handle = (args.output / (label + '.log')).open('a')
        handles.append(handle)
        proc = subprocess.Popen([str(x) for x in argv], stdout=handle, stderr=handle)
        processes.append(proc)
        results['commands'].append({'label': label, 'argv': [str(x) for x in argv], 'pid': proc.pid})
        return proc

    def rpc(name, method, params=None):
        node = nodes[name]
        if node['proc'].poll() is not None:
            raise RuntimeError('Node exited: ' + name)
        request = urllib.request.Request('http://' + node['rpc'],
            data=json.dumps({'id': 1, 'method': method, 'params': params or []}).encode(),
            headers={'Content-Type': 'application/json'})
        with opener.open(request, timeout=3) as response:
            body = json.load(response)
        if body.get('error'):
            raise RuntimeError(str(body['error']))
        return body['result']

    def wait(label, predicate):
        begin = time.monotonic()
        while True:
            value = predicate()
            if value:
                results['phases'].append({'phase': label, 'seconds': round(time.monotonic() - begin, 4)})
                return value
            if time.monotonic() - begin > LIMITS['phase_seconds']:
                raise TimeoutError(label)
            time.sleep(0.05)

    def start(name, directory=None):
        old = nodes.get(name)
        directory = directory or (old['directory'] if old else data / name)
        # Reserve unique ephemeral ports together, release immediately before exec.
        with socket.socket() as p2p, socket.socket() as api:
            p2p.bind(('127.0.0.1', 0)); api.bind(('127.0.0.1', 0))
            listen, endpoint = ['%s:%d' % s.getsockname() for s in (p2p, api)]
        proc = spawn([args.node, '--network', 'regtest', '--datadir', directory,
                      '--listen', listen, '--rpc', endpoint, '--no-discover', '--threads', '1'], 'node-' + name)
        nodes[name] = {'proc': proc, 'rpc': endpoint, 'listen': listen, 'directory': directory}
        def ready():
            try:
                return rpc(name, 'getinfo')
            except OSError:
                return False
        info = wait(name + ' startup', ready)
        check(name + ' starts on isolated regtest', info['network'] == 'regtest' and info['peers'] == 0)
        return info

    def stop(name):
        rpc(name, 'stop')
        nodes[name]['proc'].wait(timeout=15)
        check(name + ' exits cleanly', nodes[name]['proc'].returncode == 0)

    def join(name, endpoint):
        rpc(name, 'addpeer', [endpoint])

    def infos(names):
        values = {n: rpc(n, 'getinfo') for n in names}
        if any(v['height'] > LIMITS['max_height'] for v in values.values()):
            raise RuntimeError('Active chain exceeds height budget')
        return values

    def same_tip(names):
        values = infos(names)
        return len({(i['height'], i['tip'], i['chainwork']) for i in values.values()}) == 1

    def snapshot(name):
        info = rpc(name, 'getinfo')
        if info['height'] > LIMITS['max_height']:
            raise RuntimeError('Active chain exceeds height budget')
        return {'info': info, 'chain': [rpc(name, 'getblockhash', [h]) for h in range(info['height'] + 1)],
                'audit': rpc(name, 'auditsupply'),
                'balances': {k: rpc(name, 'getbalance', [v]) for k, v in PAYEES.items()},
                'peers': rpc(name, 'getpeerinfo')}

    def agreement(label, names=('a', 'b', 'c')):
        wait(label, lambda: same_tip(names))
        states = {n: snapshot(n) for n in names}
        save(label, states)
        first = states[names[0]]
        check(label + ': full chain, UTXO audit and balances agree',
              all(s['chain'] == first['chain'] and s['audit'] == first['audit'] and
                  s['balances'] == first['balances'] and s['audit']['ok'] for s in states.values()),
              height=first['info']['height'], tip=first['info']['tip'])
        return states

    def mine(name, blocks):
        before = rpc(name, 'getinfo')['height']
        target = before + blocks
        for attempt in range(blocks + 5):
            if rpc(name, 'getinfo')['height'] >= target:
                break
            proc = spawn([args.miner, '--algo', 'tnet', '--backend', 'cpu', '--rpc', nodes[name]['rpc'],
                          '--payee', PAYEES[name], '--worker', 'r3-' + name, '--threads', '1',
                          '--batch', '4', '--blocks', '1', '--seconds', '3'], f'miner-{name}-{before}-{attempt}')
            proc.wait(timeout=LIMITS['miner_seconds'])
            if proc.returncode:
                raise RuntimeError('Miner failed')
            infos((name,))
        height = rpc(name, 'getinfo')['height']
        check(name + ' real miner advances chain', height >= target, before=before, after=height)

    watcher = None
    try:
        # Set inherited OS limits before starting threads; no unsafe preexec_fn.
        process_limits()
        signal.signal(signal.SIGTERM, timeout)
        signal.signal(signal.SIGALRM, timeout)
        signal.signal(signal.SIGUSR1, timeout)
        signal.alarm(LIMITS['wall_seconds'])
        watcher = threading.Thread(target=monitor, daemon=True)
        watcher.start()
        start('a')
        check('A begins at genesis', rpc('a', 'getinfo')['height'] == 0)
        mine('a', 3)
        start('b'); join('b', nodes['a']['listen'])
        agreement('initial-b-sync', ('a', 'b'))
        start('c')
        host, port = nodes['b']['listen'].split(':')
        proxy = CutProxy((host, int(port)))
        join('c', proxy.address)
        baseline = agreement('initial-three-node-sync')
        proxy.cut()
        wait('partition detected', lambda: rpc('c', 'getinfo')['peers'] == 0)
        isolated_tip = rpc('c', 'getinfo')['tip']
        mine('a', 4)
        agreement('a-b-during-partition', ('a', 'b'))
        check('C remains live at old tip while isolated', rpc('c', 'getinfo')['tip'] == isolated_tip)
        mine('c', 2)
        fork = {n: snapshot(n) for n in ('a', 'b', 'c')}
        save('partitioned-forks', fork)
        check('Partition creates a shorter competing C branch',
              fork['c']['info']['height'] > baseline['c']['info']['height'] and
              fork['a']['info']['height'] > fork['c']['info']['height'] and
              fork['a']['info']['tip'] != fork['c']['info']['tip'] and
              fork['c']['info']['peers'] == 0)
        check('C isolated fork has a positive reward before reorg',
              fork['c']['balances']['c']['immature'] > 0)
        proxy.restore(); join('c', proxy.address)
        rejoined = agreement('partition-rejoin')
        check('C adopts A branch and removes its orphaned reward',
              rejoined['c']['info']['tip'] == fork['a']['info']['tip'] and
              rejoined['c']['balances']['c']['confirmed'] == 0 and
              rejoined['c']['balances']['c']['immature'] == 0)
        retained = snapshot('b')
        stop('b')
        backup = data / 'b-backup'
        shutil.copytree(nodes['b']['directory'], backup)
        backup_manifest = inventory(backup)
        save('backup-manifest', backup_manifest)
        mine('a', 2)
        restarted = start('b')
        check('B restart retains pre-stop tip before reconnect', restarted['tip'] == retained['info']['tip'])
        join('b', nodes['a']['listen']); join('c', nodes['b']['listen'])
        agreement('restart-rejoin')
        stop('b')
        # Restore the original stopped backup into a NEW directory; preserve both originals.
        restored_dir = data / 'b-restored'
        shutil.copytree(backup, restored_dir)
        check('Backup bytes survive copy unchanged', inventory(restored_dir) == backup_manifest)
        restored = start('b', restored_dir)
        check('Restored B reports backup tip before reconnect', restored['tip'] == retained['info']['tip'])
        join('b', nodes['a']['listen']); join('c', nodes['b']['listen'])
        agreement('backup-rejoin')
        mine('c', 1)
        final = agreement('final-new-block-relay')
        check('Second miner contributes to final shared chain', final['a']['balances']['c']['immature'] > 0)
        for name in ('a', 'b', 'c'):
            stop(name)
        results['complete'] = True
    except BaseException as exc:
        results['error'] = type(exc).__name__ + ': ' + str(exc)
        raise
    finally:
        signal.alarm(0)
        monitor_done.set()
        if watcher:
            watcher.join(timeout=3)
        if proxy:
            proxy.close()
        for proc in processes:
            if proc.poll() is None:
                proc.terminate()
                try:
                    proc.wait(timeout=3)
                except subprocess.TimeoutExpired:
                    proc.kill(); proc.wait(timeout=3)
        for handle in handles:
            handle.close()
        results['elapsed_seconds'] = round(time.monotonic() - started, 4)
        results['cleanup'] = {'owned_pids': [p.pid for p in processes],
                              'all_exited': all(p.poll() is not None for p in processes),
                              'exit_codes': [p.returncode for p in processes]}
        results['resources'] = {'peak_rss_bytes': max((s['rss_bytes'] for s in samples), default=0),
                                'peak_disk_bytes': max((s['disk_bytes'] for s in samples), default=0)}
        save('resource-samples', samples)
        save('results', results)


if __name__ == '__main__':
    main()
