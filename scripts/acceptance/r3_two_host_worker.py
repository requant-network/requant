#!/usr/bin/env python3
"""One-host owner for the frozen private R3 rehearsal; JSON lines on stdin/stdout.

No node starts until an explicit start request. EOF, failed requests and signals
stop every child owned by this worker. The VPS launcher supplies cgroup limits.
"""
import argparse
import json
import os
from pathlib import Path
import platform
import resource
import signal
import socket
import subprocess
import sys
import threading
import time
import urllib.request
import shutil

from r3_loopback import digest, inventory, PAYEES

LIMITS = {'wall_seconds': 600, 'phase_seconds': 60, 'miner_seconds': 20,
          'disk_bytes': 128 * 1024**2, 'file_bytes': 32 * 1024**2,
          'max_height': 32, 'sample_seconds': 0.25}


def wait(label, predicate, seconds=60):
    begin = time.monotonic()
    while True:
        value = predicate()
        if value:
            return value
        if time.monotonic() - begin > seconds:
            raise TimeoutError(label)
        time.sleep(0.1)


class Worker:
    def __init__(self, node, miner, output, node_sha, miner_sha, rss_bytes, monitor_output=None):
        self.node_binary, self.miner_binary = Path(node), Path(miner)
        if digest(node) != node_sha or digest(miner) != miner_sha:
            raise ValueError('Binary identity mismatch; refuse to run')
        self.output = Path(output)
        self.output.mkdir(mode=0o700, parents=True, exist_ok=False)
        self.monitor_output = Path(monitor_output) if monitor_output else self.output
        self.data = self.output / 'state'
        self.data.mkdir(mode=0o700)
        self.directory = self.data / 'node'
        self.backup_manifest = None
        self.proc = None
        self.addresses = None
        self.processes, self.handles, self.samples = [], [], []
        self.done = threading.Event()
        self.watcher = None
        self.started = time.monotonic()
        self.opener = urllib.request.build_opener(urllib.request.ProxyHandler({}))
        runtime_libraries = {}
        if platform.system() == 'Linux':
            library_directory = os.environ.get('LD_LIBRARY_PATH', '')
            if not Path(library_directory).is_absolute() or ':' in library_directory:
                raise ValueError('Linux worker requires one absolute scoped runtime-library directory')
            runtime_libraries['libgomp.so.1'] = digest(Path(library_directory) / 'libgomp.so.1')
        self.results = {'complete': False, 'started_utc': time.strftime('%Y-%m-%dT%H:%M:%SZ', time.gmtime()),
                        'commands': [], 'resource_violation': None,
                        'limits': dict(LIMITS, rss_bytes=rss_bytes),
                        'host': {'hostname': socket.gethostname(), 'system': platform.system(),
                                 'machine': platform.machine(), 'release': platform.release()},
                        'binary_sha256': {'node': node_sha, 'miner': miner_sha},
                        'runtime_library_sha256': runtime_libraries,
                        'worker_sha256': digest(__file__),
                        'loopback_helper_sha256': digest(Path(__file__).with_name('r3_loopback.py'))}

    def save(self):
        (self.output / 'worker-results.json').write_text(json.dumps(self.results, indent=2) + '\n')

    def begin_limits(self):
        # Set inherited limits before any thread/child; never use preexec_fn.
        os.nice(10)
        resource.setrlimit(resource.RLIMIT_CPU, (60, 60))
        resource.setrlimit(resource.RLIMIT_FSIZE, (LIMITS['file_bytes'], LIMITS['file_bytes']))
        self.watcher = threading.Thread(target=self.monitor, daemon=True)
        self.watcher.start()
        self.save()

    def monitor(self):
        try:
            while not self.done.wait(LIMITS['sample_seconds']):
                # All descendants, including the Mac orchestrator's SSH tunnel.
                status = subprocess.run(['/bin/ps', '-axo', 'pid=,ppid=,rss='],
                                        text=True, capture_output=True, timeout=3, check=True)
                rows = [tuple(map(int, row.split())) for row in status.stdout.splitlines()]
                owned = {os.getpid()}
                while True:
                    children = {pid for pid, ppid, _ in rows if ppid in owned}
                    if children <= owned:
                        break
                    owned.update(children)
                rss = sum(rss * 1024 for pid, _, rss in rows if pid in owned)
                size = sum(p.stat().st_size for p in self.monitor_output.rglob('*') if p.is_file())
                self.samples.append({'elapsed_s': round(time.monotonic() - self.started, 3),
                                     'rss_bytes': rss, 'disk_bytes': size})
                if rss > self.results['limits']['rss_bytes'] or size > LIMITS['disk_bytes']:
                    raise RuntimeError('RSS or run-directory size exceeded abort threshold')
        except Exception as exc:
            self.results['resource_violation'] = str(exc)
            os.kill(os.getpid(), signal.SIGUSR1)

    def spawn(self, argv, label):
        handle = (self.output / (label + '.log')).open('a')
        self.handles.append(handle)
        proc = subprocess.Popen([str(x) for x in argv], stdout=handle, stderr=handle)
        self.processes.append(proc)
        self.results['commands'].append({'label': label, 'argv': [str(x) for x in argv], 'pid': proc.pid})
        self.save()
        return proc

    def rpc(self, method, params=None):
        if self.proc is None or self.proc.poll() is not None:
            raise RuntimeError('Owned node is not running')
        if method not in ('getinfo', 'getblockhash', 'auditsupply', 'getbalance', 'getpeerinfo', 'addpeer', 'stop'):
            raise ValueError('RPC outside rehearsal scope')
        if method == 'addpeer':
            endpoint = params[0].split(':')
            if len(endpoint) != 2 or endpoint[0] != '127.0.0.1' or not 1 <= int(endpoint[1]) <= 65535:
                raise ValueError('Peer must be numeric IPv4 loopback')
        request = urllib.request.Request('http://' + self.addresses['rpc'],
            data=json.dumps({'id': 1, 'method': method, 'params': params or []}).encode(),
            headers={'Content-Type': 'application/json'})
        with self.opener.open(request, timeout=5) as response:
            body = json.load(response)
        if body.get('error'):
            raise RuntimeError(str(body['error']))
        result = body['result']
        if method == 'getinfo' and result['height'] > LIMITS['max_height']:
            raise RuntimeError('Active chain exceeds height budget')
        return result

    def start(self):
        if self.proc is not None and self.proc.poll() is None:
            raise RuntimeError('Node already running')
        if self.addresses is None:
            with socket.socket() as p2p, socket.socket() as api:
                p2p.bind(('127.0.0.1', 0)); api.bind(('127.0.0.1', 0))
                self.addresses = dict(zip(('listen', 'rpc'),
                    ['%s:%d' % s.getsockname() for s in (p2p, api)]))
        self.proc = self.spawn([self.node_binary, '--network', 'regtest', '--datadir', self.directory,
            '--listen', self.addresses['listen'], '--rpc', self.addresses['rpc'],
            '--no-discover', '--threads', '1'], 'node')
        def ready():
            try:
                return self.rpc('getinfo')
            except OSError:
                return False
        info = wait('node startup', ready)
        if info['network'] != 'regtest' or info['peers'] != 0:
            raise AssertionError('Node must start on isolated regtest with no peers')
        return {'info': info, **self.addresses}

    def stop(self):
        self.rpc('stop')
        self.proc.wait(timeout=15)
        if self.proc.returncode != 0:
            raise RuntimeError('Node did not exit cleanly')
        return {'pid': self.proc.pid, 'exit_code': self.proc.returncode}

    def snapshot(self):
        info = self.rpc('getinfo')
        return {'info': info, 'chain': [self.rpc('getblockhash', [h]) for h in range(info['height'] + 1)],
                'audit': self.rpc('auditsupply'),
                'balances': {k: self.rpc('getbalance', [v]) for k, v in PAYEES.items()},
                'peers': self.rpc('getpeerinfo')}

    def mine(self, payee, blocks):
        if payee not in PAYEES or not isinstance(blocks, int) or not 1 <= blocks <= 4:
            raise ValueError('Invalid bounded mining request')
        before = self.rpc('getinfo')['height']
        target = before + blocks
        if target > LIMITS['max_height']:
            raise ValueError('Mining would exceed height budget')
        attempts = []
        for attempt in range(blocks + 5):
            if self.rpc('getinfo')['height'] >= target:
                break
            proc = self.spawn([self.miner_binary, '--algo', 'tnet', '--backend', 'cpu',
                '--rpc', self.addresses['rpc'], '--payee', PAYEES[payee], '--worker', 'r3-two-host-' + payee,
                '--threads', '1', '--batch', '4', '--blocks', '1', '--seconds', '3'],
                f'miner-{payee}-{before}-{attempt}')
            proc.wait(timeout=LIMITS['miner_seconds'])
            attempts.append({'pid': proc.pid, 'exit_code': proc.returncode})
            if proc.returncode:
                raise RuntimeError('Miner failed')
            self.rpc('getinfo')
        after = self.rpc('getinfo')['height']
        if after < target:
            raise AssertionError('Real CPU miner did not advance chain to target')
        return {'before': before, 'after': after, 'attempts': attempts, 'payee': payee,
                'host': self.results['host'], 'miner_sha256': self.results['binary_sha256']['miner']}

    def backup(self):
        if self.proc is None or self.proc.poll() != 0:
            raise RuntimeError('Backup requires cleanly stopped node')
        backup = self.data / 'backup'
        shutil.copytree(self.directory, backup)
        self.backup_manifest = inventory(backup)
        (self.output / 'backup-manifest.json').write_text(json.dumps(self.backup_manifest, indent=2) + '\n')
        if not self.backup_manifest:
            raise AssertionError('Backup must contain files')
        return self.backup_manifest

    def restore(self):
        if self.proc is None or self.proc.poll() != 0 or self.backup_manifest is None:
            raise RuntimeError('Restore requires stopped node and existing stopped backup')
        restored = self.data / 'restored'
        shutil.copytree(self.data / 'backup', restored)
        manifest = inventory(restored)
        if manifest != self.backup_manifest:
            raise AssertionError('Backup bytes changed')
        self.directory = restored
        return manifest

    def dispatch(self, op, args=None):
        args = args or {}
        if op == 'metadata':
            return self.results
        if op == 'rpc':
            return self.rpc(**args)
        if op == 'mine':
            return self.mine(**args)
        if args or op not in ('start', 'stop', 'snapshot', 'backup', 'restore'):
            raise ValueError('Unknown worker request')
        return getattr(self, op)()

    def cleanup(self):
        self.done.set()
        if self.watcher:
            self.watcher.join(timeout=4)
        for proc in self.processes:
            if proc.poll() is None:
                proc.terminate()
                try:
                    proc.wait(timeout=3)
                except subprocess.TimeoutExpired:
                    proc.kill(); proc.wait(timeout=3)
        for handle in self.handles:
            handle.close()
        self.results['elapsed_seconds'] = round(time.monotonic() - self.started, 4)
        self.results['cleanup'] = {'owned_pids': [p.pid for p in self.processes],
            'all_exited': all(p.poll() is not None for p in self.processes),
            'exit_codes': [p.returncode for p in self.processes]}
        self.results['resources'] = {
            'peak_rss_bytes': max((s['rss_bytes'] for s in self.samples), default=0),
            'peak_disk_bytes': max((s['disk_bytes'] for s in self.samples), default=0)}
        (self.output / 'resource-samples.json').write_text(json.dumps(self.samples, indent=2) + '\n')
        self.save()
        return self.results


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for arg in ('node', 'miner', 'output', 'node-sha', 'miner-sha'):
        parser.add_argument('--' + arg, required=True)
    args = parser.parse_args()
    worker = Worker(args.node, args.miner, args.output, args.node_sha, args.miner_sha, 512 * 1024**2)
    request_id = None
    def timeout(signum, frame):
        raise TimeoutError(worker.results['resource_violation'] or 'Worker signal/deadline')
    for sig in (signal.SIGTERM, signal.SIGALRM, signal.SIGUSR1):
        signal.signal(sig, timeout)
    signal.alarm(LIMITS['wall_seconds'])
    try:
        worker.begin_limits()
        for line in sys.stdin:
            request = json.loads(line)
            request_id = request['id']
            if request['op'] == 'shutdown':
                worker.results['complete'] = True
                response = worker.cleanup()
                print(json.dumps({'id': request_id, 'result': response}), flush=True)
                return
            result = worker.dispatch(request['op'], request.get('args'))
            print(json.dumps({'id': request_id, 'result': result}), flush=True)
        worker.results['error'] = 'Control stdin closed before explicit shutdown'
    except BaseException as exc:
        worker.results['error'] = type(exc).__name__ + ': ' + str(exc)
        print(json.dumps({'id': request_id, 'error': worker.results['error']}), flush=True)
        raise
    finally:
        signal.alarm(0)
        worker.cleanup()


if __name__ == '__main__':
    main()
