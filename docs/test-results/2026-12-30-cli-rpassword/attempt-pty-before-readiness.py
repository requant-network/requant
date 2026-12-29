"""Normal offline terminal-input smoke; no interrupted-input exploit reproduction."""
import argparse
import errno
import hashlib
import json
import os
from pathlib import Path
import pty
import select
import signal
import tempfile
import time

parser = argparse.ArgumentParser()
parser.add_argument('--binary', type=Path, required=True)
parser.add_argument('--output', type=Path, required=True)
args = parser.parse_args()
results = {'complete': False, 'checks': [], 'children': [],
           'binary_sha256': hashlib.sha256(args.binary.read_bytes()).hexdigest()}


def run(command, responses):
    pid, fd = pty.fork()
    if pid == 0:
        os.environ.pop('REQUANT_WALLET_PASSPHRASE', None)
        os.environ.pop('REQUANT_WALLET_PHRASE', None)
        os.execv(args.binary, [str(args.binary), *map(str, command), '--network', 'regtest', '--yes'])
    output = b''
    sent = 0
    status = None
    deadline = time.monotonic() + 15
    try:
        while status is None:
            if time.monotonic() > deadline:
                raise TimeoutError('Normal CLI prompt deadline')
            readable, _, _ = select.select([fd], [], [], 0.05)
            if readable:
                try:
                    chunk = os.read(fd, 65536)
                except OSError as exc:
                    if exc.errno != errno.EIO:
                        raise
                    chunk = b''
                output += chunk
            if sent < len(responses):
                prompt, answer = responses[sent]
                if prompt.encode() in output:
                    os.write(fd, answer.encode() + b'\n')
                    sent += 1
            found, raw = os.waitpid(pid, os.WNOHANG)
            if found:
                status = raw
        # Drain bytes already written before child exit.
        while select.select([fd], [], [], 0)[0]:
            try:
                chunk = os.read(fd, 65536)
            except OSError as exc:
                if exc.errno != errno.EIO:
                    raise
                break
            if not chunk:
                break
            output += chunk
        assert sent == len(responses), 'Missing expected normal prompt'
        assert all(answer.encode() not in output for _, answer in responses), 'Input unexpectedly echoed'
        code = os.waitstatus_to_exitcode(status)
        results['children'].append({'pid': pid, 'exit_code': code, 'responses': sent, 'input_not_echoed': True})
        return code, output.decode(errors='replace')
    finally:
        if status is None:
            os.kill(pid, signal.SIGKILL)
            os.waitpid(pid, 0)
        os.close(fd)


def check(name, passed):
    if not passed:
        raise AssertionError(name)
    results['checks'].append(name)
    print('PASS:', name, flush=True)


try:
    with tempfile.TemporaryDirectory(prefix='requant-password-input-') as name:
        key = Path(name) / 'fixture.key'
        rejected = Path(name) / 'mismatch.key'
        # Public synthetic fixture only; no owner credentials or wallet files.
        password = 'local ПАРОЛЬ café 2026!'
        code, output = run(['keygen', key], [('new passphrase: ', password), ('repeat it: ', password)])
        check('Normal Unicode passphrase and confirmation create an encrypted test key without echo',
              code == 0 and key.exists() and 'argon2id' in key.read_text())
        code, output = run(['pubkey', key], [(f'passphrase for {key}: ', password)])
        check('The normal terminal prompt opens the disposable encrypted key', code == 0 and 'pubkey' in output)
        code, output = run(['pubkey', key], [(f'passphrase for {key}: ', 'incorrect synthetic fixture')])
        check('Incorrect normal passphrase is rejected', code != 0 and 'wrong passphrase' in output)
        code, output = run(['keygen', rejected], [('new passphrase: ', password), ('repeat it: ', 'different fixture')])
        check('Mismatched confirmation is rejected without creating a key',
              code != 0 and 'passphrases differ' in output and not rejected.exists())
    results['fixture_directory_removed'] = not Path(name).exists()
    results['complete'] = True
except BaseException as exc:
    results['error'] = type(exc).__name__ + ': ' + str(exc)
    raise
finally:
    args.output.write_text(json.dumps(results, indent=2) + '\n')
