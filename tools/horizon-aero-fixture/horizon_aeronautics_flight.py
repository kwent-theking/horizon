"""Compare one Sable ship with its stock propellers off and on under normal gravity."""

from functools import partial
import math
import os
import re
import subprocess
import uuid

from client128 import export_states
from horizon_aeronautics_acceptance import NAME, NUMBER, split_numbers, vector, write_report
from horizon_fixture import ctl_client, server_console, stop_process, wait_status
from stand128 import PORT, running_server


START = (83.5, 191.0, 83.5)
ORIGIN = (81, 187, 81)
EYE = (93.5, 195.5, 93.5)
MOTOR_RPM = 128
MOUNTS = ((0, 0, 'east'), (4, 0, 'west'), (0, 4, 'east'), (4, 4, 'west'))
PROPELLER = 'aeronautics:andesite_propeller[facing=up,reversed=true]'
UUID = '[0-9a-fA-F]{8}-(?:[0-9a-fA-F]{4}-){3}[0-9a-fA-F]{12}'


def sample(console, label):
    raw = console.reply('sable info @l', label=label)
    match = re.search(UUID, raw)
    if match is None:
        raise ValueError(f'Missing stock Sable ship UUID: {raw}')
    xyz = ' +'.join(f'({NUMBER})' for _ in range(3))
    position = vector(split_numbers(raw, 'Position: +' + xyz, 'ship position'))
    velocity = vector(split_numbers(raw, 'Linear Velocity: +' + xyz, 'ship velocity'))
    return {'id': uuid.UUID(match[0]).hex, 'position': position, 'velocity': velocity}


def step_physics(console, ticks, label):
    def game_time(suffix):
        raw = console.reply('time query gametime', label=f'{label}_{suffix}')
        now, = split_numbers(raw, r'The time is (\d+)', 'server game time')
        return int(now)

    start = game_time('START')
    console.reply(f'tick step {ticks}', label=label)
    for attempt in range(8):
        elapsed = game_time(f'POLL_{attempt}') - start
        if elapsed == ticks:
            return
        if elapsed > ticks:
            break
    raise ValueError(f'Expected {ticks} frozen-server steps, observed {elapsed}: {label}')


def drive_commands(origin, powered):
    x0, y0, z0 = origin
    for dx, dz, direction in MOUNTS:
        x, z = x0 + dx, z0 + dz
        lever = x + (1 if direction == 'east' else -1)
        value = str(powered).lower()
        yield (f'setblock {lever} {y0 + 1} {z} '
               f'minecraft:lever[face=wall,facing={direction},powered={value}]')


def speed_samples(console, plot_min, label):
    x, y, z = plot_min
    speeds = []
    for i, (dx, dz, _) in enumerate(MOUNTS):
        raw = console.reply(f'data get block {x + dx} {y + 2} {z + dz} RotationSpeed',
                            label=f'{label}_{i}')
        speed, = split_numbers(raw, rf'following block data:\s*({NUMBER})[fF]?', 'propeller speed')
        speeds.append(speed)
    return speeds


def client_plot(wait, sample_data, label):
    matched = None

    def at_server_pose(status):
        nonlocal matched
        for plot in status.get('sable_plots') or []:
            if plot['id'] == sample_data['id'] and all(
                math.dist(vector(plot[field]), sample_data['position']) < 0.24
                for field in ('position', 'network_position')
            ):
                matched = plot
                return True
        return False

    wait('powered-flight-' + label, at_server_pose, 35)
    return matched


def scenario(console, ctl, wait, evidence):
    console.reply('forceload add 64 64 111 111', 'sable paused true', 'time set 6000',
                  'gamerule doDaylightCycle false', 'weather clear', 'gamerule doMobSpawning false',
                  label='AERO_POWER_PRELOAD', timeout=120)
    mounts = []
    for dx, dz, _ in MOUNTS:
        x, z = ORIGIN[0] + dx, ORIGIN[2] + dz
        mounts.extend((f'setblock {x} 187 {z} create:creative_motor[facing=up]{{ScrollValue:{MOTOR_RPM}}}',
                       f'setblock {x} 188 {z} create:clutch[axis=y]',
                       f'setblock {x} 189 {z} {PROPELLER}'))
    setup = console.reply(
        'fill 78 179 78 90 179 90 minecraft:smooth_stone',
        'fill 81 187 81 85 187 85 minecraft:spruce_planks',
        'fill 81 187 83 85 187 83 minecraft:cyan_concrete',
        'fill 83 187 81 83 187 85 minecraft:cyan_concrete',
        'setblock 83 188 83 minecraft:ochre_froglight',
        'fill 91 180 81 91 200 81 minecraft:white_concrete',
        'setblock 91 191 81 minecraft:orange_concrete',
        *mounts, *drive_commands(ORIGIN, powered=True),
        'sable assemble area 81 187 81 85 189 85',
        'sable forceload add @l',
        'sable teleport @l 83.5 191 83.5 0 0',
        label='AERO_POWER_ASSEMBLE', timeout=90,
    )
    if 'new sub-level' not in setup:
        raise ValueError(f'The server did not assemble the aircraft: {setup}')

    ctl('connect', f'127.0.0.1:{PORT}', NAME, timeout=60)
    wait('aero-flight-world', lambda s: (s.get('server') or {}).get('loaded')
         and (s.get('renderer') or {}).get('drawn_sections', 0) > 0, 360)
    console.reply(f'gamemode spectator {NAME}', f'tp {NAME} {" ".join(map(str, EYE))}',
                  label='AERO_POWER_CAMERA')
    ctl('look-at', *START)
    ctl('key', 'f1', 'tap')

    before = sample(console, 'AERO_POWER_BEFORE')
    if math.dist(before['position'], START) > 0.1:
        raise ValueError(f'Unexpected starting pose: {before}')
    first_plot = client_plot(wait, before, 'start')
    plot_min = tuple(first_plot['plot_min'])
    off = speed_samples(console, plot_min, 'AERO_OFF_SPEED')
    if any(abs(speed) > 0.025 for speed in off):
        raise ValueError(f'The control craft has spinning propellers: {off}')
    console.reply('tick freeze', 'sable paused false', label='AERO_FREE_IDLE')
    try:
        step_physics(console, 10, 'AERO_FREE_IDLE_STEP')
    finally:
        console.reply('sable paused true', 'tick unfreeze', label='AERO_FREE_IDLE_END')
    idle = sample(console, 'AERO_IDLE_POSE')
    drop = before['position'][1] - idle['position'][1]
    if idle['id'] != before['id'] or not 0.5 <= drop <= 7.0 or idle['velocity'][1] >= -0.2:
        raise ValueError(f'The unpowered craft did not fall in free air: {before} -> {idle}')
    idle_plot = client_plot(wait, idle, 'unpowered')
    ctl('look-at', *idle['position'])
    ctl('screenshot', evidence / '01-aeronautics-before.png', timeout=45)

    console.reply(*drive_commands(plot_min, powered=False), label='AERO_ENABLE_THRUST')
    for attempt in range(12):
        on = speed_samples(console, plot_min, f'AERO_ON_SPEED_{attempt}')
        if all(speed >= MOTOR_RPM * 0.3 * 0.8 for speed in on):
            break
        ctl('wait', 4, timeout=10)
    else:
        raise ValueError(f'The stock propellers did not approach {MOTOR_RPM} RPM: {on}')
    powered_start = sample(console, 'AERO_POWERED_START')
    if powered_start['id'] != idle['id'] or math.dist(powered_start['position'], idle['position']) > 0.15:
        raise ValueError(f'The craft changed pose while the propellers spun up: {idle} -> {powered_start}')

    console.reply('tick freeze', 'sable paused false', label='AERO_RELEASE_POWERED_CRAFT')
    trajectory = []
    try:
        for attempt in range(16):
            step_physics(console, 4, f'AERO_POWERED_STEP_{attempt}')
            moving = sample(console, f'AERO_MOVING_{attempt}')
            if moving['id'] != idle['id']:
                raise ValueError(f'Unexpected ship while powered: {moving}')
            trajectory.append(moving)
            if moving['position'][1] - before['position'][1] >= 2.0:
                break
    finally:
        console.reply('sable paused true', 'tick unfreeze', label='AERO_FREEZE_FOR_CAPTURE')
    after = sample(console, 'AERO_POWER_AFTER')
    climb = after['position'][1] - before['position'][1]
    if (after['id'] != idle['id'] or climb < 2.0
            or trajectory[-1]['position'][1] - before['position'][1] < 2.0
            or trajectory[-1]['velocity'][1] <= 0.2):
        raise ValueError(f'The same ship did not climb above its initial height: {before} -> {after}')
    aligned = client_plot(wait, after, 'end')
    ctl('look-at', *after['position'])
    ctl('screenshot', evidence / '02-aeronautics-powered.png', timeout=45)
    write_report(evidence / 'powered-flight-proof.json', {
        'run': os.environ['GITHUB_RUN_ID'], 'commit': os.environ['GITHUB_SHA'],
        'gravity': 'stock_overworld', 'configured_motor_rpm': MOTOR_RPM, 'server_start': before,
        'server_idle': idle, 'server_powered_start': powered_start, 'server_end': after,
        'client_start': first_plot, 'client_idle': idle_plot, 'client_end': aligned,
        'unpowered_speed': off, 'powered_speed': on, 'powered_trajectory': trajectory,
        'drop_blocks': drop, 'climb_above_initial_blocks': climb,
        'lift_blocks': after['position'][1] - powered_start['position'][1],
    })


def play(horizon, home, evidence):
    states = export_states(horizon, home, evidence)
    runtime = home.parent / 'runtime'
    runtime.mkdir(mode=0o700)
    bins = horizon / 'target' / 'fast'
    resources = horizon / '.local' / 'horizon-client' / '26.3'
    game = home.parent / 'horizon-game'
    env = dict(os.environ, XDG_RUNTIME_DIR=str(runtime), HORIZON_SERVER_STATES=str(states))
    command = [bins / 'horizon-client', '--resources', resources, '--control', '--offscreen',
               '--render-distance', '4', '--width', '1280', '--height', '720']
    with (evidence / 'horizon.log').open('wb') as log:
        client = subprocess.Popen(command, cwd=game, env=env, stdout=log, stderr=subprocess.STDOUT)
        try:
            ctl = ctl_client(bins, env, game)
            wait = partial(wait_status, ctl, client, evidence)
            wait('title', lambda state: state.get('screen') == 'title', 1200)
            with running_server(home, evidence, heap='4G') as server:
                scenario(server_console(server, evidence / 'server.log'), ctl, wait, evidence)
        finally:
            stop_process(client, timeout=15)
