"""Made-up density functions with the shape (not the numbers) of an overworld: make_resources.py DIR"""
import json, random, sys, pathlib
r = random.Random(5)
out = pathlib.Path(sys.argv[1], 'worldgen'); out.mkdir(parents=True, exist_ok=True)
noise = lambda o, n: json.dumps({'base_amplitude': 0.9, 'base_octave': o, 'octave_count': n, 'amplitude_modifiers': [1.0] * n})
noises = {'t:continents': noise(-9, 9), 't:erosion': noise(-9, 5), 't:ridges': noise(-7, 4), 't:offset': noise(-3, 3),
          't:rough': noise(-6, 5), 't:cave': noise(-6, 3), 't:temperature': noise(-10, 4), 't:vegetation': noise(-8, 4),
          't:barrier': noise(-3, 1), 't:flood': noise(-7, 1), 't:spread': noise(-5, 1), 't:lava': noise(-1, 1)}
op = lambda t, a, b: {'type': 'minecraft:' + t, 'left': a, 'right': b}
grad = lambda a, b, c, d: {'type': 'minecraft:gradient', 'axis': 'y', 'from_coordinate': a, 'from_value': b, 'to_coordinate': c, 'to_value': d}
climate = lambda n: {'type': 'minecraft:cache', 'input': {'type': 'minecraft:noise', 'noise': 't:' + n, 'shift_x': 't:shift_x', 'shift_z': 't:shift_z', 'xz_scale': 0.25, 'y_scale': 0.0}}
axes = ['t:continents', 't:erosion', 't:ridges', 't:ridges']
def spline(depth, lo, hi):
    n = [9, 6, 4, 3][depth]; at = sorted(r.uniform(-1, 1) for _ in range(n)); pts = []
    for i, a in enumerate(at):
        mid = lo + (hi - lo) * (i + r.random()) / n
        deep = depth < 3 and r.random() < [.7, .6, .5][depth]
        pts.append({'location': round(a, 4), 'derivative': 0.0, 'value': spline(depth + 1, mid - .1 * (hi - lo), mid + .1 * (hi - lo)) if deep else round(mid, 4)})
    return {'coordinate': axes[depth], 'points': pts}
blend = lambda first, s: {'type': 'minecraft:cache', 'input': {'type': 'minecraft:lerp', 'alpha': {'type': 'minecraft:blend_alpha'}, 'first': first, 'second': s}}
sp = lambda lo, hi: {'type': 'minecraft:spline', 'spline': spline(0, lo, hi)}
cheese = lambda depth: op('mul', {'type': 'minecraft:quarter_negative', 'input': op('mul', depth, 't:factor')}, 4.0)
dens = {'t:shift_x': {'type': 'minecraft:cache', 'input': {'type': 'minecraft:shift_a', 'noise': 't:offset'}},
        't:shift_z': {'type': 'minecraft:cache', 'input': {'type': 'minecraft:shift_b', 'noise': 't:offset'}},
        **{'t:' + n: climate(n) for n in ('continents', 'erosion', 'ridges', 'temperature', 'vegetation')},
        't:offset': blend({'type': 'minecraft:blend_offset'}, op('add', -0.5, sp(-.15, .45))), 't:factor': blend(10.0, sp(3.0, 6.5)),
        't:depth': op('add', grad(-64, 1.5, 320, -1.5), 't:offset')}
dens['t:surface'] = {'type': 'minecraft:find_top_surface', 'cell_height': 8, 'lower_bound': -64,
    'density': op('add', {'type': 'minecraft:lerp', 'alpha': grad(-64, 0.0, -40, 1.0), 'first': 0.12, 'second':
        {'type': 'minecraft:lerp', 'alpha': grad(240, 1.0, 256, 0.0), 'first': -0.08, 'second':
            {'type': 'minecraft:clamp', 'min': -64.0, 'max': 64.0, 'input': op('add', cheese('t:depth'), -0.7)}}}, -0.4),
    'upper_bound': {'type': 'minecraft:clamp', 'min': -40.0, 'max': 320.0, 'input': op('add', op('mul', op('sub', op('div', 0.27, 't:factor'), 't:offset'), -128.0), 128.0)}}
n3 = lambda n, xz, y: {'type': 'minecraft:noise', 'noise': 't:' + n, 'xz_scale': xz, 'y_scale': y}
dens['t:final'] = {'type': 'minecraft:interpolated', 'cell_size_xz': 4, 'cell_size_y': 8, 'input':
    {'type': 'minecraft:min', 'left': op('add', cheese('t:depth'), op('mul', 0.5, n3('rough', 1.0, 1.0))),
     'right': op('add', {'type': 'minecraft:abs', 'input': n3('cave', 1.0, 1.5)}, -0.08)}}
up = {'cell_size': 16, 'mode': 'interpolate_linear'}
dens['t:chunk_surface'] = {'type': 'minecraft:upscale', 'input': 't:surface', 'x': up, 'y': {**up, 'cell_size': 1}, 'z': up}
settings = {'noise_router': {'chunk_surface_level': 't:chunk_surface', 'final_density': 't:final', **{n: 't:' + n for n in ('continents', 'erosion', 'depth', 'ridges', 'temperature', 'vegetation')}},
    'aquifers': {'barrier': n3('barrier', 1.0, 0.5), 'fluid_level_floodedness': n3('flood', 1.0, 0.67), 'fluid_level_spread': n3('spread', 1.0, 0.7), 'lava': n3('lava', 1.0, 1.0),
        'exclusion': op('min', op('sub', -0.2, 't:erosion'), op('max', op('sub', 't:depth', 0.9), 0.0)), 'surface_level': 't:surface'}}
def write(name, d): (out / name).write_text(json.dumps({k: v if isinstance(v, str) else json.dumps(v) for k, v in d.items()}))
write('noises.json', noises); write('densities.json', dens); write('settings.json', {'minecraft:overworld': settings})
