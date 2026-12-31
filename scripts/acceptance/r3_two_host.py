#!/usr/bin/env python3
"""Frozen two-physical-host private-regtest functional rehearsal, never public mining."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import select
import signal
import socket
import subprocess
import time

from r3_loopback import CutProxy, digest, NODE_SHA, MINER_SHA, PAYEES
from r3_two_host_worker import Worker, LIMITS, wait

PIN_FILE = Path(__file__).resolve().parents[2] / 'docs/test-results/2026-12-31-r3-two-host/binary-pins.json'


class Remote:
    def __init__(self, argv, logfile):
        self.handle = logfile.open('a')
        self.proc = subprocess.Popen(argv, stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                                     stderr=self.handle, text=True, bufsize=1)
        self.counter = 0

    def call(self, op, **args):
        self.counter += 1
        self.proc.stdin.write(json.dumps({'id': self.counter, 'op': op, 'args': args}) + '\n')
        self.proc.stdin.flush()
        # A mining request may contain several individually bounded subprocesses.
        deadline = 180 if op == 'mine' else 60
        readable, _, _ = select.select([self.proc.stdout], [], [], deadline)
        if not readable:
            raise TimeoutError('Remote command: ' + op)
        line = self.proc.stdout.readline()
        if not line:
            raise RuntimeError('Remote worker stdout closed during ' + op)
        response = json.loads(line)
        if response.get('id') != self.counter or 'error' in response:
            raise RuntimeError('Remote worker response: ' + str(response))
        return response['result']

    def close(self):
        # EOF triggers the remote finally block, even after an incomplete request.
        if not self.proc.stdin.closed:
            self.proc.stdin.close()
        try:
            self.proc.wait(timeout=20)
        except subprocess.TimeoutExpired:
            self.proc.terminate()
            try:
                self.proc.wait(timeout=3)
            except subprocess.TimeoutExpired:
                self.proc.kill(); self.proc.wait(timeout=3)
        self.handle.close()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--node', type=Path, required=True)
    parser.add_argument('--miner', type=Path, required=True)
    parser.add_argument('--output', type=Path, required=True)
    parser.add_argument('--remote-launch-json', type=Path, required=True,
                        help='JSON argv array launching the VPS worker via SSH and bounded systemd service')
    parser.add_argument('--ssh-host', required=True)
    parser.add_argument('--ssh-key', type=Path, required=True)
    parser.add_argument('--protocol-commit', required=True,
                        help='Full frozen commit; executable harness and protocol files must match it')
    args = parser.parse_args()
    repo = Path(__file__).resolve().parents[2]
    protocol = PIN_FILE.with_name('PROTOCOL.md')
    if len(args.protocol_commit) != 40 or any(c not in '0123456789abcdef' for c in args.protocol_commit):
        raise SystemExit('Protocol commit must be a full lowercase Git SHA')
    for path in (Path(__file__).resolve(), Path(__file__).with_name('r3_two_host_worker.py'),
                 Path(__file__).with_name('r3_loopback.py'), PIN_FILE, protocol):
        committed = subprocess.run(['git', 'show', args.protocol_commit + ':' + str(path.resolve().relative_to(repo))],
                                   cwd=repo, capture_output=True, check=True).stdout
        if hashlib.sha256(committed).hexdigest() != digest(path):
            raise SystemExit('File does not match frozen protocol commit: ' + str(path))
    pins = json.loads(PIN_FILE.read_text())
    linux_pins = pins['linux_amd64']['binary_sha256']
    if any(not isinstance(v, str) or len(v) != 64 or any(c not in '0123456789abcdef' for c in v)
           for v in linux_pins.values()) or set(linux_pins) != {'node', 'miner'}:
        raise SystemExit('Linux pins are not frozen; refuse to run')
    remote_argv = json.loads(args.remote_launch_json.read_text())
    if not isinstance(remote_argv, list) or not remote_argv or not all(isinstance(s, str) for s in remote_argv):
        raise SystemExit('Remote launch must be a nonempty JSON argv array')
    args.output.mkdir(mode=0o700, parents=True, exist_ok=False)
    local, remote, proxy, tunnel, tunnel_log = None, None, None, None, None
    started = time.monotonic()
    results = {'complete': False, 'started_utc': time.strftime('%Y-%m-%dT%H:%M:%SZ', time.gmtime()),
               'checks': [], 'phases': [], 'mining': [], 'limits': LIMITS, 'payees': PAYEES,
               'harness_sha256': digest(__file__), 'pins_sha256': digest(PIN_FILE),
               'protocol_commit': args.protocol_commit, 'protocol_sha256': digest(protocol),
               'remote_launch_argv': remote_argv}

    def save(name, value):
        (args.output / (name + '.json')).write_text(json.dumps(value, indent=2) + '\n')

    def check(label, condition, **detail):
        if not condition:
            raise AssertionError(label + ': ' + str(detail))
        results['checks'].append({'check': label, **detail})
        save('results', results)
        print('PASS:', label, flush=True)

    def call(name, op, **kw):
        return local.dispatch(op, kw) if name == 'a' else remote.call(op, **kw)

    def rpc(name, method, params=None):
        return call(name, 'rpc', method=method, params=params)

    def phase(label, predicate):
        begin = time.monotonic()
        value = wait(label, predicate, LIMITS['phase_seconds'])
        results['phases'].append({'phase': label, 'seconds': round(time.monotonic() - begin, 4)})
        return value

    def same_tip():
        values = [rpc(n, 'getinfo') for n in ('a', 'c')]
        return len({(i['height'], i['tip'], i['chainwork']) for i in values}) == 1

    def agreement(label):
        phase(label, same_tip)
        states = {n: call(n, 'snapshot') for n in ('a', 'c')}
        save(label, states)
        a, c = states['a'], states['c']
        check(label + ': chain, UTXO audit and reward balances agree',
              a['chain'] == c['chain'] and a['audit'] == c['audit'] and
              a['balances'] == c['balances'] and a['audit']['ok'],
              height=a['info']['height'], tip=a['info']['tip'])
        return states

    def mine(name, blocks):
        evidence = call(name, 'mine', payee=name, blocks=blocks)
        results['mining'].append(evidence)
        check(name + ' real miner advances chain', evidence['after'] >= evidence['before'] + blocks,
              **evidence)

    def reward_total(state, payee):
        balance = state['balances'][payee]
        return balance['confirmed'] + balance['immature']

    def cut():
        proxy.cut()
        phase('live partition detected on both hosts',
              lambda: all(rpc(n, 'getinfo')['peers'] == 0 for n in ('a', 'c')))

    def join():
        proxy.restore()
        rpc('a', 'addpeer', [proxy.address])

    def timeout(signum, frame):
        raise TimeoutError((local and local.results['resource_violation']) or 'Signal or whole-run deadline')

    for sig in (signal.SIGTERM, signal.SIGALRM, signal.SIGUSR1):
        signal.signal(sig, timeout)
    signal.alarm(LIMITS['wall_seconds'])
    try:
        local = Worker(args.node, args.miner, args.output / 'mac', NODE_SHA, MINER_SHA,
                       768 * 1024**2, monitor_output=args.output)
        local.begin_limits()
        remote = Remote(remote_argv, args.output / 'remote-control.log')
        metadata = remote.call('metadata')
        save('remote-metadata', metadata)
        check('Pinned Linux binaries and identical worker/helper verified before node startup',
              metadata['binary_sha256'] == linux_pins and
              metadata['runtime_library_sha256'] == pins['linux_amd64']['runtime_library_sha256'] and
              metadata['worker_sha256'] == local.results['worker_sha256'] and
              metadata['loopback_helper_sha256'] == local.results['loopback_helper_sha256'])
        check('Two distinct physical host environments identified',
              local.results['host']['system'] == 'Darwin' and metadata['host']['system'] == 'Linux' and
              metadata['host']['machine'] == 'x86_64' and
              local.results['host']['hostname'] != metadata['host']['hostname'],
              mac=local.results['host'], vps=metadata['host'])
        check('Remote worker advertises frozen budgets',
              metadata['limits'] == dict(LIMITS, rss_bytes=512 * 1024**2))
        a = call('a', 'start')
        check('Mac A begins at genesis', a['info']['height'] == 0)
        mine('a', 3)
        c = call('c', 'start')
        check('Fresh VPS C begins at genesis before late join', c['info']['height'] == 0)
        for endpoint in (c['listen'], c['rpc']):
            host, port = endpoint.split(':')
            check('VPS endpoint is numeric loopback', host == '127.0.0.1' and 1 <= int(port) <= 65535,
                  endpoint=endpoint)
        with socket.socket() as reserve:
            reserve.bind(('127.0.0.1', 0))
            tunnel_port = reserve.getsockname()[1]
        remote_port = int(c['listen'].split(':')[1])
        ssh_argv = ['/usr/bin/ssh', '-F', '/dev/null', '-N', '-T', '-o', 'BatchMode=yes', '-o', 'StrictHostKeyChecking=yes',
                    '-o', 'ExitOnForwardFailure=yes', '-o', 'ConnectTimeout=10',
                    '-o', 'ServerAliveInterval=10', '-o', 'ServerAliveCountMax=2',
                    '-i', str(args.ssh_key), '-L', f'127.0.0.1:{tunnel_port}:127.0.0.1:{remote_port}', args.ssh_host]
        tunnel_log = (args.output / 'ssh-tunnel.log').open('a')
        tunnel = subprocess.Popen(ssh_argv, stdin=subprocess.DEVNULL, stdout=tunnel_log, stderr=tunnel_log)
        results['tunnel'] = {'argv': ssh_argv, 'pid': tunnel.pid}
        def tunnel_ready():
            if tunnel.poll() is not None:
                raise RuntimeError('SSH tunnel exited')
            try:
                with socket.create_connection(('127.0.0.1', tunnel_port), timeout=1):
                    return True
            except OSError:
                return False
        phase('SSH numeric-loopback P2P tunnel ready', tunnel_ready)
        proxy = CutProxy(('127.0.0.1', tunnel_port))
        join()
        baseline = agreement('initial-two-host-sync')
        cut()
        isolated = rpc('c', 'getinfo')
        mine('a', 4)
        check('VPS C remains live at old tip while Mac A advances',
              rpc('c', 'getinfo')['tip'] == isolated['tip'])
        mine('c', 2)
        fork = {n: call(n, 'snapshot') for n in ('a', 'c')}
        save('partitioned-forks', fork)
        check('Live partition produces shorter competing VPS branch',
              fork['c']['info']['height'] > baseline['c']['info']['height'] and
              fork['a']['info']['height'] > fork['c']['info']['height'] and
              int(fork['a']['info']['chainwork'], 16) > int(fork['c']['info']['chainwork'], 16) and
              fork['a']['info']['tip'] != fork['c']['info']['tip'] and
              all(fork[n]['info']['peers'] == 0 for n in ('a', 'c')))
        check('VPS isolated fork has positive immature reward', fork['c']['balances']['c']['immature'] > 0)
        join()
        rejoined = agreement('partition-rejoin')
        check('VPS adopts Mac branch and removes orphaned reward',
              rejoined['c']['info']['tip'] == fork['a']['info']['tip'] and
              rejoined['c']['balances']['c']['confirmed'] == 0 and
              rejoined['c']['balances']['c']['immature'] == 0)
        retained = call('c', 'snapshot')
        cut()
        save('vps-stop-for-backup', call('c', 'stop'))
        backup = call('c', 'backup')
        save('vps-backup-manifest', backup)
        mine('a', 2)
        restarted = call('c', 'start')
        check('VPS restart retains stopped tip before reconnect', restarted['info']['tip'] == retained['info']['tip'])
        join()
        agreement('restart-rejoin')
        cut()
        save('vps-stop-for-restore', call('c', 'stop'))
        restored_manifest = call('c', 'restore')
        check('Stopped VPS backup bytes survive copy unchanged', restored_manifest == backup)
        restored = call('c', 'start')
        check('Restored VPS reports original backup tip before reconnect', restored['info']['tip'] == retained['info']['tip'])
        join()
        agreement('backup-rejoin')
        # Explicit fresh contributions from each physical host after restoration.
        before_c = call('a', 'snapshot')
        mine('c', 1)
        after_c = agreement('new-vps-block-relay')
        check('New VPS reward enters shared active chain after restore',
              reward_total(after_c['a'], 'c') > reward_total(before_c, 'c'))
        before_a = after_c['a']
        mine('a', 1)
        final = agreement('new-mac-block-relay')
        check('New Mac reward enters shared active chain after restore',
              reward_total(final['c'], 'a') > reward_total(before_a, 'a'))
        for name in ('a', 'c'):
            save(name + '-final-stop', call(name, 'stop'))
        remote_results = remote.call('shutdown')
        save('remote-worker-results', remote_results)
        check('Remote owned processes exited without resource violation',
              remote_results['complete'] and remote_results['cleanup']['all_exited'] and
              not remote_results['resource_violation'])
        local.results['complete'] = True
        results['complete'] = True
    except BaseException as exc:
        results['error'] = type(exc).__name__ + ': ' + str(exc)
        raise
    finally:
        signal.alarm(0)
        if proxy:
            proxy.close()
        if tunnel:
            if tunnel.poll() is None:
                tunnel.terminate()
                try:
                    tunnel.wait(timeout=3)
                except subprocess.TimeoutExpired:
                    tunnel.kill(); tunnel.wait(timeout=3)
            results['tunnel']['exit_code'] = tunnel.returncode
        if tunnel_log:
            tunnel_log.close()
        if remote:
            remote.close()
            results['remote_control_exit_code'] = remote.proc.returncode
            if remote.proc.returncode != 0:
                results['complete'] = False
                results['error'] = results.get('error', 'Remote launch/control did not exit cleanly')
        if local:
            save('local-worker-results', local.cleanup())
            if local.results['resource_violation']:
                results['complete'] = False
        results['elapsed_seconds'] = round(time.monotonic() - started, 4)
        save('results', results)
    if not results['complete']:
        raise SystemExit('Rehearsal did not complete successfully')


if __name__ == '__main__':
    main()
