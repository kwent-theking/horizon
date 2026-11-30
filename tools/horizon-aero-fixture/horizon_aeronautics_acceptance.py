"""Run the mounted-bearing, powered-flight and yawed-wall gates on hosted CI."""

import argparse
import hashlib
import json
import math
import os
import re
import subprocess
import sys
import time
from functools import partial
from pathlib import Path

NAME = 'HorizonQA'
WALL_CENTER = (83.5, 182.5, 82.5)
WALK_START = (80.5, 181.0, 82.5)
WALK_TICKS = 30
NUMBER = r'[+-]?(?:\d+(?:\.\d*)?|\.\d+)(?:[eE][+-]?\d+)?'


def write_report(path, value):
    path.write_text(json.dumps(value, indent=2, allow_nan=False) + '\n', encoding='utf-8')


def vector(values, size=3):
    if len(values) != size or not all(type(n) in (int, float) and math.isfinite(n) for n in values):
        raise ValueError(f'Expected a finite {size}-component vector: {values}')
    return tuple(values)


def split_numbers(text, pattern, description):
    match = re.search(pattern, text)
    if match is None:
        raise ValueError(f'Missing {description} in server reply: {text}')
    return tuple(map(float, match.groups()))


def server_player(reply):
    components = r'\s*,\s*'.join(f'({NUMBER})[dDfF]?' for _ in range(3))
    return vector(split_numbers(reply, rf'following entity data:\s*\[\s*{components}\s*\]', 'player Pos'))


def wall_pose(reply):
    pos = vector(split_numbers(reply, 'Position: +' + ' +'.join(f'({NUMBER})' for _ in range(3)), 'wall position'))
    quat = vector(split_numbers(reply, 'Orientation: +' + ' +'.join(f'({NUMBER})' for _ in range(4)),
                                'wall orientation'), 4)
    x, y, z, w = quat
    if (math.dist(pos, WALL_CENTER) > 0.04 or abs(x) > 0.02 or abs(z) > 0.02
            or abs(abs(y) - math.sqrt(0.5)) > 0.02 or abs(abs(w) - math.sqrt(0.5)) > 0.02):
        raise ValueError(f'The server did not place the 90-degree wall: {pos}, {quat}')
    return {'position': pos, 'orientation': quat}


def wall_target(answer):
    pos = (answer or {}).get('block') or {}
    pos = pos.get('pos')
    if isinstance(pos, list) and len(pos) == 3 and all(type(n) is int for n in pos):
        if abs(pos[0]) >= 20_000_000 and abs(pos[2]) >= 20_000_000:
            return pos
    return None


def validate_walks(blocked, cleared):
    # The 1-block wall is centered on x=83.5 after yaw. The player has a 0.3-block half-width.
    contact = WALL_CENTER[0] - 0.5 - 0.3
    for phase in (blocked, cleared):
        for side in ('client_start', 'server_start'):
            if math.dist(vector(phase[side]), WALK_START) > 0.15:
                raise ValueError(f'Both runs must begin at the same spawn: {phase}')
        if phase['held_ticks'] < WALK_TICKS or phase['held_ticks'] > WALK_TICKS + 15:
            raise ValueError(f'Unexpected walk duration: {phase}')
        for side in ('client_mid', 'client_end', 'server_end'):
            _, y, z = vector(phase[side])
            if abs(y - WALK_START[1]) > 0.20 or abs(z - WALK_START[2]) > 0.20:
                raise ValueError(f'The player left the level floor or walking line: {phase}')
        if math.dist(phase['client_end'], phase['server_end']) > 0.25:
            raise ValueError(f'Client and server disagree on the final player position: {phase}')
    if abs(blocked['client_mid'][0] - contact) > 0.38:
        raise ValueError(f'The player failed to reach the yawed wall: {blocked}')
    for side in ('client_end', 'server_end'):
        if abs(blocked[side][0] - contact) > 0.22 or cleared[side][0] < WALL_CENTER[0] + 1.0:
            raise ValueError(f'Expected contact with the wall and passage when cleared: {blocked}, {cleared}')


def collision(console, ctl, wait_status_for, wait_target, evidence):
    cx, cy, cz = WALL_CENTER
    x, y, z = WALK_START
    # Equal-mass, symmetric stock blocks make the wall pivot its geometric center.
    console.reply('sable paused true', 'forceload add 64 64 111 111',
                  'fill 76 181 77 98 185 89 minecraft:air',
                  'fill 76 180 77 98 180 89 minecraft:smooth_stone',
                  'fill 80 181 82 86 183 82 minecraft:obsidian',
                  'sable assemble area 80 181 82 86 183 82',
                  'sable forceload add @l', 'sable name set @l HorizonYawWall',
                  f'sable teleport @l {cx} {cy} {cz} 90 0', label='AERO_WALL_SETUP', timeout=90)
    pose = wall_pose(console.reply('sable info @l', label='AERO_WALL_POSE'))

    def start_walk(label):
        ctl('release')
        reply = console.reply(f'gamemode survival {NAME}', f'tp {NAME} {x} {y} {z} -90 0',
                              f'data get entity {NAME} Pos', label=f'AERO_WALL_START_{label}')
        wait_status_for(f'wall-start-{label}', lambda state: (state.get('player') or {}).get('on_ground')
                        and math.dist(state['player']['position'], WALK_START) < 0.15, 25)
        ctl('look', -90, 0)
        return server_player(reply)

    def walk(label, start):
        before = ctl('state')
        ctl('key', 'w', 'down')
        try:
            ctl('wait', WALK_TICKS // 2, timeout=25)
            midway = ctl('state')
            ctl('wait', WALK_TICKS // 2, timeout=25)
        finally:
            ctl('key', 'w', 'up')
        up = ctl('state')
        ctl('wait', 8, timeout=15)
        server_end = server_player(console.reply(f'data get entity {NAME} Pos', label=f'AERO_WALL_END_{label}'))
        end = ctl('state')
        ctl('screenshot', evidence / f'wall-{label.lower()}.png', timeout=45)
        return {'client_start': before['player']['position'], 'server_start': start,
                'held_ticks': up['ticks'] - before['ticks'], 'client_mid': midway['player']['position'],
                'client_end': end['player']['position'], 'server_end': server_end}

    start = start_walk('BLOCKED')
    target = wall_target(wait_target('wall-backing-target', lambda hit: wall_target(hit) is not None))
    backing = ' '.join(map(str, target))
    proof = console.reply(f'execute if block {backing} minecraft:obsidian run say HORIZON_AERO_WALL_FOUND',
                          label='AERO_WALL_BACKING')
    if 'HORIZON_AERO_WALL_FOUND' not in proof:
        raise ValueError(f'Client targeted the wrong backing wall block: {backing}')
    blocked = walk('BLOCKED', start)
    removed = console.reply('sable remove @l', label='AERO_WALL_REMOVE')
    if 'Removed HorizonYawWall' not in removed:
        raise ValueError(f'Server did not remove the yawed wall: {removed}')
    start = start_walk('CLEARED')
    wait_target('wall-no-backing-target', lambda hit: wall_target(hit) is None)
    cleared = walk('CLEARED', start)
    result = {'pose': pose, 'backing_target': target, 'blocked': blocked, 'cleared': cleared}
    write_report(evidence / 'collision-proof.json', result)
    validate_walks(blocked, cleared)
    return result


def gyro_stop(console, ctl, wait, evidence):
    report = json.loads((evidence / 'gyro-proof.json').read_text(encoding='utf-8'))
    x, y, z = report['controller']
    expected = report['restored']['server']
    at = f'{x} {y} {z}'
    lever = f'{x} {y - 1} {z - 1}'
    disconnected = console.reply(
        f'setblock {lever} minecraft:lever[face=wall,facing=north,powered=true]',
        f'execute if block {x} {y - 1} {z} create:clutch[powered=true] run say HORIZON_GYRO_CLUTCH_OFF',
        label='AERO_GYRO_CUT_SHAFT',
    )
    if 'HORIZON_GYRO_CLUTCH_OFF' not in disconnected:
        raise ValueError(f'The stock shaft did not disconnect: {disconnected}')

    speed = None
    deadline = time.monotonic() + 30
    while time.monotonic() < deadline:
        raw = console.reply(f'data get block {at} RotationSpeed', label='AERO_GYRO_STOP_RATE')
        speed, = split_numbers(raw, rf'(?m)following block data:[ \t]*({NUMBER})[fF]?[ \t]*\r?$',
                               'gyro rotation rate')
        if abs(speed) < 0.02:
            break
    else:
        raise ValueError(f'Stock gyro did not come to rest: {speed}')

    sample = console.reply(f'horizon_gyro_sample {at}', f'horizon_gyro_source {at}',
                           label='AERO_GYRO_STOP_SAMPLE')
    rotor = re.search(r'HORIZON_GYRO_SAMPLE (\{[^}]+\})', sample)

    def rendered_sails(status):
        return next((row for row in status.get('bearing_rotors', [])
                     if row['entity'] == expected['entity_id'] and row['vertices'] > 0), None)

    witness = {'rotation_rate': speed, 'previous_assembled_rotor': expected['uuid']}
    if rotor:
        final = json.loads(rotor[1])
        if final['uuid'] != expected['uuid'] or abs(final['rpm']) >= 0.02 or final['sail_blocks'] != 4:
            raise ValueError(f'The stock gyro did not keep the same stationary sails: {final}')
        state = wait('gyro-stopped-sails', rendered_sails, 20)
        samples = [vector(rendered_sails(state)['point_from_anchor'])]
        for ticks in (7, 11):
            ctl('wait', ticks, timeout=20)
            row = rendered_sails(ctl('status'))
            if row is None:
                raise ValueError('The assembled stationary sails are missing in Horizon')
            samples.append(vector(row['point_from_anchor']))
        if any(math.dist(samples[0], sample) > 0.05 for sample in samples[1:]):
            raise ValueError(f'Client sails kept moving after the stock gyro stopped: {samples}')
        witness.update(server=final, rendered_points=samples)
    else:
        backing = re.search(r'HORIZON_GYRO_SOURCE (\[[^\]\r\n]+\])', sample)
        if 'no live assembled rotor' not in sample or backing is None or json.loads(backing[1]) != report['source_cells_before']:
            raise ValueError(f'No proof of stock disassembly and restored sails: {sample}')
        wait('gyro-disassembled', lambda status: rendered_sails(status) is None, 20)
        witness['restored_source_cells'] = json.loads(backing[1])
    ctl('screenshot', evidence / 'gyro-stopped.png', timeout=45)
    write_report(evidence / 'gyro-stop-proof.json', witness)


def gyro_and_wall(horizon, home, evidence):
    from client128 import export_states
    from horizon_fixture import ctl_client, server_console, stop_process, wait_control, wait_status
    from horizon_gyro import install_oracle, scenario
    from stand128 import running_server

    install_oracle(horizon, home)
    states = export_states(horizon, home, evidence)
    runtime = home.parent / 'runtime'
    runtime.mkdir(mode=0o700)
    game = home.parent / 'horizon-game'
    bins = horizon / 'target' / 'fast'
    resources = horizon / '.local' / 'horizon-client' / '26.3'
    env = dict(os.environ, XDG_RUNTIME_DIR=str(runtime), HORIZON_SERVER_STATES=str(states))
    command = [bins / 'horizon-client', '--resources', resources, '--control', '--offscreen',
               '--render-distance', '4', '--width', '1280', '--height', '720']
    with (evidence / 'horizon.log').open('wb') as log:
        client = subprocess.Popen(command, cwd=game, env=env, stdout=log, stderr=subprocess.STDOUT)
        try:
            ctl = ctl_client(bins, env, game)
            wait = partial(wait_status, ctl, client, evidence)
            wait('title', lambda value: value.get('screen') == 'title', 1200)
            with running_server(home, evidence, heap='4G') as server:
                console = server_console(server, evidence / 'server.log')
                scenario(console, ctl, wait, evidence)

                def wait_target(label, predicate):
                    return wait_control(client, evidence, label, lambda: ctl('looking-at', timeout=5),
                                        predicate, timeout=20)

                def walk_at_wall():
                    removed = console.reply('sable remove @l', label='AERO_GYRO_REMOVE')
                    if 'Removed HorizonGyro' not in removed:
                        raise ValueError(f'Server did not remove the previous fixture: {removed}')
                    collision(console, ctl, wait, wait_target, evidence)

                execute_phases(evidence / 'gyro-wall-phases.json', {}, {
                    'gyro-stop': (lambda: gyro_stop(console, ctl, wait, evidence), ['gyro-stop-proof.json']),
                    'yawed-wall': (walk_at_wall, ['collision-proof.json']),
                })
        finally:
            stop_process(client, timeout=15)


def powered_flight(horizon, root, evidence):
    from horizon_droneworks_flight import play

    # Droneworks is an optional pinned overlay. Reuse the same minimal stock dependency set as the passed flight jobs.
    home = root / 'turn' / 'stand'
    prepare = Path(__file__).with_name('horizon_droneworks.py')
    env = dict(os.environ, JAVA_HOME=os.environ['JAVA_HOME_25_X64'])
    subprocess.run([sys.executable, '-B', prepare, 'prepare-stock', horizon, home, evidence],
                   env=env, check=True, timeout=2400)
    turn = evidence / 'turn'
    turn.mkdir()
    play(horizon, home, turn)

    # The rotor fixture expects the first Sable plot and four fresh motors.
    fresh = root / 'rotor' / 'stand'
    mods = fresh / 'mods'
    mods.mkdir(parents=True)
    (fresh / 'libraries').symlink_to(home / 'libraries', target_is_directory=True)
    (fresh / 'installer.jar').symlink_to(home / 'installer.jar')
    for jar in (home / 'mods').glob('*.jar'):
        if jar.name != 'horizon-drone-axis-oracle.jar':
            (mods / jar.name).symlink_to(jar)
    game = fresh.parent / 'horizon-game'
    game.mkdir()
    prepared = home.parent / 'horizon-game'
    (game / 'horizon-mods').symlink_to(prepared / 'horizon-mods', target_is_directory=True)
    (game / 'horizon-mods.txt').symlink_to(prepared / 'horizon-mods.txt')
    rotor = evidence / 'rotor'
    rotor.mkdir()
    play(horizon, fresh, rotor, attitude=True, rotor=True, stock_assets=True)


def execute_phases(report_path, source, phases):
    report = {'source': source, 'phases': {}}
    for label, (operation, witnesses) in phases.items():
        try:
            operation()
            for name in witnesses:
                artifact = report_path.parent / name
                if not artifact.is_file() or not json.loads(artifact.read_text(encoding='utf-8')):
                    raise ValueError(f'Missing proof {name}')
            report['phases'][label] = {'verified': True, 'witnesses': witnesses}
        except (Exception, SystemExit) as error:
            report['phases'][label] = {'verified': False, 'error': str(error)}
            print(f'Aeronautics {label} failed: {error}', flush=True)
        write_report(report_path, report)
    if not all(value['verified'] for value in report['phases'].values()):
        raise SystemExit('Aeronautics acceptance failed; see aeronautics-acceptance.json')
    return report


def main(horizon, home, evidence):
    if os.environ.get('GITHUB_ACTIONS') != 'true' or not os.environ.get('RUNNER_TEMP'):
        raise SystemExit('This live fixture is restricted to the hosted Actions runner')
    temp = Path(os.environ['RUNNER_TEMP']).resolve()
    if not all(path.is_relative_to(temp) and path != temp for path in (home, evidence)):
        raise SystemExit('The stand and evidence must be disposable runner paths')
    gyro = evidence / 'gyro-wall'
    flight = evidence / 'flight'
    gyro.mkdir(parents=True)
    flight.mkdir()
    source = {'actions_commit': os.environ['GITHUB_SHA'], 'actions_run': os.environ['GITHUB_RUN_ID']}
    for name in ('pack.lock.json', 'horizon-menu-suite.patch'):
        source[name] = hashlib.sha256(Path(__file__).with_name(name).read_bytes()).hexdigest()
    execute_phases(evidence / 'aeronautics-acceptance.json', source, {
        'gyro-and-wall': (lambda: gyro_and_wall(horizon, home, gyro),
                          ['gyro-wall/gyro-proof.json', 'gyro-wall/gyro-stop-proof.json',
                           'gyro-wall/collision-proof.json']),
        'flight-and-rotor': (lambda: powered_flight(horizon, home.parent / 'aeronautics-flight', flight),
                             ['flight/turn/droneworks-turn-proof.json',
                              'flight/rotor/droneworks-attitude-proof.json',
                              'flight/rotor/droneworks-rotor-proof.json']),
    })


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ('horizon', 'home', 'evidence'):
        parser.add_argument(name, type=lambda value: Path(value).resolve())
    args = parser.parse_args()
    main(args.horizon, args.home, args.evidence)
