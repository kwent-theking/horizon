"""Compare the rendered Aeronautics bearing and sails to the stock server pose."""

from functools import partial
from pathlib import Path
from zipfile import ZipFile
import json
import math
import os
import re
import shutil
import subprocess
import sys
import time

from client128 import export_states, prepare
from horizon_fixture import ctl_client, server_console, stop_process, wait_status
from stand128 import PORT, running_server

NAME = 'HorizonQA'
GYRO = 'aeronautics:gyroscopic_propeller_bearing'
BUNDLE = 'create-aeronautics-bundled-1.21.1-1.3.2.jar'
AERO_JAR = 'dev.eriksonn.aeronautics.aeronautics-neoforge-1.21.1-1.3.2.jar'
START = (83.5, 191, 82.5)


def prepare_assets(horizon, home, evidence):
    content = home.parent / 'asset-input'
    mods = content / 'mods'
    mods.mkdir(parents=True)
    for jar in (home / 'mods').glob('*.jar'):
        (mods / jar.name).symlink_to(jar)
    with ZipFile(home / 'mods' / BUNDLE) as bundle:
        nested = bundle.read(f'META-INF/jarjar/{AERO_JAR}')
    (mods / 'aeronautics-neoforge-1.21.1-1.3.2.jar').write_bytes(nested)
    prepare(horizon, content, evidence, include={'aeronautics', 'ae2', 'farmersdelight', 'apotheosis'})


def install_oracle(horizon, home):
    sys.path.insert(0, str(horizon / 'tools'))
    os.environ['HORIZON_NEOFORGE'] = '21.1.265'
    import neoforge_oracle as oracle

    oracle.LOCAL = home.parent / 'gyro-oracle-build'
    source = Path(__file__).resolve().with_name('gyro-oracle')
    addon = oracle.build(home, source=source, name='horizon-gyro-oracle.jar')
    shutil.copyfile(addon, home / 'mods' / addon.name)


def angle(a, b):
    if len(a) != 3 or len(b) != 3 or not all(map(math.isfinite, (*a, *b))):
        return math.inf
    length = math.hypot(*a) * math.hypot(*b)
    if not length:
        return math.inf
    dot = sum(x * y for x, y in zip(a, b))
    dot /= length
    return math.degrees(math.acos(max(-1.0, min(1.0, dot))))


def play(horizon, home, evidence):
    install_oracle(horizon, home)
    states = export_states(horizon, home, evidence)
    runtime = home.parent / 'runtime'
    runtime.mkdir(mode=0o700)
    game = home.parent / 'horizon-game'
    bins = horizon / 'target' / 'fast'
    resources = horizon / '.local' / 'horizon-client' / '26.3'
    env = dict(os.environ, XDG_RUNTIME_DIR=str(runtime), HORIZON_SERVER_STATES=str(states))
    with (evidence / 'gyro-client.log').open('wb') as log:
        client = subprocess.Popen([bins / 'horizon-client', '--resources', resources, '--control',
                                   '--offscreen', '--render-distance', '4', '--width', '1280', '--height', '720'],
                                  cwd=game, env=env, stdout=log, stderr=subprocess.STDOUT)
        try:
            ctl = ctl_client(bins, env, game)
            wait = partial(wait_status, ctl, client, evidence)
            wait('title', lambda s: s.get('screen') == 'title', 1200)
            with running_server(home, evidence, heap='4G') as server:
                scenario(server_console(server, evidence / 'server.log'), ctl, wait, evidence)
        finally:
            stop_process(client, timeout=15)


def scenario(console, ctl, wait, evidence):
    console.reply('forceload add 64 64 111 111', 'gamerule doDaylightCycle false', 'time set 6000',
                  'weather clear', 'sable paused true', label='GYRO_AREA', timeout=120)
    console.reply('fill 79 180 78 88 180 86 minecraft:smooth_stone',
                  'fill 81 180 80 85 180 84 minecraft:air',
                  'fill 81 181 80 85 181 84 minecraft:oak_planks',
                  'setblock 83 180 82 minecraft:oak_planks',
                  'setblock 83 181 82 create:clutch[axis=y]',
                  'fill 83 181 80 83 181 81 minecraft:air',
                  f'setblock 83 182 82 {GYRO}[facing=up]',
                  'fill 81 183 82 85 183 82 create:white_sail[facing=up]',
                  'setblock 83 183 82 create:radial_chassis[axis=y,sticky_east=true,sticky_west=true]',
                  'sable assemble area 81 180 80 85 183 84', 'sable forceload add @l',
                  'sable name set @l HorizonGyro', 'sable info @l', label='GYRO_ASSEMBLE_HULL', timeout=70)
    ctl('connect', f'127.0.0.1:{PORT}', NAME, timeout=60)
    wait('gyro-world', lambda s: (s.get('server') or {}).get('loaded')
         and (s.get('renderer') or {}).get('drawn_sections', 0) > 0, 360)

    def status_entry(state, key, pos=None):
        return next((v for v in (state.get(key) or [])
                     if v['vertices'] > 0 and (pos is None or v['controller'] == pos)), None)

    def overlook(height):
        console.reply(f'gamemode spectator {NAME}', f'tp {NAME} 89 {height + 1} 82.5',
                      label='GYRO_OVERVIEW')
        ctl('look-at', 83.5, height, 82.5, timeout=15)

    def pose(pitch, label):
        x, y, z = START
        console.reply(f'sable teleport @l {x} {y} {z} 0 {pitch}', label=label)

    overlook(183)
    state = wait('gyro-mounted-plate', lambda s: status_entry(s, 'gyro_bearings'), 90)
    controller = status_entry(state, 'gyro_bearings')['controller']
    x, y, z = controller
    at = f'{x} {y} {z}'
    clutch = f'{x} {y - 1} {z}'
    motor = f'{x} {y - 2} {z}'
    lever = [x, y - 1, z - 1]
    lever_at = ' '.join(map(str, lever))
    lock = f'{x + 1} {y} {z}'
    supply = f'{x + 2} {y} {z}'
    physical = console.reply(f'execute if block {at} {GYRO}[facing=up] run say HORIZON_GYRO_STOCK_AT_PLOT',
                             label='GYRO_VERIFY_BACKING_BLOCK')
    if 'HORIZON_GYRO_STOCK_AT_PLOT' not in physical:
        raise RuntimeError(f'The rendered plate points at the wrong block: {physical}')

    def source_blocks(label):
        raw = console.reply(f'horizon_gyro_source {at}', label='SOURCE_' + label)
        match = re.search(r'HORIZON_GYRO_SOURCE (\[[^\]\r\n]+\])', raw)
        if match is None:
            raise RuntimeError(f'No authoritative rotor block states: {raw}')
        return json.loads(match[1])

    def sample(label):
        raw = console.reply(f'horizon_gyro_sample {at}', label='ORACLE_' + label)
        found = re.search(r'HORIZON_GYRO_SAMPLE (\{[^}]+\})', raw)
        return json.loads(found[1]) if found else None

    # The stock bearing assembles as soon as its rotational input comes on.
    # Disable the clutch before placing the motor so the player controls that transition.
    console.reply(f'setblock {lever_at} minecraft:lever[face=wall,facing=north,powered=true]',
                  label='GYRO_HOLD_DRIVE')
    held = console.reply(f'execute if block {clutch} create:clutch[powered=true] '
                         'run say HORIZON_GYRO_DRIVE_HELD', label='GYRO_VERIFY_CLUTCH')
    if 'HORIZON_GYRO_DRIVE_HELD' not in held:
        raise RuntimeError(f'The stock clutch did not disconnect the drive: {held}')
    console.reply(f'setblock {motor} create:creative_motor[facing=up]', label='GYRO_ADD_MOTOR')
    original = source_blocks('BEFORE_ASSEMBLY')
    sail = 'create:white_sail'
    chassis = 'create:radial_chassis'
    if original != [sail, sail, chassis, sail, sail]:
        raise RuntimeError(f'Unexpected gyro assembly cells in the backing plot: {original}')
    if before := sample('DRIVE_HELD'):
        raise RuntimeError(f'The stock rotor assembled before Horizon released the drive: {before}')

    console.reply(f'gamemode creative {NAME}', f'clear {NAME}', f'tp {NAME} 83.5 181 78.5 0 0',
                  label='GYRO_OPERATOR')
    time.sleep(0.6)
    for height in (181.5, 181.65, 181.35, 181.8, 181.2):
        ctl('look-at', 83.5, height, 81.75, timeout=12)
        hit = ctl('looking-at', timeout=8)
        if (hit.get('block') or {}).get('pos') == lever:
            break
    else:
        raise RuntimeError(f'Horizon did not target the clutch lever in the backing plot at {lever}: {hit}')
    ctl('use-item', timeout=12)

    assembled = None
    deadline = time.monotonic() + 25
    while time.monotonic() < deadline:
        assembled = sample('ASSEMBLED')
        if assembled and abs(assembled['rpm']) >= 1 and assembled['sail_blocks'] == 4:
            break
        time.sleep(0.35)
    else:
        raise RuntimeError(f'The stock gyro did not assemble its four sails under power: {assembled}')
    drive = console.reply(f'execute if block {lever_at} minecraft:lever[powered=false] '
                          f'if block {clutch} create:clutch[powered=false] '
                          'run say HORIZON_GYRO_DRIVE_RELEASED', label='GYRO_VERIFY_LEVER')
    if 'HORIZON_GYRO_DRIVE_RELEASED' not in drive:
        raise RuntimeError(f'Horizon interaction did not reconnect the stock drive: {drive}')
    transferred = source_blocks('AFTER_ASSEMBLY')
    if any(block == sail for block in transferred):
        raise RuntimeError(f'Stock sails remained in the plot despite the entity: {transferred}')
    print('HORIZON_GYRO_ASSEMBLED ' + json.dumps({'server': assembled, 'source': transferred}), flush=True)

    pose(0, 'GYRO_LEVEL_POSE')
    overlook(192)
    ctl('key', 'f1', 'tap')

    def compare(label, locked, tilted):
        limit = lambda normal: (10 < angle(normal, (0, 1, 0)) < 12.2
                                if tilted else angle(normal, (0, 1, 0)) <= 0.6)
        deadline = time.monotonic() + 25
        current = None
        while time.monotonic() < deadline:
            current = sample(label)
            if current and current['locked'] is locked and limit(current['normal']):
                break
            time.sleep(0.3)
        else:
            raise RuntimeError(f'Stock rotor did not settle in {label}: {current}')
        server = current
        if server['uuid'] != assembled['uuid'] or abs(server['rpm']) < 1:
            raise RuntimeError(f'Stock rotor changed identity or stalled: {server}')
        if tilted and server['normal'][2] >= -0.1:
            raise RuntimeError(f'Stock rotor tilted in the wrong direction: {server}')

        plate = sails = None

        def ready(value):
            nonlocal plate, sails
            plate = status_entry(value, 'gyro_bearings', controller)
            sails = status_entry(value, 'bearing_rotors', controller)
            if not plate or plate.get('parts') != 10 or not sails or not sails.get('plot_normal'):
                return False
            if plate['powered'] is not locked or sails['entity'] != assembled['entity_id']:
                return False
            return (limit(plate['normal']) and angle(plate['normal'], server['normal']) <= 0.8
                    and angle(sails['plot_normal'], server['normal']) <= 0.8)

        try:
            wait('gyro-' + label, ready, 40)
        except RuntimeError as error:
            raise RuntimeError(f'Gyro {label} did not match stock: server={server}, plate={plate}, sails={sails}') from error
        phase = {'server': server, 'plate': plate, 'sails': sails,
                 'stock_tilt_degrees': angle(server['normal'], (0, 1, 0))}
        print(f'HORIZON_GYRO_PHASE {label} ' + json.dumps(phase), flush=True)
        ctl('screenshot', evidence / f'gyro-{label}.png', timeout=45)
        return phase

    level = compare('level', False, False)
    pose(20, 'GYRO_20_DEGREE_HULL')
    allowed = compare('free', False, True)
    console.reply(f'setblock {lock} minecraft:redstone_block', label='GYRO_REDSTONE_LOCK')
    locked = compare('locked', True, False)
    # The dust support must not relay the signal into the adjacent clutch.
    console.reply(f'setblock {x + 1} {y - 1} {z} minecraft:smooth_stone_slab[type=top]',
                  f'setblock {lock} minecraft:redstone_wire[east=side,west=side]',
                  f'setblock {supply} minecraft:redstone_block', label='GYRO_POWER_THROUGH_DUST')
    powered = console.reply(f'execute if block {lock} minecraft:redstone_wire[power=15] '
                            f'if block {clutch} create:clutch[powered=false] '
                            'run say HORIZON_GYRO_WIRED_DRIVE', label='GYRO_VERIFY_WIRING')
    if 'HORIZON_GYRO_WIRED_DRIVE' not in powered:
        raise RuntimeError(f'The dust did not power the lock independently of the drive: {powered}')
    routed = compare('wired', True, False)
    console.reply(f'setblock {supply} minecraft:air', f'setblock {lock} minecraft:air',
                  label='GYRO_REDSTONE_UNLOCK')
    restored = compare('restored', False, True)
    point = restored['sails']['point_from_anchor']
    if any(not math.isfinite(v) for v in point) or math.dist(point, (0, 0, 0)) > 8:
        raise RuntimeError(f'The finished sail mesh was drawn outside its plot anchor: {point}')

    def sails_are_spinning(state):
        sails = status_entry(state, 'bearing_rotors', controller)
        return (sails is not None and sails['entity'] == assembled['entity_id']
                and sails['vertices'] == restored['sails']['vertices']
                and math.dist(sails['point_from_anchor'], point) > 0.2)

    later = wait('gyro-sail-vertex-moves', sails_are_spinning, 15)
    delta = math.dist(status_entry(later, 'bearing_rotors', controller)['point_from_anchor'], point)
    ctl('screenshot', evidence / 'gyro-sails-spinning.png', timeout=45)
    report = {'controller': controller, 'sails_transferred': True,
              'source_cells_before': original, 'source_cells_after': transferred, 'sail_mesh_moved': delta,
              'level': level, 'free': allowed, 'locked': locked, 'wired': routed, 'restored': restored}
    (evidence / 'gyro-proof.json').write_text(json.dumps(report, indent=2), encoding='utf-8')
    print('HORIZON_GYRO_PROOF ' + json.dumps(report), flush=True)


if __name__ == '__main__':
    action, *paths = sys.argv[1:]
    {'prepare': prepare_assets, 'play': play}[action](*(Path(value).resolve() for value in paths))
