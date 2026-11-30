"""Isolated NeoForge stand for the public Aeronautics CI fixture.

This module supplies the stand helpers used by the shared scenarios. Its only
mods are pinned public downloads and the separately scoped CI login fixture.
"""

import argparse
import base64
from concurrent.futures import ThreadPoolExecutor
from contextlib import contextmanager
import hashlib
from io import BytesIO
import json
import os
from pathlib import Path
import shutil
import subprocess
import time
from urllib.parse import urlsplit
from urllib.request import Request, urlopen
from zipfile import ZipFile


NEOFORGE = '21.1.265'
MAVEN = 'https://maven.neoforged.net/releases/net/neoforged/neoforge'
INSTALLER_HASH = 'a547ccc30a80a675d1c61d04b55d10c45c39a86971e09731482c50a24399d1a2'
PORT = 25565
CHUNK_PACKET = 'play/level_chunk_with_light'
LOGIN_FIXTURE = ('loginbypass-1.0.9.jar', 8185,
                 'cedee1a81da564db5ef17accc81864ce1fd6c470319a41a3d16d9dadf803595421616f53a85f72c9c4a442ba1e4b803b9b893c91f141c73611dd9338be187507')

BASE = (
    ('create', 'create-1.21.1-6.0.10.jar', 'LNytGWDc/UjX6dr61', 19123767,
     'ef87fe5709f1ba1f5b8bb20a2925b5afb4669e178fd6d8bf10c167759eefe37a'),
    ('aeronautics_bundled', 'create-aeronautics-bundled-1.21.1-1.3.2.jar', 'oWaK0Q19/44pLdPGg', 33123131,
     'a3f330d4757640f8715d991a43eedb826e4d0e51558d859c843ae6693bd35f1e'),
    ('sable', 'sable-neoforge-1.21.1-2.0.6.jar', 'T9PomCSv/fg9dTRz9', 12986135,
     '9c199157843bf953a47dff625fc5bb41c01a90538d35ad18e6996bbcb8a617c2'),
)


def read_inputs():
    files, downloads = [], {}
    for identifier, name, pin, size, digest in BASE:
        project, version = pin.split('/')
        downloads[name] = {'url': f'https://cdn.modrinth.com/data/{project}/versions/{version}/{name}'}
        files.append({'file': name, 'mods': [{'id': identifier}], 'bytes': size, 'sha256': digest})
    return {'neoforge': NEOFORGE, 'files': files}, downloads


def verified_write(path, stream, expected_hash, expected_size=None, *, algorithm='sha256'):
    temporary = path.with_suffix('.part')
    size = 0
    digest = hashlib.new(algorithm)
    try:
        with temporary.open('xb') as target:
            for chunk in iter(lambda: stream.read(1024 * 1024), b''):
                size += len(chunk)
                if expected_size is not None and size > expected_size:
                    raise ValueError(f'Size mismatch: {path.name}')
                digest.update(chunk)
                target.write(chunk)
        if (expected_size is not None and size != expected_size) or digest.hexdigest() != expected_hash:
            raise ValueError(f'Integrity mismatch: {path.name}')
        temporary.replace(path)
    finally:
        temporary.unlink(missing_ok=True)


def download(url, path, expected_hash, expected_size=None):
    for attempt in range(3):
        try:
            request = Request(url, headers={'User-Agent': 'Horizon-Aeronautics-CI/1.0'})
            with urlopen(request, timeout=90) as response:
                site = urlsplit(response.url)
                if site.scheme != 'https' or site.hostname not in {'cdn.modrinth.com', 'maven.neoforged.net'}:
                    raise ValueError(f'Unexpected upstream for {path.name}')
                verified_write(path, response, expected_hash, expected_size)
            return
        except OSError:
            if attempt == 2:
                raise
            time.sleep(2 ** attempt)


def configure_server(home, port=PORT):
    (home / 'eula.txt').write_text('eula=true\n', encoding='utf-8')
    (home / 'server.properties').write_text(
        f'server-ip=127.0.0.1\nserver-port={port}\nonline-mode=false\n'
        'enable-query=false\nenable-rcon=false\nenforce-secure-profile=false\n'
        'max-players=2\nview-distance=4\nsimulation-distance=4\nlevel-seed=1833\n',
        encoding='utf-8',
    )


def server_args(home):
    return '@' + str(home / 'libraries' / 'net' / 'neoforged' / 'neoforge' / NEOFORGE / 'unix_args.txt')


@contextmanager
def running_server(home, evidence, *, heap='3G'):
    configure_server(home)
    server_log = evidence / 'server.log'
    with server_log.open('wb') as output:
        command = ['java', f'-Xmx{heap}', server_args(home), 'nogui']
        server = subprocess.Popen(command, cwd=home, stdin=subprocess.PIPE,
                                  stdout=output, stderr=subprocess.STDOUT)
        try:
            deadline = time.monotonic() + 900
            with server_log.open(encoding='utf-8', errors='replace') as log:
                while time.monotonic() < deadline:
                    if server.poll() is not None:
                        raise RuntimeError('NeoForge stopped before startup completed. See encrypted evidence.')
                    if any('Done (' in line and 'For help, type "help"' in line for line in log):
                        break
                    time.sleep(2)
                else:
                    raise RuntimeError('NeoForge startup timed out')
            yield server
        finally:
            if server.poll() is None:
                try:
                    server.stdin.write(b'stop\n')
                    server.stdin.flush()
                    server.wait(timeout=60)
                except (BrokenPipeError, subprocess.TimeoutExpired):
                    server.kill()
                    server.wait()


def require_runner(*paths):
    try:
        root = Path(os.environ['RUNNER_TEMP']).resolve(strict=True)
    except (OSError, KeyError):
        raise SystemExit('The Aeronautics fixture requires a hosted Actions runner') from None
    if os.environ.get('GITHUB_ACTIONS') != 'true' or not all(
            path.is_relative_to(root) and path != root for path in paths):
        raise SystemExit('Use disposable directories on a hosted Actions runner')


def reuse(home, evidence):
    """Adopt only the verified public stand inputs, leaving its server/world untouched."""
    runner = Path(os.environ['RUNNER_TEMP']).resolve()
    live = Path(os.environ['NEOFORGE_HOME']).resolve()
    source = runner / 'mods'
    mods = home / 'mods'
    mods.mkdir(parents=True)
    for mod, name, _, size, digest in BASE:
        input_name = 'aeronautics-bundle.jar' if mod == 'aeronautics_bundled' else name
        with (source / input_name).open('rb') as stream:
            verified_write(mods / name, stream, digest, size)
    name, size, digest = LOGIN_FIXTURE
    with (source / name).open('rb') as stream:
        verified_write(mods / name, stream, digest, size, algorithm='sha512')
    (home / 'libraries').symlink_to(live / 'libraries', target_is_directory=True)
    if not Path(server_args(home)[1:]).is_file():
        raise ValueError('Pinned NeoForge libraries are missing from the public stand')

    prepared = runner / 'game' / 'horizon-mods'
    game = home.parent / 'horizon-game'
    content = game / 'horizon-mods'
    content.mkdir(parents=True)
    required = ('create', 'aeronautics', 'simulated', 'offroad')
    for mod in required:
        addon = prepared / mod
        if not (addon / 'horizon-mod.toml').is_file():
            raise ValueError(f'The public stand has not prepared {mod}')
        (content / mod).symlink_to(addon, target_is_directory=True)
    (game / 'horizon-mods.txt').write_text(''.join(f'mod.{name}:true\n' for name in required),
                                          encoding='utf-8')
    record_inputs(evidence, [])


def record_inputs(evidence, overlay):
    public = [{'name': name, 'sha256': digest} for _, name, _, _, digest in BASE]
    (evidence / 'public-inputs.json').write_text(json.dumps({
        'actions_commit': os.environ['GITHUB_SHA'], 'actions_run': os.environ['GITHUB_RUN_ID'],
        'neoforge': NEOFORGE, 'installer_sha256': INSTALLER_HASH, 'public_mods': public, 'overlay': overlay,
    }, indent=2), encoding='utf-8')


def provision(home, evidence, *, droneworks):
    mods = home / 'mods'
    mods.mkdir(parents=True)
    _, downloads = read_inputs()
    with ThreadPoolExecutor(max_workers=4) as workers:
        jobs = [workers.submit(download, downloads[name]['url'], mods / name, digest, size)
                for _, name, _, size, digest in BASE]
        installer = home / 'installer.jar'
        jobs.append(workers.submit(download, f'{MAVEN}/{NEOFORGE}/neoforge-{NEOFORGE}-installer.jar',
                                   installer, INSTALLER_HASH))
        for job in jobs:
            job.result()

    overlay = []
    if droneworks:
        from droneworks import install_overlay
        overlay = install_overlay(home, baseline=len(BASE))
    try:
        fixture = base64.b64decode(os.environ.pop('LOGINBYPASS_JAR_B64'), validate=True)
    except (ValueError, KeyError):
        raise SystemExit('The existing CI login fixture is missing or invalid') from None
    name, size, digest = LOGIN_FIXTURE
    verified_write(mods / name, BytesIO(fixture), digest, size, algorithm='sha512')

    with (evidence / 'install.log').open('wb') as log:
        subprocess.run(['java', '-jar', installer, '--installServer'], cwd=home,
                       stdout=log, stderr=subprocess.STDOUT, timeout=600, check=True)
    record_inputs(evidence, overlay)


def prepare(horizon, home, evidence, *, droneworks):
    from client128 import prepare as prepare_client

    # Only these verified public content JARs enter the asset importer.
    content = home.parent / 'asset-input'
    mods = content / 'mods'
    mods.mkdir(parents=True)
    server_mods = home / 'mods'
    (mods / BASE[0][1]).symlink_to(server_mods / BASE[0][1])
    required = {'aeronautics', 'simulated', 'offroad'}
    bundle = server_mods / BASE[1][1]
    with ZipFile(bundle) as jar:
        for mod in sorted(required):
            suffix = f'.{mod}-neoforge-1.21.1-1.3.2.jar'
            member, = (name for name in jar.namelist()
                       if name.startswith('META-INF/jarjar/') and name.endswith(suffix))
            with jar.open(member) as source, (mods / f'{mod}.jar').open('xb') as target:
                shutil.copyfileobj(source, target)
    if droneworks:
        from droneworks import RELEASES
        name = RELEASES[0][0]
        (mods / name).symlink_to(server_mods / name)
        required.add('droneworks')
    prepare_client(horizon, content, evidence, include=required)


def play(horizon, home, evidence, phase):
    if phase == 'powered-flight':
        from horizon_aeronautics_flight import play as powered_flight
        powered_flight(horizon, home, evidence)
        return
    if phase == 'gyro-wall':
        from horizon_aeronautics_acceptance import gyro_and_wall
        gyro_and_wall(horizon, home, evidence)
        return
    from horizon_droneworks_flight import play as flight
    rotation = phase == 'attitude-rotor'
    flight(horizon, home, evidence, attitude=rotation, rotor=rotation, stock_assets=True)


if __name__ == '__main__':
    # When run as a script the shared helpers must import this same module.
    import sys
    sys.modules['stand128'] = sys.modules[__name__]
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('action', choices=('reuse', 'provision', 'prepare', 'play'))
    parser.add_argument('phase', choices=('gyro-wall', 'powered-flight', 'flight', 'attitude-rotor'))
    for name in ('horizon', 'home', 'evidence'):
        parser.add_argument(name, type=lambda value: Path(value).resolve())
    args = parser.parse_args()
    require_runner(args.home, args.evidence)
    args.evidence.mkdir(parents=True, exist_ok=True)
    if args.action == 'reuse':
        if args.phase not in ('gyro-wall', 'powered-flight'):
            parser.error('Prepared ci/proto-d inputs only cover stock Aeronautics')
        reuse(args.home, args.evidence)
    elif args.action == 'provision':
        provision(args.home, args.evidence, droneworks=args.phase in ('flight', 'attitude-rotor'))
    elif args.action == 'prepare':
        prepare(args.horizon, args.home, args.evidence, droneworks=args.phase in ('flight', 'attitude-rotor'))
    else:
        play(args.horizon, args.home, args.evidence, args.phase)
