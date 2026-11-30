import json
import tempfile
import unittest
from pathlib import Path

from horizon_aeronautics_acceptance import (
    WALK_START, collision, execute_phases, gyro_stop, server_player, validate_walks, wall_pose, wall_target,
)


def walkthrough(mid, end):
    return {
        'client_start': WALK_START, 'server_start': WALK_START, 'held_ticks': 33,
        'client_mid': (mid, 181, 82.5), 'client_end': (end, 181, 82.5), 'server_end': (end, 181, 82.5),
    }


class WallChecks(unittest.TestCase):
    def test_server_samples_parse_and_yaw_is_independently_checked(self):
        reply = 'HorizonQA has the following entity data: [8.07e1d, 181d, +82.5D]'
        self.assertEqual(server_player(reply), (80.7, 181, 82.5))
        with self.assertRaisesRegex(ValueError, 'Missing player Pos'):
            server_player('No entity was found')
        valid = 'Position: 83.50 182.50 82.50\nOrientation: 0.00 -0.71 0.00 0.71'
        self.assertEqual(wall_pose(valid)['position'], (83.5, 182.5, 82.5))
        with self.assertRaisesRegex(ValueError, '90-degree wall'):
            wall_pose(valid.replace('0.00 -0.71 0.00 0.71', '0.00 0.00 0.00 1.00'))
        self.assertIsNone(wall_target({'block': {'pos': [83, 182, 82]}}))
        backing = [20_481_034, 128, 20_481_032]
        self.assertEqual(wall_target({'block': {'pos': backing}}), backing)

    def test_collision_and_control_reject_stall_bypass_and_desync(self):
        blocked = walkthrough(82.7, 82.7)
        cleared = walkthrough(83.8, 86.7)
        validate_walks(blocked, cleared)
        with self.assertRaisesRegex(ValueError, 'failed to reach'):
            validate_walks(walkthrough(80.5, 80.5), cleared)
        with self.assertRaisesRegex(ValueError, 'Expected contact'):
            validate_walks(walkthrough(82.7, 86.7), cleared)
        with self.assertRaisesRegex(ValueError, 'Expected contact'):
            validate_walks(blocked, blocked)
        with self.assertRaisesRegex(ValueError, 'disagree'):
            validate_walks(blocked, dict(cleared, server_end=(82.7, 181, 82.5)))

    def test_wall_scenario_repeats_w_and_validates_two_authoritative_endpoints(self):
        class Console:
            def __init__(self):
                self.commands = {}

            def reply(self, *commands, label, timeout=15):
                self.commands[label] = commands
                if label == 'AERO_WALL_POSE':
                    return 'Position: 83.50 182.50 82.50\nOrientation: 0.00 -0.71 0.00 0.71'
                if label == 'AERO_WALL_BACKING':
                    return 'HORIZON_AERO_WALL_FOUND'
                if label == 'AERO_WALL_REMOVE':
                    return 'Removed HorizonYawWall'
                x = {'AERO_WALL_END_BLOCKED': 82.7, 'AERO_WALL_END_CLEARED': 86.7}.get(label, 80.5)
                return f'HorizonQA has the following entity data: [{x}d, 181.0d, 82.5d]'

        def frame(ticks, x):
            return {'ticks': ticks, 'player': {'on_ground': True, 'position': [x, 181, 82.5]}}

        states = iter(frame(ticks, x) for ticks, x in (
            (0, 80.5), (15, 82.7), (30, 82.7), (38, 82.7),
            (42, 80.5), (57, 84), (72, 86.65), (80, 86.7),
        ))
        commands = []

        def ctl(*args, timeout=15):
            commands.append(args)
            if args[0] == 'state':
                return next(states)

        def wait_status(label, predicate, timeout):
            self.assertTrue(predicate(frame(0, 80.5)))

        def wait_target(label, predicate):
            value = {'block': {'pos': [20_481_034, 128, 20_481_032]}} if label == 'wall-backing-target' else {}
            self.assertTrue(predicate(value))
            return value

        console = Console()
        with tempfile.TemporaryDirectory() as directory:
            folder = Path(directory)
            collision(console, ctl, wait_status, wait_target, folder)
            self.assertTrue((folder / 'collision-proof.json').is_file())
        self.assertEqual(console.commands['AERO_WALL_START_BLOCKED'], console.commands['AERO_WALL_START_CLEARED'])
        self.assertEqual(commands.count(('key', 'w', 'down')), 2)
        self.assertEqual(commands.count(('key', 'w', 'up')), 2)
        self.assertEqual(commands.count(('wait', 15)), 4)

    def test_a_missing_witness_cannot_turn_the_combined_run_green(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            report = root / 'combined.json'
            witness = root / 'flight.json'
            with self.assertRaises(SystemExit):
                execute_phases(report, {}, {
                    'wall': (lambda: None, ['wall.json']),
                    'flight': (lambda: witness.write_text('{"yaw":-7}', encoding='utf-8'), ['flight.json']),
                })
            result = json.loads(report.read_text(encoding='utf-8'))
            self.assertFalse(result['phases']['wall']['verified'])
            self.assertTrue(result['phases']['flight']['verified'])

    def test_stopped_gyro_rejects_rendered_sails_that_keep_moving(self):
        rotor = {'uuid': 'rotor', 'entity_id': 5, 'rpm': 0, 'sail_blocks': 4}

        class Console:
            def reply(self, *commands, label):
                return {
                    'AERO_GYRO_CUT_SHAFT': '[Server thread/INFO]: HORIZON_GYRO_CLUTCH_OFF',
                    'AERO_GYRO_STOP_RATE': '[Server thread/INFO]: block has the following block data: 0.001f\n'
                                          '[Server thread/INFO]: [Server] HORIZON_PORT_DONE_AERO_GYRO_STOP_RATE',
                    'AERO_GYRO_STOP_SAMPLE': 'HORIZON_GYRO_SAMPLE ' + json.dumps(rotor),
                }[label]

        def frame(x):
            return {'bearing_rotors': [{'entity': 5, 'vertices': 100, 'point_from_anchor': [x, 0, 1]}]}

        def wait(label, predicate, timeout):
            state = frame(0)
            self.assertTrue(predicate(state))
            return state

        with tempfile.TemporaryDirectory() as directory:
            folder = Path(directory)
            proof = {'controller': [20_481_034, 128, 20_481_032], 'restored': {'server': rotor}}
            (folder / 'gyro-proof.json').write_text(json.dumps(proof), encoding='utf-8')
            gyro_stop(Console(), lambda *args, timeout=15: frame(0), wait, folder)
            self.assertTrue((folder / 'gyro-stop-proof.json').is_file())
            with self.assertRaisesRegex(ValueError, 'kept moving'):
                gyro_stop(Console(), lambda *args, timeout=15: frame(0.4), wait, folder)


if __name__ == '__main__':
    unittest.main()
