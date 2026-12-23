import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';
import { GroundMap, type About } from '../src/map.ts';
import { pack, unpack } from '../src/pack.ts';

test('heights survive packing, even if they jump over the whole range', () => {
    const wild = Uint16Array.from({ length: 700 }, (_, i) => [0, 65535, 32768, i, 65535 - i][i % 5]!);
    assert.deepEqual(unpack(pack(wild, 28), 28), wild);
});

test('the map says the heights that the engine sees', () => {
    const about = JSON.parse(readFileSync(new URL('../../sites/rattlesnake.json', import.meta.url), 'utf8')) as About;
    const raw = readFileSync(new URL('../../sites/rattlesnake.bin', import.meta.url));
    const heights = new Uint16Array(raw.buffer.slice(raw.byteOffset, raw.byteOffset + raw.length));
    const map = new GroundMap(about, pack(heights, about.columns));
    assert.deepEqual(map.heights, heights);
    const at = (i: number, j: number): number => about.lowest + about.unit * heights[j * about.columns + i]!;
    const place = (i: number, j: number): [number, number] => [about.corner[0] + about.cell * i, about.corner[1] + about.cell * j];
    assert.ok(Math.abs(map.height(place(17, 40)) - at(17, 40)) < 1e-6);
    assert.ok(Math.abs(map.height(place(17.5, 40)) - (at(17, 40) + at(18, 40)) / 2) < 1e-6);
    assert.ok(Math.abs(map.drawn(place(17.5, 40.5)) - (at(17, 40) + at(18, 41)) / 2) < 1e-6);
    assert.ok(map.contains(place(0, 0)) && !map.contains(place(-1, 0)) && !map.contains(place(3, 3), 50));
});
